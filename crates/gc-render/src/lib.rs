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

#[cfg(test)]
mod session_tests;

pub use cli::{describe, main_with};

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gc_contract::{ErrorCode, GpcError, RenderData, ThemeChoice};
use gc_showcase::{Showcase, gpui_kit as kit};
use kit::{
    AnyWindowHandle, App, AppContext as _, HeadlessAppContext, MissingGlyph,
    PlatformHeadlessRenderer, PlatformTextSystem, Subscription, Window,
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

/// A showcase's off-screen window and deterministic clock.
///
/// [`Self::open`] needs no GPU adapter. When a PNG will be wanted, use
/// [`Self::open_for_capture`]: GPUI fixes the renderer and its sprite atlas when the window
/// opens, so a renderer cannot be added later without losing the window's state.
pub struct Session {
    _glyph_subscription: Subscription,
    app: HeadlessAppContext,
    window: AnyWindowHandle,
    missing: Rc<RefCell<Vec<MissingGlyph>>>,
    id: &'static str,
    theme: ThemeChoice,
    pack: Option<String>,
    can_capture: bool,
}

impl Session {
    /// Open a showcase for layout and interaction without creating a renderer.
    pub fn open(
        showcase: &Showcase,
        theme: ThemeChoice,
        pack: &RenderPack<'_>,
    ) -> Result<Self, GpcError> {
        Self::with_renderer(showcase, theme, pack, None)
    }

    /// Open a showcase whose current state can also be captured as a PNG.
    ///
    /// Adapter creation fails with `ERR_RENDER_UNAVAILABLE`. Call this on the platform's UI
    /// thread (the main thread on macOS), as with [`Self::open`].
    pub fn open_for_capture(
        showcase: &Showcase,
        theme: ThemeChoice,
        pack: &RenderPack<'_>,
    ) -> Result<Self, GpcError> {
        let renderer = kit::platform::current_headless_renderer()
            .map_err(|error| unavailable(format!("{error:#}")))?
            .ok_or_else(|| unavailable("This platform provides no headless renderer"))?;
        Self::with_renderer(showcase, theme, pack, Some(renderer))
    }

    fn with_renderer(
        showcase: &Showcase,
        theme: ThemeChoice,
        pack: &RenderPack<'_>,
        renderer: Option<Box<dyn PlatformHeadlessRenderer>>,
    ) -> Result<Self, GpcError> {
        drawing(|| {
            let can_capture = renderer.is_some();
            let renderer = RefCell::new(renderer);
            let mut app = HeadlessAppContext::with_platform(
                TEXT_SYSTEM.with(Arc::clone),
                Arc::new(kit::assets::AllAssets),
                move || Ok(renderer.borrow_mut().take()),
            );
            let missing = Rc::new(RefCell::new(Vec::new()));
            let missing_for_callback = missing.clone();
            let glyph_subscription = app.update(|cx| -> Result<_, GpcError> {
                kit::init(cx);
                cx.text_system()
                    .add_fonts(gc_themes::fonts())
                    .map_err(|error| failed(format!("Registering bundled fonts: {error:#}")))?;
                let mode = match theme {
                    ThemeChoice::Light => ThemeMode::Light,
                    ThemeChoice::Dark => ThemeMode::Dark,
                };
                match pack {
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
            let window = app
                .open_window(
                    size(px(showcase.size.0 as f32), px(showcase.size.1 as f32)),
                    |window, cx| {
                        let view = (showcase.build)(window, cx);
                        cx.new(|cx| Root::new(view, window, cx))
                    },
                )
                .map_err(|error| failed(format!("Opening headless window: {error:#}")))?;
            Ok(Self {
                _glyph_subscription: glyph_subscription,
                app,
                window: window.into(),
                missing,
                id: showcase.id,
                theme,
                pack: match pack {
                    RenderPack::BuiltIn => None,
                    RenderPack::Source { label, .. } => Some((*label).to_owned()),
                },
                can_capture,
            })
        })
    }

    /// Drain runnable work and next-frame callbacks without advancing time.
    ///
    /// A showcase that keeps scheduling frames fails with `ERR_NOT_SETTLED` after 64 frames.
    pub fn settle(&mut self) -> Result<(), GpcError> {
        drawing(|| {
            self.app.run_until_parked();
            // Drawing can start asset loading, which can reveal more content. Draw after
            // each batch of runnable work rather than sleeping or returning a partial frame.
            for _ in 0..64 {
                let callbacks = self
                    .app
                    .update_window(self.window, |_, window, cx| {
                        let callbacks = window.simulate_next_frame(cx);
                        window.draw(cx).clear(cx);
                        callbacks
                    })
                    .map_err(|error| failed(format!("Drawing showcase: {error:#}")))?;
                let ran_task = self.app.background_executor.tick();
                self.app.run_until_parked();
                if !ran_task && callbacks == 0 {
                    return Ok(());
                }
            }
            Err(GpcError::new(
                ErrorCode::NotSettled,
                "Showcase did not settle after 64 frames with motion disabled",
            ))
        })
    }

    /// Advance simulated time, not wall-clock time. Call [`Self::settle`] afterwards.
    pub fn advance(&mut self, by: Duration) {
        self.app.advance_clock(by);
    }

    /// Give a caller the existing window without implicitly drawing or advancing time.
    pub fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R, GpcError> {
        drawing(|| {
            self.app
                .update_window(self.window, |_, window, cx| f(window, cx))
                .map_err(|error| failed(format!("Updating headless window: {error:#}")))
        })
    }

    /// Write the settled frame as a PNG, rejecting missing glyphs instead of drawing tofu.
    pub fn capture(&mut self, out: &Path) -> Result<RenderData, GpcError> {
        if !self.can_capture {
            return Err(GpcError::new(
                ErrorCode::RenderUnavailable,
                "Session was opened without a renderer; use Session::open_for_capture",
            ));
        }
        let (image, scale) = drawing(|| {
            if !self.missing.borrow().is_empty() {
                return Err(failed(format!(
                    "Font fallback exhausted for glyphs: {:?}",
                    self.missing.borrow()
                )));
            }
            let scale = self
                .app
                .update_window(self.window, |_, window, _| window.scale_factor())
                .map_err(|error| failed(format!("Reading window scale: {error:#}")))?;
            let image = self
                .app
                .capture_screenshot(self.window)
                .map_err(|error| failed(format!("Reading headless frame: {error:#}")))?;
            Ok((image, scale))
        })?;
        let path = std::path::absolute(out).map_err(|error| write_failed(out, error))?;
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
            id: self.id.to_owned(),
            path: path.to_owned(),
            width: image.width(),
            height: image.height(),
            scale,
            theme: self.theme,
            pack: self.pack.clone(),
        })
    }
}

/// Draw a showcase, write its PNG, and return the actual dimensions and absolute path.
///
/// Unlike Drive's [`Session::settle`], this retains the renderer's original `ERR_RENDER_FAILED`
/// for a showcase that never settles.
pub fn render(showcase: &Showcase, options: &RenderOptions<'_>) -> Result<RenderData, GpcError> {
    let mut session = Session::open_for_capture(showcase, options.theme, &options.pack)?;
    session.settle().map_err(|mut error| {
        if error.code == ErrorCode::NotSettled {
            error.code = ErrorCode::RenderFailed;
        }
        error
    })?;
    session.capture(&options.out)
}

fn drawing<R>(f: impl FnOnce() -> Result<R, GpcError>) -> Result<R, GpcError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        failed(format!("Headless drawing panicked: {message}"))
    })?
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
