//! Usage example of the `connection-list` template: a database client's home page with four
//! configured connections, one in each state — connected, connecting, disconnected, and failed
//! with a reason longer than its column — under a header that says where they come from. The
//! application answers the events: Connect and Retry start connecting, Open opens, Reload reads
//! the configuration again.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::connection_list::{
    Connection, ConnectionList, ConnectionListEvent, ConnectionState,
};

const HINT: &str = "Connections come from ~/.config/tables/connections.toml. Add one there, then \
                    reload.";
const SOURCE: &str = "From ~/.config/tables/connections.toml";

fn connection(
    (name, profile): (&'static str, &'static str),
    address: &'static str,
    state: ConnectionState,
) -> Connection {
    Connection {
        id: name.into(),
        name: name.into(),
        profile: profile.into(),
        address: address.into(),
        state,
    }
}

fn connections() -> Vec<Connection> {
    vec![
        connection(
            ("orders-primary", "admin@orders"),
            "postgres://orders.db.internal:5432/orders",
            ConnectionState::Connected {
                detail: "PostgreSQL 16.4".into(),
            },
        ),
        connection(
            ("analytics", "analytics"),
            "postgres://warehouse.example.com:5432/analytics",
            ConnectionState::Connecting,
        ),
        connection(
            ("staging-replica", "readonly@staging"),
            "mysql://staging-replica.example.com:3306",
            ConnectionState::Disconnected,
        ),
        connection(
            ("edge-cache", ""),
            "redis://10.20.0.5:6379",
            ConnectionState::Failed {
                reason: "dial tcp 10.20.0.5:6379: connect: connection refused (after 3 attempts \
                         over 30 s)"
                    .into(),
            },
        ),
    ]
}

struct ConnectionListDemo {
    list: Entity<ConnectionList>,
    /// The application's model of the connections; the list shows a copy.
    connections: Vec<Connection>,
    /// The last thing the list asked for that the application does not show in the list itself.
    last_event: Option<SharedString>,
    _events: Subscription,
}

impl Render for ConnectionListDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx)
            .child(
                div()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(self.list.clone()),
            )
            .children(self.last_event.clone().map(|event| {
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(event)
            }))
    }
}

impl ConnectionListDemo {
    /// What the application does on a request: Connect and Retry start connecting (a real one
    /// then reports the outcome), Open opens, Reload reads the configuration again.
    fn answer(&mut self, event: &ConnectionListEvent, cx: &mut Context<Self>) {
        match event {
            ConnectionListEvent::OpenRequested { id } => {
                let Some(target) = self.connections.iter_mut().find(|c| c.id == *id) else {
                    return;
                };
                if matches!(target.state, ConnectionState::Connected { .. }) {
                    self.last_event = Some(format!("Open {id}").into());
                } else {
                    target.state = ConnectionState::Connecting;
                }
            }
            ConnectionListEvent::ReloadRequested => {
                self.connections = connections();
                self.last_event = Some("Reloaded".into());
            }
        }
        let shown = self.connections.clone();
        self.list
            .update(cx, |list, cx| list.set_connections(shown, cx));
        cx.notify();
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let list = cx.new(|cx| {
            let mut list = ConnectionList::new(connections(), HINT.into());
            list.set_source(SOURCE.into(), cx);
            list
        });
        let _events = cx.subscribe(&list, |this: &mut ConnectionListDemo, _, event, cx| {
            this.answer(event, cx)
        });
        ConnectionListDemo {
            list,
            connections: connections(),
            last_event: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "connection-list",
        title: "Connection list",
        subject: Subject::Template("connection-list"),
        size: (1000, 520),
        source: include_str!("connection_list.rs"),
        build,
    }
}
