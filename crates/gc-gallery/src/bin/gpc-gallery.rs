//! `gpc-gallery`: the windowed showcase viewer, an external `gpc` command (`gpc gallery <id>`).
//!
//! `gpc-gallery describe` prints its `CommandManifest`, `gpc-gallery --list` prints one
//! `id<TAB>kind<TAB>title` line per showcase, and `gpc-gallery <id> [--theme light|dark] [--pack id]`
//! opens the showcase in one window of its logical size; the process exits when the window closes.
//! On Unix, `--drive` explicitly exposes that window to Drive for the life of the app.

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

use clap::{Parser, Subcommand, ValueEnum};
use gc_contract::{
    ArgumentManifest, CommandManifest, ErrorCode, ExitCodeDoc, GpcError, OptionManifest,
    OptionType, Suggestion, exit,
};
use gc_showcase::gpui_kit::base::Root;
use gc_showcase::gpui_kit::component::{Theme, ThemeMode};
use gc_showcase::gpui_kit::{
    self, AppContext as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use gc_showcase::{Showcase, Subject};

/// How many ids an unknown-id error suggests.
const SUGGESTIONS: usize = 3;

#[derive(Parser)]
#[command(
    name = "gpc-gallery",
    version,
    about = "Open a GPUI Kit showcase in a window",
    args_conflicts_with_subcommands = true,
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Id of the showcase to open (see --list).
    #[arg(conflicts_with = "list")]
    id: Option<String>,
    /// Print one `id<TAB>kind<TAB>title` line per showcase.
    #[arg(long)]
    list: bool,
    /// Theme mode the showcase is drawn in.
    #[arg(long, value_enum, default_value_t = ThemeArg::Light)]
    theme: ThemeArg,
    /// Registered theme to use instead of the Kit's built-in theme.
    #[arg(long, conflicts_with = "list")]
    pack: Option<String>,
    /// Let agents read and operate this window through its local Drive socket.
    #[cfg(unix)]
    #[arg(long, conflicts_with = "list")]
    drive: bool,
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
            eprintln!("gpc-gallery: {err}");
            for suggestion in &err.suggestions {
                eprintln!("  {}  ({})", suggestion.name, suggestion.reason);
            }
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
    let showcases = gc_gallery::all();
    if cli.list {
        for showcase in &showcases {
            println!(
                "{}\t{}\t{}",
                showcase.id,
                subject_name(showcase.subject),
                showcase.title
            );
        }
        return Ok(());
    }
    let id = cli.id.ok_or_else(|| {
        GpcError::new(
            ErrorCode::MissingArgument,
            "a showcase id is required (see --list)",
        )
    })?;
    let showcase = find(showcases, &id)?;
    let pack = cli
        .pack
        .map(|id| {
            gc_themes::THEMES
                .iter()
                .find(|theme| theme.id == id)
                .map(|theme| theme.source)
                .ok_or_else(|| {
                    GpcError::new(ErrorCode::UnknownTheme, format!("Unknown theme '{id}'"))
                })
        })
        .transpose()?;
    open(
        showcase,
        cli.theme,
        pack,
        #[cfg(unix)]
        cli.drive,
    )
}

fn subject_name(subject: Subject) -> &'static str {
    match subject {
        Subject::Component(_) => "component",
        Subject::Template(_) => "template",
    }
}

/// The showcase called `id`, or `ERR_UNKNOWN_SHOWCASE` with the nearest ids.
fn find(showcases: Vec<Showcase>, id: &str) -> Result<Showcase, GpcError> {
    let mut ranked: Vec<(usize, &'static str)> = showcases
        .iter()
        .map(|showcase| (strsim::levenshtein(id, showcase.id), showcase.id))
        .collect();
    ranked.sort();
    let suggestions = ranked
        .into_iter()
        .take(SUGGESTIONS)
        .map(|(distance, name)| Suggestion {
            name: name.to_owned(),
            reason: format!("edit distance {distance}"),
        })
        .collect();
    showcases
        .into_iter()
        .find(|showcase| showcase.id == id)
        .ok_or_else(|| {
            GpcError::new(ErrorCode::UnknownShowcase, format!("no showcase `{id}`"))
                .with_suggestions(suggestions)
        })
}

/// Runs the windowed app until the showcase's window closes. Host duties as `gc-showcase`
/// documents them: init the Kit, select the theme, open a window of the showcase's size, and
/// wrap the built view in the Kit's `Root`.
fn open(
    showcase: Showcase,
    theme: ThemeArg,
    pack: Option<&'static str>,
    #[cfg(unix)] drive: bool,
) -> Result<(), GpcError> {
    let failure: Rc<RefCell<Option<GpcError>>> = Rc::default();
    let failed = failure.clone();
    #[cfg(unix)]
    let serving = Rc::new(RefCell::new(None::<gc_drive_socket::Serving>));
    #[cfg(unix)]
    let drive_server = serving.clone();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let mode = match theme {
                ThemeArg::Light => ThemeMode::Light,
                ThemeArg::Dark => ThemeMode::Dark,
            };
            if let Some(source) = pack {
                let result = cx.text_system().add_fonts(gc_themes::fonts())
                    .map_err(|err| GpcError::new(ErrorCode::ThemeInvalid, format!("Cannot load fonts: {err:#}")))
                    .and_then(|()| gc_showcase::apply_theme(source, mode, None, cx));
                if let Err(error) = result {
                    *failed.borrow_mut() = Some(error);
                    cx.spawn(async |cx| cx.update(|cx| cx.quit())).detach();
                    return;
                }
            } else {
                Theme::change(mode, None, cx);
            }

            let (width, height) = showcase.size;
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(
                    None,
                    size(px(width as f32), px(height as f32)),
                    cx,
                )),
                titlebar: Some(TitlebarOptions {
                    title: Some(showcase.title.into()),
                    ..Default::default()
                }),
                app_id: Some("gpc-gallery".to_owned()),
                ..Default::default()
            };
            // Without a display server GPUI's Linux platform falls back to headless windows,
            // which nobody would see: fail instead of running invisibly.
            let opened = if cx.compositor_name() == "headless" {
                Err(GpcError::new(
                    ErrorCode::DisplayUnavailable,
                    format!(
                        "cannot open a window for `{}`: no display server (set DISPLAY or WAYLAND_DISPLAY)",
                        showcase.id
                    ),
                ))
            } else {
                cx.open_window(options, |window, cx| {
                    let view = (showcase.build)(window, cx);
                    cx.new(|cx| Root::new(view, window, cx))
                })
                .map(drop)
                .map_err(|err| {
                    GpcError::new(
                        ErrorCode::Unknown,
                        format!("cannot open a window for `{}`: {err:#}", showcase.id),
                    )
                })
            };
            #[cfg(unix)]
            let opened = opened.and_then(|()| {
                if drive {
                    let listener = gc_drive_socket::serve(
                        gc_drive::Bridge::new("gpc-gallery", gc_drive::AllowAll),
                        cx,
                    )?;
                    eprintln!("gpc-gallery: Drive socket {}", listener.path().display());
                    *drive_server.borrow_mut() = Some(listener);
                }
                Ok(())
            });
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
        name: "gallery".to_owned(),
        description: "Open a showcase (component variants or a page template) in a window, for a person to look at and try.".to_owned(),
        arguments: vec![ArgumentManifest {
            name: "id".to_owned(),
            required: false,
            variadic: false,
            description: "Showcase id to open; omit with --list.".to_owned(),
        }],
        options: vec![
            OptionManifest {
                flag: "--list".to_owned(),
                kind: OptionType::Boolean,
                choices: Vec::new(),
                default: None,
                description: "Print one `id<TAB>kind<TAB>title` line per showcase.".to_owned(),
            },
            OptionManifest {
                flag: "--theme <mode>".to_owned(),
                kind: OptionType::Enum,
                choices: vec!["light".to_owned(), "dark".to_owned()],
                default: Some("light".to_owned()),
                description: "Theme mode the showcase is drawn in.".to_owned(),
            },
            OptionManifest {
                flag: "--pack <id>".to_owned(),
                kind: OptionType::Enum,
                choices: gc_themes::THEMES.iter().map(|theme| theme.id.to_owned()).collect(),
                default: None,
                description: "Registered theme to apply to the whole window.".to_owned(),
            },
            #[cfg(unix)]
            OptionManifest {
                flag: "--drive".to_owned(),
                kind: OptionType::Boolean,
                choices: Vec::new(),
                default: None,
                description: "Let agents read and operate this window through a local Drive socket."
                    .to_owned(),
            },
        ],
        json: false,
        response_types: Vec::new(),
        examples: vec![
            "gpc gallery --list".to_owned(),
            "gpc gallery settings-page --theme dark".to_owned(),
            "gpc gallery document-workspace --pack quartz".to_owned(),
        ],
        exit_codes: vec![
            ExitCodeDoc {
                code: exit::OK,
                when: "The list was printed, or the window was closed.".to_owned(),
            },
            ExitCodeDoc {
                code: exit::FAILED,
                when: "Unknown showcase or theme, invalid theme, no display server, or the window could not be opened."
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

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn unknown_id_suggests_the_nearest_ids_first() {
        let Err(err) = find(gc_gallery::all(), "buton-variant") else {
            panic!("`buton-variant` is not a showcase id");
        };
        assert_eq!(err.code, gc_contract::ErrorCode::UnknownShowcase);
        assert_eq!(err.suggestions[0].name, "button-variants");
    }
}
