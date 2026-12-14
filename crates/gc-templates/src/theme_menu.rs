//! Theme menu: a small button, for a title bar's end, that opens a menu of the application's
//! themes and of the appearance: follow the system, light, or dark. The current theme and
//! appearance carry a check mark.
//!
//! The menu performs nothing. Picking a theme emits [`ThemeMenuEvent::ThemeChosen`] with the
//! theme's id, picking an appearance emits [`ThemeMenuEvent::AppearanceChosen`]; the owner
//! applies the theme, then reports back with [`ThemeMenu::set_theme`] and
//! [`ThemeMenu::set_appearance`], which move the menu's check marks. With
//! [`Appearance::System`] the owner resolves light or dark with [`is_dark`] from the window's
//! appearance, and again whenever the window reports that the appearance changed.
//!
//! The button's tooltip, which is also its accessible description, says what is applied
//! ([`current_label`]), so it can be read without opening the menu. In the menu, Match system
//! names the side the system is on now ([`appearance_item`]), and each appearance has its icon.
//!
//! # Use
//!
//! ```ignore
//! let themes = vec![ThemeOption { id: "neutral".into(), title: "Neutral".into() }, …];
//! let menu = cx.new(|_| ThemeMenu::new(themes, "neutral".into(), Appearance::System));
//! cx.subscribe_in(&menu, window, |this, menu, event: &ThemeMenuEvent, window, cx| match event {
//!     ThemeMenuEvent::ThemeChosen { id } => {
//!         this.apply(id, window, cx);
//!         menu.update(cx, |menu, cx| menu.set_theme(id.clone(), cx));
//!     }
//!     ThemeMenuEvent::AppearanceChosen(appearance) => {
//!         this.apply_mode(is_dark(*appearance, window.appearance()), window, cx);
//!         menu.update(cx, |menu, cx| menu.set_appearance(*appearance, cx));
//!     }
//! })
//! .detach();
//! // In a title bar's actions:
//! h_flex().child(menu.clone())
//! ```
//!
//! The menu is a Kit popup: the window's root must be the Kit's `Root`; `gpui_kit::open_window`
//! sets that up. The Match system item's icon is `IconName::Monitor`, outside the Kit's default
//! set: it needs `gpui_kit::assets::AllAssets` or an `AssetSource` that adds it.
//!
//! # Adapt
//!
//! - The wording: `BUTTON_LABEL`, `THEMES_HEADING`, `APPEARANCE_HEADING`, [`appearance_label`],
//!   [`appearance_item`] and [`current_label`]; the icons: `appearance_icon`; `MENU_WIDTH`, in
//!   rems.
//! - The menu keeps nothing: a choice lasts as long as the owner keeps it. An owner that stores
//!   the choice across runs says so where it stores it; the menu offers no item for it.
//!
//! # Look
//!
//! A ghost icon button that sits quietly in the title bar. The menu is a Kit popup on the
//! raised surface, anchored to the button's right edge: the themes under their heading, a
//! separator, then the appearances under theirs, each after its icon. The check marks sit at the
//! right edge, so they never take an icon's place and the labels stay aligned. Without themes
//! the menu holds the appearances only.
//!
//! # Keys
//!
//! The button is a Kit button: Tab reaches it, Enter or Space opens the menu. In the menu the
//! arrow keys move, Enter picks and Escape closes it, returning focus to the button.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Icon, Side, Sizable as _};
use gpui_kit::{
    Anchor, App, Context, EventEmitter, IntoElement, Pixels, Render, SharedString, WeakEntity,
    Window, WindowAppearance, rems,
};

const BUTTON_LABEL: &str = "Theme and appearance";
const THEMES_HEADING: &str = "Theme";
const APPEARANCE_HEADING: &str = "Appearance";
/// The narrowest the menu is, in rems.
const MENU_WIDTH: f32 = 12.5;

/// One theme the menu offers. `id` is the owner's and comes back in
/// [`ThemeMenuEvent::ThemeChosen`]; `title` is what the menu shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeOption {
    pub id: SharedString,
    pub title: SharedString,
}

/// Whether the theme's light or dark variant is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    /// Whatever the system's appearance is, following it when it changes.
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    /// Every appearance, in menu order.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeMenuEvent {
    /// A theme was picked, the current one included.
    ThemeChosen { id: SharedString },
    /// An appearance was picked, the current one included.
    AppearanceChosen(Appearance),
}

/// The menu's button. See the module documentation.
pub struct ThemeMenu {
    themes: Vec<ThemeOption>,
    theme: SharedString,
    appearance: Appearance,
}

impl EventEmitter<ThemeMenuEvent> for ThemeMenu {}

impl ThemeMenu {
    /// `themes` in display order; `theme`: the id of the applied one.
    pub fn new(themes: Vec<ThemeOption>, theme: SharedString, appearance: Appearance) -> Self {
        Self {
            themes,
            theme,
            appearance,
        }
    }

    /// Marks the theme `id` as applied.
    pub fn set_theme(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if self.theme != id {
            self.theme = id;
            cx.notify();
        }
    }

    /// Marks `appearance` as applied.
    pub fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        if self.appearance != appearance {
            self.appearance = appearance;
            cx.notify();
        }
    }
}

/// What the menu calls an appearance.
pub fn appearance_label(appearance: Appearance) -> &'static str {
    match appearance {
        Appearance::System => "Match system",
        Appearance::Light => "Light",
        Appearance::Dark => "Dark",
    }
}

/// An appearance's item in the menu: Match system says which side the system is on now, so
/// picking it holds no surprise; Light and Dark are their labels.
pub fn appearance_item(appearance: Appearance, system: WindowAppearance) -> SharedString {
    match appearance {
        Appearance::System => {
            let now = if is_dark(Appearance::System, system) {
                Appearance::Dark
            } else {
                Appearance::Light
            };
            format!(
                "{} ({})",
                appearance_label(appearance),
                appearance_label(now)
            )
            .into()
        }
        _ => appearance_label(appearance).into(),
    }
}

/// What the button's tooltip says is applied: `Theme and appearance: Slate, Match system`. A
/// theme id that is not among `themes` leaves the theme out.
pub fn current_label(themes: &[ThemeOption], theme: &str, appearance: Appearance) -> SharedString {
    let appearance = appearance_label(appearance);
    match themes.iter().find(|option| option.id.as_ref() == theme) {
        Some(option) => format!("{BUTTON_LABEL}: {}, {appearance}", option.title).into(),
        None => format!("{BUTTON_LABEL}: {appearance}").into(),
    }
}

/// Whether `appearance` shows the dark variant, given what the window reports of the system.
pub fn is_dark(appearance: Appearance, system: WindowAppearance) -> bool {
    match appearance {
        Appearance::System => matches!(
            system,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
        Appearance::Light => false,
        Appearance::Dark => true,
    }
}

/// The icon before an appearance's item.
fn appearance_icon(appearance: Appearance) -> IconName {
    match appearance {
        Appearance::System => IconName::Monitor,
        Appearance::Light => IconName::Sun,
        Appearance::Dark => IconName::Moon,
    }
}

/// Emits `event` from the menu, if it still exists.
fn emit(menu: &WeakEntity<ThemeMenu>, event: ThemeMenuEvent, cx: &mut App) {
    // Fails only once the menu is gone, and then nobody listens.
    menu.update(cx, |_, cx| cx.emit(event)).ok();
}

/// The menu's items, at least `width` wide: the themes under their heading, then the
/// appearances under theirs, with the check marks at the right edge.
fn items(
    menu: PopupMenu,
    width: Pixels,
    themes: &[ThemeOption],
    theme: &SharedString,
    appearance: Appearance,
    system: WindowAppearance,
    owner: &WeakEntity<ThemeMenu>,
) -> PopupMenu {
    let menu = menu.min_w(width).check_side(Side::Right);
    let menu = if themes.is_empty() {
        menu
    } else {
        themes
            .iter()
            .fold(menu.label(THEMES_HEADING), |menu, option| {
                let (owner, id) = (owner.clone(), option.id.clone());
                menu.item(
                    PopupMenuItem::new(option.title.clone())
                        .checked(&option.id == theme)
                        .on_click(move |_, _, cx| {
                            emit(&owner, ThemeMenuEvent::ThemeChosen { id: id.clone() }, cx);
                        }),
                )
            })
            .separator()
    };
    Appearance::ALL
        .into_iter()
        .fold(menu.label(APPEARANCE_HEADING), |menu, choice| {
            let owner = owner.clone();
            menu.item(
                PopupMenuItem::new(appearance_item(choice, system))
                    .icon(Icon::new(appearance_icon(choice)))
                    .checked(choice == appearance)
                    .on_click(move |_, _, cx| {
                        emit(&owner, ThemeMenuEvent::AppearanceChosen(choice), cx);
                    }),
            )
        })
}

impl Render for ThemeMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let themes = self.themes.clone();
        let theme = self.theme.clone();
        let appearance = self.appearance;
        let owner = cx.weak_entity();
        Button::new("theme-menu")
            .ghost()
            .small()
            .icon(Icon::new(IconName::Palette))
            .tooltip(current_label(&self.themes, &self.theme, appearance))
            .accessibility_label(BUTTON_LABEL)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, _| {
                let width = rems(MENU_WIDTH).to_pixels(window.rem_size());
                let system = window.appearance();
                items(menu, width, &themes, &theme, appearance, system, &owner)
            })
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        Appearance, ThemeOption, WindowAppearance, appearance_item, appearance_label,
        current_label, is_dark,
    };

    #[test]
    fn the_system_appearance_is_followed_only_when_asked() {
        assert!(is_dark(Appearance::System, WindowAppearance::Dark));
        assert!(is_dark(Appearance::System, WindowAppearance::VibrantDark));
        assert!(!is_dark(Appearance::System, WindowAppearance::Light));
        assert!(!is_dark(Appearance::System, WindowAppearance::VibrantLight));
        assert!(is_dark(Appearance::Dark, WindowAppearance::Light));
        assert!(!is_dark(Appearance::Light, WindowAppearance::Dark));
    }

    #[test]
    fn every_appearance_has_its_own_label() {
        let labels = Appearance::ALL.map(appearance_label);
        assert_eq!(labels, ["Match system", "Light", "Dark"]);
    }

    #[test]
    fn match_system_names_the_side_the_system_is_on() {
        let item = |appearance, system| appearance_item(appearance, system);
        assert_eq!(
            item(Appearance::System, WindowAppearance::VibrantDark),
            "Match system (Dark)"
        );
        assert_eq!(
            item(Appearance::System, WindowAppearance::Light),
            "Match system (Light)"
        );
        assert_eq!(item(Appearance::Light, WindowAppearance::Dark), "Light");
        assert_eq!(item(Appearance::Dark, WindowAppearance::Light), "Dark");
    }

    #[test]
    fn the_tooltip_names_the_applied_theme_and_appearance() {
        let themes = [ThemeOption {
            id: "slate".into(),
            title: "Slate".into(),
        }];
        assert_eq!(
            current_label(&themes, "slate", Appearance::System),
            "Theme and appearance: Slate, Match system"
        );
        assert_eq!(
            current_label(&themes, "gone", Appearance::Dark),
            "Theme and appearance: Dark"
        );
    }
}
