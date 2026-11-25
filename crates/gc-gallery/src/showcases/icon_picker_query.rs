//! Usage example of the `icon-picker` template with a query typed: "book" finds the three icons
//! whose names contain it first (book-open, bookmark, notebook), then the two found through their
//! keywords (library: "books", graduation-cap: "textbook"). The Recent row hides while searching;
//! Enter would choose book-open.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::icon_picker::{IconChoice, IconPicker, IconPickerEvent};

/// (name, icon, keywords).
const ICONS: [(&str, IconName, &[&str]); 16] = [
    ("rocket", IconName::Rocket, &["launch", "ship", "startup"]),
    ("library", IconName::Library, &["books", "archive"]),
    ("book-open", IconName::BookOpen, &["read", "docs", "manual"]),
    ("star", IconName::Star, &["favorite", "rating"]),
    ("folder", IconName::Folder, &["directory"]),
    ("file-text", IconName::FileText, &["document", "note"]),
    (
        "graduation-cap",
        IconName::GraduationCap,
        &["school", "textbook"],
    ),
    ("calendar", IconName::Calendar, &["date", "schedule"]),
    ("bookmark", IconName::Bookmark, &["save"]),
    ("lightbulb", IconName::Lightbulb, &["idea"]),
    ("pencil", IconName::Pencil, &["edit", "write"]),
    ("notebook", IconName::Notebook, &["journal"]),
    ("flag", IconName::Flag, &["milestone"]),
    ("target", IconName::Target, &["goal"]),
    ("users", IconName::Users, &["team", "people"]),
    ("map", IconName::Map, &["travel"]),
];
const RECENT: [&str; 2] = ["rocket", "star"];
const QUERY: &str = "book";
/// The picker's width: ten cells, the card's padding and room for the scrollbar.
const PICKER_WIDTH: f32 = 376.;

fn icons() -> Vec<IconChoice> {
    ICONS
        .iter()
        .map(|&(name, icon, keywords)| IconChoice {
            name: name.into(),
            icon,
            keywords: keywords.iter().map(|&k| k.into()).collect(),
        })
        .collect()
}

/// The icon of `name` in the fixture.
fn icon_of(name: &str) -> Option<IconName> {
    ICONS
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|(_, icon, _)| *icon)
}

struct IconPickerQueryDemo {
    picker: Entity<IconPicker>,
    /// The document's icon; the picker's events set it.
    icon: Option<SharedString>,
    _events: Subscription,
}

impl IconPickerQueryDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let icon = Some(SharedString::from("rocket"));
        let recent = RECENT.map(SharedString::from).to_vec();
        let picker = cx.new(|cx| {
            let mut picker = IconPicker::new(icons(), icon.clone(), recent, window, cx);
            picker.set_query(QUERY, window, cx);
            picker
        });
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let _events = cx.subscribe(&picker, |this, _, event: &IconPickerEvent, cx| {
            let IconPickerEvent::Chosen(name) = event;
            this.icon = Some(name.clone());
            cx.notify();
        });
        Self {
            picker,
            icon,
            _events,
        }
    }
}

impl Render for IconPickerQueryDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let header_icon = self.icon.as_deref().and_then(icon_of);
        stage(cx).child(
            h_flex()
                .items_start()
                .gap_6()
                .child(
                    v_flex()
                        .flex_1()
                        .gap_2()
                        .child(
                            h_flex()
                                .gap_3()
                                .children(
                                    header_icon.map(|icon| {
                                        Icon::new(icon).size_8().text_color(theme.primary)
                                    }),
                                )
                                .child(
                                    div()
                                        .text_2xl()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Reading list"),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("Press Enter to take the first match."),
                        ),
                )
                .child(
                    div()
                        .w(px(PICKER_WIDTH))
                        .flex_none()
                        .p_3()
                        .rounded(theme.radius_lg)
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.popover)
                        .child(self.picker.clone()),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| IconPickerQueryDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "icon-picker-query",
        title: "Icon picker, query typed",
        subject: Subject::Template("icon-picker"),
        size: (720, 360),
        source: include_str!("icon_picker_query.rs"),
        build,
    }
}
