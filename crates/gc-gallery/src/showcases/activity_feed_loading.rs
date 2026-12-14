//! The `activity-feed` template in a narrow column while older entries load: the entry the
//! reader opened is current, a long Japanese summary wraps without being cut, and the feed
//! names itself "Activity" because it has no heading. Opening another entry moves the mark.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::activity_feed::{ActivityFeed, ActivityFeedEvent, ActorKind, More, Navigation};

use super::activity_feed::{entry, recent};

/// A related-information column's width in the document workspace.
const COLUMN_WIDTH: f32 = 272.;

struct ActivityFeedLoadingDemo {
    feed: Entity<ActivityFeed>,
    _events: Subscription,
}

impl ActivityFeedLoadingDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut items = vec![entry(
            "kickoff-minutes",
            "加藤 美奈",
            ActorKind::Person,
            "「オンボーディング改善キックオフ議事録」に、招待シートのコントラスト確認と録画共有の担当者を追記しました",
            "5分前",
            Navigation::Available,
        )];
        items.extend(recent());
        let feed = cx.new(|cx| {
            let mut feed = ActivityFeed::new(cx);
            feed.set_items(items, cx);
            feed.set_current(Some("atlas-edit".into()), cx);
            feed.set_more(More::Loading, cx);
            feed
        });
        let _events = cx.subscribe(&feed, |_, feed, event, cx| {
            // A real application opens the note, then marks the entry it came from. Older
            // entries are already being loaded, so nothing else is asked.
            if let ActivityFeedEvent::Open(id) = event {
                let id = id.clone();
                feed.update(cx, |feed, cx| feed.set_current(Some(id), cx));
            }
        });
        Self { feed, _events }
    }
}

impl Render for ActivityFeedLoadingDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .id("activity-feed-column")
                .w(px(COLUMN_WIDTH))
                .h_full()
                .overflow_y_scrollbar()
                .p_2()
                .rounded(theme.radius_lg)
                .bg(theme.group_box)
                .child(self.feed.clone()),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(ActivityFeedLoadingDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "activity-feed-loading",
        title: "Activity feed, loading older entries",
        subject: Subject::Template("activity-feed"),
        size: (320, 600),
        source: include_str!("activity_feed_loading.rs"),
        build,
    }
}
