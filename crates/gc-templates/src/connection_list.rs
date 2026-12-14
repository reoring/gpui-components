//! Connection list: the home page of a client application — every configured connection (a
//! server, a database, a device) as a row with its identity (name, profile, address), its state
//! as a quiet indicator, the one action its state allows and, for a failed connection, the error
//! line; under a header that says where the connections come from, how many there are, and
//! offers Reload.
//!
//! [`ConnectionList`] is plain data in, events out: the owner gives [`Connection`]s with ids it
//! chooses and hears [`ConnectionListEvent::OpenRequested`] when the person presses Connect,
//! Open or Retry on a row, and [`ConnectionListEvent::ReloadRequested`] for the list itself. The
//! owner connects, opens or retries, and reports the new states with
//! [`ConnectionList::set_connections`]. An empty list shows the Kit's `Empty` parts with the
//! owner's hint where connections come from.
//!
//! # Use
//!
//! ```ignore
//! let home = cx.new(|cx| {
//!     let mut home = ConnectionList::new(connections, "Add a server in Settings.".into());
//!     home.set_source("From ~/.config/app/servers.toml".into(), cx);
//!     home
//! });
//! cx.subscribe(&home, |this, _, event: &ConnectionListEvent, cx| match event {
//!     ConnectionListEvent::OpenRequested { id } => this.open_connection(id, cx),
//!     ConnectionListEvent::ReloadRequested => this.reload_configuration(cx),
//! })
//! .detach();
//! // Inside a parent with a definite size, e.g. the `app-shell` template's main region.
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; the empty state's `Unplug` is outside the
//! Kit's default set and needs `gpui_kit::assets::AllAssets` or an `AssetSource` that adds it.
//!
//! # Adapt
//!
//! - `TITLE`, `NAME_COLUMN`, `EMPTY_TITLE`: the words for what is listed (servers, databases,
//!   clusters). [`state_label`] and [`state_action`]: the words of each state and its action.
//!   Connect, Open and Retry all ask the owner to open the connection; a connecting one has no
//!   action. Only a connected one's action is a primary button.
//! - The indicator: a filled dot in the theme's success colour for a connected row, a cross in
//!   its danger colour for a failed one (a shape, so the state does not rest on colour alone), a
//!   hollow dot for a disconnected one, the Kit's spinner while connecting. Everything else stays
//!   in the text colours; what a connected end reported (its version) follows the state's word
//!   as secondary text.
//! - [`summary_label`]: the header's count, with how many are connected or failed. It is computed
//!   when the connections are set, not per frame. Counts and versions use tabular figures.
//! - Rows are a `uniform_list` of one height, `ROW_HEIGHT`, under a column header; a failure
//!   reason longer than the state column is cut, shown whole in a tooltip, and copied with the
//!   button beside it. An empty address takes no line. The list is at most `CONTENT_WIDTH` wide
//!   and as tall as its rows, so one connection reads as a list and a hundred scroll.
//!   `STATE_WIDTH`, `ACTION_WIDTH`, `FAILED_MARK`.
//!
//! # Keys
//!
//! The actions, the copy buttons and Reload are Kit buttons: Tab moves through them, Enter or
//! Space presses them.

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, EventEmitter, FontFeatures, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window, div, px,
    uniform_list,
};

const ROW_HEIGHT: f32 = 52.;
const HEADER_HEIGHT: f32 = 32.;
const STATE_WIDTH: f32 = 260.;
const ACTION_WIDTH: f32 = 96.;
const INDICATOR_WIDTH: f32 = 16.;
const DOT: f32 = 8.;
/// The failed state's cross: a little larger than the dot, so its shape reads.
const FAILED_MARK: f32 = 12.;
/// The empty state's icon frame and icon.
const MEDIA_SIZE: f32 = 40.;
const MEDIA_ICON: f32 = 20.;
const CONTENT_WIDTH: f32 = 1040.;
/// The list frame's `border_1`, counted in its height.
const BORDER: f32 = 1.;
const TITLE: &str = "Connections";
const RELOAD: &str = "Reload";
const EMPTY_TITLE: &str = "No connections configured";
const NAME_COLUMN: &str = "Name";
const STATE_COLUMN: &str = "State";
const COPY_REASON: &str = "Copy the error";

/// One configured connection. `id` is unique in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub id: SharedString,
    pub name: SharedString,
    /// The configuration entry the connection comes from (a profile, a context); shown beside
    /// the name when it is not empty and differs from it.
    pub profile: SharedString,
    /// Where it connects to, e.g. a URL; shown under the name in the monospace font.
    pub address: SharedString,
    pub state: ConnectionState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    /// Connected; `detail` is what the other end reported, e.g. its version, or empty.
    Connected {
        detail: SharedString,
    },
    /// The last attempt failed; `reason` as the client reported it.
    Failed {
        reason: SharedString,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionListEvent {
    /// Connect, Open or Retry was pressed on the connection `id`.
    OpenRequested { id: SharedString },
    /// Read the configuration again.
    ReloadRequested,
}

/// The text of a state.
pub fn state_label(state: &ConnectionState) -> SharedString {
    match state {
        ConnectionState::Connected { detail } if !detail.is_empty() => {
            format!("{} · {detail}", state_word(state)).into()
        }
        _ => state_word(state).into(),
    }
}

/// The label of a state's action; a connecting connection has none.
pub fn state_action(state: &ConnectionState) -> Option<&'static str> {
    match state {
        ConnectionState::Disconnected => Some("Connect"),
        ConnectionState::Connecting => None,
        ConnectionState::Connected { .. } => Some("Open"),
        ConnectionState::Failed { .. } => Some("Retry"),
    }
}

/// The count of configured connections, e.g. `4 configured`.
pub fn count_label(count: usize) -> SharedString {
    format!("{count} configured").into()
}

/// The header's summary: the count, then how many are connected and how many failed, leaving
/// out a part that is zero, e.g. `4 configured · 1 connected · 1 failed`.
pub fn summary_label(connections: &[Connection]) -> SharedString {
    let count = |wanted: fn(&ConnectionState) -> bool| {
        connections
            .iter()
            .filter(|connection| wanted(&connection.state))
            .count()
    };
    let connected = count(|state| matches!(state, ConnectionState::Connected { .. }));
    let failed = count(|state| matches!(state, ConnectionState::Failed { .. }));
    let mut label = count_label(connections.len()).to_string();
    if connected > 0 {
        label.push_str(&format!(" · {connected} connected"));
    }
    if failed > 0 {
        label.push_str(&format!(" · {failed} failed"));
    }
    label.into()
}

/// The profile shown beside a connection's name: none when it is empty or the name itself.
pub fn shown_profile(connection: &Connection) -> Option<SharedString> {
    (!connection.profile.is_empty() && connection.profile != connection.name)
        .then(|| connection.profile.clone())
}

pub struct ConnectionList {
    connections: Vec<Connection>,
    /// [`summary_label`] of `connections`.
    summary: SharedString,
    empty_hint: SharedString,
    source: SharedString,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<ConnectionListEvent> for ConnectionList {}

impl ConnectionList {
    /// `empty_hint` is shown when there is no connection: where connections come from and how to
    /// add one.
    pub fn new(connections: Vec<Connection>, empty_hint: SharedString) -> Self {
        Self {
            summary: summary_label(&connections),
            connections,
            empty_hint,
            source: SharedString::default(),
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn set_connections(&mut self, connections: Vec<Connection>, cx: &mut Context<Self>) {
        self.summary = summary_label(&connections);
        self.connections = connections;
        cx.notify();
    }

    /// The header's line under the title: where the connections come from (e.g. the files
    /// read). Empty shows none.
    pub fn set_source(&mut self, source: SharedString, cx: &mut Context<Self>) {
        self.source = source;
        cx.notify();
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        range
            .filter_map(|ix| self.connections.get(ix).map(|connection| (ix, connection)))
            .map(|(ix, connection)| self.render_row(ix, connection, cx))
            .collect()
    }

    fn render_row(&self, ix: usize, connection: &Connection, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (border, hover) = (theme.border, theme.list_hover);
        let inner = inner_radius(theme.radius_lg);
        let last = ix + 1 == self.connections.len();
        let action = state_action(&connection.state).map(|label| {
            let id = connection.id.clone();
            Button::new(("connection-action", ix))
                .small()
                .label(label)
                .accessibility_label(SharedString::from(format!("{label} {}", connection.name)))
                .map(|button| match connection.state {
                    ConnectionState::Connected { .. } => button.primary(),
                    _ => button.outline(),
                })
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(ConnectionListEvent::OpenRequested { id: id.clone() });
                }))
        });
        h_flex()
            .id(("connection-row", ix))
            .role(Role::ListItem)
            .accessibility_id(SharedString::from(format!("connections.{}", connection.id)))
            .aria_label(SharedString::from(format!(
                "{}, {}",
                connection.name,
                state_label(&connection.state)
            )))
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .px_4()
            .gap_3()
            .hover(move |row| row.bg(hover))
            // The frame clips to a rectangle, not to its rounded corners: the last row rounds its
            // own hover fill to fit inside the frame's border.
            .when(!last, |row| row.border_b_1().border_color(border))
            .when(last, |row| row.rounded_b(inner))
            .child(indicator(&connection.state, cx))
            .child(identity(connection, cx))
            .child(state_cell(ix, &connection.state, cx))
            .child(
                h_flex()
                    .w(px(ACTION_WIDTH))
                    .flex_shrink_0()
                    .justify_end()
                    .children(action),
            )
            .into_any_element()
    }

    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let source = (!self.source.is_empty()).then(|| {
            h_flex()
                .gap_1p5()
                .text_sm()
                .text_color(muted)
                .child(Icon::new(IconName::FileText).xsmall())
                .child(div().truncate().child(self.source.clone()))
        });
        h_flex()
            .w_full()
            .items_end()
            .gap_4()
            .pb_4()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_3()
                            .items_baseline()
                            .child(
                                div()
                                    .id("connections-title")
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label(TITLE)
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(TITLE),
                            )
                            .when(!self.connections.is_empty(), |line| {
                                line.child(
                                    div()
                                        .text_sm()
                                        .text_color(muted)
                                        .font_features(tabular_figures())
                                        .child(self.summary.clone()),
                                )
                            }),
                    )
                    .children(source),
            )
            .child(
                Button::new("connections-reload")
                    .small()
                    .outline()
                    .icon(Icon::new(IconName::RefreshCw).small())
                    .label(RELOAD)
                    .on_click(
                        cx.listener(|_, _, _, cx| cx.emit(ConnectionListEvent::ReloadRequested)),
                    ),
            )
    }

    fn render_empty(&self, cx: &App) -> Empty {
        Empty::new().header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new()
                        .with_variant(EmptyMediaVariant::Icon)
                        .size(px(MEDIA_SIZE))
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(IconName::Unplug).with_size(px(MEDIA_ICON))),
                )
                .title(
                    EmptyTitle::new()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(EMPTY_TITLE),
                )
                .description(EmptyDescription::new().child(self.empty_hint.clone())),
        )
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let column = |title: &'static str| {
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(title)
        };
        let header = h_flex()
            .h(px(HEADER_HEIGHT))
            .flex_shrink_0()
            .px_4()
            .gap_3()
            .rounded_t(inner_radius(theme.radius_lg))
            .bg(theme.table_head)
            .border_b_1()
            .border_color(theme.border)
            .child(div().w(px(INDICATOR_WIDTH)).flex_shrink_0())
            .child(column(NAME_COLUMN).flex_1())
            .child(column(STATE_COLUMN).w(px(STATE_WIDTH)).flex_shrink_0())
            .child(div().w(px(ACTION_WIDTH)).flex_shrink_0());
        let height = HEADER_HEIGHT + ROW_HEIGHT * self.connections.len() as f32 + 2. * BORDER;
        v_flex()
            .id("connection-rows")
            .role(Role::List)
            .aria_label(TITLE)
            .relative()
            .w_full()
            // As tall as its rows, and shorter (scrolling) when the region is.
            .h(px(height))
            .min_h_0()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .overflow_hidden()
            .child(header)
            .child(
                div().relative().flex_1().min_h_0().child(
                    uniform_list(
                        "connections",
                        self.connections.len(),
                        cx.processor(|this, range: Range<usize>, window, cx| {
                            this.render_rows(range, window, cx)
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.scroll),
                ),
            )
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

/// The radius of a fill inside a frame of radius `outer` and a `BORDER` wide border: the frame
/// clips its children to a rectangle, so a fill in a corner rounds itself to this.
fn inner_radius(outer: Pixels) -> Pixels {
    (outer - px(BORDER)).max(px(0.))
}

/// The quiet state mark at the start of a row. A failure is a cross, not a dot of another
/// colour, so the mark does not rest on colour alone.
fn indicator(state: &ConnectionState, cx: &App) -> Div {
    let theme = cx.theme();
    let dot = || div().size(px(DOT)).rounded_full();
    let mark = match state {
        ConnectionState::Connecting => Spinner::new().xsmall().into_any_element(),
        ConnectionState::Connected { .. } => dot().bg(theme.success).into_any_element(),
        ConnectionState::Failed { .. } => Icon::new(IconName::CircleX)
            .with_size(px(FAILED_MARK))
            .text_color(theme.danger)
            .into_any_element(),
        ConnectionState::Disconnected => dot()
            .border_1()
            .border_color(theme.muted_foreground)
            .into_any_element(),
    };
    h_flex()
        .w(px(INDICATOR_WIDTH))
        .flex_shrink_0()
        .justify_center()
        .child(mark)
}

/// The name, the profile beside it, and the address under them; an empty address takes no line.
fn identity(connection: &Connection, cx: &App) -> Div {
    let theme = cx.theme();
    let address = (!connection.address.is_empty()).then(|| {
        div()
            .truncate()
            .text_xs()
            .font_family(theme.mono_font_family.clone())
            .text_color(theme.muted_foreground)
            .child(connection.address.clone())
    });
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(
            h_flex()
                .min_w_0()
                .gap_2()
                .child(
                    div()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(connection.name.clone()),
                )
                .children(shown_profile(connection).map(|profile| {
                    div()
                        .flex_shrink_0()
                        .max_w_1_2()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(profile)
                })),
        )
        .children(address)
}

/// The word of a state, without what the other end reported.
fn state_word(state: &ConnectionState) -> &'static str {
    match state {
        ConnectionState::Disconnected => "Disconnected",
        ConnectionState::Connecting => "Connecting…",
        ConnectionState::Connected { .. } => "Connected",
        ConnectionState::Failed { .. } => "Failed",
    }
}

/// The state column: the state's word, what a connected end reported beside it as secondary
/// text (a version reads in tabular figures), and under a failed one its reason, cut to the
/// column with the whole reason in a tooltip and a copy button.
fn state_cell(ix: usize, state: &ConnectionState, cx: &App) -> Div {
    let theme = cx.theme();
    let color = match state {
        ConnectionState::Failed { .. } => theme.danger,
        ConnectionState::Connected { .. } => theme.foreground,
        ConnectionState::Disconnected | ConnectionState::Connecting => theme.muted_foreground,
    };
    let detail = match state {
        ConnectionState::Connected { detail } if !detail.is_empty() => Some(detail.clone()),
        _ => None,
    };
    let reason = match state {
        ConnectionState::Failed { reason } => Some(reason.clone()),
        _ => None,
    };
    let failed = reason.is_some();
    v_flex()
        .w(px(STATE_WIDTH))
        .flex_shrink_0()
        .gap_0p5()
        .child(
            h_flex()
                .min_w_0()
                .gap_1()
                .text_sm()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(color)
                        .when(failed, |word| word.font_weight(FontWeight::MEDIUM))
                        .child(state_word(state)),
                )
                .children(detail.map(|detail| {
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .font_features(tabular_figures())
                        .child(SharedString::from(format!("· {detail}")))
                })),
        )
        .children(reason.map(|reason| {
            let tooltip = reason.clone();
            h_flex()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .id(("connection-reason", ix))
                        .role(Role::Label)
                        .aria_label(reason.clone())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(reason.clone())
                        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx)),
                )
                .child(
                    Clipboard::new(("connection-copy-reason", ix))
                        .xsmall()
                        .tooltip(COPY_REASON)
                        .accessibility_label(COPY_REASON)
                        .value(reason),
                )
        }))
}

/// Digits of one width (OpenType `tnum`), so counts and versions line up and do not jitter.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

impl Render for ConnectionList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header(cx);
        let body = if self.connections.is_empty() {
            self.render_empty(cx).into_any_element()
        } else {
            self.render_list(cx)
        };
        div().size_full().flex().justify_center().child(
            v_flex()
                .size_full()
                .max_w(px(CONTENT_WIDTH))
                .px_8()
                .pt_8()
                .pb_6()
                .child(header)
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        Connection, ConnectionState, count_label, inner_radius, shown_profile, state_action,
        state_label, summary_label,
    };
    use gpui_kit::px;

    #[test]
    fn a_fill_in_a_corner_rounds_inside_the_border() {
        assert_eq!(inner_radius(px(14.)), px(13.));
        assert_eq!(inner_radius(px(0.)), px(0.));
    }

    fn connected(detail: &str) -> ConnectionState {
        ConnectionState::Connected {
            detail: detail.to_owned().into(),
        }
    }

    fn failed() -> ConnectionState {
        ConnectionState::Failed {
            reason: "connection refused".into(),
        }
    }

    #[test]
    fn every_state_has_its_text() {
        assert_eq!(
            state_label(&ConnectionState::Disconnected).as_ref(),
            "Disconnected"
        );
        assert_eq!(
            state_label(&ConnectionState::Connecting).as_ref(),
            "Connecting…"
        );
        assert_eq!(state_label(&connected("16.4")).as_ref(), "Connected · 16.4");
        assert_eq!(state_label(&connected("")).as_ref(), "Connected");
        assert_eq!(state_label(&failed()).as_ref(), "Failed");
    }

    #[test]
    fn one_action_per_state_and_none_while_connecting() {
        assert_eq!(
            state_action(&ConnectionState::Disconnected),
            Some("Connect")
        );
        assert_eq!(state_action(&ConnectionState::Connecting), None);
        assert_eq!(state_action(&connected("16.4")), Some("Open"));
        assert_eq!(state_action(&failed()), Some("Retry"));
    }

    #[test]
    fn the_count_names_the_configured_connections() {
        assert_eq!(count_label(4).as_ref(), "4 configured");
    }

    fn connection(name: &str, profile: &str, state: ConnectionState) -> Connection {
        Connection {
            id: name.to_owned().into(),
            name: name.to_owned().into(),
            profile: profile.to_owned().into(),
            address: "db.example.com:5432".into(),
            state,
        }
    }

    #[test]
    fn the_summary_counts_connected_and_failed_only_when_there_are_some() {
        assert_eq!(summary_label(&[]).as_ref(), "0 configured");
        assert_eq!(
            summary_label(&[connection("a", "", ConnectionState::Disconnected)]).as_ref(),
            "1 configured"
        );
        let all = [
            connection("a", "", connected("16.4")),
            connection("b", "", ConnectionState::Connecting),
            connection("c", "", failed()),
            connection("d", "", failed()),
        ];
        assert_eq!(
            summary_label(&all).as_ref(),
            "4 configured · 1 connected · 2 failed"
        );
    }

    #[test]
    fn the_profile_shows_only_when_it_adds_something() {
        let shown =
            |name, profile| shown_profile(&connection(name, profile, ConnectionState::Connecting));
        assert_eq!(shown("orders", "admin@orders"), Some("admin@orders".into()));
        assert_eq!(shown("orders", "orders"), None);
        assert_eq!(shown("orders", ""), None);
    }
}
