//! The detail page of one entry: what it is, how to take it further, and its showcase mounted
//! live in an example panel at the size the showcase is designed for. An entry with several
//! showcases switches between them with a segmented bar.

use std::rc::Rc;

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::clipboard::Clipboard;
use gc_showcase::gpui_kit::component::tab::{Tab, TabBar};
use gc_showcase::gpui_kit::component::tag::Tag;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, ClickEvent, Context, EventEmitter, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div, px, rems,
};

use crate::library::{Library, variant_label};
use crate::pages::surface;

/// Widest the summary runs before it wraps.
const SUMMARY_MAX_WIDTH: f32 = 44.;
/// Size of the page title.
const TITLE_SIZE: f32 = 36.;
/// Space between the example panel's edge and the showcase.
const PANEL_PADDING: f32 = 32.;

pub(crate) enum DetailEvent {
    /// The person asked to go back to the grid the entry belongs to.
    Back,
}

pub(crate) struct Detail {
    library: Rc<Library>,
    /// Index into `Library::entries`.
    entry: Option<usize>,
    /// Index into `Library::showcases` of the mounted showcase.
    active: Option<usize>,
    view: Option<AnyView>,
}

impl EventEmitter<DetailEvent> for Detail {}

impl Detail {
    pub fn new(library: Rc<Library>) -> Self {
        Self {
            library,
            entry: None,
            active: None,
            view: None,
        }
    }

    /// Shows `entry` with its first showcase, built afresh even when it is already shown, which
    /// is how a dismissed overlay is opened again.
    pub fn show(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.entry = Some(entry);
        let first = self.library.entries[entry].showcases.first().copied();
        self.mount(first, window, cx);
    }

    /// Unmounts the showcase, with any dialog it opened: the page is no longer shown.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mount(None, window, cx);
    }

    /// Builds showcase `ix` into the window in place of the mounted one.
    fn mount(&mut self, ix: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        // A dialog the previous showcase opened on the window is part of it. Before the first
        // mount there is none, and the window's Kit `Root` may not exist yet.
        if self.view.take().is_some() {
            window.close_all_dialogs(cx);
        }
        self.active = ix;
        if let Some(ix) = ix {
            let build = self.library.showcases[ix].build;
            self.view = Some(build(window, cx));
        }
        cx.notify();
    }

    fn variants(&self, entry: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let library = self.library.clone();
        let subject = &library.entries[entry];
        let selected = subject
            .showcases
            .iter()
            .position(|&ix| Some(ix) == self.active)
            .unwrap_or(0);
        let tabs = subject.showcases.iter().map(|&ix| {
            Tab::new().label(variant_label(subject.title(), library.showcases[ix].title))
        });
        let showcases = subject.showcases.clone();
        h_flex()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Examples"),
            )
            .child(
                TabBar::new("variants")
                    .segmented()
                    .small()
                    .children(tabs)
                    .selected_index(selected)
                    .on_click(cx.listener(move |this, ix: &usize, window, cx| {
                        let next = showcases.get(*ix).copied();
                        if next != this.active {
                            this.mount(next, window, cx);
                        }
                    })),
            )
    }
}

impl Render for Detail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let library = self.library.clone();
        let Some(entry_ix) = self.entry else {
            return v_flex();
        };
        let entry = &library.entries[entry_ix];
        let theme = cx.theme().clone();
        let command = SharedString::from(entry.command());

        let back = Button::new("back")
            .ghost()
            .small()
            .icon(IconName::ArrowLeft)
            .label(if entry.is_template() {
                "All templates"
            } else {
                "All components"
            })
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DetailEvent::Back)));

        let header =
            v_flex()
                .gap_3()
                .child(
                    div()
                        .text_size(px(TITLE_SIZE))
                        .line_height(px(TITLE_SIZE * 1.2))
                        .font_weight(FontWeight::BOLD)
                        .child(entry.title()),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(Tag::secondary().rounded_full().child(entry.kind_title()))
                        .children(entry.distinct_category().map(|category| {
                            Tag::secondary().outline().rounded_full().child(category)
                        })),
                )
                .child(
                    div()
                        .max_w(rems(SUMMARY_MAX_WIDTH))
                        .text_color(theme.muted_foreground)
                        .child(entry.summary()),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .pt_1()
                        .child(div().text_sm().text_color(theme.muted_foreground).child(
                            if entry.is_template() {
                                "Copy into an app"
                            } else {
                                "Read its API"
                            },
                        ))
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .bg(theme.muted)
                                .font_family(theme.mono_font_family.clone())
                                .text_sm()
                                .child(command.clone()),
                        )
                        .child(
                            Clipboard::new("copy-command")
                                .small()
                                .value(command)
                                .tooltip("Copy command"),
                        ),
                );

        let example = match (&self.view, self.active) {
            (Some(view), Some(ix)) => {
                let (width, height) = library.showcases[ix].size;
                div()
                    .w(px(width as f32))
                    .max_w_full()
                    .h(px(height as f32))
                    .flex_none()
                    .relative()
                    .overflow_hidden()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(view.clone())
            }
            _ => div()
                .py_16()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("No showcase mounts this template yet."),
        };

        v_flex()
            .w_full()
            .gap_6()
            .child(h_flex().child(back))
            .child(header)
            .children((entry.showcases.len() > 1).then(|| self.variants(entry_ix, cx)))
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .p(px(PANEL_PADDING))
                    .rounded(theme.radius_lg * 2.)
                    .bg(surface(cx))
                    .child(example),
            )
    }
}
