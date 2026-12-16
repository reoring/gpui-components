//! Interactive Excalidraw scenes for GPUI Kit. Keep one [`Drawing`] in the view
//! hosting the surface. Pointer motion changes a draft, not the scene. Each
//! completed gesture proposes one [`DrawingEvent::Edit`]; the host chooses
//! whether to accept it and how to persist it. Text and style forms belong to
//! the host too. Register [`fonts`] once at startup, after `gpui_kit::init`.
//!
//! ```
//! use gc_excalidraw::{Colors, Drawing, DrawingEvent, Host, Scene};
//! use gpui_kit::{component::ActiveTheme as _, prelude::*, *};
//!
//! struct Page {
//!     drawing: Drawing,
//!     json: String,
//! }
//!
//! impl Page {
//!     fn open(json: String, cx: &mut App) -> Result<Self, String> {
//!         let drawing = Drawing::new("page", Scene::parse(&json)?, cx);
//!         Ok(Self { drawing, json })
//!     }
//! }
//!
//! impl Host for Page {
//!     fn drawing(&self) -> Option<&Drawing> { Some(&self.drawing) }
//!     fn drawing_mut(&mut self) -> Option<&mut Drawing> { Some(&mut self.drawing) }
//!     fn on_drawing_event(&mut self, event: DrawingEvent, _: &mut Window, _: &mut Context<Self>) {
//!         match event {
//!             DrawingEvent::Edit(edit) => {
//!                 let now = std::time::SystemTime::now()
//!                     .duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
//!                 match self.drawing.save(edit, now, "page", |_| Ok(())) {
//!                     Ok(json) => self.json = json,
//!                     Err(error) => eprintln!("{error}"),
//!                 }
//!             }
//!             DrawingEvent::Dialog { shape, .. } => eprintln!("Edit {:?}", shape.kind),
//!             DrawingEvent::Error(error) => eprintln!("{error}"),
//!         }
//!     }
//! }
//!
//! impl Render for Page {
//!     fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
//!         self.drawing.render(Colors::from(cx.theme()), window, cx)
//!     }
//! }
//! ```
//!
//! Run `cargo run -p gc-excalidraw --example drawing` for a complete in-memory editor.

#![forbid(unsafe_code)]

#[cfg(test)]
extern crate gpui_kit as gpui;

mod paint;
mod ui;

pub use gc_diagram::{Colors, excalidraw::fonts};
pub use gc_diagram_model::{
    Vec2,
    excalidraw::{Edit, Kind, Scene, Shape, color, color_string},
};
use gpui_kit::{App, Context, FocusHandle, Pixels, Point, Window, point, px};

/// A GPUI view that can mount and unmount a drawing. Both accessors must
/// return the same drawing, or `None` if the surface has since been closed.
pub trait Host: Sized + 'static {
    fn drawing(&self) -> Option<&Drawing>;
    fn drawing_mut(&mut self) -> Option<&mut Drawing>;
    /// Called synchronously, after releasing the mutable borrow of the drawing.
    fn on_drawing_event(
        &mut self,
        event: DrawingEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
}

/// A proposed change, never a notification that a write already happened.
pub enum DrawingEvent {
    /// Call [`Drawing::save`] now to accept this gesture, or discard the edit.
    Edit(Edit),
    /// Show a form for a new text label (`None`) or an existing element.
    /// Check the drawing's identity and [`Drawing::revision`] before using an
    /// index retained across a reload or another edit.
    Dialog { index: Option<usize>, shape: Shape },
    /// The draft exceeded the scene's limits and was cancelled.
    Error(String),
}

/// A scene and its independent camera, selection, gesture and render cache.
pub struct Drawing {
    scene: Scene,
    revision: u64,
    focus: FocusHandle,
    camera: Camera,
    tool: Tool,
    selected: Option<usize>,
    drag: Option<Drag>,
    cache: paint::DrawingCache,
    controls: ui::Controls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pan,
    Draw(Kind),
}

#[derive(Clone, Copy, Default)]
struct Camera {
    screen: Vec2,
    center: Vec2,
    size: Vec2,
    zoom: f32,
}

impl Camera {
    fn fit(&mut self, scene: &Scene) {
        self.zoom = 1.;
        self.center = Vec2::ZERO;
        if let Some(bounds) = scene.bounds() {
            let size = bounds.size();
            self.center = bounds.center();
            self.zoom = ((self.size.x - 64.) / size.x.max(1.))
                .min((self.size.y - 64.) / size.y.max(1.))
                .clamp(0.00001, 1.);
        }
    }

    fn world(self, screen: Vec2) -> Vec2 {
        self.center + (screen - self.screen) * (1. / self.zoom)
    }

    fn point(self, world: Vec2) -> Point<Pixels> {
        let p = self.screen + (world - self.center) * self.zoom;
        point(px(p.x), px(p.y))
    }

    fn zoom_at(&mut self, screen: Vec2, factor: f32) {
        let anchor = self.world(screen);
        self.zoom = (self.zoom * factor).clamp(0.00001, 8.);
        self.center += anchor - self.world(screen);
    }
}

struct Drag {
    press: Vec2,
    action: Action,
    draft: Option<Shape>,
}

#[derive(Clone, Copy)]
enum Action {
    Pan(Vec2),
    Move(usize),
    Resize(usize),
    Create,
}

impl Drawing {
    /// `id` namespaces the toolbar and accessibility IDs within the window.
    pub fn new(id: &str, scene: Scene, cx: &App) -> Self {
        Self {
            cache: paint::DrawingCache::new(&scene),
            scene,
            revision: 0,
            focus: cx.focus_handle(),
            camera: Camera::default(),
            tool: Tool::Select,
            selected: None,
            drag: None,
            controls: ui::Controls::new(id),
        }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Advances only when a new scene is installed or a write succeeds.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn selection(&self) -> Option<usize> {
        self.selected
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Replace externally changed data without resetting the user's viewport.
    pub fn replace_scene(&mut self, scene: Scene) {
        self.scene = scene;
        self.changed(None);
    }

    /// Apply a gesture or a form edit through [`Scene::save`]. The write
    /// callback receives the proposed JSON. A failed write rolls back the
    /// model and leaves the tool, selection and cached geometry untouched.
    pub fn save(
        &mut self,
        edit: Edit,
        now_ms: u64,
        id_prefix: &str,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        let selected = match &edit {
            Edit::Insert(_) => Some(self.scene.shapes().len()),
            Edit::Replace(i, _) => Some(*i),
            Edit::Delete(_) => None,
        };
        let source = self.scene.save(edit, now_ms, id_prefix, write)?;
        self.changed(selected);
        if self.tool != Tool::Draw(Kind::Freedraw) {
            self.tool = Tool::Select;
        }
        Ok(source)
    }

    fn changed(&mut self, selected: Option<usize>) {
        self.drag = None;
        self.selected = selected;
        self.revision += 1;
        self.cache = paint::DrawingCache::new(&self.scene);
        self.controls.invalidate_items();
    }

    /// Switching tools discards an unfinished gesture.
    pub fn select_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.drag = None;
        if tool != Tool::Select {
            self.selected = None;
        }
    }

    /// Return a form request on a text click or double-click of a shape.
    fn press(&mut self, press: Vec2, double: bool) -> Option<DrawingEvent> {
        self.drag = None;
        let p = self.camera.world(press);
        let (action, draft) = match self.tool {
            Tool::Pan => (Action::Pan(self.camera.center), None),
            Tool::Draw(kind) => {
                self.selected = None;
                let shape = Shape::new(kind, p);
                if kind == Kind::Text {
                    return Some(DrawingEvent::Dialog { index: None, shape });
                }
                (Action::Create, Some(shape))
            }
            Tool::Select => {
                let resize = self.selected.filter(|&i| {
                    (self.scene.shapes()[i].grip() - p).length() * self.camera.zoom <= 8.
                });
                self.selected = resize.or_else(|| self.scene.hit(p, 5. / self.camera.zoom));
                match self.selected {
                    None => (Action::Pan(self.camera.center), None),
                    Some(i) => {
                        let shape = self.scene.shapes()[i].clone();
                        if double {
                            return Some(DrawingEvent::Dialog {
                                index: Some(i),
                                shape,
                            });
                        }
                        let action = if resize.is_some() {
                            Action::Resize(i)
                        } else {
                            Action::Move(i)
                        };
                        (action, Some(shape))
                    }
                }
            }
        };
        self.drag = Some(Drag {
            press,
            action,
            draft,
        });
        None
    }

    fn motion(&mut self, screen: Vec2) -> Result<(), String> {
        let Some(drag) = &mut self.drag else {
            return Ok(());
        };
        let delta = (screen - drag.press) * (1. / self.camera.zoom);
        if let Action::Pan(start) = drag.action {
            self.camera.center = start - delta;
        } else if let Some(shape) = &mut drag.draft {
            match drag.action {
                Action::Move(i) => shape.origin = self.scene.shapes()[i].origin + delta,
                Action::Resize(i) => shape.resize_from(&self.scene.shapes()[i], delta),
                Action::Create => {
                    if shape.kind != Kind::Freedraw
                        || shape
                            .points()
                            .last()
                            .is_none_or(|&p| (p - delta).length() * self.camera.zoom >= 1.)
                    {
                        shape.draw_to(self.camera.world(drag.press), self.camera.world(screen))?;
                    }
                }
                Action::Pan(_) => unreachable!(),
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Option<Edit> {
        let drag = self.drag.take()?;
        let shape = drag.draft?;
        match drag.action {
            Action::Pan(_) => None,
            Action::Move(i) | Action::Resize(i) => {
                (shape != self.scene.shapes()[i]).then_some(Edit::Replace(i, shape))
            }
            Action::Create => {
                let size = shape.rect().size() * self.camera.zoom;
                let valid = if shape.kind == Kind::Freedraw {
                    true
                } else if shape.kind.is_path() {
                    size.length() >= 1.
                } else {
                    size.x >= 1. && size.y >= 1.
                };
                valid.then_some(Edit::Insert(shape))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    fn drawing(cx: &mut TestAppContext) -> Drawing {
        let scene = Scene::parse(r#"{"elements":[]}"#).unwrap();
        let mut drawing = cx.update(|cx| Drawing::new("test", scene, cx));
        drawing.camera.fit(&drawing.scene);
        drawing
    }

    #[gpui_kit::test]
    fn rejected_drag_keeps_the_original_shape_and_resize_target(cx: &mut TestAppContext) {
        let mut drawing = drawing(cx);
        drawing.select_tool(Tool::Draw(Kind::Rectangle));
        drawing.press(Vec2::ZERO, false);
        drawing.motion(Vec2::new(80., 50.)).unwrap();
        let edit = drawing.finish().unwrap();
        drawing.save(edit, 1, "test", |_| Ok(())).unwrap();
        let revision = drawing.revision();
        let grip = drawing.scene().shapes()[0].grip();
        drawing.press(Vec2::new(25., 25.), false);
        drawing.motion(Vec2::new(75., 35.)).unwrap();
        let edit = drawing.finish().unwrap();
        let err = drawing
            .save(edit, 2, "test", |_| Err("conflict".into()))
            .unwrap_err();
        assert_eq!(err, "conflict");
        assert_eq!(drawing.revision(), revision);
        assert_eq!(drawing.scene().shapes()[0].origin, Vec2::ZERO);
        drawing.press(grip, false);
        drawing.motion(Vec2::new(120., 70.)).unwrap();
        let Edit::Replace(0, resized) = drawing.finish().unwrap() else {
            panic!("expected a resize of the saved rectangle");
        };
        assert_eq!(resized.origin, Vec2::ZERO);
        assert_eq!(resized.rect().size(), Vec2::new(120., 70.));
    }

    #[gpui_kit::test]
    fn reload_during_drag_cannot_replace_a_different_element(cx: &mut TestAppContext) {
        let mut drawing = drawing(cx);
        let scene = |x| {
            Scene::parse(&format!(
                r#"{{"elements":[{{"type":"rectangle","x":{x},"y":0,"width":50,"height":50}}]}}"#
            ))
            .unwrap()
        };
        drawing.replace_scene(scene(0));
        drawing.press(Vec2::new(20., 20.), false);
        drawing.motion(Vec2::new(30., 25.)).unwrap();
        let revision = drawing.revision();
        drawing.replace_scene(scene(10));
        drawing.motion(Vec2::new(60., 20.)).unwrap();
        assert!(drawing.finish().is_none());
        assert!(drawing.selection().is_none());
        assert_ne!(drawing.revision(), revision);
        assert_eq!(drawing.scene().shapes()[0].origin.x, 10.);
    }

    #[gpui_kit::test]
    fn text_placement_after_editing_ignores_the_old_selection(cx: &mut TestAppContext) {
        let mut drawing = drawing(cx);
        drawing.replace_scene(
            Scene::parse(
                r#"{"elements":[
            {"type":"rectangle","x":0,"y":0,"width":50,"height":50},
            {"type":"ellipse","x":0,"y":0,"width":50,"height":50,"locked":true}
        ]}"#,
            )
            .unwrap(),
        );
        let click = Vec2::new(25., 25.);
        let Some(DrawingEvent::Dialog {
            index: Some(0),
            shape,
        }) = drawing.press(click, true)
        else {
            panic!("double-click should pass through the locked element");
        };
        assert_eq!(shape.kind, Kind::Rectangle);
        drawing.select_tool(Tool::Draw(Kind::Text));
        drawing.camera.zoom_at(Vec2::ZERO, 2.);
        let Some(DrawingEvent::Dialog { index: None, shape }) = drawing.press(click, false) else {
            panic!("placing text should not overwrite the previous element");
        };
        assert_eq!(shape.kind, Kind::Text);
        assert_eq!(shape.origin, Vec2::new(12.5, 12.5));
        assert!(drawing.finish().is_none());
    }

    #[gpui_kit::test]
    fn a_pen_tap_draws_a_dot_but_a_box_tap_does_not_insert(cx: &mut TestAppContext) {
        let mut drawing = drawing(cx);
        drawing.select_tool(Tool::Draw(Kind::Rectangle));
        drawing.press(Vec2::ZERO, false);
        assert!(drawing.finish().is_none());
        drawing.select_tool(Tool::Draw(Kind::Freedraw));
        drawing.press(Vec2::ZERO, false);
        drawing.motion(Vec2::new(0.3, 0.2)).unwrap();
        let edit = drawing.finish().unwrap();
        drawing.save(edit, 1, "test", |_| Ok(())).unwrap();
        assert_eq!(drawing.scene().shapes()[0].points(), &[Vec2::ZERO]);
        assert_eq!(drawing.tool(), Tool::Draw(Kind::Freedraw));
    }

    #[test]
    fn fit_accounts_for_the_canvas_origin_and_wheel_keeps_its_anchor() {
        let scene = Scene::parse(
            r#"{"elements":[{"type":"rectangle","x":-500,"y":25,"width":800,"height":300}]}"#,
        )
        .unwrap();
        let mut camera = Camera {
            screen: Vec2::new(750., 410.),
            size: Vec2::new(640., 500.),
            ..Default::default()
        };
        camera.fit(&scene);
        assert_eq!(
            camera.point(Vec2::new(-100., 175.)),
            point(px(750.), px(410.))
        );
        let cursor = Vec2::new(535., 290.);
        let world = camera.world(cursor);
        camera.zoom_at(cursor, 1.5);
        assert!((camera.world(cursor) - world).length() < 0.001);
    }
}
