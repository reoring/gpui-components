//! The `theme-menu` block at the end of a document window's title bar. Open it: four themes and
//! the three appearances, the current ones checked. Pick one: the check mark moves and the page
//! says what is chosen. This example only records the choice; an application applies it.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::theme_menu::{
    Appearance, ThemeMenu, ThemeMenuEvent, ThemeOption, appearance_label,
};

const THEMES: [(&str, &str); 4] = [
    ("paper", "Paper"),
    ("slate", "Slate"),
    ("harbor", "Harbor"),
    ("ember", "Ember"),
];

fn options() -> Vec<ThemeOption> {
    THEMES
        .iter()
        .map(|(id, title)| ThemeOption {
            id: SharedString::new_static(id),
            title: SharedString::new_static(title),
        })
        .collect()
}

struct ThemeMenuDemo {
    menu: Entity<ThemeMenu>,
    theme: SharedString,
    appearance: Appearance,
    _events: Subscription,
}

impl ThemeMenuDemo {
    fn on_event(&mut self, event: &ThemeMenuEvent, cx: &mut Context<Self>) {
        match event {
            ThemeMenuEvent::ThemeChosen { id } => {
                self.theme = id.clone();
                let id = id.clone();
                self.menu.update(cx, |menu, cx| menu.set_theme(id, cx));
            }
            ThemeMenuEvent::AppearanceChosen(appearance) => {
                self.appearance = *appearance;
                let appearance = *appearance;
                self.menu
                    .update(cx, |menu, cx| menu.set_appearance(appearance, cx));
            }
        }
        cx.notify();
    }

    /// `Slate · Match system`.
    fn chosen(&self) -> SharedString {
        let title = THEMES
            .iter()
            .find(|(id, _)| *id == self.theme.as_ref())
            .map_or("", |(_, title)| title);
        format!("{title} · {}", appearance_label(self.appearance)).into()
    }
}

impl Render for ThemeMenuDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .h_10()
                        .flex_shrink_0()
                        .pl_3()
                        .pr_1()
                        .gap_2()
                        .bg(theme.title_bar)
                        .border_b_1()
                        .border_color(theme.title_bar_border)
                        .child(Icon::new(IconName::FileText).small())
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Quarterly report"),
                        )
                        .child(self.menu.clone()),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .p_4()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child("Chosen"),
                        )
                        .child(div().child(self.chosen())),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let theme = SharedString::new_static(THEMES[1].0);
        let menu = cx.new(|_| ThemeMenu::new(options(), theme.clone(), Appearance::System));
        let _events = cx.subscribe(&menu, |this: &mut ThemeMenuDemo, _, event, cx| {
            this.on_event(event, cx);
        });
        ThemeMenuDemo {
            menu,
            theme,
            appearance: Appearance::System,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "theme-menu",
        title: "Theme menu",
        subject: Subject::Template("theme-menu"),
        size: (480, 200),
        source: include_str!("theme_menu.rs"),
        build,
    }
}
