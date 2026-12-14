//! Usage example of the `icon-picker` template: a document header whose icon the picker beside it
//! sets, the way a popover under the header's icon would. The current icon (rocket) is filled in
//! the grid and leads the Recent row; choosing a cell changes the header and, if new, joins the
//! front of the Recent row. Down from the search field enters the grid, where the arrow keys move
//! a focus ring that never looks like the current icon's fill, and Enter or Space chooses.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::icon_picker::{IconChoice, IconPicker, IconPickerEvent};

/// (name, icon, keywords).
const ICONS: [(&str, IconName, &[&str]); 40] = [
    ("rocket", IconName::Rocket, &["launch", "ship", "startup"]),
    ("book-open", IconName::BookOpen, &["read", "docs", "manual"]),
    ("star", IconName::Star, &["favorite", "rating"]),
    ("heart", IconName::Heart, &["like", "love"]),
    ("house", IconName::House, &["home"]),
    ("folder", IconName::Folder, &["directory"]),
    ("file-text", IconName::FileText, &["document", "note"]),
    ("calendar", IconName::Calendar, &["date", "schedule"]),
    ("camera", IconName::Camera, &["photo"]),
    ("music", IconName::Music, &["audio", "song"]),
    ("coffee", IconName::Coffee, &["cafe", "break"]),
    ("leaf", IconName::Leaf, &["nature", "plant"]),
    ("sun", IconName::Sun, &["day", "weather"]),
    ("moon", IconName::Moon, &["night", "dark"]),
    ("cloud", IconName::Cloud, &["weather"]),
    ("zap", IconName::Zap, &["lightning", "fast"]),
    ("flag", IconName::Flag, &["milestone"]),
    ("bell", IconName::Bell, &["alert", "notification"]),
    ("bookmark", IconName::Bookmark, &["save"]),
    ("briefcase", IconName::Briefcase, &["work", "job"]),
    ("code", IconName::Code, &["develop"]),
    ("terminal", IconName::Terminal, &["shell", "console"]),
    ("globe", IconName::Globe, &["world", "web"]),
    ("compass", IconName::Compass, &["explore", "direction"]),
    ("gift", IconName::Gift, &["present"]),
    ("trophy", IconName::Trophy, &["award", "win"]),
    ("lightbulb", IconName::Lightbulb, &["idea"]),
    ("palette", IconName::Palette, &["color", "design"]),
    ("pencil", IconName::Pencil, &["edit", "write"]),
    ("puzzle", IconName::Puzzle, &["plugin"]),
    ("shield", IconName::Shield, &["security"]),
    ("sparkles", IconName::Sparkles, &["magic", "new"]),
    ("target", IconName::Target, &["goal"]),
    ("users", IconName::Users, &["team", "people"]),
    ("mail", IconName::Mail, &["email", "inbox"]),
    ("lock", IconName::Lock, &["private"]),
    ("notebook", IconName::Notebook, &["journal"]),
    ("library", IconName::Library, &["books", "archive"]),
    (
        "graduation-cap",
        IconName::GraduationCap,
        &["school", "textbook"],
    ),
    ("map", IconName::Map, &["travel"]),
];
const RECENT: [&str; 3] = ["rocket", "book-open", "star"];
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

struct IconPickerDemo {
    picker: Entity<IconPicker>,
    /// The document's icon; the picker's events set it.
    icon: Option<SharedString>,
    _events: Subscription,
}

impl IconPickerDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let icon = Some(SharedString::from("rocket"));
        let recent = RECENT.map(SharedString::from).to_vec();
        let picker = cx.new(|cx| IconPicker::new(icons(), icon.clone(), recent, window, cx));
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

impl Render for IconPickerDemo {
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
                                        .child("Roadmap"),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("Pick an icon for this page."),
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
    cx.new(|cx| IconPickerDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "icon-picker",
        title: "Icon picker",
        subject: Subject::Template("icon-picker"),
        size: (720, 360),
        source: include_str!("icon_picker.rs"),
        build,
    }
}
