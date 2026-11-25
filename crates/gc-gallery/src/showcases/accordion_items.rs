//! A Kit `Accordion` whose open items live in the view: click a title to open or close it, the
//! switch lets several stay open at once, and the last item is disabled. Items carry an icon; the
//! first one starts open.

use gc_showcase::gpui_kit::component::accordion::Accordion;
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// (icon, title, body) of each item.
const ITEMS: [(IconName, &str, &str); 4] = [
    (
        IconName::Info,
        "What is GPUI Kit?",
        "A component library for GPUI: buttons, inputs, menus, dialogs and more, themed together.",
    ),
    (
        IconName::Settings,
        "Can I change the theme?",
        "Yes. Every component reads its colours from the active theme, light or dark.",
    ),
    (
        IconName::Globe,
        "Does it run in a browser?",
        "The same views run natively and on the web platform of GPUI.",
    ),
    (
        IconName::Ban,
        "Disabled item",
        "A disabled item cannot be opened.",
    ),
];

struct AccordionItems {
    /// Indices of the open items, as the accordion last reported them.
    open: Vec<usize>,
    multiple: bool,
}

impl Render for AccordionItems {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let last = ITEMS.len() - 1;
        let accordion = ITEMS.iter().enumerate().fold(
            Accordion::new("faq")
                .multiple(self.multiple)
                .on_toggle_click(cx.listener(|this, open: &[usize], _, cx| {
                    this.open = open.to_vec();
                    cx.notify();
                })),
            |accordion, (ix, (icon, title, body))| {
                let open = self.open.contains(&ix);
                accordion.item(|item| {
                    item.icon(icon.clone())
                        .title(*title)
                        .open(open)
                        .disabled(ix == last)
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(*body),
                        )
                })
            },
        );
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(
                    Switch::new("multiple")
                        .label("Allow several open")
                        .checked(self.multiple)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.multiple = *checked;
                            cx.notify();
                        })),
                )
                .child(accordion),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| AccordionItems {
        open: vec![0],
        multiple: false,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "accordion-items",
        title: "Accordion items",
        subject: Subject::Component("Accordion"),
        size: (560, 300),
        source: include_str!("accordion_items.rs"),
        build,
    }
}
