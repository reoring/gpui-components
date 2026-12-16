use std::{cell::OnceCell, sync::Arc};

use gc_diagram_model::canvas::geometry::ARROW_LENGTH;
use gpui_kit::component::{ActiveTheme as _, Theme, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{
    Board, Camera, Canvas, Item, LABEL_HEIGHT, LABEL_WIDTH, MIN_TEXT_ZOOM, Request, Target, V,
    camera, origin, pointer, size_of,
};

/// Implement on the GPUI view that owns the board. Both accessors must return
/// the same instance, or `None` if the document was closed between events.
pub trait Host: Sized + 'static {
    fn board(&self) -> Option<&Board>;
    fn board_mut(&mut self) -> Option<&mut Board>;

    /// Handle selection/focus, activation, or a proposed edit. The board will
    /// request a redraw after this callback, even when the edit is declined.
    fn request(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>);
}

/// Forward focused key events here after checking for dialogs and app shortcuts.
/// Escape clears selection, Enter activates, Delete/Backspace request removal.
/// Arrows move, Alt resizes, and Shift changes the step from 1 to 10.
pub fn key_down<H: Host>(
    host: &mut H,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let key = &event.keystroke;
    if let Some(board) = host.board_mut()
        && let Some(request) = board.key(&key.key, key.modifiers.shift, key.modifiers.alt)
    {
        host.request(request, window, cx);
        cx.notify();
        cx.stop_propagation();
    }
}

fn release<H: Host>(host: &mut H, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<H>) {
    if let Some(board) = host.board_mut()
        && board.drag.is_some()
    {
        if let Some(request) = board.release(pointer(event.position)) {
            host.request(request, window, cx);
        }
        cx.notify();
    }
}

/// Per-frame colors, including the six JSON Canvas presets. Hex codes in
/// the document always take precedence over the preset mapping.
#[derive(Clone, Copy)]
pub struct Palette {
    pub ink: Hsla,
    pub paper: Hsla,
    pub muted: Hsla,
    pub line: Hsla,
    pub dot: Hsla,
    pub shadow: Hsla,
    pub dark: bool,
    pub presets: [Hsla; 6],
}

impl Palette {
    pub fn new(theme: &Theme) -> Self {
        Self {
            ink: theme.foreground,
            paper: theme.background,
            muted: theme.muted_foreground,
            line: theme.border,
            dot: theme.muted_foreground.opacity(0.32),
            shadow: theme.foreground.opacity(0.08),
            dark: theme.is_dark(),
            presets: [
                theme.red,
                theme.warning,
                theme.yellow,
                theme.green,
                theme.cyan,
                theme.magenta,
            ],
        }
    }

    pub fn color(&self, code: &str) -> Hsla {
        match code.as_bytes() {
            [index @ b'1'..=b'6'] => self.presets[(index - b'1') as usize],
            [] => self.line,
            _ => Rgba::try_from(code).map(Hsla::from).unwrap_or(self.line),
        }
    }

    fn border(&self, code: &str) -> Hsla {
        if code.is_empty() {
            self.line
        } else {
            self.paper
                .blend(self.color(code).opacity(if self.dark { 0.8 } else { 0.72 }))
        }
    }
}

/// Resolve during `render` so palette changes are reflected immediately.
pub struct BoardStyle {
    pub palette: Palette,
    pub label: SharedString,
    pub empty: SharedString,
}

impl BoardStyle {
    pub fn new(theme: &Theme) -> Self {
        Self {
            palette: Palette::new(theme),
            label: "Canvas. Drag to pan, scroll to zoom, double-click to edit or add a card".into(),
            empty: "Double-click to add a card".into(),
        }
    }
}

/// Inputs to a host's visible-card callback. Frame dimensions are in pixels.
pub struct Card<'a> {
    pub index: usize,
    pub item: &'a Item,
    pub frame: V,
    pub zoom: f32,
    pub selected: bool,
    pub palette: &'a Palette,
}

impl Card<'_> {
    pub fn text_visible(&self) -> bool {
        self.frame.x >= 12. && self.frame.y >= 8. && self.zoom >= MIN_TEXT_ZOOM
    }
}

/// Return the default for an inert caption card. A body replaces the caption;
/// a title sits above the card. An image and its original dimensions render
/// as a group background or a fitted file preview. No image I/O is performed.
#[derive(Default)]
pub struct CardContent {
    pub body: Option<AnyElement>,
    pub title: Option<SharedString>,
    pub image: Option<(Arc<Image>, V)>,
    pub subtitle: Option<SharedString>,
}

// Construct strings only on first visibility (or on AX demand), never per frame.
#[derive(Default)]
struct Label {
    id: OnceCell<SharedString>,
    name: OnceCell<SharedString>,
    caption: OnceCell<SharedString>,
}

impl Label {
    fn name(&self, item: &Item) -> SharedString {
        self.name
            .get_or_init(|| {
                let caption = item.caption();
                let text = if caption.is_empty() {
                    item.text("id")
                } else {
                    caption
                };
                text.chars().take(128).collect::<String>().into()
            })
            .clone()
    }
}

pub(super) struct Labels {
    nodes: Vec<Label>,
    edges: Vec<Label>,
}

impl Labels {
    pub(super) fn new(board: &Canvas) -> Self {
        Self {
            nodes: board.nodes().iter().map(|_| Label::default()).collect(),
            edges: board.edges().iter().map(|_| Label::default()).collect(),
        }
    }
}

fn image_layer(image: Arc<Image>, original: V, frame: V, zoom: f32, style: &str) -> Div {
    let mut layer = div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .overflow_hidden();
    let picture = |image: Arc<Image>, x: f32, y: f32, w: f32, h: f32, fit| {
        img(image)
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .object_fit(fit)
    };
    if style == "repeat" {
        // Even a one-pixel texture on a huge group must not expand into millions of elements.
        let tile = original
            * zoom
                .max(frame.x / (original.x * 12.))
                .max(frame.y / (original.y * 12.));
        for row in 0..(frame.y / tile.y).ceil() as usize {
            for column in 0..(frame.x / tile.x).ceil() as usize {
                layer = layer.child(picture(
                    image.clone(),
                    column as f32 * tile.x,
                    row as f32 * tile.y,
                    tile.x,
                    tile.y,
                    ObjectFit::Cover,
                ));
            }
        }
        layer
    } else {
        layer.child(picture(
            image,
            0.,
            0.,
            frame.x,
            frame.y,
            if style == "ratio" {
                ObjectFit::Contain
            } else {
                ObjectFit::Cover
            },
        ))
    }
}

fn card_face(card: &Card<'_>, content: CardContent, label: &Label, theme: &Theme) -> Div {
    let (item, frame, zoom) = (card.item, card.frame, card.zoom);
    let group = item.text("type") == "group";
    let mut face = div().relative().size_full().overflow_hidden();
    if let Some((image, size)) = content.image {
        let style = if group {
            item.text("backgroundStyle")
        } else {
            "ratio"
        };
        face = face.child(
            image_layer(image, size, frame, zoom, style).opacity(if group { 0.65 } else { 1. }),
        );
        if !group {
            return face;
        }
    }
    if let Some(body) = content.body {
        return face.child(body);
    }
    if !card.text_visible() {
        return face;
    }
    let font = 16. * zoom;
    let text = |value: SharedString| {
        div()
            .w_full()
            .text_size(px(font))
            .line_height(px(font * 1.38))
            .whitespace_normal()
            .child(value)
    };
    let mut inner = v_flex().relative().w_full().gap_1().p(px(16. * zoom));
    let caption = label
        .caption
        .get_or_init(|| item.caption().chars().take(4096).collect::<String>().into())
        .clone();
    match item.text("type") {
        "file" => {
            inner = inner.child(text(caption).text_color(theme.primary));
            if let Some(subtitle) = content.subtitle {
                inner = inner.child(text(subtitle).text_color(theme.muted_foreground));
            }
        }
        "link" => inner = inner.child(text(caption).text_color(theme.cyan)),
        "group" => {
            if !caption.is_empty() {
                inner = inner.child(text(caption).bg(theme.background.opacity(0.85)));
            }
        }
        _ => inner = inner.child(text(caption)),
    }
    face.child(inner)
}

/// Paint the world-aligned grid and connections below the cards.
fn paint_board(
    editor: &Board,
    camera: Camera,
    size: V,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    palette: &Palette,
    primary: Hsla,
) {
    let point_at = |p: V| bounds.origin + point(px(p.x), px(p.y));
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let (first, step) = camera::grid(camera, size);
        let diameter = px(1.5);
        let scale = window.scale_factor();
        let snap = |pos: f32| (pos * scale).round() / scale;
        let mut y = first.y;
        while y < size.y {
            let mut x = first.x;
            while x < size.x {
                let dot = Bounds::new(
                    point_at(V::new(snap(x), snap(y))),
                    gpui_kit::size(diameter, diameter),
                );
                window.paint_quad(fill(dot, palette.dot).corner_radii(diameter / 2.));
                x += step;
            }
            y += step;
        }
        for (i, edge) in editor.board.edges().iter().enumerate() {
            let mut route = editor.curve(i);
            route.points = route.points.map(|p| camera.screen(p, size));
            if route.points.iter().all(|p| p.x < -12.)
                || route.points.iter().all(|p| p.x > size.x + 12.)
                || route.points.iter().all(|p| p.y < -12.)
                || route.points.iter().all(|p| p.y > size.y + 12.)
            {
                continue;
            }
            let selected = editor.selected == Some(Target::Edge(i));
            let paint = if selected {
                primary
            } else {
                palette.border(edge.text("color"))
            };
            let scale = camera.zoom;
            let stroke = if selected { 3.5 } else { 2. };
            let mut path = PathBuilder::stroke(px((stroke * scale).max(0.5)));
            let [a, b, c, d] = route.points;
            path.move_to(point_at(a));
            path.cubic_bezier_to(point_at(d), point_at(b), point_at(c));
            if let Ok(path) = path.build() {
                window.paint_path(path, paint);
            }
            for [l, tip, r] in route.arrowheads(ARROW_LENGTH * scale) {
                let mut triangle = PathBuilder::fill();
                triangle.move_to(point_at(l));
                triangle.line_to(point_at(tip));
                triangle.line_to(point_at(r));
                triangle.close();
                if let Ok(path) = triangle.build() {
                    window.paint_path(path, paint);
                }
            }
        }
    });
}

fn accessible<H: Host>(
    target: Target,
    item: &Item,
    editor: &Board,
    cx: &Context<H>,
) -> Stateful<Div> {
    let (kind, label) = match target {
        Target::Node(i) => ("node", &editor.labels.nodes[i]),
        Target::Edge(i) => ("edge", &editor.labels.edges[i]),
    };
    let id = label
        .id
        .get_or_init(|| format!("{}.{kind}.{}", editor.id, item.text("id")).into());
    let view = cx.entity().downgrade();
    let revision = std::rc::Rc::downgrade(&editor.viewport);
    div()
        .id(id.clone())
        .role(Role::Button)
        .accessibility_id(id.clone())
        .aria_label(label.name(item))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            view.update(cx, |host, cx| {
                let Some(board) = host.board_mut() else {
                    return;
                };
                // The AX snapshot may refer to indices in a replaced document.
                if !std::ptr::eq(revision.as_ptr(), std::rc::Rc::as_ptr(&board.viewport)) {
                    return;
                }
                let request = board.select(Some(target));
                host.request(request, window, cx);
                cx.notify();
            })
            .ok();
        })
}

fn pinned(element: Stateful<Div>) -> Stateful<Div> {
    element.absolute().top_0().left_0().size(px(1.))
}

impl Board {
    /// A clipped, flex-growing board. The returned element accepts GPUI handlers,
    /// e.g. for application-specific drops. Attach [`key_down`] to the focused view.
    pub fn render<H: Host>(
        &mut self,
        style: BoardStyle,
        window: &mut Window,
        cx: &mut Context<H>,
        mut contents: impl FnMut(&Card<'_>, &mut Window, &mut App) -> CardContent,
    ) -> Stateful<Div> {
        let editor = self;
        let size = editor.size();
        if editor.camera.is_none() && size.x > 0. && size.y > 0. {
            editor.fit();
        }
        let camera = editor.camera();
        let palette = style.palette;
        let view = cx.entity();
        let viewport = editor.viewport.clone();
        let mut board = div()
            .id(editor.board_id.clone())
            .role(Role::Group)
            .accessibility_id(editor.board_id.clone())
            .aria_label(style.label)
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(cx.theme().background)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|host, e: &MouseDownEvent, window, cx| {
                    let Some(board) = host.board_mut() else {
                        return;
                    };
                    let request = board.press(e.position, e.modifiers.shift, e.click_count >= 2);
                    cx.stop_propagation();
                    host.request(request, window, cx);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|host, e: &MouseMoveEvent, _, cx| {
                if let Some(board) = host.board_mut()
                    && board.drag.is_some()
                {
                    if e.pressed_button == Some(MouseButton::Left) {
                        board.update_drag(pointer(e.position));
                    } else {
                        board.cancel_drag();
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .on_scroll(cx.listener(|host, e: &ScrollEvent, _, cx| {
                if let Some(board) = host.board_mut()
                    && board.drag.is_none()
                {
                    let lines = match e.delta {
                        ScrollDelta::Lines(delta) => delta.y,
                        ScrollDelta::Pixels(delta) => f32::from(delta.y) / 48.,
                    };
                    board.zoom((lines * 0.15).clamp(-1., 1.).exp(), board.local(e.position));
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(
                canvas(
                    move |bounds, window, _| {
                        let previous = viewport.replace(bounds);
                        if previous.size != bounds.size {
                            window.request_animation_frame();
                        }
                    },
                    move |bounds, _, window, cx| {
                        if let Some(editor) = view.read(cx).board() {
                            paint_board(
                                editor,
                                camera,
                                size,
                                bounds,
                                window,
                                &palette,
                                cx.theme().primary,
                            );
                        }
                    },
                )
                .absolute()
                .left_0()
                .top_0()
                .size_full(),
            );
        // Keep offscreen items directly pressable even when an AX client rejects
        // nodes with no visible area. Stack their stand-ins on a single clipped pixel.
        let mut offscreen = div()
            .absolute()
            .top_0()
            .left_0()
            .size(px(1.))
            .overflow_hidden();
        let ax_active = window.is_a11y_active();
        for (i, item) in editor.board.nodes().iter().enumerate() {
            let target = Target::Node(i);
            let rect = editor.rects()[i];
            let at = camera.screen(origin(rect), size);
            let frame = size_of(rect) * camera.zoom;
            if at.x > size.x
                || at.y > size.y
                || at.x + frame.x < 0.
                || at.y + frame.y < 0.
                || size == V::ZERO
            {
                if ax_active {
                    offscreen = offscreen.child(pinned(accessible(target, item, editor, cx)));
                }
                continue;
            }
            let group = item.text("type") == "group";
            let selected = editor.selected == Some(target);
            let info = Card {
                index: i,
                item,
                frame,
                zoom: camera.zoom,
                selected,
                palette: &palette,
            };
            let mut content = contents(&info, window, cx);
            let theme = cx.theme();
            let code = item.text("color");
            let tone = palette.border(code);
            let fill = if group {
                tone.opacity(0.14)
            } else if code.is_empty() {
                palette.paper
            } else {
                palette
                    .paper
                    .blend(
                        palette
                            .color(code)
                            .opacity(if palette.dark { 0.14 } else { 0.072 }),
                    )
            };
            if let Some(title) = content.title.take()
                && camera.zoom >= MIN_TEXT_ZOOM
            {
                board = board.child(
                    div()
                        .absolute()
                        .left(px(at.x))
                        .top(px(at.y - 23. * camera.zoom))
                        .max_w(px(frame.x))
                        .truncate()
                        .text_size(px(16. * camera.zoom))
                        .line_height(px(21. * camera.zoom))
                        .text_color(palette.muted)
                        .child(title),
                );
            }
            let mut card = accessible(target, item, editor, cx)
                .absolute()
                .top(px(at.y))
                .left(px(at.x))
                .w(px(frame.x))
                .h(px(frame.y))
                .overflow_hidden()
                .rounded(px(8. * camera.zoom))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(camera.zoom), palette.shadow)
                        .blur_radius(px(2. * camera.zoom)),
                ])
                .bg(fill)
                .border(px((if selected || !code.is_empty() { 2. } else { 1. }
                    * camera.zoom)
                    .max(0.5)))
                .border_color(if selected { theme.primary } else { tone })
                .text_color(palette.ink)
                .cursor_grab()
                .child(card_face(&info, content, &editor.labels.nodes[i], theme));
            if selected {
                card = card.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .right_0()
                        .size(px(13.))
                        .rounded_tl(px(4.))
                        .bg(theme.primary)
                        .cursor(CursorStyle::ResizeUpLeftDownRight),
                );
            }
            board = board.child(card);
        }
        for (i, edge) in editor.board.edges().iter().enumerate() {
            let target = Target::Edge(i);
            let mid = camera.screen(editor.curve(i).at(0.5), size);
            if edge.caption().is_empty()
                || camera.zoom < MIN_TEXT_ZOOM
                || mid.x + LABEL_WIDTH * camera.zoom * 0.5 < 0.
                || mid.y + LABEL_HEIGHT * camera.zoom * 0.5 < 0.
                || mid.x - LABEL_WIDTH * camera.zoom * 0.5 > size.x
                || mid.y - LABEL_HEIGHT * camera.zoom * 0.5 > size.y
            {
                if ax_active {
                    offscreen = offscreen.child(pinned(accessible(target, edge, editor, cx)));
                }
                continue;
            }
            let theme = cx.theme();
            board = board.child(
                accessible(target, edge, editor, cx)
                    .absolute()
                    .left(px(mid.x - LABEL_WIDTH * camera.zoom * 0.5))
                    .top(px(mid.y - LABEL_HEIGHT * camera.zoom * 0.5))
                    .w(px(LABEL_WIDTH * camera.zoom))
                    .h(px(LABEL_HEIGHT * camera.zoom))
                    .flex()
                    .justify_center()
                    .items_center()
                    .cursor_pointer()
                    .child(
                        div()
                            .px(px(6. * camera.zoom))
                            .rounded(px(4. * camera.zoom))
                            .bg(palette.paper)
                            .truncate()
                            .text_size(px(20. * camera.zoom))
                            .line_height(px(LABEL_HEIGHT * camera.zoom))
                            .text_color(if editor.selected == Some(target) {
                                theme.primary
                            } else {
                                palette.ink
                            })
                            .child(editor.labels.edges[i].name(edge)),
                    ),
            );
        }
        if ax_active {
            board = board.child(offscreen);
        }
        if editor.board.nodes().is_empty() && !style.empty.is_empty() {
            let id: SharedString = format!("{}.empty", editor.id).into();
            board = board.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .id(id.clone())
                            .role(Role::Label)
                            .accessibility_id(id)
                            .aria_label(style.empty.clone())
                            .child(style.empty)
                            .text_color(cx.theme().muted_foreground)
                            .text_sm(),
                    ),
            );
        }
        board
    }
}
