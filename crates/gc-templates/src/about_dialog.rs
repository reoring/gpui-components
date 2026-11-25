//! About dialog: a Kit dialog with the product's mark, name and version, its build lines, links,
//! a licence note and a Copy Details button, opened by one function like the confirm dialogs.
//!
//! [`open_about`] shows an [`About`] over the window and reports what the user asked for as an
//! [`AboutAction`]: the text to copy (the version and build lines, for a bug report) or the link
//! to open. Copying and opening stay with the application; the button turns into "Copied" once
//! pressed. Every way out (OK, Enter, Escape, the close button, a click outside) gives the focus
//! back to what had it before the dialog opened. Dialogs do not stack: while another dialog is
//! open the function opens nothing and returns `false`.
//!
//! # Use
//!
//! ```ignore
//! let about = About {
//!     mark: IconName::Gem,
//!     name: "Amethyst".into(),
//!     tagline: "Markdown notes with Vim editing.".into(),
//!     version: env!("CARGO_PKG_VERSION").into(),
//!     build: vec![("Commit".into(), GIT_SHA.into()), ("Built".into(), BUILD_DATE.into())],
//!     links: vec![AboutLink { label: "Website".into(), url: HOMEPAGE.into() }],
//!     license: "Licensed under MIT OR Apache-2.0".into(),
//! };
//! open_about(about, window, cx, |action, _, cx| match action {
//!     AboutAction::Copy(text) => cx.write_to_clipboard(ClipboardItem::new_string(text.into())),
//!     AboutAction::Open(url) => cx.open_url(&url),
//! });
//! ```
//!
//! Open it from an event handler, a menu action or a `window.defer` callback, not while the window
//! is being built: the Kit's `Root` must already wrap the window's view (`gpui_kit::open_window`
//! sets it up). Icons outside the Kit's default set need the application's asset source (or
//! `gpui_kit::assets::AllAssets`).
//!
//! # Adapt
//!
//! - [`About`]: the application's identity; the build lines are whatever a bug report needs
//!   (commit, build date, platform, runtime versions).
//! - [`details_text`]: the format of the copied text.
//! - `WIDTH`, `MARK_SIZE`, `BUILD_LABEL_WIDTH`, `COPY`, `COPIED`, `OK`: geometry and wording.
//!
//! # Keys
//!
//! The dialog takes the focus when it opens. Enter, OK, Escape, the close button and a click
//! outside all close it; there is no choice to report.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::description_list::DescriptionList;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{App, FontWeight, ParentElement as _, SharedString, Styled as _, Window, div, px};

const WIDTH: f32 = 440.;
/// Side of the square that holds the product's mark.
const MARK_SIZE: f32 = 48.;
/// Width of the labels of the build lines.
const BUILD_LABEL_WIDTH: f32 = 96.;
const COPY: &str = "Copy Details";
const COPIED: &str = "Copied";
const OK: &str = "OK";

/// What the dialog shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    /// The product's mark, drawn on the primary colour.
    pub mark: IconName,
    pub name: SharedString,
    /// One sentence on what the product is.
    pub tagline: SharedString,
    /// Shown as "Version {version}".
    pub version: SharedString,
    /// Label and value lines under the tagline: commit, build date, platform.
    pub build: Vec<(SharedString, SharedString)>,
    pub links: Vec<AboutLink>,
    /// The licence sentence, e.g. "Licensed under MIT".
    pub license: SharedString,
}

/// A link button of the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutLink {
    pub label: SharedString,
    pub url: SharedString,
}

/// What the user asked the application to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AboutAction {
    /// Copy Details was pressed: the text to put on the clipboard ([`details_text`]).
    Copy(SharedString),
    /// A link was pressed: the URL to open.
    Open(SharedString),
}

/// The text Copy Details hands over: the name and version, then one `label: value` line per build
/// line, as a bug report wants it.
pub fn details_text(about: &About) -> String {
    let mut text = format!("{} {}", about.name, about.version);
    for (label, value) in &about.build {
        text.push_str(&format!("\n{label}: {value}"));
    }
    text
}

/// Open the About dialog over the window; `on_action` receives copy and link requests while it
/// is open. `false` (and no dialog) while another dialog is open.
pub fn open_about(
    about: About,
    window: &mut Window,
    cx: &mut App,
    on_action: impl Fn(AboutAction, &mut Window, &mut App) + 'static,
) -> bool {
    if window.has_active_dialog(cx) {
        return false;
    }
    let restore_focus = window.focused(cx);
    let refocus = Rc::new(move |window: &mut Window, cx: &mut App| {
        if let Some(handle) = &restore_focus {
            window.focus(handle, cx);
        }
    });
    let on_action = Rc::new(on_action);
    // Whether Copy Details was pressed; the dialog is rebuilt every frame and reads it.
    let copied = Rc::new(Cell::new(false));
    let details = SharedString::from(details_text(&about));

    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let mark = div()
            .flex_none()
            .size(px(MARK_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius_lg)
            .bg(theme.primary)
            .child(
                Icon::new(about.mark)
                    .size_7()
                    .text_color(theme.primary_foreground),
            );
        let identity = h_flex().gap_3().child(mark).child(
            v_flex()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(about.name.clone()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(format!("Version {}", about.version)),
                ),
        );
        let build = (about.build.iter()).fold(
            DescriptionList::horizontal()
                .columns(1)
                .label_width(px(BUILD_LABEL_WIDTH))
                .small(),
            |list, (label, value)| list.item(label.clone(), value.clone(), 1),
        );
        let links = h_flex()
            .gap_3()
            .children(about.links.iter().enumerate().map(|(ix, link)| {
                let (on_action, url) = (on_action.clone(), link.url.clone());
                Button::new(("about-link", ix))
                    .link()
                    .small()
                    .label(link.label.clone())
                    .tooltip(link.url.clone())
                    .on_click(move |_, window, cx| {
                        on_action(AboutAction::Open(url.clone()), window, cx)
                    })
            }));
        let copy = {
            let (on_action, copied, details) = (on_action.clone(), copied.clone(), details.clone());
            let done = copied.get();
            Button::new("about-copy")
                .outline()
                .icon(if done {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .label(if done { COPIED } else { COPY })
                .on_click(move |_, window, cx| {
                    copied.set(true);
                    on_action(AboutAction::Copy(details.clone()), window, cx);
                    window.refresh();
                })
        };
        let ok = {
            let refocus = refocus.clone();
            Button::new("about-ok")
                .primary()
                .label(OK)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    refocus(window, cx);
                })
        };
        let (on_ok, on_cancel) = (refocus.clone(), refocus.clone());
        dialog
            .w(px(WIDTH))
            .title(format!("About {}", about.name))
            .child(
                v_flex()
                    .gap_4()
                    .child(identity)
                    .child(div().text_sm().child(about.tagline.clone()))
                    // The list sets its labels in small text; its values take this size too.
                    .child(div().text_sm().child(build))
                    .child(
                        v_flex().gap_1().items_start().child(links).child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(about.license.clone()),
                        ),
                    ),
            )
            .footer(DialogFooter::new().child(copy).child(ok))
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
            .on_cancel(move |_, window, cx| {
                on_cancel(window, cx);
                true
            })
    });
    true
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{About, details_text};
    use gpui_kit::assets::IconName;

    fn about(build: &[(&'static str, &'static str)]) -> About {
        About {
            mark: IconName::Gem,
            name: "Quartz".into(),
            tagline: "Notes.".into(),
            version: "2.4.0".into(),
            build: build.iter().map(|&(l, v)| (l.into(), v.into())).collect(),
            links: Vec::new(),
            license: "Licensed under MIT".into(),
        }
    }

    #[test]
    fn details_start_with_name_and_version_then_one_line_per_build_line() {
        let about = about(&[("Commit", "3f2a9c1"), ("Built", "2026-11-25")]);
        assert_eq!(
            details_text(&about),
            "Quartz 2.4.0\nCommit: 3f2a9c1\nBuilt: 2026-11-25"
        );
    }

    #[test]
    fn details_without_build_lines_are_one_line() {
        assert_eq!(details_text(&about(&[])), "Quartz 2.4.0");
    }
}
