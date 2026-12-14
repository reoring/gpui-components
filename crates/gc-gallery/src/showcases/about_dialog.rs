//! Usage example of the `about-dialog` template: a plain application page with the About dialog
//! open over it — mark, name and version, three build lines, two links, the licence, and Copy
//! Details beside OK. The page puts copied details on the clipboard and notes link requests in a
//! status line; Enter on a focused Copy Details or link presses it and keeps the dialog open.
//! "About Quartz" opens the dialog again after it is closed, and gets the focus back when the
//! keyboard pressed it.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, ClipboardItem, Context, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::about_dialog::{About, AboutAction, AboutLink, open_about};

fn about() -> About {
    About {
        mark: IconName::Gem,
        name: "Quartz".into(),
        tagline: "A notebook for plain-text notes, with links, tags and fast search.".into(),
        version: "2.4.0".into(),
        build: vec![
            ("Commit".into(), "3f2a9c1".into()),
            ("Built".into(), "2026-11-25".into()),
            ("Platform".into(), "Linux x86_64".into()),
        ],
        links: vec![
            AboutLink {
                label: "Website".into(),
                url: "https://quartz.example.com".into(),
            },
            AboutLink {
                label: "Release notes".into(),
                url: "https://quartz.example.com/releases/2.4.0".into(),
            },
        ],
        license: "Licensed under MIT. Icons from Lucide (ISC).".into(),
    }
}

struct AboutDialogDemo {
    focus: FocusHandle,
    /// What the dialog last asked for.
    last: Option<SharedString>,
}

impl AboutDialogDemo {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the dialog has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let view = cx.entity().downgrade();
        open_about(about(), window, cx, move |action, _, cx| {
            let note = match action {
                AboutAction::Copy(text) => {
                    let lines = text.lines().count();
                    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
                    format!("Copied {lines} lines of details.")
                }
                // A real application calls `cx.open_url(&url)`.
                AboutAction::Open(url) => format!("Asked to open {url}."),
            };
            view.update(cx, |this, cx| {
                this.last = Some(note.into());
                cx.notify();
            })
            .ok();
        });
    }
}

impl Render for AboutDialogDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = (self.last.clone())
            .unwrap_or_else(|| SharedString::from("Help › About Quartz opens this dialog."));
        stage(cx).track_focus(&self.focus).child(
            v_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Quartz"),
                )
                .child(
                    div()
                        .id("about-status")
                        .role(Role::Status)
                        .aria_label(status.clone())
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(
                    Button::new("open-about")
                        .small()
                        .label("About Quartz")
                        .on_click(cx.listener(|this, _, window, cx| this.open(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| AboutDialogDemo {
        focus: cx.focus_handle(),
        last: None,
    });
    // The Kit's Root wraps the view after `build`: open the dialog once it does.
    let demo = view.downgrade();
    window.defer(cx, move |window, cx| {
        demo.update(cx, |demo, cx| demo.open(window, cx)).ok();
    });
    view.into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "about-dialog",
        title: "About dialog",
        subject: Subject::Template("about-dialog"),
        size: (720, 520),
        source: include_str!("about_dialog.rs"),
        build,
    }
}
