use std::cell::OnceCell;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{prelude::*, *};

use super::{Colors, Drawing, DrawingEvent, Edit, Host, Kind, Tool, paint};

#[derive(Clone, Copy)]
enum Command {
    Tool(Tool),
    Edit,
    Delete,
    Fit,
    Zoom(f32),
    Cancel,
}

const BUTTONS: [(&str, &str, &str, Command); 14] = [
    (
        "select",
        "Select",
        "Select, move or resize · V",
        Command::Tool(Tool::Select),
    ),
    ("pan", "Pan", "Drag to pan · H", Command::Tool(Tool::Pan)),
    (
        "rectangle",
        "Box",
        "Rectangle · R",
        Command::Tool(Tool::Draw(Kind::Rectangle)),
    ),
    (
        "ellipse",
        "Ellipse",
        "Ellipse · O",
        Command::Tool(Tool::Draw(Kind::Ellipse)),
    ),
    (
        "diamond",
        "Diamond",
        "Diamond · D",
        Command::Tool(Tool::Draw(Kind::Diamond)),
    ),
    (
        "line",
        "Line",
        "Line · L",
        Command::Tool(Tool::Draw(Kind::Line)),
    ),
    (
        "arrow",
        "Arrow",
        "Arrow · A",
        Command::Tool(Tool::Draw(Kind::Arrow)),
    ),
    (
        "freedraw",
        "Pen",
        "Freehand drawing · P",
        Command::Tool(Tool::Draw(Kind::Freedraw)),
    ),
    (
        "text",
        "Text",
        "Click to place text · T",
        Command::Tool(Tool::Draw(Kind::Text)),
    ),
    (
        "edit",
        "Edit",
        "Edit text and colours · Enter",
        Command::Edit,
    ),
    ("delete", "Delete", "Delete selection", Command::Delete),
    ("zoom-out", "−", "Zoom out", Command::Zoom(0.8)),
    ("fit", "Fit", "Fit drawing · 0", Command::Fit),
    ("zoom-in", "+", "Zoom in", Command::Zoom(1.25)),
];

/// Build IDs once; don't copy the labels of a large drawing on each pan.
pub(super) struct Controls {
    prefix: String,
    buttons: [SharedString; BUTTONS.len()],
    surface: SharedString,
    omitted: SharedString,
    omission_label: OnceCell<SharedString>,
    items: SharedString,
    labels: OnceCell<Vec<(SharedString, SharedString)>>,
}

impl Controls {
    pub(super) fn new(prefix: &str) -> Self {
        let id = |suffix: &str| SharedString::from(format!("{prefix}.{suffix}"));
        Self {
            prefix: prefix.to_owned(),
            buttons: BUTTONS.map(|(name, ..)| id(name)),
            surface: id("surface"),
            omitted: id("omitted"),
            omission_label: OnceCell::new(),
            items: id("items"),
            labels: OnceCell::new(),
        }
    }

    pub(super) fn invalidate_items(&mut self) {
        self.labels.take();
        self.omission_label.take();
    }
}

fn command<T: Host>(view: &mut T, cmd: Command, window: &mut Window, cx: &mut Context<T>) {
    let Some(drawing) = view.drawing_mut() else {
        return;
    };
    window.focus(&drawing.focus, cx);
    drawing.drag = None;
    match cmd {
        Command::Tool(tool) => drawing.select_tool(tool),
        Command::Cancel => {
            drawing.select_tool(Tool::Select);
            drawing.selected = None;
        }
        Command::Delete => {
            if let Some(i) = drawing.selected {
                view.on_drawing_event(DrawingEvent::Edit(Edit::Delete(i)), window, cx);
            }
        }
        Command::Edit => {
            if let Some(i) = drawing.selected {
                let shape = drawing.scene.shapes()[i].clone();
                view.on_drawing_event(
                    DrawingEvent::Dialog {
                        index: Some(i),
                        shape,
                    },
                    window,
                    cx,
                );
            }
        }
        Command::Fit => drawing.camera.fit(&drawing.scene),
        Command::Zoom(factor) => drawing.camera.zoom_at(drawing.camera.screen, factor),
    }
    cx.notify();
}

fn key<T: Host>(view: &mut T, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<T>) {
    if !view.drawing().is_some_and(|d| d.focus.is_focused(window)) {
        return;
    }
    let mods = event.keystroke.modifiers;
    if mods.control || mods.platform || mods.alt {
        return;
    }
    let cmd = match event.keystroke.key.as_str() {
        "escape" => Command::Cancel,
        "backspace" | "delete" => Command::Delete,
        "enter" => Command::Edit,
        "0" => Command::Fit,
        "-" => Command::Zoom(0.8),
        "=" | "+" => Command::Zoom(1.25),
        "v" => Command::Tool(Tool::Select),
        "h" => Command::Tool(Tool::Pan),
        "r" => Command::Tool(Tool::Draw(Kind::Rectangle)),
        "o" => Command::Tool(Tool::Draw(Kind::Ellipse)),
        "d" => Command::Tool(Tool::Draw(Kind::Diamond)),
        "l" => Command::Tool(Tool::Draw(Kind::Line)),
        "a" => Command::Tool(Tool::Draw(Kind::Arrow)),
        "p" => Command::Tool(Tool::Draw(Kind::Freedraw)),
        "t" => Command::Tool(Tool::Draw(Kind::Text)),
        _ => return,
    };
    command(view, cmd, window, cx);
    cx.stop_propagation();
}

impl Drawing {
    /// Draw the toolbar and viewport in the available space. Pass the current
    /// page palette (or `Colors::from(cx.theme())`) during each window's render.
    pub fn render<T: Host>(
        &self,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> AnyElement {
        let mut tools = h_flex()
            .flex_wrap()
            .flex_shrink_0()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border);
        for ((_, label, title, cmd), id) in BUTTONS.into_iter().zip(&self.controls.buttons) {
            let button = Button::new(id.clone())
                .ghost()
                .xsmall()
                .label(label)
                .accessibility_id(id.clone())
                .accessibility_label(title)
                .tooltip(title)
                .on_click(cx.listener(move |view, _, window, cx| command(view, cmd, window, cx)));
            tools = tools.child(match cmd {
                Command::Tool(tool) => button.selected(self.tool == tool),
                Command::Edit | Command::Delete => button.disabled(self.selected.is_none()),
                _ => button,
            });
        }
        let mut body = v_flex().size_full().overflow_hidden().child(tools);
        if self.scene.unsupported > 0 {
            let text = self.controls.omission_label.get_or_init(|| {
                SharedString::from(format!(
                    "{} unsupported elements preserved but not shown",
                    self.scene.unsupported
                ))
            });
            body = body.child(
                div()
                    .id(self.controls.omitted.clone())
                    .role(Role::Label)
                    .accessibility_id(self.controls.omitted.clone())
                    .aria_label(text.clone())
                    .child(text.clone())
                    .px_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        let mut surface = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .id(self.controls.surface.clone())
            .role(Role::Group)
            .accessibility_id(self.controls.surface.clone())
            .aria_label("Drawing. Drag empty space to pan, scroll to zoom, double-click to edit.")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(key))
            .child(paint::surface(cx.entity(), colors));
        if window.is_a11y_active() {
            surface = surface.child(self.accessible_items(cx));
        }
        body.child(surface).into_any_element()
    }

    fn accessible_items<T: Host>(&self, cx: &mut Context<T>) -> Stateful<Div> {
        // Give all virtual items one visible pixel. Some clients refuse to
        // press nodes outside the viewport or with no area.
        let pinned = || div().absolute().top_0().left_0().size(px(1.));
        let mut list = pinned()
            .overflow_hidden()
            .id(self.controls.items.clone())
            .role(Role::List)
            .accessibility_id(self.controls.items.clone())
            .aria_label("Drawing elements");
        let labels = self.controls.labels.get_or_init(|| {
            let prefix = &self.controls.prefix;
            self.scene
                .shapes()
                .iter()
                .enumerate()
                .map(|(i, shape)| {
                    let id = if let Some(id) = self.scene.id(i) {
                        format!("{prefix}.item.{id}")
                    } else {
                        format!("{prefix}.unnamed.{i}")
                    };
                    let label = if shape.text.is_empty() {
                        SharedString::from(shape.kind.name())
                    } else {
                        SharedString::from(shape.text.clone())
                    };
                    (SharedString::from(id), label)
                })
                .collect()
        });
        for (i, (id, label)) in labels.iter().enumerate() {
            let mut item = pinned()
                .id(id.clone())
                .role(Role::ListItem)
                .accessibility_id(id.clone())
                .aria_label(label.clone())
                .aria_selected(self.selected == Some(i));
            if !self.scene.shapes()[i].locked {
                let revision = self.revision;
                let focus = self.focus.clone();
                let select = move |view: &mut T, window: &mut Window, cx: &mut Context<T>| {
                    if let Some(drawing) = view.drawing_mut()
                        && drawing.revision == revision
                        && drawing.focus == focus
                    {
                        window.focus(&drawing.focus, cx);
                        drawing.select_tool(Tool::Select);
                        drawing.selected = Some(i);
                        cx.notify();
                    }
                };
                let press = select.clone();
                let activate = cx.listener(move |view, _: &(), window, cx| press(view, window, cx));
                item = item
                    .on_click(cx.listener(move |view, _, window, cx| select(view, window, cx)))
                    .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                        activate(&(), window, cx)
                    });
            }
            list = list.child(item);
        }
        list
    }
}
