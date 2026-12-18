//! `cargo run --locked -p gc-flow --example studio`
//! A native graph workspace. Run rehearses the dependency graph without a media backend.
#![forbid(unsafe_code)]

#[path = "studio/cards.rs"]
mod cards;
#[path = "studio/chrome.rs"]
mod chrome;
#[path = "studio/graph.rs"]
mod graph;
#[path = "studio/host.rs"]
mod host;
#[path = "studio/overview.rs"]
mod overview;
#[path = "studio/palette.rs"]
mod palette;
#[path = "studio/routing.rs"]
mod routing;

use gc_flow::{Flow, FlowState, History, NodeId, NodeRegistry, Route, Vec2, flow_element};
use gpui_kit::component::{
    Theme, ThemeMode, h_flex,
    input::{InputState, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};

const TOP: f32 = 92.;
const RAIL: f32 = 68.;
const PANEL: f32 = 362.;
const BASE: u32 = 0x181818;
const LINE: u32 = 0x353638;
const MUTED: u32 = 0xa0a2a5;
const TEXT: u32 = 0xebedef;
const BLUE: u32 = 0x078be9;

#[derive(Clone)]
struct Card {
    inputs: Vec<&'static str>,
    outputs: Vec<&'static str>,
    fields: Vec<Field>,
}

#[derive(Clone)]
struct Field {
    label: &'static str,
    editor: Editor,
}

#[derive(Clone)]
enum Editor {
    Number {
        value: Entity<i32>,
        min: i32,
        max: i32,
        step: i32,
        decimals: u8,
    },
    Choice {
        selected: Entity<usize>,
        options: &'static [&'static str],
    },
    Prompt(Entity<TextareaState>),
}

type Document = Flow<Card, ()>;

struct Sheet {
    name: String,
    dirty: bool,
    flow: Document,
    state: FlowState,
    history: History<Card, ()>,
    next_id: u64,
    favorites: Vec<(NodeId, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Parameters,
    Nodes,
    Settings,
}

struct Studio {
    sheets: Vec<Sheet>,
    active: usize,
    registry: NodeRegistry<Self>,
    focus: FocusHandle,
    search: Entity<InputState>,
    query: SharedString,
    page: Page,
    panel: bool,
    grid: bool,
    minimap: bool,
    route: Route,
    repeats: usize,
    trace: host::Trace,
    notice: SharedString,
    palette: Option<palette::Palette>,
    scrub: Option<cards::Scrub>,
    routes: routing::Routes,
}

impl Studio {
    fn sheet(&self) -> &Sheet {
        &self.sheets[self.active]
    }
    fn sheet_mut(&mut self) -> &mut Sheet {
        &mut self.sheets[self.active]
    }

    fn pane_size(&self, window: &Window) -> Vec2 {
        let size = window.viewport_size();
        Vec2::new(
            f32::from(size.width) - RAIL - if self.panel { PANEL } else { 0. },
            f32::from(size.height) - TOP,
        )
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.sheet_mut().dirty = true;
        self.trace = Default::default();
        self.notice = SharedString::default();
        cx.notify();
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(window, cx);
        let sheet = &self.sheets[self.active];
        self.routes.prepare(&sheet.flow, &sheet.state, self.route);
        let canvas = flow_element(self, window, cx);
        let pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(canvas)
            .children(self.overlays(window, cx));
        v_flex()
            .size_full()
            .bg(rgb(BASE))
            .text_color(rgb(TEXT))
            .text_size(px(15.))
            .relative()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .child(self.track_scrub(window, cx))
            .child(self.top_bar(cx))
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(self.rail(cx))
                    .child(pane)
                    .when(self.panel, |row| row.child(self.overview(cx))),
            )
            .when(self.palette.is_some(), |root| {
                root.child(self.palette_overlay(window, cx))
            })
    }
}

fn main() {
    application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let mut frame = size(px(1568.), px(1268.));
            if let Some(screen) = cx.primary_display() {
                let available = screen.bounds().size;
                frame.width = frame.width.min(available.width - px(32.));
                frame.height = frame.height.min(available.height - px(56.));
            }
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, frame, cx)),
                window_min_size: Some(size(px(1024.), px(640.))),
                titlebar: None,
                app_owns_titlebar_drag: true,
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("Flow Studio");
                cx.new(|cx| Studio::new(window, cx))
            })
            .expect("open Flow Studio");
            cx.activate(true);
        });
}
