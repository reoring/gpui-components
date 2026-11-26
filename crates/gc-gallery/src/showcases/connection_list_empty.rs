//! The `connection-list` template with nothing configured: the Kit's empty state with the
//! application's hint where connections come from. Reload asks the application to read the
//! configuration again; here it still finds nothing.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::connection_list::{ConnectionList, ConnectionListEvent};

const HINT: &str = "Connections come from ~/.config/tables/connections.toml. Add one there, then \
                    reload.";
const SOURCE: &str = "From ~/.config/tables/connections.toml";

struct EmptyDemo {
    list: Entity<ConnectionList>,
    reloads: usize,
    _events: Subscription,
}

impl Render for EmptyDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let reloaded: Option<SharedString> =
            (self.reloads > 0).then(|| format!("Reloaded {}×, still empty", self.reloads).into());
        stage(cx)
            .child(
                div()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(self.list.clone()),
            )
            .children(reloaded.map(|text| {
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(text)
            }))
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let list = cx.new(|cx| {
            let mut list = ConnectionList::new(Vec::new(), HINT.into());
            list.set_source(SOURCE.into(), cx);
            list
        });
        let _events = cx.subscribe(&list, |this: &mut EmptyDemo, _, event, cx| {
            if *event == ConnectionListEvent::ReloadRequested {
                this.reloads += 1;
                cx.notify();
            }
        });
        EmptyDemo {
            list,
            reloads: 0,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "connection-list-empty",
        title: "Connection list, empty",
        subject: Subject::Template("connection-list"),
        size: (1000, 520),
        source: include_str!("connection_list_empty.rs"),
        build,
    }
}
