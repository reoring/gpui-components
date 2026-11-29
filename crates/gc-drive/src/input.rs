use gc_contract::{ErrorCode, GpcError, Node, PointerButton, Step};
use gpui_kit::{
    App, InputEvent as _, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, Window, point, px,
};

use crate::Next;

pub(crate) fn centre(node: &Node, window: &Window) -> Result<Point<Pixels>, GpcError> {
    if let Some([x, y, width, height]) = node.bounds {
        let viewport = window.viewport_size();
        if [x, y, width, height].into_iter().all(f32::is_finite)
            && width > 0.
            && height > 0.
            && x + width > 0.
            && y + height > 0.
            && px(x) < viewport.width
            && px(y) < viewport.height
        {
            return Ok(point(px(x + width / 2.), px(y + height / 2.)));
        }
    }
    Err(GpcError::new(
        ErrorCode::ActionUnsupported,
        format!("{} has no visible area for pointer input", node.node_ref),
    ))
}

enum Kind {
    Click {
        at: Point<Pixels>,
        button: MouseButton,
        count: u32,
        modifiers: Modifiers,
        previous: Modifiers,
    },
    Hover {
        at: Point<Pixels>,
    },
    Scroll {
        at: Point<Pixels>,
        delta: Point<Pixels>,
    },
    Drag {
        from: Point<Pixels>,
        to: Point<Pixels>,
    },
    Keys {
        keys: std::vec::IntoIter<Keystroke>,
    },
    Text {
        text: String,
    },
}

/// Coordinates and identity belong to phase zero, even when a press changes a node's label.
/// Each move ends at the same frame boundary as the Kit's input helpers, without drawing here.
pub(crate) struct Input {
    kind: Kind,
    phase: u32,
    node: Option<String>,
}

impl Input {
    pub(crate) fn new(
        step: &Step,
        node: Option<&Node>,
        destination: Option<&Node>,
        window: &Window,
        cx: &App,
    ) -> Result<Self, GpcError> {
        let at = || centre(node.expect("pointer steps have a resolved target"), window);
        let kind = match step {
            Step::Click {
                button,
                count,
                modifiers,
                ..
            } => {
                if *count == 0 || *count > (u32::MAX - 3) / 2 {
                    return Err(GpcError::new(
                        ErrorCode::InvalidArgument,
                        "click count must be positive and fit its input phases",
                    ));
                }
                let modifiers = match modifiers.as_deref() {
                    None | Some("") => Modifiers::default(),
                    Some(modifiers) => {
                        Keystroke::parse_with_os(&format!("{modifiers}-a"), cx.platform_info().os)
                            .map_err(|error| {
                                GpcError::new(ErrorCode::InvalidArgument, error.to_string())
                            })?
                            .modifiers
                    }
                };
                Kind::Click {
                    at: at()?,
                    button: match button {
                        PointerButton::Left => MouseButton::Left,
                        PointerButton::Right => MouseButton::Right,
                        PointerButton::Middle => MouseButton::Middle,
                    },
                    count: *count,
                    modifiers,
                    previous: window.modifiers(),
                }
            }
            Step::Hover { .. } => Kind::Hover { at: at()? },
            Step::Scroll { dx, dy, .. } => Kind::Scroll {
                at: at()?,
                delta: point(px(*dx), px(*dy)),
            },
            Step::Drag { .. } => Kind::Drag {
                from: at()?,
                to: centre(
                    destination.expect("drag has a resolved destination"),
                    window,
                )?,
            },
            Step::Key { keys } => {
                let keys = keys
                    .split_whitespace()
                    .map(|key| {
                        Keystroke::parse_with_os(key, cx.platform_info().os).map_err(|error| {
                            GpcError::new(ErrorCode::InvalidArgument, error.to_string())
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if keys.is_empty() {
                    return Err(GpcError::new(
                        ErrorCode::InvalidArgument,
                        "key needs at least one keystroke",
                    ));
                }
                Kind::Keys {
                    keys: keys.into_iter(),
                }
            }
            Step::Type { text } => Kind::Text { text: text.clone() },
            _ => unreachable!("only input steps prepare input"),
        };
        Ok(Self {
            kind,
            phase: 0,
            node: node.map(|node| node.node_ref.clone()),
        })
    }

    pub(crate) fn advance(
        &mut self,
        phase: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Next, GpcError> {
        if phase != self.phase {
            return Err(GpcError::new(
                ErrorCode::InvalidArgument,
                "Input phases must run consecutively from zero",
            ));
        }
        let done = match &mut self.kind {
            Kind::Click {
                at,
                button,
                count,
                modifiers,
                previous,
            } => {
                let change = modifiers != previous;
                let offset = u32::from(change);
                if change && phase == 0 {
                    change_modifiers(window, *modifiers, cx);
                    false
                } else if phase == offset {
                    move_pointer(window, *at, None, *modifiers, cx);
                    false
                } else if phase <= offset + *count * 2 {
                    let movement = phase - offset - 1;
                    let click_count = (movement / 2 + 1) as usize;
                    if movement % 2 == 0 {
                        mouse_down(window, *at, *button, click_count, *modifiers, cx);
                    } else {
                        mouse_up(window, *at, *button, click_count, *modifiers, cx);
                    }
                    phase == offset + *count * 2 && !change
                } else {
                    change_modifiers(window, *previous, cx);
                    true
                }
            }
            Kind::Hover { at } => {
                move_pointer(window, *at, None, window.modifiers(), cx);
                true
            }
            Kind::Scroll { at, delta } => {
                if phase == 0 {
                    move_pointer(window, *at, None, window.modifiers(), cx);
                    false
                } else {
                    window.dispatch_event(
                        ScrollEvent {
                            position: *at,
                            delta: ScrollDelta::Pixels(*delta),
                            modifiers: window.modifiers(),
                            ..Default::default()
                        }
                        .to_platform_input(),
                        cx,
                    );
                    true
                }
            }
            Kind::Drag { from, to } => {
                match phase {
                    0 => move_pointer(window, *from, None, window.modifiers(), cx),
                    1 => mouse_down(window, *from, MouseButton::Left, 1, window.modifiers(), cx),
                    2..=9 => {
                        let fraction = (phase - 1) as f32 / 8.;
                        let at = point(
                            from.x + (to.x - from.x) * fraction,
                            from.y + (to.y - from.y) * fraction,
                        );
                        move_pointer(window, at, Some(MouseButton::Left), window.modifiers(), cx);
                    }
                    _ => mouse_up(window, *to, MouseButton::Left, 1, window.modifiers(), cx),
                }
                phase == 10
            }
            Kind::Keys { keys } => {
                if let Some(key) = keys.next() {
                    press_key(window, key, cx);
                }
                keys.len() == 0
            }
            Kind::Text { text } => {
                // An empty physical key with explicit key_char commits the whole string through
                // GPUI's installed input handler, without interpreting text as keybindings.
                if !text.is_empty() {
                    window.dispatch_keystroke(
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: String::new(),
                            key_char: Some(std::mem::take(text)),
                        },
                        cx,
                    );
                }
                true
            }
        };
        self.phase += 1;
        Ok(if done {
            Next::Done {
                node: self.node.take(),
            }
        } else {
            Next::Again
        })
    }
}

fn move_pointer(
    window: &mut Window,
    position: Point<Pixels>,
    pressed_button: Option<MouseButton>,
    modifiers: Modifiers,
    cx: &mut App,
) {
    window.dispatch_event(
        MouseMoveEvent {
            position,
            pressed_button,
            modifiers,
        }
        .to_platform_input(),
        cx,
    );
}

fn mouse_down(
    window: &mut Window,
    position: Point<Pixels>,
    button: MouseButton,
    click_count: usize,
    modifiers: Modifiers,
    cx: &mut App,
) {
    window.dispatch_event(
        MouseDownEvent {
            position,
            button,
            click_count,
            modifiers,
            first_mouse: false,
        }
        .to_platform_input(),
        cx,
    );
}

fn mouse_up(
    window: &mut Window,
    position: Point<Pixels>,
    button: MouseButton,
    click_count: usize,
    modifiers: Modifiers,
    cx: &mut App,
) {
    window.dispatch_event(
        MouseUpEvent {
            position,
            button,
            click_count,
            modifiers,
        }
        .to_platform_input(),
        cx,
    );
}

fn change_modifiers(window: &mut Window, modifiers: Modifiers, cx: &mut App) {
    window.dispatch_event(
        ModifiersChangedEvent {
            modifiers,
            capslock: window.capslock(),
        }
        .to_platform_input(),
        cx,
    );
}

fn press_key(window: &mut Window, key: Keystroke, cx: &mut App) {
    // Enter and Tab are control keys: simulated IME would insert a newline/tab after a
    // deliberately propagated binding. Key-up is still required for button activation.
    let key = if matches!(key.key.as_str(), "enter" | "tab") {
        window.dispatch_event(
            KeyDownEvent {
                keystroke: key.clone(),
                is_held: false,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
        key
    } else {
        let key = key.with_simulated_ime();
        window.dispatch_keystroke(key.clone(), cx);
        key
    };
    window.dispatch_event(KeyUpEvent { keystroke: key }.to_platform_input(), cx);
}
