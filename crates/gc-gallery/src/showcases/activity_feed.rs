//! Usage example of the `activity-feed` template: recent activity in a shared Space, in a side
//! column. People and an agent edited notes; one note is out of the reader's reach and one entry
//! has nothing to open. Opening an entry marks it current. The first Show more fails as an
//! offline application's would, and Retry brings the older entries.
//!
//! The demo stands in for the application: it answers the feed's events from fixed entries and
//! never fetches or reads a clock. The fixture is shared by `activity-feed-loading`.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::activity_feed::{
    ActivityFeed, ActivityFeedEvent, ActivityItem, Actor, ActorKind, More, Navigation,
};

pub(super) const HEADING: &str = "Recent activity";
/// What the first Show more says, as an offline application would.
const OFFLINE: &str = "You are offline. Older activity will load when you reconnect.";

pub(super) fn entry(
    id: &'static str,
    actor: &'static str,
    kind: ActorKind,
    summary: &'static str,
    time: &'static str,
    navigation: Navigation,
) -> ActivityItem {
    ActivityItem {
        id: id.into(),
        actor: Actor {
            name: actor.into(),
            kind,
        },
        summary: summary.into(),
        time: time.into(),
        navigation,
    }
}

/// The newest entries, as the feed first shows them.
pub(super) fn recent() -> Vec<ActivityItem> {
    use ActorKind::{Agent, Person};
    vec![
        entry(
            "atlas-edit",
            "Mina Kato",
            Person,
            "edited Project Atlas",
            "2 min ago",
            Navigation::Available,
        ),
        entry(
            "synthesis-tags",
            "Research Agent",
            Agent,
            "tagged 14 quotes in Interview Synthesis",
            "18 min ago",
            Navigation::Available,
        ),
        entry(
            "onboarding-screens",
            "Jonas Weber",
            Person,
            "added three screens to Onboarding Flow",
            "1 h ago",
            Navigation::Available,
        ),
        entry(
            "recovery-keys",
            "Ana Lima",
            Person,
            "changed Recovery Keys",
            "3 h ago",
            Navigation::Unavailable("You do not have access to this note".into()),
        ),
        entry(
            "space-join",
            "Jonas Weber",
            Person,
            "joined Design Team",
            "Yesterday",
            Navigation::None,
        ),
    ]
}

/// What Retry brings: the entries before the first page.
fn older() -> Vec<ActivityItem> {
    use ActorKind::Person;
    vec![
        entry(
            "tokens-contrast",
            "Mina Kato",
            Person,
            "checked contrast in Color Tokens",
            "Dec 12",
            Navigation::Available,
        ),
        entry(
            "sync-notes",
            "Ana Lima",
            Person,
            "wrote up Design Sync · Dec 7",
            "Dec 7",
            Navigation::Available,
        ),
    ]
}

struct ActivityFeedDemo {
    feed: Entity<ActivityFeed>,
    items: Vec<ActivityItem>,
    /// Whether a request for older entries has failed once already.
    failed_once: bool,
    _events: Subscription,
}

impl ActivityFeedDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let items = recent();
        let feed = cx.new(|cx| {
            let mut feed = ActivityFeed::new(cx);
            feed.set_heading(Some(HEADING.into()), cx);
            feed.set_items(items.clone(), cx);
            feed.set_more(More::Available, cx);
            feed
        });
        let _events = cx.subscribe(&feed, |this: &mut Self, feed, event, cx| match event {
            // A real application opens the note, then marks the entry it came from.
            ActivityFeedEvent::Open(id) => {
                let id = id.clone();
                feed.update(cx, |feed, cx| feed.set_current(Some(id), cx));
            }
            // A real application fetches the page and answers with set_items and set_more.
            ActivityFeedEvent::RequestMore => {
                if this.failed_once {
                    this.items.extend(older());
                    let items = this.items.clone();
                    feed.update(cx, |feed, cx| {
                        feed.set_items(items, cx);
                        feed.set_more(More::None, cx);
                    });
                } else {
                    this.failed_once = true;
                    feed.update(cx, |feed, cx| {
                        feed.set_more(More::Failed(OFFLINE.into()), cx)
                    });
                }
            }
        });
        Self {
            feed,
            items,
            failed_once: false,
            _events,
        }
    }
}

impl Render for ActivityFeedDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .id("activity-feed-column")
                .size_full()
                .overflow_y_scrollbar()
                .p_2()
                .rounded(theme.radius_lg)
                .bg(theme.sidebar)
                .child(self.feed.clone()),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(ActivityFeedDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "activity-feed",
        title: "Activity feed",
        subject: Subject::Template("activity-feed"),
        size: (368, 560),
        source: include_str!("activity_feed.rs"),
        build,
    }
}
