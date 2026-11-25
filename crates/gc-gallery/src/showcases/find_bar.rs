//! Usage example of the `find-bar` template: the bar docked above a document, searching it for a
//! query typed in lowercase (so case is ignored). The document view is the application: it hands
//! the bar its text and the cursor, and highlights the matches the bar reports, the current one
//! more strongly.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, HighlightStyle, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, StyledText, Subscription, Window, div,
    rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::find_bar::{FindBar, FindBarEvent};

const TEXT: &str = "Every frame, GPUI asks each view to render itself. A view's render method \
    returns an element tree; the window lays it out, paints it and keeps nothing else. Because \
    rendering is cheap, a view renders again whenever its state changes, and the framework \
    compares nothing: it simply renders the new tree. To render less, split a large view into \
    smaller ones that change independently.";
const QUERY: &str = "render";
/// The document's cursor: at "rendering", the third of six matches, so it becomes current.
const CURSOR: usize = 165;

struct FindBarDemo {
    bar: Entity<FindBar>,
    /// Whether the bar is open; Escape or its close button closes it.
    open: bool,
    _events: Subscription,
}

impl FindBarDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bar = cx.new(|cx| {
            let mut bar = FindBar::new(window, cx);
            bar.set_text(TEXT.into(), CURSOR, cx);
            bar.set_query(QUERY, window, cx);
            bar
        });
        let _events = cx.subscribe(&bar, |this, _, event: &FindBarEvent, cx| {
            match event {
                // A real editor selects the current match and scrolls to it.
                FindBarEvent::QueryChanged { .. } | FindBarEvent::Stepped(_) => {}
                FindBarEvent::Closed => this.open = false,
            }
            cx.notify();
        });
        Self {
            bar,
            open: true,
            _events,
        }
    }
}

impl Render for FindBarDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (bar, highlights) = if self.open {
            let bar = self.bar.read(cx);
            let current = bar.current_match();
            let highlights: Vec<_> = bar
                .matches()
                .iter()
                .map(|range| {
                    let strength = if Some(range) == current.as_ref() {
                        0.7
                    } else {
                        0.25
                    };
                    let style = HighlightStyle {
                        background_color: Some(theme.warning.opacity(strength)),
                        ..HighlightStyle::default()
                    };
                    (range.clone(), style)
                })
                .collect();
            (Some(self.bar.clone()), highlights)
        } else {
            (None, Vec::new())
        };
        stage(cx).child(
            v_flex()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .children(bar)
                .child(
                    div().flex_1().min_h_0().p_4().line_height(rems(1.6)).child(
                        StyledText::new(SharedString::from(TEXT)).with_highlights(highlights),
                    ),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| FindBarDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "find-bar",
        title: "Find bar",
        subject: Subject::Template("find-bar"),
        size: (720, 270),
        source: include_str!("find_bar.rs"),
        build,
    }
}
