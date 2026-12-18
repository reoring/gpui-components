use super::*;
use gc_flow::FlowHost as _;
use gpui_kit::assets::IconName as Glyph;
use gpui_kit::base::Button;
use gpui_kit::component::{
    Icon,
    button::{Button as Trigger, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    tooltip::Tooltip,
};

const FACE: u32 = 0x252728;
const HOVER: u32 = 0x343638;
const ON: u32 = 0x414447;

#[derive(Clone, Copy)]
enum Tool {
    New,
    Sheet(usize),
    Add,
    Undo(bool),
    Fit,
    Zoom(f32),
    Reveal(NodeId),
    Select(bool),
    Panel,
    Show(Page),
    Search,
    Map,
    Grid,
    Fullscreen,
    Repeat(usize),
    Run,
    Dismiss,
}

impl Tool {
    fn apply(self, host: &mut Studio, window: &mut Window, cx: &mut Context<Studio>) {
        window.focus(&host.focus, cx);
        match self {
            Self::New => host.add_sheet(window, cx),
            Self::Sheet(i) => host.switch(i, window, cx),
            Self::Add => {
                let center = host.sheet().state.world(host.pane_size(window) * 0.5);
                host.add_node(center, window, cx);
            }
            Self::Undo(redo) => host.undo(redo, cx),
            Self::Fit => host.fit(window),
            Self::Zoom(scale) => host.zoom(scale, window),
            Self::Reveal(id) => host.reveal(id, window),
            Self::Select(all) => {
                let sheet = host.sheet_mut();
                if all {
                    sheet
                        .state
                        .select_nodes(&sheet.flow, sheet.flow.nodes().iter().map(|node| node.id));
                } else {
                    sheet.state.clear_selection();
                }
            }
            Self::Panel => host.panel = !host.panel,
            Self::Show(page) => {
                host.page = page;
                host.panel = true;
            }
            Self::Search => {
                host.page = Page::Nodes;
                host.panel = true;
                host.search.update(cx, |input, cx| input.focus(window, cx));
            }
            Self::Map => host.minimap = !host.minimap,
            Self::Grid => host.grid = !host.grid,
            Self::Fullscreen => window.toggle_fullscreen(),
            Self::Repeat(count) => host.repeats = count,
            Self::Run => host.run(cx),
            Self::Dismiss => host.notice = SharedString::default(),
        }
        cx.notify();
    }

    fn item(self, host: &WeakEntity<Studio>, label: impl Into<SharedString>) -> PopupMenuItem {
        let host = host.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            _ = host.update(cx, |host, cx| self.apply(host, window, cx));
        })
    }
}

fn glyph(name: Glyph, size: f32) -> Icon {
    Icon::new(name).size(px(size))
}

fn key(id: &'static str, tip: &'static str) -> Button {
    Button::new(id)
        .accessibility_id(id)
        .accessibility_label(tip)
        .size(px(40.))
        .flex_shrink_0()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(0xffffff)))
        .active(|s| s.bg(rgb(ON)))
        .focus_visible(|s| s.border_1().border_color(rgb(BLUE)))
        .styles(|s| s.disabled(|s| s.opacity(0.46).cursor_default()))
        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
}

fn button(id: &'static str, tip: &'static str, cmd: Tool, cx: &Context<Studio>) -> Button {
    key(id, tip).on_click(cx.listener(move |host, _, w, cx| cmd.apply(host, w, cx)))
}

fn trigger(id: &'static str, tip: &'static str) -> Trigger {
    Trigger::new(id)
        .accessibility_id(id)
        .accessibility_label(tip)
        .tooltip(tip)
        .ghost()
        .size(px(40.))
        .p_0()
        .rounded(px(8.))
        .cursor_pointer()
        .text_color(rgb(TEXT))
        // The Kit opens a menu on press. Expose its click to assistive clients too.
        .on_click(|_, _, cx| cx.stop_propagation())
}

fn popup(
    trigger: Trigger,
    anchor: Anchor,
    cx: &Context<Studio>,
    build: fn(PopupMenu, &Studio, &WeakEntity<Studio>) -> PopupMenu,
) -> AnyElement {
    let host = cx.weak_entity();
    trigger
        .dropdown_menu_with_anchor(anchor, move |menu, _, cx| {
            let Some(view) = host.upgrade() else {
                return menu;
            };
            build(menu, view.read(cx), &host)
        })
        .into_any_element()
}

fn commands(menu: PopupMenu, studio: &Studio, host: &WeakEntity<Studio>) -> PopupMenu {
    let history = &studio.sheet().history;
    menu.item(Tool::New.item(host, "New workflow").icon(Glyph::FilePlus))
        .item(
            Tool::Add
                .item(host, "Add LoRA     Shift+A")
                .icon(Glyph::SquarePlus),
        )
        .item(Tool::Fit.item(host, "Fit graph     F").icon(Glyph::Focus))
        .item(Tool::Search.item(host, "Find a node").icon(Glyph::Search))
        .separator()
        .item(
            Tool::Undo(false)
                .item(host, "Undo     Ctrl/⌘ Z")
                .icon(Glyph::Undo2)
                .disabled(!history.can_undo()),
        )
        .item(
            Tool::Undo(true)
                .item(host, "Redo     Ctrl/⌘ Y")
                .icon(Glyph::Redo2)
                .disabled(!history.can_redo()),
        )
        .separator()
        .item(
            Tool::Run
                .item(
                    host,
                    if studio.running() {
                        "Stop     Ctrl/⌘ Enter"
                    } else {
                        "Rehearse graph     Ctrl/⌘ Enter"
                    },
                )
                .icon(Glyph::Terminal),
        )
}

fn light(id: &'static str, name: &'static str, color: u32, action: fn(&mut Window)) -> Button {
    key(id, name)
        .size(px(28.))
        .rounded_full()
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(rgb(color))
                .border_1()
                .border_color(rgba(0xffffff38)),
        )
        .on_click(move |_, window, _| action(window))
}

// Keep manual scrolling across redraws, but reveal a newly opened or chosen tab.
#[derive(IntoElement)]
struct Tabs {
    row: Stateful<Div>,
    active: usize,
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll =
            window.use_keyed_state("studio.tab-scroll", cx, |_, _| (None, ScrollHandle::new()));
        scroll.update(cx, |(active, handle), _| {
            if *active != Some(self.active) {
                handle.scroll_to_item(self.active);
                *active = Some(self.active);
            }
            self.row.track_scroll(handle)
        })
    }
}

impl Studio {
    pub(super) fn top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let strip = h_flex()
            .h(px(44.))
            .w_full()
            .flex_shrink_0()
            .pl(px(10.))
            .pr(px(15.))
            .pb(px(2.))
            .text_color(rgb(0xcdced0))
            .border_b_1()
            .border_color(rgb(0x2b2c2e))
            .child(light(
                "window.close",
                "Close",
                0xff5f57,
                Window::remove_window,
            ))
            .child(light("window.minimize", "Minimize", 0xffbd2e, |w| {
                w.minimize_window()
            }))
            .child(light("window.zoom", "Maximize or restore", 0x28c840, |w| {
                w.zoom_window()
            }))
            .child(
                button("studio.home", "Fit graph", Tool::Fit, cx)
                    .w(px(100.))
                    .gap(px(10.))
                    .text_size(px(16.))
                    .child(glyph(Glyph::House, 19.))
                    .child("Home"),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |e, w, _| {
                        if e.click_count == 2 {
                            w.zoom_window()
                        } else {
                            w.start_window_move()
                        }
                    })
                    .on_mouse_down(MouseButton::Right, |e, w, _| w.show_window_menu(e.position)),
            )
            .children(
                [
                    (
                        "studio.actual",
                        "Actual size",
                        Glyph::RotateCw,
                        Tool::Zoom(1.),
                    ),
                    ("studio.find", "Find a node", Glyph::Search, Tool::Search),
                    (
                        "studio.fullscreen",
                        "Toggle full screen",
                        Glyph::Maximize,
                        Tool::Fullscreen,
                    ),
                ]
                .map(|(id, title, icon, tool)| {
                    button(id, title, tool, cx)
                        .mr(px(7.))
                        .child(glyph(icon, 20.))
                }),
            )
            .child(popup(
                trigger("studio.menu", "Workflow commands").child(glyph(Glyph::Menu, 20.)),
                Anchor::TopRight,
                cx,
                commands,
            ));

        let row = h_flex()
            .id("studio.tabs")
            .role(Role::TabList)
            .aria_label("Workflows")
            .h_full()
            .min_w_0()
            .overflow_x_scroll()
            .gap(px(4.))
            .children(self.sheets.iter().enumerate().map(|(i, sheet)| {
                let active = self.active == i;
                let name = SharedString::from(sheet.name.clone());
                Button::new(("studio.sheet", i))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .accessibility_label(name.clone())
                    .h_full()
                    .min_w(px(111.))
                    .flex_shrink_0()
                    .when(sheet.dirty, |tab| tab.aria_description("Modified"))
                    .px(px(20.))
                    .gap(px(15.))
                    .rounded(px(10.))
                    .justify_start()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .text_size(px(17.))
                    .text_color(rgb(MUTED))
                    .when(active, |tab| {
                        tab.bg(rgb(FACE))
                            .text_color(rgb(TEXT))
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(TEXT)))
                    .focus_visible(|s| s.border_1().border_color(rgb(BLUE)))
                    .child(name)
                    .child(div().size(px(10.)).rounded_full().when(sheet.dirty, |dot| {
                        dot.bg(rgb(if active { TEXT } else { 0x8a8b8c }))
                    }))
                    .on_click(cx.listener(move |host, _, w, cx| Tool::Sheet(i).apply(host, w, cx)))
            }));
        let tabs = h_flex()
            .h(px(48.))
            .w_full()
            .flex_shrink_0()
            .pl(px(10.))
            .pr(px(20.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(Tabs {
                row,
                active: self.active,
            })
            .child(
                button("studio.new", "New workflow", Tool::New, cx)
                    .text_color(rgb(MUTED))
                    .child(glyph(Glyph::Plus, 25.)),
            )
            .child(div().flex_1())
            .child(popup(
                trigger("studio.workflows", "Switch workflow")
                    .size(px(31.))
                    .rounded(px(16.))
                    .bg(rgb(0x222324))
                    .child(glyph(Glyph::Layers, 19.)),
                Anchor::TopRight,
                cx,
                |menu, studio, host| {
                    studio
                        .sheets
                        .iter()
                        .enumerate()
                        .fold(menu.scrollable(true), |m, (i, sheet)| {
                            m.item(
                                Tool::Sheet(i)
                                    .item(host, sheet.name.clone())
                                    .checked(i == studio.active),
                            )
                        })
                },
            ));
        v_flex()
            .h(px(TOP))
            .w_full()
            .flex_shrink_0()
            .child(strip)
            .child(tabs)
            .into_any_element()
    }

    pub(super) fn rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let slot = |element: AnyElement| {
            h_flex()
                .h(px(60.))
                .min_h(px(44.))
                .justify_center()
                .child(element)
        };
        let tool = |id, title, icon, cmd, disabled| {
            slot(
                button(id, title, cmd, cx)
                    .size(px(44.))
                    .disabled(disabled)
                    .when(matches!(cmd, Tool::Show(Page::Nodes)), |b| {
                        b.text_color(rgb(TEXT))
                    })
                    .child(glyph(icon, 23.))
                    .into_any_element(),
            )
        };
        let history = &self.sheet().history;
        v_flex()
            .id("studio.rail")
            .role(Role::Toolbar)
            .aria_label("Workflow tools")
            .w(px(RAIL))
            .flex_shrink_0()
            .h_full()
            .overflow_y_scroll()
            .py(px(6.))
            .border_r_1()
            .border_color(rgb(LINE))
            .text_color(rgb(MUTED))
            .child(tool(
                "rail.nodes",
                "Browse nodes",
                Glyph::Workflow,
                Tool::Show(Page::Nodes),
                false,
            ))
            .child(tool(
                "rail.add",
                "Add LoRA (Shift+A)",
                Glyph::SquarePlus,
                Tool::Add,
                false,
            ))
            .child(tool(
                "rail.search",
                "Find a node",
                Glyph::Search,
                Tool::Search,
                false,
            ))
            .child(tool(
                "rail.undo",
                "Undo",
                Glyph::Undo2,
                Tool::Undo(false),
                !history.can_undo(),
            ))
            .child(tool(
                "rail.redo",
                "Redo",
                Glyph::Redo2,
                Tool::Undo(true),
                !history.can_redo(),
            ))
            .child(tool(
                "rail.panel",
                "Toggle workflow overview",
                Glyph::PanelsTopLeft,
                Tool::Panel,
                false,
            ))
            .child(tool(
                "rail.parameters",
                "Favorite parameters",
                Glyph::LayoutDashboard,
                Tool::Show(Page::Parameters),
                false,
            ))
            .child(div().flex_1())
            .child(tool(
                "rail.fit",
                "Fit graph (F)",
                Glyph::LocateFixed,
                Tool::Fit,
                false,
            ))
            .child(tool(
                "rail.run",
                if self.running() {
                    "Stop rehearsal"
                } else {
                    "Rehearse graph"
                },
                Glyph::Terminal,
                Tool::Run,
                false,
            ))
            .child(slot(popup(
                trigger("rail.commands", "Commands and shortcuts")
                    .text_color(rgb(MUTED))
                    .child(glyph(Glyph::Keyboard, 23.)),
                Anchor::BottomLeft,
                cx,
                commands,
            )))
            .child(tool(
                "rail.settings",
                "Global settings",
                Glyph::Settings,
                Tool::Show(Page::Settings),
                false,
            ))
            .into_any_element()
    }

    fn graph_bar(&self, cx: &Context<Self>) -> Div {
        floating()
            .left(px(10.))
            .top(px(10.))
            .gap(px(6.))
            .child(
                button(
                    "graph.overview",
                    "Toggle workflow overview",
                    Tool::Panel,
                    cx,
                )
                .aria_expanded(self.panel)
                .text_color(rgb(MUTED))
                .child(glyph(Glyph::PanelsTopLeft, 19.)),
            )
            .child(popup(
                trigger("graph.navigate", "Navigate graph")
                    .w(px(124.))
                    .bg(rgb(FACE))
                    .child(glyph(Glyph::Workflow, 21.))
                    .child(div().text_size(px(17.)).child("Graph"))
                    .child(glyph(Glyph::ChevronDown, 16.).text_color(rgb(MUTED))),
                Anchor::TopLeft,
                cx,
                |menu, studio, host| {
                    let menu = menu
                        .scrollable(true)
                        .max_h(px(390.))
                        .item(Tool::Fit.item(host, "Fit graph").icon(Glyph::Focus))
                        .item(Tool::Add.item(host, "Add LoRA").icon(Glyph::SquarePlus))
                        .separator();
                    studio.sheet().flow.nodes().iter().fold(menu, |m, node| {
                        m.item(
                            Tool::Reveal(node.id)
                                .item(host, format!("{}  ·  {}", node.kind, node.id.0)),
                        )
                    })
                },
            ))
    }

    fn run_bar(&self, width: f32, cx: &Context<Self>) -> Div {
        let running = self.running();
        let wide = width >= 710.;
        let color = if running { 0xbe4541 } else { BLUE };
        let step = |id, tip, icon, count| {
            button(id, tip, Tool::Repeat(count), cx)
                .w(px(28.))
                .h(px(20.))
                .rounded(px(5.))
                .text_color(rgb(MUTED))
                .disabled(running || !(1..=99).contains(&count))
                .child(glyph(icon, 14.))
        };
        let repeats = h_flex()
            .w(px(70.))
            .h(px(40.))
            .rounded_l(px(8.))
            .bg(rgb(FACE))
            .child(div().flex_1().text_center().child(self.repeats.to_string()))
            .child(
                v_flex()
                    .child(step(
                        "run.more",
                        "Increase repeats",
                        Glyph::ChevronUp,
                        self.repeats + 1,
                    ))
                    .child(step(
                        "run.less",
                        "Decrease repeats",
                        Glyph::ChevronDown,
                        self.repeats - 1,
                    )),
            );
        let presets = !running && width >= 265.;
        let run_width = if width < 265. {
            48.
        } else if presets {
            100.
        } else {
            130.
        };
        let run = button(
            "run.toggle",
            if running {
                "Stop rehearsal"
            } else {
                "Rehearse graph locally"
            },
            Tool::Run,
            cx,
        )
        .w(px(run_width))
        .gap(px(8.))
        .when(presets, |b| b.rounded_r(px(0.)))
        .bg(rgb(color))
        .text_color(rgb(0xffffff))
        .hover(move |s| s.bg(rgb(if running { 0xd9524c } else { 0x199cf7 })))
        .active(|s| s.opacity(0.8))
        .child(glyph(
            if running { Glyph::Square } else { Glyph::Play },
            20.,
        ))
        .when(width >= 265., |b| {
            b.child(if running { "Stop" } else { "Run" })
        });
        floating()
            .right(px(10.))
            .top(px(10.))
            .when(wide, |bar| {
                bar.child(
                    glyph(Glyph::Repeat, 15.)
                        .mr(px(7.))
                        .text_color(rgb(0x707274)),
                )
            })
            .child(repeats)
            .child(run)
            .when(presets, |bar| {
                bar.child(popup(
                    trigger("run.presets", "Repeat count")
                        .w(px(30.))
                        .rounded(px(0.))
                        .rounded_r(px(8.))
                        .border_l_1()
                        .border_color(rgba(0xffffff45))
                        .bg(rgb(color))
                        .child(glyph(Glyph::ChevronDown, 16.)),
                    Anchor::TopRight,
                    cx,
                    |menu, studio, host| {
                        [1, 2, 5, 10, 25, 50, 99].into_iter().fold(menu, |m, n| {
                            m.item(
                                Tool::Repeat(n)
                                    .item(host, format!("{n}×"))
                                    .checked(n == studio.repeats),
                            )
                        })
                    },
                ))
            })
            .when(wide, |bar| {
                bar.child(
                    button(
                        "run.clear",
                        if running {
                            "Cancel rehearsal"
                        } else {
                            "Dismiss status"
                        },
                        if running { Tool::Run } else { Tool::Dismiss },
                        cx,
                    )
                    .ml(px(10.))
                    .bg(rgb(FACE))
                    .disabled(!running && self.notice.is_empty())
                    .child(glyph(Glyph::X, 19.)),
                )
            })
            .when(width >= 395., |bar| {
                bar.child(
                    h_flex()
                        .ml(px(10.))
                        .justify_center()
                        .bg(rgb(FACE))
                        .rounded(px(8.))
                        .w(px(96.))
                        .h(px(40.))
                        .child(if running { "1 active" } else { "0 active" }),
                )
            })
            .when(wide, |bar| {
                bar.child(
                    button("run.grid", "Toggle grid", Tool::Grid, cx)
                        .ml(px(10.))
                        .bg(rgb(FACE))
                        .when(!self.grid, |b| b.text_color(rgb(MUTED)))
                        .child(glyph(Glyph::LayoutGrid, 19.)),
                )
            })
            .when(width >= 200., |bar| {
                bar.child(
                    button("run.overview", "Toggle workflow overview", Tool::Panel, cx)
                        .aria_expanded(self.panel)
                        .ml(px(10.))
                        .bg(rgb(FACE))
                        .child(glyph(
                            if self.panel {
                                Glyph::PanelRight
                            } else {
                                Glyph::PanelRightOpen
                            },
                            20.,
                        )),
                )
            })
    }

    fn view_bar(&self, width: f32, cx: &Context<Self>) -> Div {
        let zoom = self.sheet().state.zoom();
        let divider = || div().w(px(1.)).h(px(32.)).bg(rgb(0x494a4c));
        floating()
            .right(px(10.))
            .bottom(px(10.))
            .gap(px(3.))
            .when(width >= 340., |bar| {
                bar.child(popup(
                    trigger("view.select", "Selection tools")
                        .w(px(57.))
                        .bg(rgb(ON))
                        .child(glyph(Glyph::MousePointer2, 19.))
                        .child(glyph(Glyph::ChevronDown, 14.)),
                    Anchor::BottomLeft,
                    cx,
                    |menu, studio, host| {
                        let sheet = studio.sheet();
                        let selection = sheet.state.selection();
                        menu.item(
                            Tool::Select(true)
                                .item(host, "Select all nodes")
                                .disabled(sheet.flow.nodes().is_empty()),
                        )
                        .item(Tool::Select(false).item(host, "Clear selection").disabled(
                            selection.is_empty() && sheet.state.selected_edge().is_none(),
                        ))
                        .when_some(
                            selection.iter().next().filter(|_| selection.len() == 1),
                            |m, &id| m.item(Tool::Reveal(id).item(host, "Center selected node")),
                        )
                    },
                ))
                .child(divider())
            })
            .child(
                button("view.fit", "Fit graph (F)", Tool::Fit, cx).child(glyph(Glyph::Focus, 20.)),
            )
            .child(
                button("view.out", "Zoom out", Tool::Zoom(zoom - 0.1), cx)
                    .w(px(23.))
                    .disabled(zoom <= 0.125)
                    .child(glyph(Glyph::Minus, 15.)),
            )
            .child(popup(
                trigger("view.scale", "Zoom percentage").w(px(49.)).child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{:.0}%", zoom * 100.)),
                ),
                Anchor::BottomRight,
                cx,
                |menu, studio, host| {
                    [25, 50, 75, 81, 100, 125, 150, 200]
                        .into_iter()
                        .fold(menu, |m, n| {
                            let scale = n as f32 / 100.;
                            m.item(
                                Tool::Zoom(scale)
                                    .item(host, format!("{n}%"))
                                    .checked(studio.sheet().state.zoom() == scale),
                            )
                        })
                },
            ))
            .child(
                button("view.in", "Zoom in", Tool::Zoom(zoom + 0.1), cx)
                    .w(px(23.))
                    .disabled(zoom >= 2.)
                    .child(glyph(Glyph::Plus, 15.)),
            )
            .child(divider())
            .child(
                button("view.map", "Toggle minimap", Tool::Map, cx)
                    .aria_expanded(self.minimap)
                    .when(self.minimap, |b| b.bg(rgb(ON)))
                    .child(glyph(Glyph::Map, 20.)),
            )
            .when(width >= 275., |bar| {
                bar.child(
                    button(
                        "view.settings",
                        "Graph settings",
                        Tool::Show(Page::Settings),
                        cx,
                    )
                    .child(glyph(Glyph::Settings2, 20.)),
                )
            })
    }

    pub(super) fn overlays(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let size = self.pane_size(window);
        let mut layers = Vec::with_capacity(6);
        if size.x >= 580. {
            layers.push(self.graph_bar(cx).into_any_element());
        }
        layers.push(self.run_bar(size.x, cx).into_any_element());
        layers.push(self.view_bar(size.x, cx).into_any_element());
        if let Some((map, inset)) = self.appearance(window).and_then(|a| a.minimap)
            && size.x >= map.x + inset.x
            && size.y >= map.y + inset.y + 114.
        {
            layers.push(
                h_flex()
                    .absolute()
                    .occlude()
                    .right(px(inset.x))
                    .bottom(px(inset.y + map.y))
                    .w(px(map.x))
                    .h(px(42.))
                    .justify_between()
                    .bg(rgb(BASE))
                    .text_color(rgb(MUTED))
                    .border_1()
                    .border_color(rgb(0x555658))
                    .rounded_t(px(10.))
                    .child(
                        button(
                            "map.settings",
                            "Graph settings",
                            Tool::Show(Page::Settings),
                            cx,
                        )
                        .child(glyph(Glyph::Settings2, 18.)),
                    )
                    .child(
                        button("map.close", "Hide minimap", Tool::Map, cx)
                            .child(glyph(Glyph::X, 20.)),
                    )
                    .into_any_element(),
            );
        }
        if size.x >= 450. && size.y >= 320. {
            let sheet = self.sheet();
            let origin = sheet.state.world(Vec2::ZERO);
            let stats = format!(
                "X: {:.0}\nY: {:.0}\nN: {}\nE: {}\nS: {}",
                origin.x,
                origin.y,
                sheet.flow.nodes().len(),
                sheet.flow.edges().len(),
                sheet.state.selection().len()
            );
            layers.push(
                div()
                    .absolute()
                    .left(px(10.))
                    .bottom(px(10.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(0x97999b))
                    .child(stats)
                    .into_any_element(),
            );
        }
        if !self.notice.is_empty() {
            let notice = self.notice.clone();
            layers.push(
                h_flex()
                    .absolute()
                    .occlude()
                    .left(px(10.))
                    .top(px(70.))
                    .max_w(px((size.x - 20.).max(0.)))
                    .gap(px(8.))
                    .pl(px(12.))
                    .rounded(px(8.))
                    .bg(rgb(FACE))
                    .shadow_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .child(
                        div()
                            .id("studio.status")
                            .role(Role::Status)
                            .aria_label(notice.clone())
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.))
                            .child(notice.clone())
                            .tooltip(move |w, cx| Tooltip::new(notice.clone()).build(w, cx)),
                    )
                    .child(
                        button("notice.close", "Dismiss status", Tool::Dismiss, cx)
                            .size(px(32.))
                            .child(glyph(Glyph::X, 16.)),
                    )
                    .into_any_element(),
            );
        }
        layers
    }
}

fn floating() -> Div {
    h_flex()
        .absolute()
        .occlude()
        .h(px(50.))
        .px(px(5.))
        .rounded(px(12.))
        .bg(rgb(0x191a1b))
        .border_t_1()
        .border_color(rgb(0x38393b))
        .shadow_lg()
        .text_size(px(17.))
        .text_color(rgb(TEXT))
        .whitespace_nowrap()
}
