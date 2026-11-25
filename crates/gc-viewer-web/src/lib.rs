//! Browser host of the viewer: a wasm32 `cdylib` that opens the viewer through GPUI's web platform.
//!
//! The page loads the `wasm-bindgen` output and calls [`start`]; `scripts/build-web.sh` assembles
//! the site. GPUI draws into a canvas it appends to `<body>`. Icons are downloaded on demand from
//! `assets/icons/` next to the page (see `icons`), the card previews from `assets/thumbs/`
//! (through GPUI's fetch client), and the fonts are embedded because a browser gives GPUI no
//! system fonts.
//!
//! On native targets the crate is empty: it stays a buildable workspace member.
#![cfg(target_family = "wasm")]

mod icons;

use std::borrow::Cow;

use gc_showcase::gpui_kit::base::Root;
use gc_showcase::gpui_kit::component::{Theme, ThemeMode};
use gc_showcase::gpui_kit::{self, AppContext as _, TitlebarOptions, WindowOptions};
use gc_viewer::{Thumbnails, Viewer};
use wasm_bindgen::prelude::*;

/// The UI family: IBM Plex Sans in four weights (licence in `fonts/LICENSE-IBM-PLEX`).
const UI_FONT: &str = "IBM Plex Sans";

/// IBM Plex Sans Regular, Medium, SemiBold and Bold; DejaVu Sans and Sans Bold as the base family,
/// because GPUI resolves its system UI font before the theme names Plex and panics without a face
/// for it; DejaVu Sans Mono for code (licence in `fonts/LICENSE`).
const FONTS: [&[u8]; 7] = [
    include_bytes!("../fonts/IBMPlexSans-400.ttf"),
    include_bytes!("../fonts/IBMPlexSans-500.ttf"),
    include_bytes!("../fonts/IBMPlexSans-600.ttf"),
    include_bytes!("../fonts/IBMPlexSans-700.ttf"),
    include_bytes!("../fonts/DejaVuSans.ttf"),
    include_bytes!("../fonts/DejaVuSans-Bold.ttf"),
    include_bytes!("../fonts/DejaVuSansMono.ttf"),
];

/// Opens the viewer in the page. Host duties as `gc-showcase` documents them: init the Kit,
/// select the theme, open the (one, page-filling) window, and wrap the viewer in the Kit's `Root`.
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
                .add_fonts(FONTS.iter().map(|font| Cow::Borrowed(*font)).collect())
                .expect("the embedded fonts load");
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Light, None, cx);
            // The theme modes name no family, so switching modes keeps it.
            Theme::update(cx, |theme| theme.font_family = UI_FONT.into());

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
                        thumbnails,
                        window,
                        cx,
                    )
                });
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
