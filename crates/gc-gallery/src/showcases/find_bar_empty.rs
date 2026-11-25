//! Usage example of the `find-bar` template in its empty state, framed like a window region: the
//! query matches nothing in the document, so the counter reads "No results" and the previous /
//! next buttons are disabled. The document view is the application: it highlights whatever the
//! bar matches (nothing, until the query is edited), takes the focus back when the bar closes, and
//! opens the bar again on Ctrl+F or its Find button.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, HighlightStyle,
    InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, ParentElement as _, Render,
    SharedString, Styled as _, StyledText, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::find_bar::{FindBar, FindBarEvent};

const TEXT: &str = "Every frame, GPUI asks each view to render itself. A view's render method \
    returns an element tree; the window lays it out, paints it and keeps nothing else. Because \
    rendering is cheap, a view renders again whenever its state changes, and the framework \
    compares nothing: it simply renders the new tree.";
const QUERY: &str = "Layout engine";

/// Whether `event` is the document's find key, Ctrl+F.
fn opens_find(event: &KeyDownEvent) -> bool {
    let modifiers = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    event.keystroke.key == "f" && event.keystroke.modifiers == modifiers
}

struct FindBarEmptyDemo {
    bar: Entity<FindBar>,
    /// The document's focus: closing the bar returns it here, where Ctrl+F is heard.
    focus: FocusHandle,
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
        let _events = cx.subscribe_in(&bar, window, |this, _, event: &FindBarEvent, window, cx| {
            if let FindBarEvent::Closed = event {
                this.open = false;
                window.focus(&this.focus, cx);
            }
            cx.notify();
        });
        Self {
            bar,
            focus: cx.focus_handle(),
            open: true,
            _events,
        }
    }

    /// Show the bar with its query selected, so typing replaces it.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.bar.update(cx, |bar, cx| bar.focus(window, cx));
        cx.notify();
    }
}

impl Render for FindBarEmptyDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        // Above the text: the bar while it is open, else the toolbar button that opens it.
        let (top, highlights) = if self.open {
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
            (self.bar.clone().into_any_element(), highlights)
        } else {
            let find = h_flex()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    Button::new("open-find")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Search)
                        .label("Find")
                        .tooltip("Find (Ctrl+F)")
                        .on_click(cx.listener(|this, _, window, cx| this.open_find(window, cx))),
                );
            (find.into_any_element(), Vec::new())
        };
        stage(cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if opens_find(event) {
                    cx.stop_propagation();
                    this.open_find(window, cx);
                }
            }))
            .child(
                v_flex()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(top)
                    .child(div().flex_1().min_h_0().p_4().line_height(rems(1.6)).child(
                        StyledText::new(SharedString::from(TEXT)).with_highlights(highlights),
                    )),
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
