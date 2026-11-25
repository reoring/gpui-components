//! Browser host of the viewer: a wasm32 `cdylib` that opens the viewer through GPUI's web platform.
//!
//! The page loads the `wasm-bindgen` output and calls [`start`]; `scripts/build-web.sh` assembles
//! the site. GPUI draws into a canvas it appends to `<body>`. Icons are downloaded on demand from
//! `assets/icons/` next to the page (see `icons`), and the fonts are embedded because a browser
//! gives GPUI no system fonts.
//!
//! On native targets the crate is empty: it stays a buildable workspace member.
#![cfg(target_family = "wasm")]

mod icons;

use std::borrow::Cow;

use gc_showcase::gpui_kit::base::Root;
use gc_showcase::gpui_kit::component::{Theme, ThemeMode};
use gc_showcase::gpui_kit::{self, AppContext as _, TitlebarOptions, WindowOptions};
use gc_viewer::Viewer;
use wasm_bindgen::prelude::*;

/// DejaVu Sans, Sans Bold and Sans Mono (licence in `fonts/LICENSE`): without fonts GPUI's text
/// system has nothing to shape with and the app panics.
const FONTS: [&[u8]; 3] = [
    include_bytes!("../fonts/DejaVuSans.ttf"),
    include_bytes!("../fonts/DejaVuSans-Bold.ttf"),
    include_bytes!("../fonts/DejaVuSansMono.ttf"),
];

/// Opens the viewer in the page. Host duties as `gc-showcase` documents them: init the Kit,
/// select the theme, open the (one, page-filling) window, and wrap the viewer in the Kit's `Root`.
#[wasm_bindgen]
pub fn start() -> Result<(), JsValue> {
    gpui_kit::platform::web_init();
    let (icons, icon_ready) = icons::WebIcons::new(page_directory()?);
    gpui_kit::platform::single_threaded_web()
        .with_assets(icons)
        .run(move |cx| {
            cx.text_system()
                .add_fonts(FONTS.iter().map(|font| Cow::Borrowed(*font)).collect())
                .expect("the embedded DejaVu fonts load");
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
                let viewer = cx.new(|cx| Viewer::new(gc_gallery::all, window, cx));
                cx.new(|cx| Root::new(viewer, window, cx))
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
