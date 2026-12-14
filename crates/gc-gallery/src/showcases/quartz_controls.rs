//! The Kit primitives Quartz dresses, state by state: a button, an icon-only button, a search
//! field, a segmented switch, tags, progress and people, each in a row across rest, focus,
//! selected, disabled, busy and failure, with what a screen reader hears at the end of the row.
//! Hover is live on every enabled control. The Focus column's button has the focus when the
//! showcase opens, so a still image shows the ring; Tab moves it, and the line at the bottom
//! names what has it. The ring is drawn in the theme's `ring`, the selected fill in its own
//! colours, so focus never reads as selection. Star toggles, Retry counts its presses, the live
//! switch changes mode; a state that does not apply to a control is a dash, not an invented one.

use gc_showcase::gpui_kit::component::avatar::{Avatar, AvatarGroup};
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::input::{Input, InputState};
use gc_showcase::gpui_kit::component::progress::Progress;
use gc_showcase::gpui_kit::component::tab::{Tab, TabBar};
use gc_showcase::gpui_kit::component::tag::Tag;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _, h_flex,
    v_flex,
};
use gc_showcase::gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

const STATES: [&str; 6] = ["Rest", "Focus", "Selected", "Disabled", "Busy", "Failure"];
const MODES: [&str; 2] = ["Read", "Edit"];
const PEOPLE: [&str; 3] = ["Ada Lovelace", "Grace Hopper", "Alan Turing"];
const SEARCH_LABEL: &str = "Search notes";
const QUERY: &str = "atlas";
/// Column widths in logical pixels: the control's name, each state, what a screen reader hears.
const LABEL_WIDTH: f32 = 104.;
const STATE_WIDTH: f32 = 136.;
const AX_WIDTH: f32 = 176.;

struct QuartzControls {
    /// The Focus column's controls, whose focus the bottom line reports.
    save_focus: FocusHandle,
    share_focus: FocusHandle,
    /// One field per state: a Kit input's state is its own.
    search_rest: Entity<InputState>,
    search_focus: Entity<InputState>,
    search_filled: Entity<InputState>,
    search_disabled: Entity<InputState>,
    search_busy: Entity<InputState>,
    search_failed: Entity<InputState>,
    starred: bool,
    mode: usize,
    retries: usize,
}

/// A search field's state holding `value`, with its spinner when `busy`.
fn field(
    value: &'static str,
    busy: bool,
    window: &mut Window,
    cx: &mut Context<QuartzControls>,
) -> Entity<InputState> {
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(SEARCH_LABEL);
        state.set_value(value, window, cx);
        state.set_loading(busy, window, cx);
        state
    })
}

impl QuartzControls {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let save_focus = cx.focus_handle();
        // Focused from the first frame, so a still image of the showcase shows the ring.
        window.focus(&save_focus, cx);
        Self {
            save_focus,
            share_focus: cx.focus_handle(),
            search_rest: field("", false, window, cx),
            search_focus: field("", false, window, cx),
            search_filled: field(QUERY, false, window, cx),
            search_disabled: field(QUERY, false, window, cx),
            search_busy: field(QUERY, true, window, cx),
            search_failed: field(QUERY, false, window, cx),
            starred: true,
            mode: 0,
            retries: 0,
        }
    }

    /// What has the focus, as a screen reader names it.
    fn focus_line(&self, window: &Window, cx: &App) -> SharedString {
        let focused = [
            (&self.save_focus, "button “Save”"),
            (&self.share_focus, "button “Share”"),
        ]
        .into_iter()
        .find(|(handle, _)| handle.is_focused(window))
        .map(|(_, name)| name);
        let search = self.search_focus.focus_handle(cx).is_focused(window);
        match (focused, search) {
            (Some(name), _) => format!("Focus: {name}. Tab moves it.").into(),
            (None, true) => format!("Focus: text input “{SEARCH_LABEL}”. Tab moves it.").into(),
            (None, false) => "Focus: elsewhere. Tab brings the ring back to a control.".into(),
        }
    }
}

/// A dash for a state the control does not have.
fn none(cx: &App) -> AnyElement {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child("—")
        .into_any_element()
}

/// The search field as every template draws it: small, the muted search icon, a name.
fn search(state: &Entity<InputState>, disabled: bool, cx: &App) -> Input {
    Input::new(state)
        .small()
        .aria_label(SEARCH_LABEL)
        .disabled(disabled)
        .prefix(
            Icon::new(IconName::Search)
                .small()
                .text_color(cx.theme().muted_foreground),
        )
}

/// One control's row: its name, a cell per state and what a screen reader hears.
fn row(label: &'static str, cells: [AnyElement; 6], heard: &'static str, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_2()
        .min_h(px(44.))
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_none()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .children(
            cells
                .into_iter()
                .map(|cell| h_flex().w(px(STATE_WIDTH)).flex_none().child(cell)),
        )
        .child(
            div()
                .w(px(AX_WIDTH))
                .flex_none()
                .text_xs()
                .text_color(muted)
                .child(heard),
        )
}

impl Render for QuartzControls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let focus_line = self.focus_line(window, cx);
        let retry_label: SharedString = match self.retries {
            0 => "Retry".into(),
            n => format!("Retry ({n})").into(),
        };

        let header = h_flex()
            .gap_2()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted)
            .child(div().w(px(LABEL_WIDTH)).flex_none())
            .children(STATES.map(|state| div().w(px(STATE_WIDTH)).flex_none().child(state)))
            .child(div().w(px(AX_WIDTH)).flex_none().child("Heard"));

        let buttons = row(
            "Button",
            [
                Button::new("save-rest")
                    .primary()
                    .label("Save")
                    .into_any_element(),
                Button::new("save-focus")
                    .primary()
                    .label("Save")
                    .track_focus(&self.save_focus)
                    .into_any_element(),
                Button::new("star")
                    .outline()
                    .icon(IconName::Star)
                    .label(if self.starred { "Starred" } else { "Star" })
                    .selected(self.starred)
                    .toggled(self.starred)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.starred = !this.starred;
                        cx.notify();
                    }))
                    .into_any_element(),
                Button::new("save-disabled")
                    .primary()
                    .label("Save")
                    .disabled(true)
                    .into_any_element(),
                Button::new("save-busy")
                    .primary()
                    .icon(IconName::Check)
                    .label("Saving")
                    .loading(true)
                    .into_any_element(),
                Button::new("save-retry")
                    .danger()
                    .icon(IconName::RefreshCw)
                    .label(retry_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.retries += 1;
                        cx.notify();
                    }))
                    .into_any_element(),
            ],
            "button “Save”; the toggle adds “on”",
            cx,
        );

        // An icon in place of text still has a name, not only a tooltip.
        let share = |id: &'static str| {
            Button::new(id)
                .ghost()
                .icon(gc_showcase::gpui_kit::assets::IconName::Share2)
                .accessibility_label("Share")
                .tooltip("Share")
        };
        let icon_buttons = row(
            "Icon button",
            [
                share("share-rest").into_any_element(),
                share("share-focus")
                    .track_focus(&self.share_focus)
                    .into_any_element(),
                share("share-selected")
                    .selected(true)
                    .toggled(true)
                    .into_any_element(),
                share("share-disabled").disabled(true).into_any_element(),
                share("share-busy").loading(true).into_any_element(),
                Button::new("share-failed")
                    .ghost()
                    .icon(Icon::new(IconName::TriangleAlert).text_color(danger))
                    .accessibility_label("Share failed, retry")
                    .tooltip("Share failed, retry")
                    .into_any_element(),
            ],
            "button “Share”",
            cx,
        );

        let fields = row(
            "Search",
            [
                search(&self.search_rest, false, cx).into_any_element(),
                search(&self.search_focus, false, cx).into_any_element(),
                search(&self.search_filled, false, cx).into_any_element(),
                search(&self.search_disabled, true, cx).into_any_element(),
                search(&self.search_busy, false, cx).into_any_element(),
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(search(&self.search_failed, false, cx))
                    .child(
                        h_flex()
                            .id("search-failed")
                            .role(Role::Alert)
                            .aria_label("Search failed: offline")
                            .gap_1()
                            .text_xs()
                            .text_color(danger)
                            .child(Icon::new(IconName::TriangleAlert).xsmall())
                            .child("Offline"),
                    )
                    .into_any_element(),
            ],
            "text input “Search notes”",
            cx,
        );

        let switch = |id: &'static str, selected: usize| {
            TabBar::new(id)
                .segmented()
                .small()
                .children(MODES)
                .selected_index(selected)
        };
        let switches = row(
            "Switch",
            [
                switch("mode-rest", 0).into_any_element(),
                switch("mode-live", self.mode)
                    .on_click(cx.listener(|this, ix: &usize, _, cx| {
                        this.mode = *ix;
                        cx.notify();
                    }))
                    .into_any_element(),
                switch("mode-selected", 1).into_any_element(),
                TabBar::new("mode-disabled")
                    .segmented()
                    .small()
                    .child(Tab::new().label(MODES[0]))
                    .child(Tab::new().label(MODES[1]).disabled(true))
                    .selected_index(0)
                    .into_any_element(),
                none(cx),
                none(cx),
            ],
            "tab “Read”, selected",
            cx,
        );

        let tags = row(
            "Tag",
            [
                Tag::secondary().child("Draft").into_any_element(),
                none(cx),
                Tag::primary().child("Active").into_any_element(),
                none(cx),
                Tag::info().child("Syncing").into_any_element(),
                Tag::danger().child("Sync failed").into_any_element(),
            ],
            "text “Sync failed”",
            cx,
        );

        let progress = |id: &'static str| {
            Progress::new(id)
                .value(50.)
                .accessibility_label("Tasks 2 of 4")
        };
        let progresses = row(
            "Progress",
            [
                progress("progress-rest").into_any_element(),
                none(cx),
                none(cx),
                none(cx),
                Progress::new("progress-busy")
                    .loading(true)
                    .accessibility_label("Tasks loading")
                    .into_any_element(),
                progress("progress-failed").color(danger).into_any_element(),
            ],
            "progress “Tasks 2 of 4”",
            cx,
        );

        let people = row(
            "People",
            [
                AvatarGroup::new()
                    .small()
                    .children(PEOPLE.map(|person| Avatar::new().name(person)))
                    .into_any_element(),
                none(cx),
                none(cx),
                none(cx),
                none(cx),
                none(cx),
            ],
            "image “Ada Lovelace”, …",
            cx,
        );

        stage(cx).child(
            v_flex()
                .gap_2()
                .child(header)
                .child(buttons)
                .child(icon_buttons)
                .child(fields)
                .child(switches)
                .child(tags)
                .child(progresses)
                .child(people)
                .child(
                    div()
                        .id("focus-line")
                        .role(Role::Status)
                        .aria_label(focus_line.clone())
                        .pt_2()
                        .pl(px(LABEL_WIDTH + 8.))
                        .text_sm()
                        .text_color(muted)
                        .child(focus_line),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| QuartzControls::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "quartz-controls",
        title: "Quartz controls",
        subject: Subject::Component("Button"),
        size: (1200, 560),
        source: include_str!("quartz_controls.rs"),
        build,
    }
}
