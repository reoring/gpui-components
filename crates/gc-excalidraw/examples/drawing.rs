//! Run with `cargo run -p gc-excalidraw --example drawing`.
//! Drag the rectangle, then drag its corner to resize. R draws a box, P draws
//! freehand, T places text. Double-click a shape to edit its stroke or text.
#![forbid(unsafe_code)]

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use gc_excalidraw::{
    Colors, Drawing, DrawingEvent, Edit, Host, Kind, Scene, Shape, color, color_string, fonts,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};

const START: &str = r##"{"type":"excalidraw","version":2,"elements":[
    {"id":"box","type":"rectangle","x":0,"y":0,"width":180,"height":110,"roughness":1,"strokeColor":"#1971c2","backgroundColor":"#a5d8ff"},
    {"id":"arrow","type":"arrow","x":195,"y":55,"points":[[0,0],[110,0]],"roughness":1},
    {"id":"ball","type":"ellipse","x":320,"y":0,"width":110,"height":110,"roughness":1,"strokeColor":"#2b8a3e","backgroundColor":"#b2f2bb"}
]}"##;

struct Sketchbook {
    drawing: Drawing,
    json: String,
}

impl Sketchbook {
    fn save(&mut self, edit: Edit) -> Result<(), String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        // This host keeps the accepted JSON in memory for export.
        self.json = self.drawing.save(edit, now, "sketch", |_| Ok(()))?;
        Ok(())
    }

    fn edit(
        &self,
        index: Option<usize>,
        shape: Shape,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (label, initial) = if shape.kind == Kind::Text {
            ("Text", shape.text.clone())
        } else {
            ("Stroke colour (hex)", color_string(shape.stroke))
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        let field = input.clone();
        let original = Rc::new(shape);
        let revision = self.drawing.revision();
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let original = original.clone();
            let view = view.clone();
            let field = field.clone();
            dialog
                .confirm()
                .title(label)
                .ok_text("Apply")
                .child(
                    Input::new(&field)
                        .aria_label(label)
                        .accessibility_id("sketch.value"),
                )
                .on_ok(move |_, window, cx| {
                    let value = field.read(cx).value();
                    let mut shape = (*original).clone();
                    if shape.kind == Kind::Text {
                        if value.trim().is_empty() {
                            window.push_notification(Notification::error("Enter text first"), cx);
                            return false;
                        }
                        if shape.text.as_str() != &*value {
                            shape.set_text(value.to_string());
                            shape.keep_text_anchor(&original);
                        }
                    } else if let Some(stroke) = color(&value) {
                        shape.stroke = stroke;
                    } else {
                        window.push_notification(Notification::error("Enter a hex colour"), cx);
                        return false;
                    }
                    if index.is_some() && shape == *original {
                        return true;
                    }
                    let edit = match index {
                        Some(i) => Edit::Replace(i, shape),
                        None => Edit::Insert(shape),
                    };
                    view.update(cx, |book, cx| {
                        if book.drawing.revision() != revision {
                            window
                                .push_notification(Notification::error("The drawing changed"), cx);
                            return false;
                        }
                        match book.save(edit) {
                            Ok(()) => {
                                cx.notify();
                                true
                            }
                            Err(error) => {
                                window.push_notification(Notification::error(error), cx);
                                false
                            }
                        }
                    })
                    .unwrap_or(true)
                })
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Host for Sketchbook {
    fn drawing(&self) -> Option<&Drawing> {
        Some(&self.drawing)
    }

    fn drawing_mut(&mut self) -> Option<&mut Drawing> {
        Some(&mut self.drawing)
    }

    fn on_drawing_event(
        &mut self,
        event: DrawingEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = match event {
            DrawingEvent::Edit(edit) => self.save(edit),
            DrawingEvent::Dialog { index, shape } => return self.edit(index, shape, window, cx),
            DrawingEvent::Error(error) => Err(error),
        };
        if let Err(error) = result {
            window.push_notification(Notification::error(error), cx);
        }
    }
}

impl Render for Sketchbook {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drawing = self.drawing.render(Colors::from(cx.theme()), window, cx);
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .child(div().flex_1().min_h_0().child(drawing))
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .child(
                        Button::new("copy-json")
                            .label("Copy JSON")
                            .accessibility_id("sketch.copy")
                            .accessibility_label("Copy drawing JSON")
                            .on_click(cx.listener(|book, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(book.json.clone()));
                            })),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                "Drag shapes to move · Drag the corner to resize · Scroll to zoom",
                            ),
                    ),
            )
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        fonts::register(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let drawing = Drawing::new("sketch", Scene::parse(START).unwrap(), cx);
                window.focus(drawing.focus_handle(), cx);
                Sketchbook {
                    drawing,
                    json: START.to_owned(),
                }
            })
        })
        .expect("open drawing example");
        cx.activate(true);
    });
}
