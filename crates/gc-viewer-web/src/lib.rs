//! Browser host of the viewer: a wasm32 `cdylib` that opens the viewer through GPUI's web platform.
//!
//! The page loads the `wasm-bindgen` output and calls [`start`]; `scripts/build-web.sh` assembles
//! the site. GPUI draws into a canvas it appends to `<body>`. Icons are downloaded on demand from
//! `assets/icons/` next to the page (see `icons`), the card previews from `assets/thumbs/`
//! (through GPUI's fetch client), and the font bundle of `gc-themes` is embedded because a
//! browser gives GPUI no system fonts.
//!
//! On native targets the crate is empty: it stays a buildable workspace member.
#![cfg(target_family = "wasm")]

mod icons;

use gc_showcase::gpui_kit::base::Root;
use gc_showcase::gpui_kit::component::{Theme, ThemeMode};
use gc_showcase::gpui_kit::{
    self, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TitlebarOptions, Window, WindowOptions, div,
};
use gc_viewer::{Thumbnails, Viewer};
use wasm_bindgen::prelude::*;

/// Finishes keyboard dispatch after the viewer's actions and bubbling key handlers.
struct WebRoot {
    viewer: Entity<Viewer>,
}

impl Render for WebRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_key_down(|event, _, cx| {
                // Kit single-line inputs emit PressEnter and propagate the action. In GPUI web
                // 0.3.9, an unhandled keydown then causes beforeinput to synthesize another,
                // unmodified Enter. Finish only an Enter that already passed through the app:
                // bindings run first, then key handlers bubble here. This lets the platform
                // cancel the DOM default without intercepting IME-deferred input or multiline
                // actions that already consumed the key. See ../UPSTREAM-enter-twice.md.
                if event.keystroke.key == "enter" {
                    cx.stop_propagation();
                }
            })
            .child(self.viewer.clone())
    }
}

/// Opens the viewer in the page. Host duties as `gc-showcase` documents them: register the font
/// bundle, init the Kit, select the theme mode (the viewer applies the default theme in it), open
/// the (one, page-filling) window, and wrap the viewer in the Kit's `Root`.
#[wasm_bindgen]
pub fn start() -> Result<(), JsValue> {
    gpui_kit::platform::web_init();
    let page = page_directory()?;
    let thumbnails = Thumbnails::Url(format!("{page}assets/thumbs/"));
    let (icons, icon_ready) = icons::WebIcons::new(page);
    gpui_kit::platform::single_threaded_web()
        .with_assets(icons)
        .run(move |cx| {
            cx.text_system()
                .add_fonts(gc_themes::fonts())
                .expect("the bundled fonts load");
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Light, None, cx);

            cx.spawn(async move |cx| {
                while icon_ready.recv().await.is_ok() {
                    // Icons tend to finish together: one repaint shows every one that has.
                    while icon_ready.try_recv().is_ok() {}
                    cx.update(|cx| cx.refresh_windows());
                }
            })
            .detach();

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some(gc_viewer::TITLE.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opened = cx.open_window(options, |window, cx| {
                let viewer = cx.new(|cx| {
                    Viewer::new(
                        gc_gallery::all,
                        gc_gallery::component_categories,
                        gc_gallery::theme_board,
                        thumbnails,
                        window,
                        cx,
                    )
                });
                let web_root = cx.new(|_| WebRoot { viewer });
                cx.new(|cx| Root::new(web_root, window, cx))
            });
            match opened {
                Ok(_) => cx.activate(true),
                Err(err) => log::error!("cannot open the viewer window: {err:#}"),
            }
        });
    Ok(())
}

/// The URL of the page's directory, ending in `/`.
fn page_directory() -> Result<String, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no browser window"))?;
    let href = window.location().href()?;
    let end = href.find(['?', '#']).unwrap_or(href.len());
    let directory = href[..end].rfind('/').map_or(end, |slash| slash + 1);
    Ok(href[..directory].to_owned())
}
