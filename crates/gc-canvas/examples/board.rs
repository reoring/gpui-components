//! Run with `cargo run -p gc-canvas --example board`.
#![forbid(unsafe_code)]

use gc_canvas::{Board, BoardStyle, Canvas, CardContent, Host, Request, Target};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, button::Button, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use serde_json::json;

const TITLE: &str = "JSON Canvas — Project board";
const SOURCE: &str = r#"{
  "nodes": [
    {"id":"discovery","type":"group","label":"Discovery","x":0,"y":0,"width":288,"height":376,"color":"5"},
    {"id":"interviews","type":"text","text":"Interview readers\n\nWhich stories do they save?","x":24,"y":60,"width":240,"height":132,"color":"5"},
    {"id":"notes","type":"text","text":"Compare notes\n\nCollect examples and quotes.","x":24,"y":220,"width":240,"height":132},
    {"id":"draft","type":"text","text":"Draft the first issue\n\nChoose three stories and a lead illustration.","x":484,"y":36,"width":256,"height":152,"color":"6"},
    {"id":"release","type":"text","text":"Send to subscribers","x":484,"y":284,"width":256,"height":84,"color":"4"}
  ],
  "edges": [
    {"id":"outline","fromNode":"interviews","toNode":"draft","label":"Outline","color":"5"},
    {"id":"examples","fromNode":"notes","toNode":"draft","color":"5"},
    {"id":"review","fromNode":"draft","toNode":"release","label":"Review","color":"6"}
  ]
}"#;

struct Project {
    board: Board,
    focus: FocusHandle,
    serial: usize,
    error: Option<SharedString>,
}

impl Host for Project {
    fn board(&self) -> Option<&Board> {
        Some(&self.board)
    }

    fn board_mut(&mut self) -> Option<&mut Board> {
        Some(&mut self.board)
    }

    fn request(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let scene = self.board.document();
        let next = match request {
            Request::Selected(_) => return,
            Request::Reframe(rects) => scene.clone().reframe(&rects),
            Request::Add(center) => {
                self.serial += 1;
                scene.clone().edit(&json!({"op":"upsert_node", "node": {
                    "type":"text", "id":format!("idea-{}", self.serial), "width":192, "height":96,
                    "text":format!("Idea {}", self.serial), "color":"3",
                    "x":(center.x - 96.).round() as i32, "y":(center.y - 48.).round() as i32
                }}))
            }
            Request::Edit(target) => {
                let item = target.item(scene);
                let color = match item.text("color") {
                    "1" => "2",
                    "2" => "3",
                    "3" => "4",
                    "4" => "5",
                    "5" => "6",
                    _ => "1",
                };
                let patch = json!({"id": item.text("id"), "color": color});
                let op = match target {
                    Target::Node(_) => json!({"op":"upsert_node", "node":patch}),
                    Target::Edge(_) => json!({"op":"upsert_edge", "edge":patch}),
                };
                scene.clone().edit(&op)
            }
            Request::Delete(target) => {
                let op = match target {
                    Target::Node(_) => "remove_node",
                    Target::Edge(_) => "remove_edge",
                };
                scene
                    .clone()
                    .edit(&json!({"op":op, "id":target.item(scene).text("id")}))
            }
            Request::Connect { from, to } => {
                self.serial += 1;
                scene.clone().edit(&json!({"op":"upsert_edge", "edge": {
                    "id":format!("edge-{}", self.serial), "fromNode":scene.nodes()[from].text("id"),
                    "toNode":scene.nodes()[to].text("id")
                }}))
            }
        };
        self.error = match next {
            Ok(scene) => {
                self.board.reload(scene);
                None
            }
            Err(message) => Some(message.into()),
        };
    }
}

impl Render for Project {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = BoardStyle::new(cx.theme());
        let board = self
            .board
            .render(style, window, cx, |_, _, _| CardContent::default());
        let mut tools = h_flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Newsletter"))
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.error.clone().unwrap_or_else(|| {
                        "Drag to move · Scroll to zoom · Double-click to add or recolor".into()
                    })),
            );
        if matches!(self.board.selected(), Some(Target::Node(_))) {
            tools = tools.child(
                Button::new("connect")
                    .small()
                    .label(if self.board.connecting() {
                        "Pick target…"
                    } else {
                        "Connect"
                    })
                    .accessibility_id("project.connect")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.board.toggle_connection();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })),
            );
        }
        tools = tools.child(
            Button::new("fit")
                .small()
                .label("Fit")
                .accessibility_id("project.fit")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.board.fit();
                    window.focus(&this.focus, cx);
                    cx.notify();
                })),
        );
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(gc_canvas::key_down))
            .child(tools)
            .child(board)
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(960.), px(600.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            window.set_window_title(TITLE);
            cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                Project {
                    board: Board::new("project", Canvas::parse(SOURCE).expect("valid sample")),
                    focus,
                    serial: 0,
                    error: None,
                }
            })
        })
        .expect("open project board");
        cx.activate(true);
    });
}
