//! `gpc-viewer`: the viewer in a native window, an external `gpc` command (`gpc viewer`).
//!
//! `gpc-viewer describe` prints its `CommandManifest`; `gpc-viewer [--theme light|dark]` opens one
//! window listing every template and component showcase with the selected one live. The process
//! exits when the window closes.

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

use clap::{Parser, Subcommand, ValueEnum};
use gc_contract::{
    CommandManifest, ErrorCode, ExitCodeDoc, GpcError, OptionManifest, OptionType, exit,
};
use gc_showcase::gpui_kit::base::Root;
use gc_showcase::gpui_kit::component::{Theme, ThemeMode};
use gc_showcase::gpui_kit::{
    self, AppContext as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use gc_viewer::Viewer;

/// Logical size of the window.
const WINDOW_SIZE: (f32, f32) = (1280., 800.);

#[derive(Parser)]
#[command(
    name = "gpc-viewer",
    version,
    about = "Browse the templates and component showcases in one window",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Theme mode the window starts in; the status bar switches it.
    #[arg(long, value_enum, default_value_t = ThemeArg::Light)]
    theme: ThemeArg,
}

#[derive(Subcommand)]
enum Command {
    /// Print this command's manifest (`CommandManifest`) as JSON.
    Describe,
}

#[derive(Clone, Copy, ValueEnum)]
enum ThemeArg {
    Light,
    Dark,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("gpc-viewer: {err}");
            ExitCode::from(err.code.exit_code() as u8)
        }
    }
}

fn run(cli: Cli) -> Result<(), GpcError> {
    if let Some(Command::Describe) = cli.command {
        let manifest = serde_json::to_string_pretty(&describe())
            .map_err(|err| GpcError::new(ErrorCode::Unknown, err.to_string()))?;
        println!("{manifest}");
        return Ok(());
    }
    open(cli.theme)
}

/// Runs the windowed app until the window closes. Host duties as `gc-showcase` documents them:
/// init the Kit, select the theme, open the window, and wrap the viewer in the Kit's `Root`.
fn open(theme: ThemeArg) -> Result<(), GpcError> {
    let failure: Rc<RefCell<Option<GpcError>>> = Rc::default();
    let failed = failure.clone();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let mode = match theme {
                ThemeArg::Light => ThemeMode::Light,
                ThemeArg::Dark => ThemeMode::Dark,
            };
            Theme::change(mode, None, cx);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(
                    size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)),
                    cx,
                )),
                titlebar: Some(TitlebarOptions {
                    title: Some(gc_viewer::TITLE.into()),
                    ..Default::default()
                }),
                app_id: Some("gpc-viewer".to_owned()),
                ..Default::default()
            };
            // Without a display server GPUI's Linux platform falls back to headless windows,
            // which nobody would see: fail instead of running invisibly.
            let opened = if cx.compositor_name() == "headless" {
                Err(GpcError::new(
                    ErrorCode::DisplayUnavailable,
                    "cannot open the viewer: no display server (set DISPLAY or WAYLAND_DISPLAY)",
                ))
            } else {
                cx.open_window(options, |window, cx| {
                    let viewer = cx.new(|cx| Viewer::new(gc_gallery::all, window, cx));
                    cx.new(|cx| Root::new(viewer, window, cx))
                })
                .map(drop)
                .map_err(|err| {
                    GpcError::new(
                        ErrorCode::Unknown,
                        format!("cannot open the viewer window: {err:#}"),
                    )
                })
            };
            match opened {
                Ok(()) => {
                    cx.on_window_closed(|cx, _| cx.quit()).detach();
                    cx.activate(true);
                }
                Err(err) => {
                    *failed.borrow_mut() = Some(err);
                    // Quit from the event loop: a quit requested before it starts is lost.
                    cx.spawn(async |cx| cx.update(|cx| cx.quit())).detach();
                }
            }
        });
    match failure.take() {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn describe() -> CommandManifest {
    CommandManifest {
        name: "viewer".to_owned(),
        description: "Open one window that lists every template and component showcase and shows the selected one live, to click and type into.".to_owned(),
        arguments: Vec::new(),
        options: vec![OptionManifest {
            flag: "--theme <mode>".to_owned(),
            kind: OptionType::Enum,
            choices: vec!["light".to_owned(), "dark".to_owned()],
            default: Some("light".to_owned()),
            description: "Theme mode the window starts in; the status bar switches it."
                .to_owned(),
        }],
        json: false,
        response_types: Vec::new(),
        examples: vec!["gpc viewer".to_owned(), "gpc viewer --theme dark".to_owned()],
        exit_codes: vec![
            ExitCodeDoc {
                code: exit::OK,
                when: "The manifest was printed, or the window was closed.".to_owned(),
            },
            ExitCodeDoc {
                code: exit::FAILED,
                when: "No display server (ERR_DISPLAY_UNAVAILABLE), or the window could not be opened."
                    .to_owned(),
            },
            ExitCodeDoc {
                code: exit::USAGE,
                when: "The arguments were not understood.".to_owned(),
            },
        ],
        external: true,
    }
}
