//! Agent card: one assistant or agent at the foot of a sidebar — its mark with a status dot, its
//! name, and what it is doing — that opens the agent's detail when pressed and offers Stop only
//! while it runs.
//!
//! [`AgentCard`] is plain data in, events out: the owner gives an [`Agent`] (a key, a name, an
//! [`AgentStatus`], an optional description of the work, and whether Open and Stop are
//! [`Availability::Available`], unavailable with a reason, or hidden) and hears
//! [`AgentCardEvent::OpenRequested`] and [`AgentCardEvent::StopRequested`] with the key. The card
//! starts, stops or opens nothing itself and never decides what a person may do: the owner sets
//! the agent again as its state changes ([`AgentCard::set_agent`] skips an equal one). Showing
//! the card is not a request; it reads only what it is given.
//!
//! # Use
//!
//! ```ignore
//! let card = cx.new(|_| {
//!     AgentCard::new(
//!         Agent::new("assistant", "Assistant")
//!             .status(AgentStatus::Working)
//!             .description("Summarizing the meeting notes")
//!             .stop(Availability::Available),
//!     )
//! });
//! cx.subscribe(&card, |this, _, event: &AgentCardEvent, cx| match event {
//!     AgentCardEvent::OpenRequested(key) => this.open_agent(key, cx),
//!     AgentCardEvent::StopRequested(key) => this.stop_agent(key, cx), // then status Stopping
//! })
//! .detach();
//! // In the sidebar, under its list:
//! v_flex().size_full().child(list).child(div().p_2().child(card.clone()))
//! ```
//!
//! The card is a block as wide as its parent and as tall as its two lines. Kit components need
//! the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that up. The default
//! mark (`Bot`) and Stop's `Square` are in the Kit's default icon set; another
//! `gpui_kit::assets::IconName` may need `gpui_kit::assets::AllAssets`.
//!
//! # Adapt
//!
//! - The words of each [`AgentStatus`] (`WORD_READY`, `WORD_CONNECTING`, `WORD_WORKING`,
//!   `WORD_STOPPING`, `WORD_FAILED`, `WORD_OFFLINE`), `STOP` (Stop's tooltip, and with the
//!   agent's name its accessible name: `Stop Research Agent`), and `JOINER` between a word and
//!   a description.
//! - What the second line says, in [`subline`]: the description while it is ready, connecting
//!   or working; `Stopping…` alone while stopping; the word and the description when it failed
//!   or is offline (the description then says why).
//! - When Stop shows, in [`stop_shown`]: while working or stopping, if the owner made it
//!   available or unavailable; an agent that cannot be stopped hides it.
//! - The colour of each status's dot, in `dot_color`.
//!
//! # Look
//!
//! A raised card with the theme's large radius and a hairline frame, on the page colour: a round
//! mark in the primary colour with a dot at its lower right (success while ready or working,
//! the muted colour while connecting or offline, warning while stopping, danger when failed),
//! the name in semibold, and under it the second line in the muted colour (the danger colour,
//! mixed toward the text so it stays readable, when failed). A spinner follows the line while
//! connecting, working or stopping. Both lines cut at their end; the whole line is in the
//! tooltip and the accessible description. Stop is a small icon button at the right end; while
//! stopping it shows a spinner and takes no press. Under the pointer the frame takes the focus
//! colour faintly. An agent that cannot be opened now is dimmed and says why.
//!
//! # Keys
//!
//! The card and Stop are buttons: Tab reaches the card, then Stop; Enter or Space presses the
//! one with focus. A card or Stop that is unavailable is skipped by Tab and shows its reason
//! under the pointer. A card whose Open is hidden is not a button and takes no focus.

use gpui_kit::assets::IconName;
use gpui_kit::base::Button as Pressable;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, EventEmitter, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, relative, rems, transparent_black,
};

const WORD_READY: &str = "Ready";
const WORD_CONNECTING: &str = "Connecting…";
const WORD_WORKING: &str = "Working";
const WORD_STOPPING: &str = "Stopping…";
const WORD_FAILED: &str = "Failed";
const WORD_OFFLINE: &str = "Offline";
/// Stop's tooltip, and with the agent's name its accessible name.
const STOP: &str = "Stop";
/// Between a status word and a description on the second line.
pub const JOINER: &str = " · ";

/// Sizes in rems (16 px at the reference rem): padding, gap between the mark and the text,
/// the mark and its glyph, the status dot (its ring included) and how far it sits outside the
/// mark, the two lines' text sizes and line height, the gap before the spinner, Stop's margin.
const PAD_X: f32 = 0.625;
const PAD_Y: f32 = 0.5625;
const GAP: f32 = 0.5625;
const MARK: f32 = 1.625;
const MARK_ICON: f32 = 0.9375;
const DOT: f32 = 0.75;
const DOT_OFFSET: f32 = -0.125;
const NAME_SIZE: f32 = 0.78125;
const LINE_SIZE: f32 = 0.71875;
const LINE_HEIGHT: f32 = 1.4;
const SPINNER_GAP: f32 = 0.25;
const STOP_MARGIN: f32 = 0.5;
/// How a card that cannot be opened now is dimmed.
const UNAVAILABLE_OPACITY: f32 = 0.55;
/// How strongly the frame takes the focus colour under the pointer.
const HOVER_FRAME: f32 = 0.35;
/// How much of the text colour is mixed into the danger colour where it colours text.
const TONE_INK: f32 = 0.45;

/// What the agent is doing, as far as the owner knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentStatus {
    /// Available and idle.
    #[default]
    Idle,
    /// Starting or reaching its service; not running work yet.
    Connecting,
    /// Running work: Stop can show.
    Working,
    /// A stop was requested and has not finished.
    Stopping,
    /// The last work failed; the description says why.
    Failed,
    /// Not reachable; the description may say why.
    Offline,
}

/// Whether an action of the card can be taken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    #[default]
    Available,
    /// Shown but not pressable; one sentence says why, e.g. a missing permission.
    Unavailable(SharedString),
    /// Not shown at all.
    Hidden,
}

/// What the card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    /// The owner's key, reported in every event and part of the accessibility ids.
    pub key: SharedString,
    pub name: SharedString,
    /// The glyph in the mark.
    pub icon: IconName,
    pub status: AgentStatus,
    /// What it is doing, or why it failed or is offline, one short line. `None` shows the
    /// status word alone.
    pub description: Option<SharedString>,
    /// Pressing the card: opens the agent's detail.
    pub open: Availability,
    /// Stop, shown only while working or stopping (see [`stop_shown`]).
    pub stop: Availability,
}

impl Agent {
    /// An idle agent with the `Bot` mark that can be opened and has no Stop.
    pub fn new(key: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            icon: IconName::Bot,
            status: AgentStatus::Idle,
            description: None,
            open: Availability::Available,
            stop: Availability::Hidden,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = icon;
        self
    }

    pub fn status(mut self, status: AgentStatus) -> Self {
        self.status = status;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn open(mut self, open: Availability) -> Self {
        self.open = open;
        self
    }

    pub fn stop(mut self, stop: Availability) -> Self {
        self.stop = stop;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentCardEvent {
    /// The card was pressed: open the agent with this key.
    OpenRequested(SharedString),
    /// Stop was pressed: stop the agent with this key.
    StopRequested(SharedString),
}

/// The word for `status`.
pub fn status_word(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Idle => WORD_READY,
        AgentStatus::Connecting => WORD_CONNECTING,
        AgentStatus::Working => WORD_WORKING,
        AgentStatus::Stopping => WORD_STOPPING,
        AgentStatus::Failed => WORD_FAILED,
        AgentStatus::Offline => WORD_OFFLINE,
    }
}

/// The description, or `None` when it is blank.
fn description(agent: &Agent) -> Option<&str> {
    agent
        .description
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// The card's second line: the description while ready, connecting or working (the word when
/// there is none); the word alone while stopping; the word and the description when failed or
/// offline.
pub fn subline(agent: &Agent) -> SharedString {
    let word = status_word(agent.status);
    match (agent.status, description(agent)) {
        (AgentStatus::Stopping, _) | (_, None) => word.into(),
        (AgentStatus::Failed | AgentStatus::Offline, Some(text)) => {
            format!("{word}{JOINER}{text}").into()
        }
        (_, Some(text)) => text.to_string().into(),
    }
}

/// The status as one sentence, the status line's accessible name: `Working: Summarizing`, or
/// the word alone.
pub fn status_label(agent: &Agent) -> SharedString {
    let word = status_word(agent.status);
    match (agent.status, description(agent)) {
        (AgentStatus::Stopping, _) | (_, None) => word.into(),
        (_, Some(text)) => format!("{word}: {text}").into(),
    }
}

/// Whether Stop is drawn: while working or stopping, unless the owner hid it.
pub fn stop_shown(agent: &Agent) -> bool {
    matches!(agent.status, AgentStatus::Working | AgentStatus::Stopping)
        && agent.stop != Availability::Hidden
}

/// Whether the status is work under way, drawn with a spinner.
fn busy(status: AgentStatus) -> bool {
    matches!(
        status,
        AgentStatus::Connecting | AgentStatus::Working | AgentStatus::Stopping
    )
}

/// The colour of the status dot on the mark.
fn dot_color(status: AgentStatus, cx: &App) -> Hsla {
    let theme = cx.theme();
    match status {
        AgentStatus::Idle | AgentStatus::Working => theme.success,
        AgentStatus::Connecting | AgentStatus::Offline => theme.muted_foreground,
        AgentStatus::Stopping => theme.warning,
        AgentStatus::Failed => theme.danger,
    }
}

/// The card. See the module documentation.
pub struct AgentCard {
    agent: Agent,
}

impl EventEmitter<AgentCardEvent> for AgentCard {}

impl AgentCard {
    /// A card showing `agent`.
    pub fn new(agent: Agent) -> Self {
        Self { agent }
    }

    /// What the card shows.
    pub fn agent(&self) -> &Agent {
        &self.agent
    }

    /// Shows another agent, or the same with a new state; an equal agent changes nothing.
    pub fn set_agent(&mut self, agent: Agent, cx: &mut Context<Self>) {
        if self.agent != agent {
            self.agent = agent;
            cx.notify();
        }
    }

    /// The mark: the agent's glyph on the primary colour, the status dot at its lower right
    /// ringed in the card's colour.
    fn render_mark(&self, cx: &App) -> Div {
        let theme = cx.theme();
        div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(rems(MARK))
            .rounded_full()
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .child(Icon::new(self.agent.icon).size(rems(MARK_ICON)))
            .child(
                div()
                    .absolute()
                    .right(rems(DOT_OFFSET))
                    .bottom(rems(DOT_OFFSET))
                    .size(rems(DOT))
                    .rounded_full()
                    .border_2()
                    .border_color(theme.background)
                    .bg(dot_color(self.agent.status, cx)),
            )
    }

    /// The name over the second line.
    fn render_text(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let agent = &self.agent;
        let line_color = if agent.status == AgentStatus::Failed {
            theme.danger.blend(theme.foreground.opacity(TONE_INK))
        } else {
            theme.muted_foreground
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .line_height(relative(LINE_HEIGHT))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(rems(NAME_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(agent.name.clone()),
            )
            .child(
                h_flex()
                    .id("agent-card-status")
                    .accessibility_id(SharedString::from(format!(
                        "agent-card.{}.status",
                        agent.key
                    )))
                    .role(Role::Status)
                    .aria_label(status_label(agent))
                    .min_w_0()
                    .gap(rems(SPINNER_GAP))
                    .text_size(rems(LINE_SIZE))
                    .text_color(line_color)
                    .child(div().min_w_0().truncate().child(subline(agent)))
                    .when(busy(agent.status), |line| {
                        line.child(Spinner::new().xsmall().color(line_color))
                    }),
            )
    }

    fn render_stop(&self, cx: &mut Context<Self>) -> Option<Button> {
        let agent = &self.agent;
        if !stop_shown(agent) {
            return None;
        }
        let stopping = agent.status == AgentStatus::Stopping;
        let reason = match &agent.stop {
            Availability::Unavailable(reason) => Some(reason.clone()),
            Availability::Available | Availability::Hidden => None,
        };
        let tooltip: SharedString = match (&reason, stopping) {
            (Some(reason), _) => reason.clone(),
            (None, true) => WORD_STOPPING.into(),
            (None, false) => STOP.into(),
        };
        Some(
            Button::new("agent-card-stop")
                .ghost()
                .small()
                .icon(IconName::Square)
                .tooltip(tooltip)
                .accessibility_label(format!("{STOP} {}", agent.name))
                .accessibility_id(format!("agent-card.{}.stop", agent.key))
                .loading(stopping)
                .disabled(stopping || reason.is_some())
                .mr(rems(STOP_MARGIN))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.emit(AgentCardEvent::StopRequested(this.agent.key.clone()));
                })),
        )
    }
}

impl Render for AgentCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let agent = &self.agent;
        let accessibility_id = SharedString::from(format!("agent-card.{}", agent.key));
        let body = h_flex()
            .w_full()
            .min_w_0()
            .gap(rems(GAP))
            .px(rems(PAD_X))
            .py(rems(PAD_Y))
            .child(self.render_mark(cx))
            .child(self.render_text(cx));
        let stop = self.render_stop(cx);
        let theme = cx.theme();
        let (radius, ring, hover_frame) =
            (theme.radius_lg, theme.ring, theme.ring.opacity(HOVER_FRAME));
        let main: AnyElement = match &agent.open {
            Availability::Hidden => div()
                .id("agent-card-main")
                .accessibility_id(accessibility_id)
                .role(Role::Group)
                .aria_label(agent.name.clone())
                .flex_1()
                .min_w_0()
                .child(body)
                .into_any_element(),
            open => {
                let reason = match open {
                    Availability::Unavailable(reason) => Some(reason.clone()),
                    Availability::Available | Availability::Hidden => None,
                };
                let tooltip = reason.clone().unwrap_or_else(|| status_label(agent));
                Pressable::new("agent-card-open")
                    .accessibility_id(accessibility_id)
                    .accessibility_label(agent.name.clone())
                    .aria_description(tooltip.clone())
                    .disabled(reason.is_some())
                    .flex_1()
                    .min_w_0()
                    .justify_start()
                    .rounded(radius)
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |style| style.border_color(ring))
                    .when(reason.is_some(), |main| main.opacity(UNAVAILABLE_OPACITY))
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .child(body)
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.emit(AgentCardEvent::OpenRequested(this.agent.key.clone()));
                    }))
                    .into_any_element()
            }
        };
        let openable = agent.open == Availability::Available;
        let theme = cx.theme();
        h_flex()
            .w_full()
            .min_w_0()
            .rounded(radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(theme.shadow, |card| card.shadow_xs())
            .when(openable, |card| {
                card.hover(move |style| style.border_color(hover_frame))
            })
            .child(main)
            .children(stop)
    }
}

#[cfg(test)]
mod tests {
    use super::{Agent, AgentStatus, Availability, status_label, stop_shown, subline};

    fn agent(status: AgentStatus) -> Agent {
        Agent::new("research", "Research Agent").status(status)
    }

    #[test]
    fn the_second_line_says_what_it_does_or_what_went_wrong() {
        assert_eq!(subline(&agent(AgentStatus::Idle)).as_ref(), "Ready");
        assert_eq!(
            subline(&agent(AgentStatus::Working).description("Summarizing 3 new calls")).as_ref(),
            "Summarizing 3 new calls"
        );
        assert_eq!(subline(&agent(AgentStatus::Working)).as_ref(), "Working");
        assert_eq!(
            subline(&agent(AgentStatus::Stopping).description("Summarizing")).as_ref(),
            "Stopping…"
        );
        assert_eq!(
            subline(&agent(AgentStatus::Failed).description("The model refused the request"))
                .as_ref(),
            "Failed · The model refused the request"
        );
        assert_eq!(
            subline(&agent(AgentStatus::Offline).description("   ")).as_ref(),
            "Offline"
        );
    }

    #[test]
    fn the_status_label_names_the_status_first() {
        assert_eq!(
            status_label(&agent(AgentStatus::Working).description("Summarizing")).as_ref(),
            "Working: Summarizing"
        );
        assert_eq!(
            status_label(&agent(AgentStatus::Connecting)).as_ref(),
            "Connecting…"
        );
        assert_eq!(
            status_label(&agent(AgentStatus::Stopping).description("Summarizing")).as_ref(),
            "Stopping…"
        );
    }

    #[test]
    fn stop_shows_only_while_it_runs_and_only_if_offered() {
        let offered = |status| agent(status).stop(Availability::Available);
        assert!(stop_shown(&offered(AgentStatus::Working)));
        assert!(stop_shown(&offered(AgentStatus::Stopping)));
        for status in [
            AgentStatus::Idle,
            AgentStatus::Connecting,
            AgentStatus::Failed,
            AgentStatus::Offline,
        ] {
            assert!(!stop_shown(&offered(status)), "{status:?}");
        }
        assert!(!stop_shown(&agent(AgentStatus::Working)));
        assert!(stop_shown(
            &agent(AgentStatus::Working).stop(Availability::Unavailable("Not yours".into()))
        ));
    }
}
