//! The main region: what the selected entry is, how to take it further, and its showcase mounted
//! live. An entry with several showcases switches between them with the project's `tab-strip`
//! template.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::clipboard::Clipboard;
use gc_showcase::gpui_kit::component::tag::Tag;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, rems,
};
use gc_templates::tab_strip::{TabItem, TabStrip, TabStripEvent};

use crate::library::{Library, variant_label};

/// Widest a summary line runs before it wraps.
const SUMMARY_MAX_WIDTH: f32 = 46.;

pub(crate) struct Preview {
    library: Rc<Library>,
    /// Index into `Library::entries`.
    entry: Option<usize>,
    /// The entry's showcases as tabs; closing one hides it until the entry is selected again.
    tabs: Vec<TabItem>,
    /// Index into `Library::showcases` of the mounted showcase.
    active: Option<usize>,
    view: Option<AnyView>,
    strip: Entity<TabStrip>,
    _strip_events: Subscription,
}

impl Preview {
    pub fn new(library: Rc<Library>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let strip = cx.new(|_| TabStrip::new(Vec::new(), None));
        let _strip_events = cx.subscribe_in(&strip, window, Self::on_strip_event);
        Self {
            library,
            entry: None,
            tabs: Vec::new(),
            active: None,
            view: None,
            strip,
            _strip_events,
        }
    }

    /// Shows `entry` with its first showcase, built afresh even when it is already shown.
    pub fn show(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let subject = &library.entries[entry];
        self.entry = Some(entry);
        // Pinned: a variant is part of the entry, so its tab has no close button.
        self.tabs = subject
            .showcases
            .iter()
            .map(|&ix| TabItem {
                id: library.showcases[ix].id.into(),
                title: variant_label(subject.title(), library.showcases[ix].title).into(),
                detail: None,
                icon: None,
                pinned: true,
                modified: false,
            })
            .collect();
        self.mount(subject.showcases.first().copied(), window, cx);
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
        self.sync_strip(cx);
    }

    fn sync_strip(&mut self, cx: &mut Context<Self>) {
        let (tabs, active) = (
            self.tabs.clone(),
            self.active
                .map(|ix| SharedString::from(self.library.showcases[ix].id)),
        );
        self.strip
            .update(cx, |strip, cx| strip.set_tabs(tabs, active, cx));
        cx.notify();
    }

    /// Every strip event is answered by changing the tabs, as the template expects.
    fn on_strip_event(
        &mut self,
        _: &Entity<TabStrip>,
        event: &TabStripEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TabStripEvent::Activate(id) => {
                let ix = self.library.showcase_index(id);
                self.mount(ix, window, cx);
                return;
            }
            TabStripEvent::Close(id) => self.tabs.retain(|tab| &tab.id != id),
            TabStripEvent::CloseOthers(id) => self.tabs.retain(|tab| &tab.id == id || tab.pinned),
            TabStripEvent::TogglePin(id) => {
                for tab in self.tabs.iter_mut().filter(|tab| &tab.id == id) {
                    tab.pinned = !tab.pinned;
                }
            }
        }
        let library = self.library.clone();
        let active_open = self.active.is_some_and(|ix| {
            self.tabs
                .iter()
                .any(|tab| tab.id.as_ref() == library.showcases[ix].id)
        });
        if active_open {
            self.sync_strip(cx);
        } else {
            let next = self
                .tabs
                .last()
                .and_then(|tab| library.showcase_index(&tab.id));
            self.mount(next, window, cx);
        }
    }
}

/// Centred muted text in place of a showcase.
fn notice(text: SharedString, cx: &Context<Preview>) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let page = v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground);
        let Some(entry) = self.entry.map(|ix| &self.library.entries[ix]) else {
            return page.child(notice("The registry has no showcases.".into(), cx));
        };

        let command = SharedString::from(entry.command());
        let header = v_flex()
            .flex_shrink_0()
            .gap_2()
            .px_6()
            .pt_5()
            .pb_4()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_lg().font_semibold().child(entry.title()))
                    .child(Tag::secondary().xsmall().child(entry.kind())),
            )
            .child(
                div()
                    .max_w(rems(SUMMARY_MAX_WIDTH))
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(entry.summary()),
            )
            .child(
                h_flex()
                    .gap_2()
                    .pt_1()
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        if entry.is_template() {
                            "Copy into an app"
                        } else {
                            "Read its API"
                        },
                    ))
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.muted)
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .child(command.clone()),
                    )
                    .child(
                        Clipboard::new("copy-command")
                            .xsmall()
                            .value(command)
                            .tooltip("Copy command"),
                    ),
            );

        let body = match &self.view {
            Some(view) => div()
                .flex_1()
                .min_h_0()
                .relative()
                .overflow_hidden()
                .child(view.clone()),
            None if entry.showcases.is_empty() => {
                notice("No showcase mounts this template yet.".into(), cx)
            }
            None => notice(
                format!(
                    "Every variant is closed. Select “{}” in the list to open them again.",
                    entry.title()
                )
                .into(),
                cx,
            ),
        };

        page.child(header)
            .children((entry.showcases.len() > 1).then(|| self.strip.clone()))
            .child(body)
    }
}
