//! Usage example of the `dashboard-page` template: a shop's dashboard over the last 30 days.
//! Choosing another period marks the numbers as loading and answers after `ANSWER_AFTER`
//! (simulated time off screen) with that period's numbers, which this example derives from one
//! fixture by scaling; a real application queries them. The first request for 90 days fails, so
//! the failure and Retry can be seen; Retry asks again and succeeds. Export, the cards and the
//! activity rows are reported in the corner.

use std::time::Duration;

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::dashboard_page::{
    Activity, Dashboard, DashboardPage, DashboardPageEvent, Freshness, Point, Series, Stat,
};

/// How long the simulated query takes.
const ANSWER_AFTER: Duration = Duration::from_millis(600);
/// The period whose first request fails, and what the page says then.
const FAILING_PERIOD: usize = 2;
const FAILURE: &str = "Couldn't load the 90-day numbers: the report server didn't answer.";

const PERIODS: [&str; 3] = ["7 days", "30 days", "90 days"];
/// Revenue per period, in dollars, and how the other numbers scale with it.
const SCALE: [f64; 3] = [0.24, 1., 2.9];
const REVENUE: [f64; 12] = [2.1, 2.6, 2.4, 3.1, 3.6, 3.3, 4.2, 4.0, 4.7, 5.1, 4.8, 5.6];
const CHANNELS: [(&str, f64); 5] = [
    ("Search", 412.),
    ("Direct", 288.),
    ("Social", 196.),
    ("Email", 141.),
    ("Referral", 87.),
];

fn dashboard(period: usize) -> Dashboard {
    let scale = SCALE[period];
    let point = |label: String, value: f64| Point {
        label: label.into(),
        value,
    };
    let activity = |id: &str, icon, title: &str, detail: &str, time: &str| Activity {
        id: id.to_owned().into(),
        icon,
        title: title.to_owned().into(),
        detail: detail.to_owned().into(),
        time: time.to_owned().into(),
    };
    Dashboard {
        title: "Overview".into(),
        meta: Some("Field Notes shop · all channels".into()),
        periods: PERIODS.iter().map(|&p| p.into()).collect(),
        period,
        action: Some("Export".into()),
        stats: vec![
            Stat {
                label: "Revenue".into(),
                value: format!("${:.1}k", 48.2 * scale).into(),
                change: Some(12.4),
                rising_is_good: true,
                parts: Vec::new(),
            },
            Stat {
                label: "Orders".into(),
                value: format!("{:.0}", 1_124. * scale).into(),
                change: Some(6.1),
                rising_is_good: true,
                parts: Vec::new(),
            },
            Stat {
                label: "Refunds".into(),
                value: format!("{:.0}", 38. * scale).into(),
                change: Some(9.8),
                rising_is_good: false,
                parts: Vec::new(),
            },
            Stat {
                label: "Conversion".into(),
                value: "3.2%".into(),
                change: Some(-0.02),
                rising_is_good: true,
                parts: Vec::new(),
            },
        ],
        trend: Some(Series {
            title: "Revenue".into(),
            summary: format!("${:.1}k total", 48.2 * scale).into(),
            points: REVENUE
                .iter()
                .enumerate()
                .map(|(ix, k)| point(format!("W{}", ix + 1), k * 1_000. * scale))
                .collect(),
        }),
        breakdown: Some(Series {
            title: "Orders by channel".into(),
            summary: format!("{:.0} orders", 1_124. * scale).into(),
            points: CHANNELS
                .iter()
                // Orders are counts: scaled, they stay whole.
                .map(|&(label, orders)| point(label.to_owned(), (orders * scale).round()))
                .collect(),
        }),
        activity: vec![
            activity(
                "o-1042",
                IconName::ShoppingCart,
                "Order #1042",
                "Grace Hopper · $184.00",
                "4 min",
            ),
            activity(
                "r-311",
                IconName::RefreshCw,
                "Refund issued",
                "Order #1031 · $42.50",
                "28 min",
            ),
            activity(
                "c-88",
                IconName::UserPlus,
                "New customer",
                "Alan Turing signed up",
                "1 h",
            ),
            activity(
                "o-1041",
                IconName::ShoppingCart,
                "Order #1041",
                "Ada Lovelace · $96.00",
                "2 h",
            ),
            activity(
                "p-7",
                IconName::Star,
                "Review received",
                "5 stars on Field Notebook",
                "3 h",
            ),
            activity(
                "o-1040",
                IconName::ShoppingCart,
                "Order #1040",
                "Edsger Dijkstra · $58.20",
                "5 h",
            ),
            activity(
                "s-2",
                IconName::CreditCard,
                "Payout sent",
                "$3,420.00 to your bank",
                "1 d",
            ),
        ],
    }
}

struct DashboardDemo {
    page: Entity<DashboardPage>,
    last: Option<SharedString>,
    /// The period last asked for, and that request's number: an answer to an older request,
    /// overtaken by a quicker choice, is dropped.
    period: usize,
    request: u64,
    /// Whether the failing period has failed once; Retry then succeeds.
    failed: bool,
    _events: Subscription,
}

impl DashboardDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let page = cx.new(|_| DashboardPage::new(dashboard(1)));
        let _events = cx.subscribe(&page, |this, _, event: &DashboardPageEvent, cx| {
            match event {
                DashboardPageEvent::PeriodChanged(period) => {
                    this.load(*period, cx);
                    this.last = None;
                }
                DashboardPageEvent::Retry => {
                    this.load(this.period, cx);
                    this.last = None;
                }
                DashboardPageEvent::ActionPressed => this.last = Some("Export pressed".into()),
                DashboardPageEvent::ActivityActivated(id) => {
                    let activity = dashboard(0).activity;
                    let title = activity
                        .iter()
                        .find(|item| &item.id == id)
                        .map_or_else(|| id.clone(), |item| item.title.clone());
                    this.last = Some(format!("Opened {title}").into())
                }
                DashboardPageEvent::StatActivated(index) => {
                    let label = dashboard(0)
                        .stats
                        .get(*index)
                        .map(|stat| stat.label.clone())
                        .unwrap_or_default();
                    this.last = Some(format!("Opened {label}").into())
                }
            }
            cx.notify();
        });
        Self {
            page,
            last: None,
            period: 1,
            request: 0,
            failed: false,
            _events,
        }
    }

    /// Ask for `period`'s numbers: the page shows the earlier ones as loading until the answer.
    fn load(&mut self, period: usize, cx: &mut Context<Self>) {
        self.period = period;
        self.request += 1;
        let request = self.request;
        let fail = period == FAILING_PERIOD && !self.failed;
        self.failed |= fail;
        self.page
            .update(cx, |page, cx| page.set_freshness(Freshness::Loading, cx));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ANSWER_AFTER).await;
            this.update(cx, |this, cx| {
                if this.request != request {
                    return;
                }
                this.page.update(cx, |page, cx| {
                    if fail {
                        page.set_freshness(Freshness::Failed(FAILURE.into()), cx);
                    } else {
                        page.set_dashboard(dashboard(period), cx);
                    }
                });
            })
            .ok();
        })
        .detach();
    }
}

impl Render for DashboardDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx)
            .child(self.page.clone())
            .children(self.last.clone().map(|last| {
                div()
                    .absolute()
                    .bottom_1()
                    .right_6()
                    .text_xs()
                    .text_color(muted)
                    .child(last)
            }))
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(DashboardDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "dashboard-page",
        title: "Dashboard page",
        subject: Subject::Template("dashboard-page"),
        size: (1100, 760),
        source: include_str!("dashboard_page.rs"),
        build,
    }
}
