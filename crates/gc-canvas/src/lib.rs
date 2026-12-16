//! An interactive JSON Canvas board for GPUI Kit. Keep a [`Board`] in the view
//! implementing [`Host`]. Dragging previews geometry without modifying the scene;
//! the host decides whether to accept a [`Request::Reframe`] or persist it first.
//! Card renderers run only for visible cards. No file or URL is opened by the board.
//!
//! ```
//! use gc_canvas::{Board, BoardStyle, CardContent, Host, Request};
//! use gpui_kit::{component::{ActiveTheme as _, v_flex}, prelude::*, *};
//!
//! struct Map(Board);
//!
//! impl Host for Map {
//!     fn board(&self) -> Option<&Board> { Some(&self.0) }
//!     fn board_mut(&mut self) -> Option<&mut Board> { Some(&mut self.0) }
//!     fn request(&mut self, event: Request, _: &mut Window, _: &mut Context<Self>) {
//!         if let Request::Reframe(rects) = event {
//!             if let Ok(next) = self.0.document().clone().reframe(&rects) {
//!                 self.0.reload(next);
//!             }
//!         }
//!     }
//! }
//!
//! impl Render for Map {
//!     fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
//!         let style = BoardStyle::new(cx.theme());
//!         v_flex().size_full().child(self.0.render(style, window, cx,
//!             |_, _, _| CardContent::default()))
//!     }
//! }
//!
//! let map = Map(Board::new("map", gc_canvas::Canvas::parse("{}").unwrap()));
//! ```
//!
//! Run `cargo run -p gc-canvas --example board` for a standalone editor.

#![forbid(unsafe_code)]

use std::{cell::Cell, rc::Rc};

use Vec2 as V;
use gc_diagram_model::canvas::geometry::{Curve, SceneBounds, origin, size_of};
pub use gc_diagram_model::{
    Vec2,
    canvas::{Canvas, Item, Rect},
};
use gpui_kit::{Bounds, Pixels, Point};

mod camera;
mod view;

pub use camera::Camera;
pub use view::{BoardStyle, Card, CardContent, Host, Palette, key_down};

const LABEL_WIDTH: f32 = 128.;
const LABEL_HEIGHT: f32 = 26.;
const MIN_TEXT_ZOOM: f32 = 0.08;

/// An index in the current document. Use [`Target::resolve`] after a replacement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Node(usize),
    Edge(usize),
}

impl Target {
    /// The addressed item. The index must belong to `canvas`.
    pub fn item(self, canvas: &Canvas) -> &Item {
        match self {
            Self::Node(i) => &canvas.nodes()[i],
            Self::Edge(i) => &canvas.edges()[i],
        }
    }

    pub fn resolve(canvas: &Canvas, node: bool, id: &str) -> Option<Self> {
        if node {
            canvas
                .nodes()
                .iter()
                .position(|n| n.text("id") == id)
                .map(Self::Node)
        } else {
            canvas
                .edges()
                .iter()
                .position(|e| e.text("id") == id)
                .map(Self::Edge)
        }
    }
}

/// Requests are synchronous and refer to the current document. Selection has
/// already changed on `Selected` and `Edit`. Other edits are proposals only.
#[derive(Debug, PartialEq)]
pub enum Request {
    Selected(Option<Target>),
    Edit(Target),
    Add(Vec2),
    Connect {
        from: usize,
        to: usize,
    },
    Delete(Target),
    /// One rectangle per node, in document order, ready for [`Canvas::reframe`].
    Reframe(Vec<Rect>),
}

enum Drag {
    Pan {
        press: V,
        center: V,
    },
    Cards {
        index: usize,
        press: V,
        resize: bool,
        moving: Vec<usize>,
        preview: Vec<Rect>,
    },
}

fn pointer(p: Point<Pixels>) -> V {
    V::new(f32::from(p.x), f32::from(p.y))
}

fn members(board: &Canvas, i: usize, resize: bool) -> Vec<usize> {
    if resize || board.nodes()[i].text("type") != "group" {
        return vec![i];
    }
    let group = board.rects()[i];
    board
        .rects()
        .iter()
        .enumerate()
        .filter_map(|(j, &r)| group.encloses(r).then_some(j))
        .collect()
}

fn transform(before: &[Rect], preview: &mut [Rect], members: &[usize], resize: bool, delta: V) {
    let (dx, dy) = (delta.x.round() as i32, delta.y.round() as i32);
    for &i in members {
        let mut r = before[i];
        if resize {
            r.width = r.width.saturating_add(dx).max(48.min(r.width));
            r.height = r.height.saturating_add(dy).max(32.min(r.height));
        } else {
            r.x = r.x.saturating_add(dx);
            r.y = r.y.saturating_add(dy);
        }
        preview[i] = r;
    }
}

/// Per-view interaction state. The document remains the last accepted revision.
pub struct Board {
    id: gpui_kit::SharedString,
    board_id: gpui_kit::SharedString,
    board: Canvas,
    viewport: Rc<Cell<Bounds<Pixels>>>,
    camera: Option<Camera>,
    selected: Option<Target>,
    connecting: bool,
    drag: Option<Drag>,
    labels: view::Labels,
}

impl Board {
    /// `id` namespaces element and accessibility IDs within the window.
    pub fn new(id: impl Into<gpui_kit::SharedString>, board: Canvas) -> Self {
        let id = id.into();
        Self {
            board_id: format!("{id}.board").into(),
            id,
            labels: view::Labels::new(&board),
            board,
            viewport: Rc::default(),
            camera: None,
            selected: None,
            connecting: false,
            drag: None,
        }
    }

    pub fn document(&self) -> &Canvas {
        &self.board
    }

    pub fn selected(&self) -> Option<Target> {
        self.selected
    }

    pub fn connecting(&self) -> bool {
        self.connecting
    }

    /// Select another card by pointer or accessibility press to request an edge.
    pub fn toggle_connection(&mut self) {
        self.cancel_drag();
        self.connecting = !self.connecting && matches!(self.selected, Some(Target::Node(_)));
    }

    pub fn cancel_drag(&mut self) {
        self.drag = None;
    }

    /// Replace the document while following the selected node or edge by ID.
    pub fn reload(&mut self, board: Canvas) {
        let selected = self.selected.and_then(|s| {
            Target::resolve(
                &board,
                matches!(s, Target::Node(_)),
                s.item(&self.board).text("id"),
            )
        });
        self.replace(board, selected);
    }

    /// Accept a document and select an item in the new revision. Keep the camera.
    pub fn replace(&mut self, board: Canvas, selected: Option<Target>) {
        self.selected = selected.filter(|target| match *target {
            Target::Node(i) => i < board.nodes().len(),
            Target::Edge(i) => i < board.edges().len(),
        });
        self.labels = view::Labels::new(&board);
        self.board = board;
        // The viewport doubles as the identity checked by deferred AX actions.
        self.viewport = Rc::new(Cell::new(self.viewport.get()));
        self.connecting = false;
        self.drag = None;
    }

    pub fn size(&self) -> V {
        let size = self.viewport.get().size;
        V::new(f32::from(size.width), f32::from(size.height))
    }

    fn local(&self, position: Point<Pixels>) -> V {
        pointer(position - self.viewport.get().origin)
    }

    /// Convert a GPUI window coordinate (e.g. a drop location) to scene coordinates.
    pub fn world_position(&self, position: Point<Pixels>) -> V {
        self.camera().world(self.local(position), self.size())
    }

    /// Current geometry, including the temporary overlay during a drag.
    pub fn rects(&self) -> &[Rect] {
        match &self.drag {
            Some(Drag::Cards { preview, .. }) if !preview.is_empty() => preview,
            _ => self.board.rects(),
        }
    }

    fn curve(&self, i: usize) -> Curve {
        let (a, b) = self.board.endpoints()[i];
        Curve::new(self.rects()[a], self.rects()[b], &self.board.edges()[i])
    }

    fn fitted(&self) -> Camera {
        let mut bounds = SceneBounds::for_cards(self.rects());
        if let Some(bounds) = &mut bounds {
            for i in 0..self.board.edges().len() {
                for p in self.curve(i).points {
                    bounds.include(p);
                }
            }
        }
        Camera::fit(bounds, self.size())
    }

    pub fn camera(&self) -> Camera {
        self.camera.unwrap_or_else(|| self.fitted())
    }

    pub fn fit(&mut self) {
        self.cancel_drag();
        self.camera = Some(self.fitted());
    }

    /// Zoom around a point in viewport-local pixels.
    pub fn zoom(&mut self, factor: f32, at: V) {
        self.cancel_drag();
        let mut camera = self.camera();
        camera.zoom_at(factor, at, self.size());
        self.camera = Some(camera);
    }

    /// Topmost target at a viewport-local point, and whether its resize grip was hit.
    pub fn hit(&self, at: V) -> (Option<Target>, bool) {
        let camera = self.camera();
        let p = camera.world(at, self.size());
        if let Some(Target::Node(i)) = self.selected
            && !self.connecting
        {
            let r = self.rects()[i];
            let corner = (p - origin(r) - size_of(r)) * camera.zoom;
            if (-16.0..=4.0).contains(&corner.x) && (-16.0..=4.0).contains(&corner.y) {
                return (self.selected, true);
            }
        }
        // Labels are above cards, but a connector passing underneath a card
        // must not steal a double-click or a drag from its visible face.
        if !self.connecting && camera.zoom >= MIN_TEXT_ZOOM {
            for (i, edge) in self.board.edges().iter().enumerate().rev() {
                if edge.caption().is_empty() {
                    continue;
                }
                let offset = p - self.curve(i).at(0.5);
                if offset.x.abs() <= LABEL_WIDTH * 0.5 && offset.y.abs() <= LABEL_HEIGHT * 0.5 {
                    return (Some(Target::Edge(i)), false);
                }
            }
        }
        for (i, &r) in self.rects().iter().enumerate().rev() {
            let d = p - origin(r);
            if d.x >= 0. && d.y >= 0. && d.x <= r.width as f32 && d.y <= r.height as f32 {
                return (Some(Target::Node(i)), false);
            }
        }
        if !self.connecting {
            for i in (0..self.board.edges().len()).rev() {
                if self.curve(i).hit(p, 6. / camera.zoom) {
                    return (Some(Target::Edge(i)), false);
                }
            }
        }
        (None, false)
    }

    fn update_drag(&mut self, at: V) {
        let Some(camera) = self.camera.as_mut() else {
            return;
        };
        match &mut self.drag {
            Some(Drag::Pan { press, center }) => {
                camera.center = *center - (at - *press) * camera.zoom.recip()
            }
            Some(Drag::Cards {
                index,
                press,
                resize,
                moving,
                preview,
            }) => {
                let delta = at - *press;
                if preview.is_empty() {
                    if delta.length() < 2. {
                        return;
                    }
                    *moving = members(&self.board, *index, *resize);
                    preview.extend_from_slice(self.board.rects());
                }
                transform(
                    self.board.rects(),
                    preview,
                    moving,
                    *resize,
                    delta * camera.zoom.recip(),
                );
            }
            None => {}
        }
    }

    fn select(&mut self, target: Option<Target>) -> Request {
        if std::mem::take(&mut self.connecting)
            && let (Some(Target::Node(from)), Some(Target::Node(to))) = (self.selected, target)
        {
            return Request::Connect { from, to };
        }
        self.selected = target;
        Request::Selected(target)
    }

    fn press(&mut self, position: Point<Pixels>, shift: bool, double: bool) -> Request {
        let at = self.local(position);
        let (target, resize) = if shift { (None, false) } else { self.hit(at) };
        let selection = self.select(target);
        if matches!(selection, Request::Connect { .. }) {
            return selection;
        }
        let camera = self.camera();
        self.camera = Some(camera);
        if double && !resize {
            return match target {
                Some(target) => Request::Edit(target),
                None => Request::Add(camera.world(at, self.size())),
            };
        }
        // Window coordinates keep toolbar reflow between down and up from moving a card.
        let press = pointer(position);
        self.drag = match target {
            Some(Target::Node(index)) => Some(Drag::Cards {
                index,
                press,
                resize,
                moving: Vec::new(),
                preview: Vec::new(),
            }),
            None => Some(Drag::Pan {
                press,
                center: camera.center,
            }),
            Some(Target::Edge(_)) => None,
        };
        selection
    }

    fn release(&mut self, position: V) -> Option<Request> {
        self.update_drag(position);
        if let Some(Drag::Cards { preview, .. }) = self.drag.take()
            && !preview.is_empty()
            && preview != self.board.rects()
        {
            return Some(Request::Reframe(preview));
        }
        None
    }

    fn key(&mut self, key: &str, shift: bool, alt: bool) -> Option<Request> {
        match key {
            "escape" => {
                self.cancel_drag();
                self.connecting = false;
                Some(self.select(None))
            }
            "enter" | "backspace" | "delete" => {
                let target = self.selected?;
                self.cancel_drag();
                Some(if key == "enter" {
                    Request::Edit(target)
                } else {
                    Request::Delete(target)
                })
            }
            "up" | "down" | "left" | "right" => {
                let Target::Node(i) = self.selected? else {
                    return None;
                };
                let delta = match key {
                    "up" => V::new(0., -1.),
                    "down" => V::new(0., 1.),
                    "left" => V::new(-1., 0.),
                    _ => V::new(1., 0.),
                };
                let mut rects = self.board.rects().to_vec();
                transform(
                    self.board.rects(),
                    &mut rects,
                    &members(&self.board, i, alt),
                    alt,
                    delta * if shift { 10. } else { 1. },
                );
                Some(Request::Reframe(rects))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crossing_edge_does_not_steal_input_from_a_card() {
        let source = r#"{"nodes":[{"type":"text","id":"a","text":"A","x":0,"y":0,"width":200,"height":100},{"type":"text","id":"b","text":"B","x":300,"y":0,"width":200,"height":100},{"type":"text","id":"c","text":"C","x":600,"y":0,"width":200,"height":100}],"edges":[{"id":"e","fromNode":"a","toNode":"c"}]}"#;
        let mut editor = Board::new("test", Canvas::parse(source).unwrap());
        editor.camera = Some(Camera {
            center: V::ZERO,
            zoom: 1.,
        });
        assert_eq!(
            editor.hit(V::new(400., 50.)),
            (Some(Target::Node(1)), false)
        );
        assert_eq!(
            editor.hit(V::new(250., 50.)),
            (Some(Target::Edge(0)), false)
        );
    }

    #[test]
    fn drag_ignores_toolbar_reflow_and_a_rejected_move_is_not_installed() {
        use gpui_kit::{point, px};

        let source = r#"{"nodes":[{"type":"text","id":"a","text":"A","x":0,"y":0,"width":200,"height":100}]}"#;
        let mut board = Board::new("test", Canvas::parse(source).unwrap());
        board.camera = Some(Camera {
            center: V::ZERO,
            zoom: 1.,
        });
        board.press(point(px(50.), px(40.)), false, false);
        let mut bounds = board.viewport.get();
        bounds.origin.y = px(32.);
        board.viewport.set(bounds);
        assert_eq!(board.release(V::new(51., 40.)), None);
        board.press(point(px(50.), px(72.)), false, false);
        board.update_drag(V::new(60., 72.));
        assert_eq!(board.rects()[0].x, 10);
        let Some(Request::Reframe(rects)) = board.release(V::new(70., 72.)) else {
            panic!("expected a completed drag");
        };
        assert_eq!((rects[0].x, rects[0].y), (20, 0));
        assert_eq!(board.rects()[0].x, 0);
    }

    #[test]
    fn reload_tracks_selection_by_id_and_cancels_a_pending_connection() {
        let source = r#"{"nodes":[{"type":"group","id":"a","x":0,"y":0,"width":20,"height":20},{"type":"group","id":"b","x":30,"y":0,"width":20,"height":20}]}"#;
        let mut board = Board::new("test", Canvas::parse(source).unwrap());
        board.select(Some(Target::Node(1)));
        board.toggle_connection();
        board.reload(
            Canvas::parse(
                r#"{"nodes":[{"type":"group","id":"b","x":30,"y":0,"width":20,"height":20}]}"#,
            )
            .unwrap(),
        );
        assert_eq!(board.selected(), Some(Target::Node(0)));
        assert!(!board.connecting());
        let Some(Request::Reframe(rects)) = board.key("left", true, true) else {
            panic!("expected keyboard resize");
        };
        // A small imported card must not grow to the usual minimum or move
        // when attempting to shrink it below its current size.
        assert_eq!(rects, board.document().rects());
    }

    #[test]
    fn picking_a_connection_target_ignores_the_label_over_a_card() {
        let source = r#"{"nodes":[{"type":"group","id":"left","x":0,"y":0,"width":100,"height":60},{"type":"group","id":"middle","x":150,"y":0,"width":100,"height":60},{"type":"group","id":"right","x":300,"y":0,"width":100,"height":60}],"edges":[{"id":"e","fromNode":"left","toNode":"right","label":"across"}]}"#;
        let mut board = Board::new("test", Canvas::parse(source).unwrap());
        board.camera = Some(Camera {
            center: V::ZERO,
            zoom: 1.,
        });
        let point = V::new(200., 30.);
        assert_eq!(board.hit(point).0, Some(Target::Edge(0)));
        board.select(Some(Target::Node(0)));
        board.toggle_connection();
        let target = board.hit(point).0;
        assert_eq!(board.select(target), Request::Connect { from: 0, to: 1 });
        assert_eq!(board.selected(), Some(Target::Node(0)));
        assert!(!board.connecting());
    }

    #[test]
    fn dragging_group_translates_enclosed_cards_once_but_resizing_never_resizes_members() {
        let board = Canvas::parse(r#"{"nodes":[{"id":"g","type":"group","x":-10,"y":0,"width":200,"height":100},{"id":"x","type":"text","text":"inside","x":0,"y":0,"width":80,"height":50},{"id":"y","type":"text","text":"overlap","x":180,"y":20,"width":40,"height":50}]}"#).unwrap();
        let mut preview = board.rects().to_vec();
        for dx in [12., 30.] {
            transform(
                board.rects(),
                &mut preview,
                &members(&board, 0, false),
                false,
                V::new(dx, -10.),
            );
        }
        assert_eq!((preview[0].x, preview[1].x, preview[2].x), (20, 30, 180));
        assert_eq!(members(&board, 0, true), vec![0]);
        transform(board.rects(), &mut preview, &[0], true, V::new(-200., 50.));
        assert_eq!((preview[0].width, preview[0].height), (48, 150));
    }
}
