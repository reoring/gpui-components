use super::*;
use gc_flow::Node;
use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    input::Input,
    scroll::ScrollableElement as _,
    switch::Switch,
};

const DIVIDER: u32 = 0x505050;
const CONTROL: u32 = 0x252728;

impl Studio {
    pub(super) fn overview(&self, cx: &mut Context<Self>) -> AnyElement {
        let close = Button::new("hide-overview")
            .ghost()
            .size(px(40.))
            .p_0()
            .rounded(px(9.))
            .bg(rgb(CONTROL))
            .accessibility_label("Hide workflow overview")
            .child(Icon::new(IconName::PanelRight).with_size(px(20.)))
            .on_click(cx.listener(|host, _, window, cx| {
                host.panel = false;
                window.focus(&host.focus, cx);
                cx.notify();
            }));
        let header = h_flex()
            .flex_none()
            .h(px(70.))
            .pl(px(19.))
            .pr(px(16.))
            .justify_between()
            .text_size(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("Workflow Overview")
            .child(close);
        let mut tabs = h_flex()
            .id("overview-tabs")
            .role(Role::TabList)
            .aria_label("Workflow overview")
            .flex_none()
            .pl(px(19.))
            .gap(px(8.))
            .h(px(40.));
        for (page, label, width) in [
            (Page::Parameters, "Parameters", 114.),
            (Page::Nodes, "Nodes", 72.),
            (Page::Settings, "Global Settings", 136.),
        ] {
            let active = self.page == page;
            tabs = tabs.child(
                Button::new(label)
                    .ghost()
                    .role(Role::Tab)
                    .toggled(active)
                    .accessibility_label(label)
                    .selected(active)
                    .w(px(width))
                    .h_full()
                    .px_0()
                    .rounded(px(9.))
                    .text_color(rgb(if active { TEXT } else { MUTED }))
                    .when(active, |tab| tab.bg(rgb(0x303335)))
                    .child(div().text_size(px(17.)).child(label))
                    .on_click(cx.listener(move |host, _, _, cx| {
                        host.page = page;
                        cx.notify();
                    })),
            );
        }

        let sheet = self.sheet();
        let body = match self.page {
            Page::Settings => self.overview_settings(cx),
            Page::Nodes => {
                self.overview_rows(sheet.flow.nodes().iter().map(|node| (node, None)), cx)
            }
            Page::Parameters => {
                let mut pins = sheet
                    .favorites
                    .iter()
                    .filter_map(|&(id, index)| Some((sheet.flow.node(id)?, Some(index))))
                    .peekable();
                if pins.peek().is_none() {
                    empty_favorites()
                } else {
                    self.overview_rows(pins, cx)
                }
            }
        };
        v_flex()
            .id("workflow-overview")
            .flex_none()
            .w(px(PANEL))
            .h_full()
            .bg(rgb(BASE))
            .border_l_1()
            .border_color(rgb(DIVIDER))
            .child(header)
            .child(tabs)
            .child(div().flex_none().mt(px(17.)).h(px(1.)).bg(rgb(LINE)))
            .when(self.page != Page::Settings, |panel| {
                panel.child(
                    div()
                        .flex_none()
                        .px(px(19.))
                        .pt(px(16.))
                        .pb(px(20.))
                        .border_b_1()
                        .border_color(rgb(DIVIDER))
                        .child(
                            Input::new(&self.search)
                                .aria_label("Search workflow overview")
                                .cleanable(true)
                                .min_h(px(40.))
                                .max_h(px(40.))
                                .text_size(px(17.))
                                .gap(px(12.))
                                .rounded(px(9.))
                                .bg(rgb(CONTROL))
                                .border_color(rgb(CONTROL))
                                .prefix(
                                    Icon::new(IconName::Search)
                                        .with_size(px(20.))
                                        .text_color(rgb(MUTED)),
                                ),
                        ),
                )
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .overflow_y_scrollbar()
                    .id(("overview-scroll", self.page as usize)),
            )
            .into_any_element()
    }

    fn overview_rows<'a>(
        &self,
        entries: impl Iterator<Item = (&'a Node<Card>, Option<usize>)>,
        cx: &mut Context<Self>,
    ) -> Div {
        let query = self.query.as_bytes();
        let contains = |text: &str| {
            query.is_empty()
                || text
                    .as_bytes()
                    .windows(query.len())
                    .any(|part| part.eq_ignore_ascii_case(query))
        };
        let number = self
            .query
            .strip_prefix('#')
            .unwrap_or(&self.query)
            .parse::<u64>()
            .ok();
        let mut rows = v_flex().flex_none().p(px(12.)).gap(px(4.));
        let mut found = false;
        for (position, (node, index)) in entries.enumerate() {
            let id = node.id;
            let field = index.map(|i| (i, &node.data.fields[i]));
            if number != Some(id.0)
                && !contains(&node.kind)
                && !field.is_some_and(|(_, field)| contains(field.label))
            {
                continue;
            }
            found = true;
            let title = SharedString::from(format!("#{}   {}", id.0, node.kind));
            let reveal = Button::new(("reveal-node", id.0))
                .ghost()
                .w_full()
                .h(px(36.))
                .selected(self.sheet().state.selected(id))
                .accessibility_label(title.clone())
                .child(div().flex_1().min_w_0().truncate().child(title))
                .child(
                    Icon::new(IconName::ChevronRight)
                        .small()
                        .text_color(rgb(MUTED)),
                )
                .on_click(cx.listener(move |host, _, window, cx| {
                    host.reveal(id, window);
                    window.focus(&host.focus, cx);
                    cx.notify();
                }));
            let row = v_flex()
                .id(("overview-entry", position))
                .flex_none()
                .child(reveal)
                .when_some(field, |row, (i, field)| {
                    row.child(cards::field_row(self, id, i, field, 1., true, cx))
                });
            rows = rows.child(row);
        }
        rows.when(!found, |rows| {
            rows.child(
                div()
                    .p(px(8.))
                    .text_color(rgb(MUTED))
                    .child(match self.page {
                        Page::Parameters => "No matching favorites",
                        _ if self.sheet().flow.nodes().is_empty() => "No nodes in this workflow",
                        _ => "No matching nodes",
                    }),
            )
        })
    }

    fn overview_settings(&self, cx: &mut Context<Self>) -> Div {
        let mut routes = ButtonGroup::new("wire-route").w_full();
        for (route, label) in [
            (Route::Straight, "Straight"),
            (Route::Bezier, "Bézier"),
            (Route::Step, "Step"),
            (Route::SmoothStep, "Smooth step"),
        ] {
            let active = self.route == route;
            routes = routes.child(
                Button::new(label)
                    .label(label)
                    .small()
                    .flex_grow(1.)
                    .selected(active)
                    .when(active, |button| button.primary())
                    .on_click(cx.listener(move |host, _, _, cx| {
                        host.route = route;
                        cx.notify();
                    })),
            );
        }
        v_flex()
            .flex_none()
            .p(px(19.))
            .gap(px(16.))
            .child(
                Switch::new("show-grid")
                    .label("Show grid")
                    .checked(self.grid)
                    .color(rgb(BLUE))
                    .on_change(cx.listener(|host, value: &bool, _, cx| {
                        host.grid = *value;
                        cx.notify();
                    })),
            )
            .child(
                Switch::new("show-map")
                    .label("Show minimap")
                    .checked(self.minimap)
                    .color(rgb(BLUE))
                    .on_change(cx.listener(|host, value: &bool, _, cx| {
                        host.minimap = *value;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .mt(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Wire routing"),
            )
            .child(routes)
    }
}

fn empty_favorites() -> Div {
    let star = h_flex()
        .size(px(25.))
        .justify_center()
        .rounded(px(6.))
        .bg(rgb(0x303335))
        .child(
            Icon::new(IconName::Star)
                .with_size(px(16.))
                .text_color(rgb(TEXT)),
        );
    v_flex()
        .flex_none()
        .h(px(281.))
        .pt(px(18.))
        .border_b_1()
        .border_color(rgb(DIVIDER))
        .text_color(rgb(MUTED))
        .text_size(px(17.))
        .line_height(px(24.))
        .child(
            div()
                .pl(px(19.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0x929292))
                .child("NO FAVORITED INPUTS"),
        )
        .child(
            div()
                .mt(px(86.))
                .text_center()
                .child("Inputs you favorite will show up here"),
        )
        .child(
            h_flex()
                .mt(px(17.))
                .justify_center()
                .gap(px(5.))
                .text_size(px(15.))
                .child("Hover over a node input and click")
                .child(star),
        )
        .child(
            div()
                .text_center()
                .text_size(px(15.))
                .child("to add it here"),
        )
}
