//! Welcome page: a first-run page in a centred column — a heading, titled sections of setting
//! rows (a switch, a segmented choice or a button on the right of a title and a description),
//! grids of selectable choice cards — above a footer that holds Finish Setup with its key hint.
//!
//! The page is built from plain descriptors ([`Welcome`]). Every control applies at once: the
//! page updates its own copy and emits one event per change, so the application stores the
//! choice the moment it is made, and Finish Setup (or its key) emits [`WelcomePageEvent::Finished`].
//!
//! The heading is the page's title (`Heading`, level 1); sections are set apart by space, not
//! rules. A card group is a radio group named after its section, and each card a radio button
//! named after its title. The selected card has a primary border and a filled "Selected" strip
//! with a check; the keyboard focus draws a separate ring around the card, so focus and
//! selection never look alike. At narrow widths nothing is cut off: a row's control moves under
//! its text, cards wrap onto further rows, and Finish Setup wraps under the footer's note while
//! staying at the right.
//!
//! # Use
//!
//! ```ignore
//! welcome_page::bind_keys(cx); // once, at startup
//! let page = cx.new(|cx| WelcomePage::new(welcome, cx));
//! window.focus(&page.focus_handle(cx), cx); // so its key context (Finish Setup) applies
//! cx.subscribe(&page, |this, _, event: &WelcomePageEvent, cx| match event {
//!     WelcomePageEvent::Toggled { id, on } => this.set_flag(id, *on, cx),
//!     WelcomePageEvent::Chose { id, index } => this.set_option(id, *index, cx),
//!     WelcomePageEvent::Picked { id, card } => this.set_card(id, *card, cx),
//!     WelcomePageEvent::Pressed { id } => this.run(id, cx),
//!     WelcomePageEvent::Finished => this.close_welcome(cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a main region):
//! div().size_full().child(page.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - [`Welcome`]: the heading, the sections and the footer note. A row's or a card group's `id`
//!   comes back in its events.
//! - [`CardChoice::optional`]: whether clicking the selected card clears the choice.
//! - `FINISH_LABEL` and the binding in [`bind_keys`].
//! - The heading shows a Kit icon; an application logo is `Icon::empty().path(…)`.
//! - `COLUMN_WIDTH`, `CARD_MIN_WIDTH`, `ROW_TEXT_MIN_WIDTH`, `HEADING_ICON_SIZE`, `TITLE_SIZE`
//!   and `RING_OUTSET`.
//!
//! # Keys
//!
//! Secondary+Enter (Cmd on macOS, Ctrl elsewhere) finishes while the page or a control in it has
//! the focus: the root tracks [`WelcomePage`]'s focus handle under the `WelcomePage` key context.
//! Tab reaches every control and card; Enter or Space on a focused card selects it.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Div, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement as _,
    IntoElement, KeyBinding, ParentElement as _, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, actions, div, px, rems,
    transparent_black,
};

actions!(welcome_page, [FinishSetup]);

/// Key context of the page's root; [`bind_keys`] binds Finish Setup in it.
pub const KEY_CONTEXT: &str = "WelcomePage";
const FINISH_LABEL: &str = "Finish Setup";
/// Widest the column gets; narrower windows shrink it.
const COLUMN_WIDTH: f32 = 640.;
/// Narrowest a card gets before the cards wrap onto another row.
const CARD_MIN_WIDTH: f32 = 160.;
/// Narrowest a row's text gets before its control moves below it.
const ROW_TEXT_MIN_WIDTH: f32 = 240.;
const HEADING_ICON_SIZE: f32 = 40.;
/// The page title's size, in rems: 28 px at the 16 px rem.
const TITLE_SIZE: f32 = 1.75;
/// How far the focus ring sits outside a card: a 2 px gap and the 2 px ring.
const RING_OUTSET: f32 = 4.;

/// Bind Finish Setup's key: Cmd+Enter on macOS, Ctrl+Enter elsewhere. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let keys = if cx.platform_info().is_mac() {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };
    cx.bind_keys([KeyBinding::new(keys, FinishSetup, Some(KEY_CONTEXT))]);
}

/// Everything the page shows.
#[derive(Clone)]
pub struct Welcome {
    pub icon: IconName,
    pub title: SharedString,
    pub subtitle: SharedString,
    pub sections: Vec<WelcomeSection>,
    /// The footer's text beside Finish Setup, e.g. where these settings live later.
    pub footer_note: SharedString,
}

/// A titled group of setting rows, then optionally a grid of choice cards.
#[derive(Clone)]
pub struct WelcomeSection {
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub rows: Vec<SettingRow>,
    pub cards: Option<CardChoice>,
}

#[derive(Clone)]
pub struct SettingRow {
    /// Comes back in the row's events.
    pub id: SharedString,
    pub title: SharedString,
    pub description: SharedString,
    pub control: Control,
}

/// The control on the right of a setting row.
#[derive(Clone)]
pub enum Control {
    Switch(bool),
    /// A segmented choice of short labels; `selected` indexes `options`.
    Segmented {
        options: Vec<SharedString>,
        selected: usize,
    },
    /// A button that leads elsewhere (an import, more settings).
    Button(SharedString),
}

/// A grid of cards of which at most one is selected.
#[derive(Clone)]
pub struct CardChoice {
    /// Comes back in [`WelcomePageEvent::Picked`].
    pub id: SharedString,
    pub cards: Vec<ChoiceCard>,
    pub selected: Option<usize>,
    /// Clicking the selected card clears the choice (e.g. "turn the assistant off").
    pub optional: bool,
}

#[derive(Clone)]
pub struct ChoiceCard {
    pub icon: IconName,
    pub title: SharedString,
    pub description: SharedString,
}

pub enum WelcomePageEvent {
    /// A switch row changed.
    Toggled { id: SharedString, on: bool },
    /// A segmented row changed to the option at `index`.
    Chose { id: SharedString, index: usize },
    /// A button row was pressed.
    Pressed { id: SharedString },
    /// A card group's selection changed; `None` when an optional choice was cleared.
    Picked {
        id: SharedString,
        card: Option<usize>,
    },
    /// Finish Setup was pressed or its key was typed.
    Finished,
}

pub struct WelcomePage {
    welcome: Welcome,
    focus: FocusHandle,
}

impl EventEmitter<WelcomePageEvent> for WelcomePage {}

impl Focusable for WelcomePage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WelcomePage {
    pub fn new(welcome: Welcome, cx: &mut Context<Self>) -> Self {
        Self {
            welcome,
            focus: cx.focus_handle(),
        }
    }

    fn set_control(
        &mut self,
        section: usize,
        row: usize,
        control: Control,
        cx: &mut Context<Self>,
    ) {
        let row = &mut self.welcome.sections[section].rows[row];
        let event = match &control {
            Control::Switch(on) => WelcomePageEvent::Toggled {
                id: row.id.clone(),
                on: *on,
            },
            Control::Segmented { selected, .. } => WelcomePageEvent::Chose {
                id: row.id.clone(),
                index: *selected,
            },
            Control::Button(_) => WelcomePageEvent::Pressed { id: row.id.clone() },
        };
        row.control = control;
        cx.emit(event);
        cx.notify();
    }

    fn pick(&mut self, section: usize, card: usize, cx: &mut Context<Self>) {
        let Some(choice) = &mut self.welcome.sections[section].cards else {
            return;
        };
        let next = next_selection(choice.selected, card, choice.optional);
        if next != choice.selected {
            choice.selected = next;
            cx.emit(WelcomePageEvent::Picked {
                id: choice.id.clone(),
                card: next,
            });
            cx.notify();
        }
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        cx.emit(WelcomePageEvent::Finished);
    }
}

/// The selection after a click on `clicked`: that card, or nothing when it was already selected
/// and the choice is optional.
fn next_selection(selected: Option<usize>, clicked: usize, optional: bool) -> Option<usize> {
    if optional && selected == Some(clicked) {
        None
    } else {
        Some(clicked)
    }
}

/// A title over a muted description: a section's heading, a row's text.
fn titled(title: Div, description: Option<SharedString>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .gap_1()
        .child(title)
        .children(description.map(|text| div().text_sm().text_color(muted).child(text)))
}

impl WelcomePage {
    fn render_heading(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .gap_4()
            .child(
                Icon::new(self.welcome.icon.clone())
                    .with_size(px(HEADING_ICON_SIZE))
                    .flex_shrink_0()
                    .text_color(theme.primary),
            )
            .child(
                // Long titles wrap beside the icon instead of running past the column.
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .id("welcome-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(self.welcome.title.clone())
                            .text_size(rems(TITLE_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .child(self.welcome.title.clone()),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(self.welcome.subtitle.clone()),
                    ),
            )
    }

    fn render_section(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let section = &self.welcome.sections[ix];
        let title = div().text_base().font_weight(FontWeight::SEMIBOLD);
        v_flex()
            .gap_4()
            .child(titled(
                title.child(section.title.clone()),
                section.description.clone(),
                cx,
            ))
            .children((0..section.rows.len()).map(|row| self.render_row(ix, row, cx)))
            .children(section.cards.as_ref().map(|choice| {
                // Pulled out by the ring's outset, so the cards' faces line up with the text.
                h_flex()
                    .id(SharedString::from(format!("welcome-{}-choices", choice.id)))
                    .role(Role::RadioGroup)
                    .aria_label(section.title.clone())
                    .mx(px(-RING_OUTSET))
                    .flex_wrap()
                    .items_stretch()
                    .gap_2()
                    .children(
                        (0..choice.cards.len()).map(|card| self.render_card(ix, choice, card, cx)),
                    )
            }))
    }

    fn render_row(&self, section: usize, ix: usize, cx: &mut Context<Self>) -> Div {
        let row = &self.welcome.sections[section].rows[ix];
        let key = SharedString::from(format!("welcome-{}", row.id));
        let control = match &row.control {
            Control::Switch(on) => Switch::new(key)
                .checked(*on)
                .accessibility_label(row.title.clone())
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    this.set_control(section, ix, Control::Switch(*on), cx)
                }))
                .into_any_element(),
            // The selected segment is filled: the outline group's own selected tint is faint in
            // the Kit's dark theme.
            Control::Segmented { options, selected } => ButtonGroup::new(key.clone())
                .small()
                .children(options.iter().enumerate().map(|(option, label)| {
                    let options = options.clone();
                    let on = *selected == option;
                    Button::new((key.clone(), option))
                        .label(label.clone())
                        .map(|button| {
                            if on {
                                button.primary()
                            } else {
                                button.outline()
                            }
                        })
                        .selected(on)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let control = Control::Segmented {
                                options: options.clone(),
                                selected: option,
                            };
                            this.set_control(section, ix, control, cx)
                        }))
                }))
                .into_any_element(),
            Control::Button(label) => {
                let control = row.control.clone();
                Button::new(key)
                    .outline()
                    .small()
                    .label(label.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_control(section, ix, control.clone(), cx)
                    }))
                    .into_any_element()
            }
        };
        let title = div().text_sm().font_weight(FontWeight::MEDIUM);
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_6()
            .gap_y_2()
            .child(
                titled(
                    title.child(row.title.clone()),
                    Some(row.description.clone()),
                    cx,
                )
                // Shares the line with the control while it keeps `ROW_TEXT_MIN_WIDTH`, and
                // can still shrink below it in a column narrower than that.
                .flex_basis(px(ROW_TEXT_MIN_WIDTH))
                .flex_grow(1.)
                .min_w_0(),
            )
            .child(control)
    }

    /// A card: icon, title and description on top, a strip below that says "Select" or, on the
    /// selected card, shows a check and "Selected" on the primary colour, with a primary border.
    /// The keyboard focus rings the card from `RING_OUTSET` outside it.
    fn render_card(
        &self,
        section: usize,
        choice: &CardChoice,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let card = &choice.cards[ix];
        let selected = choice.selected == Some(ix);
        let theme = cx.theme();
        let radius = theme.radius_lg;
        let (primary, border, hover_border, ring) = (
            theme.primary,
            theme.border,
            theme.muted_foreground,
            theme.ring,
        );
        let strip = h_flex()
            .h_8()
            .justify_center()
            .gap_1()
            .rounded_b((radius - px(1.)).max(px(0.)))
            .border_t_1()
            .text_sm()
            .map(|strip| {
                if selected {
                    strip
                        .border_color(primary)
                        .bg(primary)
                        .text_color(theme.primary_foreground)
                        .font_weight(FontWeight::MEDIUM)
                        .child(Icon::new(IconName::Check).small())
                        .child("Selected")
                } else {
                    strip
                        .border_color(border)
                        .bg(theme.muted)
                        .text_color(theme.foreground)
                        .child("Select")
                }
            });
        let face = v_flex()
            .flex_1()
            .rounded(radius)
            .border_1()
            .bg(theme.background)
            .border_color(if selected { primary } else { border })
            .when(!selected, |card| {
                card.hover(|style| style.border_color(hover_border))
            })
            .child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .gap_1()
                    .p_4()
                    .child(
                        h_flex()
                            .max_w_full()
                            .gap_2()
                            .child(
                                Icon::new(card.icon.clone())
                                    .flex_shrink_0()
                                    .text_color(theme.foreground),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(card.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_center()
                            .text_color(theme.muted_foreground)
                            .child(card.description.clone()),
                    ),
            )
            .child(strip);
        // The focusable frame around the face: clear until the keyboard focus rings it.
        v_flex()
            .id((SharedString::from(format!("welcome-{}", choice.id)), ix))
            .role(Role::RadioButton)
            .aria_label(card.title.clone())
            .aria_description(card.description.clone())
            .aria_toggled(if selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .flex_basis(px(CARD_MIN_WIDTH + 2. * RING_OUTSET))
            .flex_grow(1.)
            .min_w_0()
            .p(px(RING_OUTSET / 2.))
            .rounded(radius + px(RING_OUTSET))
            .border_2()
            .border_color(transparent_black())
            .tab_index(0)
            .focus_visible(move |style| style.border_color(ring))
            .cursor_pointer()
            .child(face)
            .on_click(cx.listener(move |this, _, _, cx| this.pick(section, ix, cx)))
    }

    fn render_footer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let key_color = theme.primary_foreground.opacity(0.7);
        let finish_key = Kbd::binding_for_action(&FinishSetup, Some(KEY_CONTEXT), window);
        h_flex()
            .w_full()
            .max_w(px(COLUMN_WIDTH))
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex_basis(px(ROW_TEXT_MIN_WIDTH))
                    .flex_grow(1.)
                    .min_w_0()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.welcome.footer_note.clone()),
            )
            .child(
                // Stays at the right, also when it wraps under the note.
                Button::new("welcome-finish")
                    .primary()
                    .ml_auto()
                    .label(FINISH_LABEL)
                    .when_some(finish_key, |button, key| {
                        button.child(div().text_color(key_color).child(key.appearance(false)))
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.finish(cx))),
            )
    }
}

impl Render for WelcomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, border) = (theme.background, theme.border);
        let column = v_flex()
            .w_full()
            .max_w(px(COLUMN_WIDTH))
            .gap_8()
            .child(
                v_flex()
                    .gap_6()
                    .child(self.render_heading(cx))
                    .child(Separator::horizontal()),
            )
            .children((0..self.welcome.sections.len()).map(|ix| self.render_section(ix, cx)));
        v_flex()
            .id("welcome-page")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(background)
            .on_action(cx.listener(|this, _: &FinishSetup, _, cx| this.finish(cx)))
            .child(
                div()
                    .id("welcome-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(v_flex().w_full().items_center().px_8().py_8().child(column))
                    .overflow_y_scrollbar(),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_center()
                    .px_8()
                    .py_4()
                    .border_t_1()
                    .border_color(border)
                    .child(self.render_footer(window, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::next_selection;

    #[test]
    fn a_click_selects_the_card_and_an_optional_choice_can_be_cleared() {
        assert_eq!(next_selection(None, 1, false), Some(1));
        assert_eq!(next_selection(Some(0), 2, true), Some(2));
        assert_eq!(next_selection(Some(2), 2, false), Some(2));
        assert_eq!(next_selection(Some(2), 2, true), None);
    }
}
