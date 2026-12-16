//! `cargo run -p gc-graph --example network`
#![forbid(unsafe_code)]

use gc_graph::{Graph, GraphElement, GraphHost, GraphState, StepBudget};
use gpui_kit::{component::ActiveTheme as _, component::button::Button, *};

fn services(expanded: bool) -> Graph<&'static str> {
    let clients = [
        "Web", "Mobile", "Gateway", "Identity", "API", "Cache", "Database",
    ];
    let connections = [
        ("Web", "Gateway"),
        ("Mobile", "Gateway"),
        ("Gateway", "Identity"),
        ("Gateway", "API"),
        ("API", "Cache"),
        ("API", "Database"),
    ];
    if expanded {
        Graph::from_edges(
            clients.into_iter().chain(["Queue", "Worker", "Storage"]),
            connections.into_iter().chain([
                ("API", "Queue"),
                ("Queue", "Worker"),
                ("Worker", "Database"),
                ("Worker", "Storage"),
            ]),
        )
    } else {
        Graph::from_edges(clients, connections)
    }
}

struct Network {
    graph: GraphState<&'static str>,
    budget: StepBudget,
    active: &'static str,
    expanded: bool,
}

impl GraphHost for Network {
    type Key = &'static str;

    fn graph_state(&self) -> &GraphState<Self::Key> {
        &self.graph
    }

    fn graph_mut(&mut self) -> (&mut GraphState<Self::Key>, &mut StepBudget) {
        (&mut self.graph, &mut self.budget)
    }

    fn graph_active(&self) -> Option<&Self::Key> {
        Some(&self.active)
    }

    fn graph_label(&self, key: &Self::Key) -> SharedString {
        SharedString::from(*key)
    }

    fn graph_activate(&mut self, key: Self::Key, _: &mut Window, cx: &mut Context<Self>) {
        self.active = key;
        cx.notify();
    }
}

impl Render for Network {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = Button::new("workers")
            .label(if self.expanded {
                "Hide workers"
            } else {
                "Show workers"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.expanded = !this.expanded;
                let graph = services(this.expanded);
                if graph.index_of(&this.active).is_none() {
                    this.active = "API";
                }
                this.graph.retarget(graph);
                cx.notify();
            }));
        let fit = Button::new("fit")
            .label("Fit")
            .on_click(cx.listener(|this, _, _, cx| {
                this.graph.fit();
                cx.notify();
            }));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .child(toggle)
                    .child(fit)
                    .child(format!("Selected: {}", self.active)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(GraphElement::new(cx.entity())),
            )
            .child(
                div()
                    .p_3()
                    .child("Select a node, drag nodes or the background, and scroll to zoom."),
            )
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Network {
                graph: GraphState::new(services(true)),
                budget: StepBudget::default(),
                active: "API",
                expanded: true,
            })
        })
        .expect("open network graph");
        cx.activate(true);
    });
}
