//! The `agent-card` block in every state, at the foot of two sidebars: one at the reference
//! width of 232 px, one narrowed to 168 px where names and lines are cut at their end. Research
//! Agent is working and can be stopped: press Stop and it shows `Stopping…` with Stop disabled
//! until `Settle` here finishes the stop. The Assistant is ready, Importer failed and says why,
//! Review Bot is connecting, Archive Agent is offline and cannot be opened (dimmed, the reason
//! under the pointer), and Shared Agent runs work only its owner can stop. Press a card, or
//! focus it and press Enter: the line under the page says which detail the owner was asked to
//! open.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::agent_card::{Agent, AgentCard, AgentCardEvent, AgentStatus, Availability};

/// The sidebars' widths in logical pixels: the reference column and a narrowed one.
const WIDE: f32 = 232.;
const NARROW: f32 = 168.;

fn research(status: AgentStatus) -> Agent {
    let agent = Agent::new("research", "Research Agent")
        .icon(IconName::Bot)
        .status(status)
        .stop(Availability::Available);
    match status {
        AgentStatus::Working => agent.description("Summarizing 3 new calls"),
        _ => agent,
    }
}

fn others() -> [Agent; 5] {
    [
        Agent::new("assistant", "Assistant").icon(IconName::Sparkles),
        Agent::new("importer", "Importer")
            .status(AgentStatus::Failed)
            .description("Couldn't reach the calendar service"),
        Agent::new("review", "Review Bot").status(AgentStatus::Connecting),
        Agent::new("archive", "Archive Agent")
            .status(AgentStatus::Offline)
            .description("Turned off")
            .open(Availability::Unavailable(
                "Turned off in Settings; turn it on to open it".into(),
            )),
        Agent::new("shared", "Shared Agent")
            .status(AgentStatus::Working)
            .description("Indexing the team's meeting notes")
            .stop(Availability::Unavailable(
                "Only Mika, who started it, can stop it".into(),
            )),
    ]
}

struct AgentCardDemo {
    research: Entity<AgentCard>,
    status: AgentStatus,
    cards: Vec<Entity<AgentCard>>,
    last: SharedString,
    _events: Vec<Subscription>,
}

impl AgentCardDemo {
    fn on_event(&mut self, event: &AgentCardEvent, cx: &mut Context<Self>) {
        self.last = match event {
            AgentCardEvent::OpenRequested(key) => {
                let app: &App = cx;
                let name = std::iter::once(&self.research)
                    .chain(&self.cards)
                    .map(|card| card.read(app).agent())
                    .find(|agent| agent.key == *key)
                    .map_or_else(SharedString::default, |agent| agent.name.clone());
                format!("Opened {name}").into()
            }
            AgentCardEvent::StopRequested(key) => {
                if key == "research" && self.status == AgentStatus::Working {
                    self.set_status(AgentStatus::Stopping, cx);
                }
                format!("Stop requested: {key}").into()
            }
        };
        cx.notify();
    }

    fn set_status(&mut self, status: AgentStatus, cx: &mut Context<Self>) {
        self.status = status;
        self.research
            .update(cx, |card, cx| card.set_agent(research(status), cx));
        cx.notify();
    }
}

impl Render for AgentCardDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (sidebar, border, muted) = (theme.sidebar, theme.border, theme.muted_foreground);
        let column = |width: f32, cards: Vec<Entity<AgentCard>>| {
            v_flex()
                .w(px(width))
                .h_full()
                .justify_end()
                .gap_2()
                .p_2()
                .bg(sidebar)
                .border_1()
                .border_color(border)
                .children(cards)
        };
        let mut wide = vec![self.research.clone()];
        wide.extend(self.cards[..2].iter().cloned());
        let narrow = self.cards[2..].to_vec();
        let (stopping, idle) = (
            self.status == AgentStatus::Stopping,
            self.status == AgentStatus::Idle,
        );
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .items_start()
                        .gap_4()
                        .child(column(WIDE, wide))
                        .child(column(NARROW, narrow)),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("settle")
                                .ghost()
                                .xsmall()
                                .label("Settle")
                                .disabled(!stopping)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_status(AgentStatus::Idle, cx);
                                    this.last = "Research Agent stopped".into();
                                })),
                        )
                        .child(
                            Button::new("run-again")
                                .ghost()
                                .xsmall()
                                .label("Run again")
                                .disabled(!idle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_status(AgentStatus::Working, cx);
                                    this.last = "Research Agent working".into();
                                })),
                        ),
                )
                .child(
                    div()
                        .id("agent-card-demo-last")
                        .accessibility_id("agent-card-demo.last")
                        .role(Role::Status)
                        .aria_label(self.last.clone())
                        .h_4()
                        .text_xs()
                        .text_color(muted)
                        .child(self.last.clone()),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let research = cx.new(|_| AgentCard::new(research(AgentStatus::Working)));
        let cards: Vec<_> = others()
            .into_iter()
            .map(|agent| cx.new(|_| AgentCard::new(agent)))
            .collect();
        let _events = std::iter::once(&research)
            .chain(&cards)
            .map(|card| {
                cx.subscribe(card, |this: &mut AgentCardDemo, _, event, cx| {
                    this.on_event(event, cx);
                })
            })
            .collect();
        AgentCardDemo {
            research,
            status: AgentStatus::Working,
            cards,
            last: SharedString::default(),
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "agent-card",
        title: "Agent card",
        subject: Subject::Template("agent-card"),
        size: (520, 360),
        source: include_str!("agent_card.rs"),
        build,
    }
}
