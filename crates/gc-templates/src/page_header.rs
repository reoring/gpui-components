//! Page header: the top of a page that shows one thing — a Back button, its title (copyable), a
//! meta line of short facts, a status with a tone, an optional notice line, and the owner's
//! actions on the right.
//!
//! [`PageHeader`] is plain data in, events out: the owner gives a [`Header`] (strings, tones,
//! icons and action descriptions; the header knows nothing of what the page shows) and hears
//! [`PageHeaderEvent::BackRequested`], [`PageHeaderEvent::ActionInvoked`] with an action's id,
//! and [`PageHeaderEvent::Copied`] after the title went to the clipboard. The owner refreshes a
//! value that changes, such as an age, by setting the header again ([`PageHeader::set_header`]
//! skips an unchanged one).
//!
//! # Use
//!
//! ```ignore
//! let header = cx.new(|_| PageHeader::new(Header {
//!     title: "invoice-export-7f3k2".into(),
//!     meta: vec![
//!         MetaPart::new("Job"),
//!         MetaPart::new("billing"),
//!         MetaPart::new("2d4h").icon(IconName::Clock),
//!     ],
//!     status: Some(HeaderStatus { text: "Running · step 2 of 3".into(), tone: Tone::Positive }),
//!     notice: None,
//!     actions: vec![
//!         HeaderAction::new("logs", "Logs").icon(IconName::ScrollText),
//!         HeaderAction::new("shell", "Shell").disabled("Your account may not exec into pods"),
//!         HeaderAction::new("delete", "Delete").icon(IconName::Delete).destructive(),
//!     ],
//! }));
//! cx.subscribe(&header, |this, _, event: &PageHeaderEvent, cx| match event {
//!     PageHeaderEvent::BackRequested => this.back(cx),
//!     PageHeaderEvent::ActionInvoked(id) => this.run(id, cx),
//!     PageHeaderEvent::Copied(title) => this.say(format!("Copied {title}"), cx),
//! })
//! .detach();
//! v_flex().size_full().child(header.clone()).child(body)
//! ```
//!
//! Kit buttons need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that
//! up. Icons are `gpui_kit::assets::IconName`s; those outside the Kit's default set need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - The wording: `BACK` and `COPY_TITLE`; [`META_SEPARATOR`] between the meta line's parts.
//! - A [`HeaderNotice`] says something about the whole page, e.g. that the thing shown no longer
//!   exists and the page shows its last known state. The owner decides what else changes with
//!   it (drop the status, a meta part that no longer holds).
//! - [`Tone`]: a dot of the tone's colour before the word; the word keeps the text colour,
//!   except `Critical` (the danger colour) and `Muted` (the muted text colour).
//!
//! # Look
//!
//! One band across the top of the page, square, a hairline under it: Back on the left, the
//! title beside it with the copy button, under it the meta line as a muted caption
//! (`Job · billing · ◷ 2d4h`), then the status and the notice. The title is the one heading of
//! the band, semibold in the text colour; everything under it is smaller or muted, so it reads
//! first. Actions are small outline buttons at the right end, top-aligned with the title, in the
//! order given.
//!
//! Nothing is clipped at a narrow width. A long title wraps onto `TITLE_LINES` lines and is then
//! cut at the end, shown whole in its tooltip, its accessible name and what the copy button
//! copies. The meta line wraps between its parts, never inside a part's icon and word; the
//! status and the notice wrap under their first word, the dot on the first line. When the band
//! cannot hold `TITLE_MIN_WIDTH` of title beside the actions, the actions move to a line of
//! their own under the title, still at the right end, and wrap there.
//!
//! A destructive action ([`HeaderAction::destructive`], e.g. Delete) is the Kit's outline danger
//! button: its word and frame in the danger colour on a faint danger tint. It is not moved or set
//! apart; where it sits is the owner's order. A disabled action ([`HeaderAction::disabled`]) is
//! drawn disabled, emits nothing, and shows its reason as a tooltip, which is also the button's
//! accessible description; a destructive one that is disabled looks disabled first.
//!
//! # Keys
//!
//! Back, the copy button and the actions are Kit buttons: Tab moves through them, Enter or Space
//! presses them (the copy button copies the whole title). A disabled action takes no press; the
//! pointer still shows its reason.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, EventEmitter, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, rems,
};

const BACK: &str = "Back";
const COPY_TITLE: &str = "Copy the title";
/// What stands between the meta line's parts.
pub const META_SEPARATOR: &str = "·";
/// Diameter of a tone's dot, in rems.
const DOT: f32 = 0.5;
/// The line box of the status and the notice, in rems: the dot is centred on its first line.
const LINE: f32 = 1.5;
/// Lines of the title before it is cut.
const TITLE_LINES: usize = 2;
/// The narrowest the title's column gets beside the actions, in rems; narrower, the actions go
/// under it.
const TITLE_MIN_WIDTH: f32 = 12.;

/// What the header shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// The name of what the page shows: the page's title, copyable.
    pub title: SharedString,
    /// Short facts under the title, in order, e.g. what it is, where it lives, its age. Parts
    /// with empty text are left out.
    pub meta: Vec<MetaPart>,
    /// A one-line condition; `None` shows none.
    pub status: Option<HeaderStatus>,
    /// A line about the whole page under the status; `None` shows none.
    pub notice: Option<HeaderNotice>,
    /// The owner's actions, in order, at the right end.
    pub actions: Vec<HeaderAction>,
}

/// One fact of the meta line: a short text, with an icon before it when given.
#[derive(Clone, Debug, PartialEq)]
pub struct MetaPart {
    pub text: SharedString,
    pub icon: Option<IconName>,
}

impl MetaPart {
    /// A part without an icon.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            icon: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The status line of a [`Header`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderStatus {
    pub text: SharedString,
    pub tone: Tone,
}

/// The notice line of a [`Header`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderNotice {
    pub text: SharedString,
    pub tone: Tone,
}

/// One action button. Pressing it emits [`PageHeaderEvent::ActionInvoked`] with `id`. The same
/// fields mean the same as in `detail-panel`'s `DetailAction`.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderAction {
    /// Unique among the header's actions.
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<IconName>,
    /// Why it cannot be pressed now, one sentence, e.g. that the person lacks the permission:
    /// drawn disabled, the reason is its tooltip and accessible description.
    pub disabled: Option<SharedString>,
    /// Drawn as destructive, e.g. Delete; its place among the actions stays the owner's.
    pub destructive: bool,
}

impl HeaderAction {
    /// An enabled action without an icon, not destructive.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: None,
            destructive: false,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Disabled, saying why.
    pub fn disabled(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = Some(reason.into());
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

/// How the status and the notice read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Positive,
    Warning,
    Critical,
    Muted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageHeaderEvent {
    /// The Back button was pressed.
    BackRequested,
    /// The action with this id was pressed.
    ActionInvoked(SharedString),
    /// The copy button put the title on the clipboard.
    Copied(SharedString),
}

/// The meta parts that are drawn: those with text.
pub fn shown_meta(meta: &[MetaPart]) -> impl Iterator<Item = &MetaPart> {
    meta.iter().filter(|part| !part.text.trim().is_empty())
}

/// The meta line as one text, its accessible name: `Job · billing · 2d4h`.
pub fn meta_label(meta: &[MetaPart]) -> SharedString {
    shown_meta(meta)
        .map(|part| part.text.as_ref())
        .collect::<Vec<_>>()
        .join(&format!(" {META_SEPARATOR} "))
        .into()
}

/// The colour of a tone's dot.
fn dot_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Neutral => theme.foreground,
        Tone::Positive => theme.success,
        Tone::Warning => theme.warning,
        Tone::Critical => theme.danger,
        Tone::Muted => theme.muted_foreground,
    }
}

/// The colour of a tone's word.
fn text_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Critical => theme.danger,
        Tone::Muted => theme.muted_foreground,
        Tone::Neutral | Tone::Positive | Tone::Warning => theme.foreground,
    }
}

/// A line of a dot and a word: the status or the notice. The text wraps; the dot stays on its
/// first line.
fn toned_line(
    id: &'static str,
    text: &SharedString,
    tone: Tone,
    cx: &App,
) -> impl IntoElement + use<> {
    let dot = div().size(rems(DOT)).rounded_full().bg(dot_color(tone, cx));
    h_flex()
        .id(id)
        .role(Role::Status)
        .aria_label(text.clone())
        .items_start()
        .gap_2()
        .min_w_0()
        .line_height(rems(LINE))
        .text_color(text_color(tone, cx))
        .child(h_flex().h(rems(LINE)).flex_shrink_0().child(dot))
        .child(div().min_w_0().whitespace_normal().child(text.clone()))
}

/// The header. See the module documentation.
pub struct PageHeader {
    header: Header,
}

impl EventEmitter<PageHeaderEvent> for PageHeader {}

impl PageHeader {
    /// A header showing `header`.
    pub fn new(header: Header) -> Self {
        Self { header }
    }

    /// Shows something else, or the same with new values; an equal header changes nothing.
    pub fn set_header(&mut self, header: Header, cx: &mut Context<Self>) {
        if self.header != header {
            self.header = header;
            cx.notify();
        }
    }

    fn render_title(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = self.header.title.clone();
        let header = cx.weak_entity();
        let tooltip = title.clone();
        h_flex()
            .items_start()
            .gap_1()
            .min_w_0()
            .child(
                div()
                    .id("page-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
                    .min_w_0()
                    .whitespace_normal()
                    .line_clamp(TITLE_LINES)
                    .text_ellipsis()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .child(title.clone()),
            )
            .child(
                div().flex_shrink_0().pt_0p5().child(
                    Clipboard::new("page-copy-title")
                        .xsmall()
                        .tooltip(COPY_TITLE)
                        .accessibility_label(COPY_TITLE)
                        .value(title)
                        .on_copied(move |value, _, cx| {
                            // Fails only once the header is gone, when nobody is left to tell.
                            header
                                .update(cx, |_, cx| cx.emit(PageHeaderEvent::Copied(value)))
                                .ok();
                        }),
                ),
            )
    }

    /// The meta line: its parts wrap as units, each separator with the part after it.
    fn render_meta(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let meta = &self.header.meta;
        shown_meta(meta).next()?;
        let parts = shown_meta(meta).enumerate().map(|(ix, part)| {
            h_flex()
                .gap_2()
                .min_w_0()
                .max_w_full()
                .when(ix > 0, |part| part.child(META_SEPARATOR))
                .child(
                    h_flex()
                        .gap_1()
                        .min_w_0()
                        .when_some(part.icon, |line, icon| {
                            line.child(Icon::new(icon).xsmall().flex_shrink_0())
                        })
                        .child(div().min_w_0().whitespace_normal().child(part.text.clone())),
                )
        });
        Some(
            h_flex()
                .id("page-meta")
                .role(Role::Label)
                .aria_label(meta_label(meta))
                .flex_wrap()
                .gap_x_2()
                .gap_y_0p5()
                .min_w_0()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .children(parts),
        )
    }

    /// The actions, at the right end of the title's line, or of a line of their own when they
    /// move under the title; they wrap there.
    fn render_actions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .justify_end()
            .gap_1()
            .ml_auto()
            .max_w_full()
            .children(self.header.actions.iter().map(|action| {
                let id = action.id.clone();
                Button::new(SharedString::from(format!("page-action-{}", action.id)))
                    .outline()
                    .when(action.destructive, |button| button.danger())
                    .small()
                    .label(action.label.clone())
                    .when_some(action.icon, |button, icon| button.icon(icon))
                    .when_some(action.disabled.clone(), Button::tooltip)
                    .disabled(action.disabled.is_some())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(PageHeaderEvent::ActionInvoked(id.clone()));
                    }))
            }))
    }
}

impl Render for PageHeader {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self
            .header
            .status
            .as_ref()
            .map(|status| toned_line("page-status", &status.text, status.tone, cx));
        let notice = self
            .header
            .notice
            .as_ref()
            .map(|notice| toned_line("page-notice", &notice.text, notice.tone, cx));
        let title = self.render_title(cx);
        let meta = self.render_meta(cx);
        let actions = self.render_actions(cx);
        let theme = cx.theme();
        // The band wraps: below `TITLE_MIN_WIDTH` of title beside them, the actions take a line
        // of their own.
        h_flex()
            .id("page-header")
            .role(Role::Group)
            .aria_label(self.header.title.clone())
            .w_full()
            .flex_wrap()
            .items_start()
            .gap_2()
            .pl_2()
            .pr_4()
            .py_3()
            .bg(theme.background)
            .text_color(theme.foreground)
            .border_b_1()
            .border_color(theme.border)
            .child(
                Button::new("page-back")
                    .ghost()
                    .small()
                    .flex_shrink_0()
                    .icon(IconName::ArrowLeft)
                    .tooltip(BACK)
                    .accessibility_label(BACK)
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(PageHeaderEvent::BackRequested);
                    })),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(rems(TITLE_MIN_WIDTH))
                    .gap_1()
                    .child(title)
                    .children(meta)
                    .children(status)
                    .children(notice),
            )
            .child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::{MetaPart, meta_label, shown_meta};
    use gpui_kit::assets::IconName;

    #[test]
    fn the_meta_line_joins_its_parts_and_leaves_out_empty_ones() {
        let meta = [
            MetaPart::new("Job"),
            MetaPart::new(""),
            MetaPart::new("billing"),
            MetaPart::new("  "),
            MetaPart::new("2d4h").icon(IconName::Clock),
        ];
        assert_eq!(meta_label(&meta).as_ref(), "Job · billing · 2d4h");
        assert_eq!(shown_meta(&meta).count(), 3);
        assert_eq!(meta_label(&[MetaPart::new("Job")]).as_ref(), "Job");
        assert_eq!(meta_label(&[]).as_ref(), "");
    }
}
