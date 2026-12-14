//! Dashboard page: a header with the title, a period selector and an action; a row of stat
//! cards (label, value, change against the previous period, coloured by whether it is good
//! news); a trend chart and a breakdown chart; and a list of recent activity.
//!
//! Everything shown is one [`Dashboard`] of plain data, drawn with Kit parts (a `ButtonGroup`,
//! an `AreaChart`, a `BarChart`, `ListItem` rows). The page computes nothing: choosing a period
//! emits [`DashboardPageEvent::PeriodChanged`] and the application answers with that period's
//! numbers through [`DashboardPage::set_dashboard`]; the charts then draw in again.
//!
//! How current the numbers are is said apart from them, with [`Freshness`]: while the chosen
//! period's numbers load, the earlier ones stay in place, dimmed, beside an "Updating…" status;
//! when loading fails, a message with Retry appears under the header and the earlier numbers stay
//! dimmed, so a failure never reads as an empty period. [`DashboardPage::set_dashboard`] makes
//! the numbers current again.
//!
//! A part with nothing true to show is left out through the data: no periods (no selector), no
//! action, a stat without a change, no trend or breakdown, no activity. A stat may divide its
//! value into [`StatPart`]s, a dot of a [`Tone`] and words each; pressing a card (a click, Enter
//! or Space) emits [`DashboardPageEvent::StatActivated`].
//!
//! The values come first: each card leads with its value in large tabular figures, under a quiet
//! label. At narrow widths nothing is cut off: the header's controls wrap under the title, the
//! cards wrap onto further rows, the activity moves under the charts, and the body scrolls.
//!
//! # Use
//!
//! ```ignore
//! let page = cx.new(|_| DashboardPage::new(dashboard)); // a `Dashboard` of plain data
//! cx.subscribe(&page, |this, page, event: &DashboardPageEvent, cx| match event {
//!     DashboardPageEvent::PeriodChanged(period) => {
//!         page.update(cx, |page, cx| page.set_freshness(Freshness::Loading, cx));
//!         this.load(*period, page, cx); // later: `set_dashboard`, or on failure
//!         // `set_freshness(Freshness::Failed("Couldn't load these numbers.".into()), cx)`
//!     }
//!     DashboardPageEvent::Retry => this.load(this.period, page, cx),
//!     DashboardPageEvent::ActionPressed => this.export(cx),
//!     DashboardPageEvent::ActivityActivated(id) => this.open(id, cx),
//!     DashboardPageEvent::StatActivated(ix) => this.open_stat(*ix, cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a main region):
//! div().size_full().child(page.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; outside the Kit's default set they need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - [`Dashboard`]: the copy, the stats, the two series and the activity. Values arrive
//!   formatted (`"$48.2k"`); only the change and the axis ticks are formatted here
//!   ([`change_label`], [`compact`]).
//! - [`Tone`]: a part's dot takes the tone's colour; its words keep the text colour, except
//!   `Critical` (the danger colour) and `Muted` (the muted text colour).
//! - `render`: which chart draws which series (the Kit also has `LineChart`, `PieChart`).
//! - `ACTIVITY_TITLE`, `COMPARED_TO`, `UPDATING`, `RETRY`, `ACTIVITY_WIDTH`,
//!   `ACTIVITY_MIN_HEIGHT`, `CHART_MIN_HEIGHT`, `CHARTS_MIN_WIDTH`, `CHARTS_GROW`,
//!   `STAT_MIN_WIDTH`, `TITLE_MIN_WIDTH` and `STALE_OPACITY`.
//!
//! # Keys
//!
//! Tab reaches the period buttons, the action, Retry, every stat card and every activity row;
//! Enter or Space presses the focused one. A card or row reached from the keyboard shows the
//! focus ring.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::chart::{AreaChart, BarChart};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, Theme, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, ElementId, EventEmitter, FontFeatures, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, rems, transparent_black,
};

const ACTIVITY_WIDTH: f32 = 340.;
/// The activity panel's least height, also when it has moved under the charts.
const ACTIVITY_MIN_HEIGHT: f32 = 240.;
const CHART_MIN_HEIGHT: f32 = 180.;
/// Narrowest the charts get beside the activity before the activity moves under them.
const CHARTS_MIN_WIDTH: f32 = 360.;
/// How much faster the charts widen than the activity: beside the charts the activity stays
/// close to `ACTIVITY_WIDTH`, and under them it takes the full width.
const CHARTS_GROW: f32 = 64.;
/// Narrowest a stat card gets before the cards wrap onto another row.
const STAT_MIN_WIDTH: f32 = 180.;
/// Narrowest the title gets before the header's controls wrap under it.
const TITLE_MIN_WIDTH: f32 = 200.;
/// Opacity of numbers that are not the chosen period's yet (loading) or any more (failed).
const STALE_OPACITY: f32 = 0.5;
/// After a stat's change: what it is compared with.
const COMPARED_TO: &str = "vs previous period";
const ACTIVITY_TITLE: &str = "Recent activity";
/// The status beside the controls while the chosen period's numbers load.
const UPDATING: &str = "Updating…";
const RETRY: &str = "Retry";
/// Diameter of a part's dot, in rems.
const DOT: f32 = 0.5;

/// Everything the page shows.
#[derive(Clone)]
pub struct Dashboard {
    pub title: SharedString,
    /// A muted line of short facts under the title; `None` for none.
    pub meta: Option<SharedString>,
    /// Labels of the period selector, e.g. "7 days", "30 days", "90 days"; empty for none.
    pub periods: Vec<SharedString>,
    /// Index into `periods`.
    pub period: usize,
    /// Label of the header's action button (an export, a new report); `None` for none.
    pub action: Option<SharedString>,
    pub stats: Vec<Stat>,
    /// Drawn as an area chart: a value over time; `None` for no trend panel.
    pub trend: Option<Series>,
    /// Drawn as a bar chart: a value per category; `None` for no breakdown panel.
    pub breakdown: Option<Series>,
    /// Empty for no activity panel.
    pub activity: Vec<Activity>,
}

/// One stat card.
#[derive(Clone)]
pub struct Stat {
    pub label: SharedString,
    /// Formatted by the application, e.g. "$48.2k".
    pub value: SharedString,
    /// Change against the previous period, in percent: `12.5` is +12.5 %; `None` when there is
    /// nothing to compare with.
    pub change: Option<f64>,
    /// Whether a rise is good news (revenue) or bad (churn, errors).
    pub rising_is_good: bool,
    /// What the value divides into, drawn under it; empty for nothing.
    pub parts: Vec<StatPart>,
}

/// One part of a stat's value, e.g. "3 warning": a dot of the tone's colour, then the words.
#[derive(Clone)]
pub struct StatPart {
    pub label: SharedString,
    pub tone: Tone,
}

/// A part's condition: the colour of its dot, and of its words for [`Tone::Critical`] and
/// [`Tone::Muted`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// The text colour.
    #[default]
    Neutral,
    Positive,
    Warning,
    Critical,
    /// The muted text colour.
    Muted,
}

/// A titled series of labelled values.
#[derive(Clone)]
pub struct Series {
    pub title: SharedString,
    /// A short line beside the title, e.g. the total.
    pub summary: SharedString,
    pub points: Vec<Point>,
}

#[derive(Clone)]
pub struct Point {
    pub label: SharedString,
    pub value: f64,
}

/// One row of recent activity; a click emits [`DashboardPageEvent::ActivityActivated`].
#[derive(Clone)]
pub struct Activity {
    pub id: SharedString,
    pub icon: IconName,
    pub title: SharedString,
    pub detail: SharedString,
    /// Formatted by the application, e.g. "2 h ago".
    pub time: SharedString,
}

/// Whether the numbers shown are the chosen period's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Freshness {
    /// They are.
    #[default]
    Current,
    /// The chosen period's numbers are on their way; the earlier ones stay, dimmed.
    Loading,
    /// The chosen period's numbers could not be loaded; the message says so in the person's
    /// words, beside Retry, and the earlier numbers stay, dimmed.
    Failed(SharedString),
}

pub enum DashboardPageEvent {
    /// The period at this index of `periods` was chosen; send its numbers with `set_dashboard`.
    PeriodChanged(usize),
    ActionPressed,
    ActivityActivated(SharedString),
    /// The card of the stat at this index of `stats` was pressed.
    StatActivated(usize),
    /// Retry was pressed after [`Freshness::Failed`]: load the chosen period's numbers again.
    Retry,
}

/// Whether `change` (percent) is good news: `None` when it rounds to 0.0 %.
pub fn good_news(change: f64, rising_is_good: bool) -> Option<bool> {
    ((change * 10.).round() != 0.).then_some((change > 0.) == rising_is_good)
}

/// `change` (percent) as a card shows it: a sign and one decimal, `"+12.5%"`, `"−3.0%"`,
/// `"0.0%"`. The minus is the typographic one.
pub fn change_label(change: f64) -> SharedString {
    let rounded = (change * 10.).round() / 10.;
    if rounded == 0. {
        "0.0%".into()
    } else if rounded > 0. {
        format!("+{rounded:.1}%").into()
    } else {
        format!("−{:.1}%", -rounded).into()
    }
}

/// An axis tick in at most four characters: `950`, `1.2k`, `48k`, `3.1M`.
pub fn compact(value: f64) -> SharedString {
    let (scaled, suffix) = match value.abs() {
        m if m >= 1e6 => (value / 1e6, "M"),
        m if m >= 1e3 => (value / 1e3, "k"),
        _ => (value, ""),
    };
    if suffix.is_empty() || scaled.abs() >= 10. {
        format!("{scaled:.0}{suffix}").into()
    } else {
        format!("{scaled:.1}{suffix}").into()
    }
}

/// What a stat card is announced as: its label, value and change, e.g.
/// `"Revenue: $48.2k, +12.4% vs previous period"`.
fn stat_summary(stat: &Stat) -> SharedString {
    match stat.change {
        Some(change) => format!(
            "{}: {}, {} {COMPARED_TO}",
            stat.label,
            stat.value,
            change_label(change)
        ),
        None => format!("{}: {}", stat.label, stat.value),
    }
    .into()
}

/// The activity panel's summary: `"1 event"`, `"7 events"`.
fn events_label(count: usize) -> SharedString {
    match count {
        1 => "1 event".into(),
        count => format!("{count} events").into(),
    }
}

/// Digits of equal width, so values line up across cards and do not shift as they update.
fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

pub struct DashboardPage {
    dashboard: Dashboard,
    freshness: Freshness,
}

impl EventEmitter<DashboardPageEvent> for DashboardPage {}

impl DashboardPage {
    pub fn new(dashboard: Dashboard) -> Self {
        Self {
            dashboard,
            freshness: Freshness::Current,
        }
    }

    /// Show `dashboard`; its numbers are current from now on.
    pub fn set_dashboard(&mut self, dashboard: Dashboard, cx: &mut Context<Self>) {
        self.dashboard = dashboard;
        self.freshness = Freshness::Current;
        cx.notify();
    }

    /// Say whether the numbers shown are the chosen period's, without replacing them.
    pub fn set_freshness(&mut self, freshness: Freshness, cx: &mut Context<Self>) {
        self.freshness = freshness;
        cx.notify();
    }
}

/// A bordered panel: a title with a muted summary above `body`.
fn panel(title: SharedString, summary: SharedString, theme: &Theme) -> Div {
    v_flex()
        .gap_3()
        .p_4()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .font_features(tabular())
                        .child(summary),
                ),
        )
}

/// The colour of a tone: a dot's, and for `Critical` and `Muted` the words'.
fn tone_color(tone: Tone, theme: &Theme) -> Hsla {
    match tone {
        Tone::Neutral => theme.foreground,
        Tone::Positive => theme.success,
        Tone::Warning => theme.warning,
        Tone::Critical => theme.danger,
        Tone::Muted => theme.muted_foreground,
    }
}

/// A part of a stat: the dot, then the words.
fn stat_part(part: &StatPart, theme: &Theme) -> Div {
    let words = match part.tone {
        Tone::Critical | Tone::Muted => tone_color(part.tone, theme),
        Tone::Neutral | Tone::Positive | Tone::Warning => theme.foreground,
    };
    h_flex()
        .gap_1p5()
        .min_w_0()
        .child(
            div()
                .size(rems(DOT))
                .flex_shrink_0()
                .rounded_full()
                .bg(tone_color(part.tone, theme)),
        )
        .child(div().truncate().text_color(words).child(part.label.clone()))
}

/// A stat card: the label, the value, the change with an arrow in the colour of its tone, and
/// the parts. A click, or Enter or Space while it has the focus, emits `StatActivated`.
fn stat_card(ix: usize, stat: &Stat, cx: &Context<DashboardPage>) -> Stateful<Div> {
    let theme = cx.theme();
    let (hover, ring) = (theme.list_hover, theme.ring);
    v_flex()
        .id(("dashboard-stat", ix))
        .role(Role::Button)
        .aria_label(stat_summary(stat))
        .tab_index(0)
        // Cards share a row while each keeps `STAT_MIN_WIDTH`, then wrap onto the next.
        .flex_basis(px(STAT_MIN_WIDTH))
        .flex_grow(1.)
        .min_w_0()
        .gap_1()
        .p_4()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |card| card.bg(hover))
        .focus_visible(move |card| card.border_color(ring))
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(DashboardPageEvent::StatActivated(ix))))
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(stat.label.clone()),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular())
                .child(stat.value.clone()),
        )
        .when_some(stat.change, |card, change| {
            let color = match good_news(change, stat.rising_is_good) {
                Some(true) => theme.success,
                Some(false) => theme.danger,
                None => theme.muted_foreground,
            };
            let icon = match change_label(change).as_ref() {
                "0.0%" => IconName::Minus,
                _ if change > 0. => IconName::TrendingUp,
                _ => IconName::TrendingDown,
            };
            // The comparison wraps under the change rather than being cut off.
            card.child(
                h_flex()
                    .flex_wrap()
                    .gap_x_1()
                    .text_xs()
                    .child(
                        h_flex()
                            .gap_1()
                            .text_color(color)
                            .font_features(tabular())
                            .child(Icon::new(icon).xsmall())
                            .child(change_label(change)),
                    )
                    .child(div().text_color(theme.muted_foreground).child(COMPARED_TO)),
            )
        })
        .when(!stat.parts.is_empty(), |card| {
            card.child(
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .text_xs()
                    .children(stat.parts.iter().map(|part| stat_part(part, theme))),
            )
        })
}

/// An activity row: the icon in a round tile, the title over the detail, the time. Tab reaches
/// it; a click, Enter or Space emits `ActivityActivated`.
fn activity_row(item: &Activity, cx: &Context<DashboardPage>) -> AnyElement {
    let theme = cx.theme();
    let ring = theme.ring;
    let id = item.id.clone();
    ListItem::new(ElementId::from(SharedString::from(format!(
        "activity-{id}"
    ))))
    .accessibility_label(format!("{}, {}, {}", item.title, item.detail, item.time))
    .role(Role::Button)
    .tab_index(0)
    .rounded(theme.radius)
    .py_2()
    // A clear border keeps the row in place when the focus ring paints it.
    .border_1()
    .border_color(transparent_black())
    .focus_visible(move |row| row.border_color(ring))
    .child(
        h_flex()
            .gap_3()
            .items_start()
            .child(
                h_flex()
                    .size_8()
                    .flex_shrink_0()
                    .justify_center()
                    .rounded_full()
                    .bg(theme.muted)
                    .child(Icon::new(item.icon).small()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(item.title.clone()))
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(item.detail.clone()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .font_features(tabular())
                    .child(item.time.clone()),
            ),
    )
    .on_click(
        cx.listener(move |_, _, _, cx| cx.emit(DashboardPageEvent::ActivityActivated(id.clone()))),
    )
    .into_any_element()
}

/// The trend and the breakdown panels, each when its series is given.
fn chart_panels(dashboard: &Dashboard, theme: &Theme) -> (Option<Div>, Option<Div>) {
    let (trend_color, bar_color) = (theme.chart_1, theme.chart_2);
    let period = dashboard.period;
    let chart_panel = |series: &Series, chart: AnyElement| {
        panel(series.title.clone(), series.summary.clone(), theme)
            .flex_1()
            .min_h(px(CHART_MIN_HEIGHT))
            .child(div().flex_1().min_h_0().child(chart))
    };
    let trend = dashboard.trend.as_ref().map(|trend| {
        let trend_chart = AreaChart::new(trend.points.clone())
            .id("dashboard-trend")
            .appear_key(period)
            .x(|point: &Point| point.label.clone())
            .y(|point: &Point| point.value)
            .name(trend.title.clone())
            .stroke(trend_color)
            .fill(trend_color.opacity(0.15))
            .natural()
            .y_axis(true)
            .y_tick_format(compact);
        chart_panel(trend, trend_chart.into_any_element())
    });
    let breakdown = dashboard.breakdown.as_ref().map(|breakdown| {
        let breakdown_chart = BarChart::new(breakdown.points.clone())
            .id("dashboard-breakdown")
            .appear_key(period)
            .band(|point: &Point| point.label.clone())
            .value(|point: &Point| point.value)
            .name(breakdown.title.clone())
            .fill(move |_, _, _, _| bar_color)
            .corner_radii(theme.radius)
            .value_axis(true)
            .value_tick_format(compact);
        chart_panel(breakdown, breakdown_chart.into_any_element())
    });
    (trend, breakdown)
}

/// The failure under the header: what went wrong, in the danger colour with a warning icon, and
/// Retry. It wraps Retry under the message rather than cutting the message off.
fn failure_banner(message: &SharedString, cx: &Context<DashboardPage>) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .id("dashboard-failure")
        .role(Role::Alert)
        .aria_label(message.clone())
        .flex_shrink_0()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .gap_y_2()
        .px_3()
        .py_2()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.danger.opacity(0.4))
        .bg(theme.danger.opacity(0.08))
        .child(
            h_flex()
                .flex_basis(px(TITLE_MIN_WIDTH))
                .flex_grow(1.)
                .min_w_0()
                .items_start()
                .gap_2()
                .text_sm()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .small()
                        .mt_0p5()
                        .text_color(theme.danger),
                )
                .child(div().flex_1().min_w_0().child(message.clone())),
        )
        .child(
            Button::new("dashboard-retry")
                .outline()
                .small()
                .icon(Icon::new(IconName::RefreshCw).small())
                .label(RETRY)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DashboardPageEvent::Retry))),
        )
}

impl Render for DashboardPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dashboard = &self.dashboard;
        let theme = cx.theme();
        let period = dashboard.period;

        let periods = ButtonGroup::new("dashboard-periods").small().children(
            dashboard.periods.iter().enumerate().map(|(ix, label)| {
                Button::new(("dashboard-period", ix))
                    .label(label.clone())
                    .map(|button| {
                        if ix == period {
                            button.primary()
                        } else {
                            button.outline()
                        }
                    })
                    .selected(ix == period)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.dashboard.period != ix {
                            this.dashboard.period = ix;
                            cx.emit(DashboardPageEvent::PeriodChanged(ix));
                            cx.notify();
                        }
                    }))
            }),
        );
        let updating = (self.freshness == Freshness::Loading).then(|| {
            h_flex()
                .id("dashboard-updating")
                .role(Role::Status)
                .aria_label(UPDATING)
                .gap_1p5()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall())
                .child(UPDATING)
        });
        let controls = h_flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .children(updating)
            .when(!dashboard.periods.is_empty(), |controls| {
                controls.child(periods)
            })
            .when_some(dashboard.action.clone(), |controls, action| {
                controls.child(
                    Button::new("dashboard-action")
                        .outline()
                        .small()
                        .icon(Icon::new(IconName::Download).small())
                        .label(action)
                        .on_click(
                            cx.listener(|_, _, _, cx| cx.emit(DashboardPageEvent::ActionPressed)),
                        ),
                )
            });
        // The controls stay on the title's line while the title keeps `TITLE_MIN_WIDTH`, and
        // wrap under it after that.
        let header = h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_4()
            .gap_y_2()
            .child(
                v_flex()
                    .flex_basis(px(TITLE_MIN_WIDTH))
                    .flex_grow(1.)
                    .min_w_0()
                    .child(
                        div()
                            .id("dashboard-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(dashboard.title.clone())
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(dashboard.title.clone()),
                    )
                    .when_some(dashboard.meta.clone(), |title, meta| {
                        title.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(meta),
                        )
                    }),
            )
            .child(controls);
        let failure = match &self.freshness {
            Freshness::Failed(message) => Some(failure_banner(message, cx)),
            Freshness::Current | Freshness::Loading => None,
        };

        let stats: Vec<Stateful<Div>> = dashboard
            .stats
            .iter()
            .enumerate()
            .map(|(ix, stat)| stat_card(ix, stat, cx))
            .collect();

        let (trend, breakdown) = chart_panels(dashboard, theme);
        let charts = (trend.is_some() || breakdown.is_some()).then(|| {
            v_flex()
                .flex_basis(px(CHARTS_MIN_WIDTH))
                .flex_grow(CHARTS_GROW)
                .min_w_0()
                .gap_4()
                .children(trend)
                .children(breakdown)
        });

        let rows: Vec<AnyElement> = dashboard
            .activity
            .iter()
            .map(|item| activity_row(item, cx))
            .collect();

        let activity = (!rows.is_empty()).then(|| {
            panel(
                ACTIVITY_TITLE.into(),
                events_label(dashboard.activity.len()),
                theme,
            )
            .flex_basis(px(ACTIVITY_WIDTH))
            .flex_grow(1.)
            .min_w_0()
            .min_h(px(ACTIVITY_MIN_HEIGHT))
            .px_2()
            .child(
                div()
                    .id("dashboard-activity")
                    .flex_1()
                    .min_h_0()
                    .child(v_flex().gap_0p5().children(rows))
                    .overflow_y_scrollbar(),
            )
        });

        let stale = self.freshness != Freshness::Current;
        // The body fills the page while it fits and scrolls once the parts' least sizes do not.
        let body = v_flex()
            .id("dashboard-body")
            .flex_1()
            .min_h_0()
            .gap_4()
            .when(stale, |body| body.opacity(STALE_OPACITY))
            .when(!stats.is_empty(), |body| {
                body.child(h_flex().flex_wrap().items_stretch().gap_4().children(stats))
            })
            .child(
                h_flex()
                    .flex_1()
                    .flex_wrap()
                    .items_stretch()
                    .gap_4()
                    .children(charts)
                    .children(activity),
            )
            .overflow_y_scrollbar();

        v_flex()
            .size_full()
            .gap_4()
            .bg(theme.background)
            .child(header)
            .children(failure)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::{Stat, change_label, compact, events_label, good_news, stat_summary};

    #[test]
    fn changes_carry_a_sign_and_one_decimal() {
        assert_eq!(change_label(12.46).as_ref(), "+12.5%");
        assert_eq!(change_label(-3.0).as_ref(), "−3.0%");
        assert_eq!(change_label(0.04).as_ref(), "0.0%");
        assert_eq!(change_label(-0.04).as_ref(), "0.0%");
    }

    #[test]
    fn good_news_follows_whether_rising_is_good() {
        assert_eq!(good_news(5., true), Some(true));
        assert_eq!(good_news(-5., true), Some(false));
        assert_eq!(good_news(5., false), Some(false));
        assert_eq!(good_news(-5., false), Some(true));
        assert_eq!(good_news(0.04, true), None);
    }

    #[test]
    fn ticks_are_compact() {
        assert_eq!(compact(0.).as_ref(), "0");
        assert_eq!(compact(950.).as_ref(), "950");
        assert_eq!(compact(1_234.).as_ref(), "1.2k");
        assert_eq!(compact(48_000.).as_ref(), "48k");
        assert_eq!(compact(3_100_000.).as_ref(), "3.1M");
        assert_eq!(compact(-2_500.).as_ref(), "-2.5k");
    }

    #[test]
    fn a_card_is_announced_with_its_value_and_change() {
        let mut stat = Stat {
            label: "Revenue".into(),
            value: "$48.2k".into(),
            change: Some(12.44),
            rising_is_good: true,
            parts: Vec::new(),
        };
        assert_eq!(
            stat_summary(&stat).as_ref(),
            "Revenue: $48.2k, +12.4% vs previous period"
        );
        stat.change = None;
        assert_eq!(stat_summary(&stat).as_ref(), "Revenue: $48.2k");
    }

    #[test]
    fn the_event_count_agrees_in_number() {
        assert_eq!(events_label(1).as_ref(), "1 event");
        assert_eq!(events_label(7).as_ref(), "7 events");
        assert_eq!(events_label(0).as_ref(), "0 events");
    }
}
