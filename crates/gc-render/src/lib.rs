//! Off-screen host for any [`gc_showcase::Registry`].
//!
//! The host uses the Kit's bundled icons, its theme's font, real platform text shaping,
//! and GPUI's headless renderer. Missing glyphs are errors rather than successful images
//! containing tofu. Decorative motion is disabled, and runnable tasks and next-frame
//! callbacks are drained without advancing simulated time before readback. The platform's
//! actual scale (currently 2 on Linux) is reported; it is not a user option.
//!
//! No process-global driver environment is mutated: the library may be called after other
//! threads have started. Mesa's software GL adapter works without overrides on the prototype
//! host. If adapter creation fails, the error includes explicit software-driver setup advice.

mod cli;
pub mod conformance;

pub use cli::{describe, main_with};

use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};

use gc_contract::{ErrorCode, GpcError, RenderData, ThemeChoice};
use gc_showcase::{Showcase, gpui_kit as kit};
use kit::{
    AppContext as _, HeadlessAppContext, PlatformTextSystem,
    base::Root,
    component::{Theme, ThemeMode},
    px, size,
};

/// The Kit's built-in theme, or a theme file with its reported label.
#[derive(Default)]
pub enum RenderPack<'a> {
    /// The Kit's built-in light and dark variants.
    #[default]
    BuiltIn,
    /// A complete theme file and the registered id or caller-supplied path.
    Source { source: &'a str, label: &'a str },
}

/// Rendering mode, theme source, and destination.
pub struct RenderOptions<'a> {
    pub theme: ThemeChoice,
    pub pack: RenderPack<'a>,
    pub out: PathBuf,
}

// Linux's platform constructor owns a real dispatcher. Reuse its text system rather than
// creating another pool of platform threads for each library call.
thread_local! {
    static TEXT_SYSTEM: Arc<dyn PlatformTextSystem> = kit::platform::current_platform(true).text_system();
}

/// Draw a showcase, write its PNG, and return the actual dimensions and absolute path.
///
/// Adapter creation fails with `ERR_RENDER_UNAVAILABLE`; drawing, missing fonts/glyphs,
/// or readback fails with `ERR_RENDER_FAILED`; filesystem/PNG output fails with
/// `ERR_WRITE_FAILED`. Call this on the platform's UI thread (the main thread on macOS).
pub fn render(showcase: &Showcase, options: &RenderOptions<'_>) -> Result<RenderData, GpcError> {
    let renderer = kit::platform::current_headless_renderer()
        .map_err(|error| unavailable(format!("{error:#}")))?
        .ok_or_else(|| unavailable("This platform provides no headless renderer"))?;
    let renderer = RefCell::new(Some(renderer));
    let (image, scale) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut app = HeadlessAppContext::with_platform(
            TEXT_SYSTEM.with(Arc::clone),
            Arc::new(kit::assets::AllAssets),
            move || Ok(renderer.borrow_mut().take()),
        );
        let missing = Rc::new(RefCell::new(Vec::new()));
        let missing_for_callback = missing.clone();
        let _glyph_subscription = app.update(|cx| -> Result<_, GpcError> {
            kit::init(cx);
            cx.text_system()
                .add_fonts(gc_themes::fonts())
                .map_err(|error| failed(format!("Registering bundled fonts: {error:#}")))?;
            let mode = match options.theme {
                ThemeChoice::Light => ThemeMode::Light,
                ThemeChoice::Dark => ThemeMode::Dark,
            };
            match &options.pack {
                RenderPack::BuiltIn => Theme::change(mode, None, cx),
                RenderPack::Source { source, label } => {
                    gc_showcase::apply_theme(source, mode, None, cx).map_err(|error| {
                        GpcError::new(error.code, format!("theme `{label}`: {error}"))
                    })?;
                }
            }
            cx.set_reduce_motion(true);
            Ok(cx.on_missing_glyphs(move |glyphs, _| {
                missing_for_callback
                    .borrow_mut()
                    .extend(glyphs.iter().cloned());
            }))
        })?;
        let handle = app
            .open_window(
                size(px(showcase.size.0 as f32), px(showcase.size.1 as f32)),
                |window, cx| {
                    let view = (showcase.build)(window, cx);
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .map_err(|error| failed(format!("Opening headless window: {error:#}")))?;
        app.run_until_parked();
        // Drawing can start async icon/image loading, which can in turn reveal more
        // content. Redraw after each batch of runnable work, not after an arbitrary sleep.
        // Bound non-settling authors instead of returning a partially loaded image.
        let mut settled = false;
        for _ in 0..64 {
            let callbacks = app
                .update_window(handle.into(), |_, window, cx| {
                    let callbacks = window.simulate_next_frame(cx);
                    window.draw(cx).clear(cx);
                    callbacks
                })
                .map_err(|error| failed(format!("Drawing showcase: {error:#}")))?;
            let ran_task = app.background_executor.tick();
            app.run_until_parked();
            if !ran_task && callbacks == 0 {
                settled = true;
                break;
            }
        }
        if !settled {
            return Err(failed(
                "Showcase did not settle after 64 frames with motion disabled",
            ));
        }
        if !missing.borrow().is_empty() {
            return Err(failed(format!(
                "Font fallback exhausted for glyphs: {:?}",
                missing.borrow()
            )));
        }
        let scale = app
            .update_window(handle.into(), |_, window, _| window.scale_factor())
            .map_err(|error| failed(format!("Reading window scale: {error:#}")))?;
        let image = app
            .capture_screenshot(handle.into())
            .map_err(|error| failed(format!("Reading headless frame: {error:#}")))?;
        Ok((image, scale))
    }))
    .map_err(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        failed(format!("Headless drawing panicked: {message}"))
    })??;

    let path =
        std::path::absolute(&options.out).map_err(|error| write_failed(&options.out, error))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| write_failed(&path, error))?;
    }
    image
        .save_with_format(&path, image::ImageFormat::Png)
        .map_err(|error| write_failed(&path, error))?;
    let path = std::fs::canonicalize(&path).map_err(|error| write_failed(&path, error))?;
    let path = path
        .to_str()
        .ok_or_else(|| write_failed(&path, "Output path is not valid UTF-8"))?;
    Ok(RenderData {
        id: showcase.id.to_owned(),
        path: path.to_owned(),
        width: image.width(),
        height: image.height(),
        scale,
        theme: options.theme,
        pack: match &options.pack {
            RenderPack::BuiltIn => None,
            RenderPack::Source { label, .. } => Some((*label).to_owned()),
        },
    })
}

fn unavailable(message: impl std::fmt::Display) -> GpcError {
    GpcError::new(
        ErrorCode::RenderUnavailable,
        format!(
            "Headless renderer unavailable: {message}. On Linux, install Mesa EGL/GL and start with LIBGL_ALWAYS_SOFTWARE=1 EGL_PLATFORM=surfaceless WGPU_BACKEND=gl; alternatively install lavapipe and set VK_ICD_FILENAMES=/absolute/path/to/lvp_icd.x86_64.json."
        ),
    )
}

fn failed(message: impl Into<String>) -> GpcError {
    GpcError::new(ErrorCode::RenderFailed, message)
}

fn write_failed(path: &std::path::Path, error: impl std::fmt::Display) -> GpcError {
    GpcError::new(
        ErrorCode::WriteFailed,
        format!("Writing '{}': {error}", path.display()),
    )
}
