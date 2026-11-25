//! Usage example of the `find-bar` template in its empty state: the query matches nothing in the
//! document, so the counter reads "No results" and the previous / next buttons are disabled. The
//! document view is the application; with no match it highlights nothing.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::find_bar::{FindBar, FindBarEvent};

const TEXT: &str = "Every frame, GPUI asks each view to render itself. A view's render method \
    returns an element tree; the window lays it out, paints it and keeps nothing else. Because \
    rendering is cheap, a view renders again whenever its state changes, and the framework \
    compares nothing: it simply renders the new tree.";
const QUERY: &str = "Layout engine";

struct FindBarEmptyDemo {
    bar: Entity<FindBar>,
    open: bool,
    _events: Subscription,
}

impl FindBarEmptyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bar = cx.new(|cx| {
            let mut bar = FindBar::new(window, cx);
            bar.set_text(TEXT.into(), 0, cx);
            bar.set_query(QUERY, window, cx);
            bar
        });
        let _events = cx.subscribe(&bar, |this, _, event: &FindBarEvent, cx| {
            if let FindBarEvent::Closed = event {
                this.open = false;
                cx.notify();
            }
        });
        Self {
            bar,
            open: true,
            _events,
        }
    }
}

impl Render for FindBarEmptyDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .children(self.open.then(|| self.bar.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .line_height(rems(1.6))
                        .child(TEXT),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| FindBarEmptyDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "find-bar-empty",
        title: "Find bar, no match",
        subject: Subject::Template("find-bar"),
        size: (720, 230),
        source: include_str!("find_bar_empty.rs"),
        build,
    }
}
