use std::{ffi::OsString, io::Write as _, path::PathBuf, process::ExitCode};

use clap::{
    Arg, ArgAction, Command,
    error::{ContextKind, ContextValue, ErrorKind},
};
use gc_contract::{
    ArgumentManifest, CommandManifest, Envelope, ErrorCode, ExitCodeDoc, GpcError, OptionManifest,
    OptionType, RenderListData, ResponseType, Suggestion, ThemeChoice,
};
use gc_showcase::Registry;

use crate::{RenderOptions, RenderPack, render};

fn command() -> Command {
    Command::new("render")
        .bin_name("gpc-render")
        .about("Render a GPUI Kit showcase to a PNG without a display; describe prints the command manifest")
        .disable_help_subcommand(true)
        .subcommand_negates_reqs(true)
        .args_conflicts_with_subcommands(true)
        .subcommand(Command::new("describe").about("Print the command manifest as JSON"))
        .arg(Arg::new("id").required_unless_present_any(["list", "check", "check-pack-file"])
            .help("Showcase id; omitted when listing or checking a theme"))
        .arg(Arg::new("list").long("list").action(ArgAction::SetTrue)
            .conflicts_with_all(["id", "out", "theme", "pack", "pack-file", "check", "check-pack-file"])
            .help("List showcase metadata instead of rendering"))
        .arg(Arg::new("out").long("out").value_name("path")
            .value_parser(clap::value_parser!(PathBuf))
            .help("Destination PNG; defaults to out/<id>-<theme>.png under the current directory"))
        .arg(Arg::new("theme").long("theme").value_name("light|dark")
            .value_parser(["light", "dark"]).default_value("light")
            .help("Theme selected before building the showcase"))
        .arg(Arg::new("pack").long("pack").value_name("id")
            .conflicts_with("pack-file")
            .help("Registered theme to apply instead of the Kit's built-in theme"))
        .arg(Arg::new("pack-file").long("pack-file").value_name("path")
            .help("GPUI Kit theme file to apply instead of a registered theme"))
        .arg(Arg::new("check-pack-file").long("check-pack-file").value_name("path")
            .conflicts_with_all(["id", "out", "theme", "pack", "pack-file", "check", "json"])
            .help("Check a theme file's resolved contrast and fonts in both modes; text output"))
        .arg(Arg::new("check").long("check").action(ArgAction::SetTrue).requires("pack")
            .conflicts_with_all(["id", "out", "theme", "json"])
            .help("Check --pack instead of rendering; text output"))
        .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)
            .help("Print the typed JSON response, including errors"))
}

/// Describe the same argument definitions used by [`main_with`].
pub fn describe() -> CommandManifest {
    let mut command = command();
    command.build();
    let arguments = command
        .get_positionals()
        .map(|arg| ArgumentManifest {
            name: arg.get_id().to_string(),
            required: arg.is_required_set(),
            variadic: arg
                .get_num_args()
                .is_some_and(|range| range.max_values() > 1),
            description: arg.get_help().map(ToString::to_string).unwrap_or_default(),
        })
        .collect();
    let options = command
        .get_arguments()
        .filter_map(|arg| {
            let long = arg.get_long()?;
            let takes_value = arg.get_action().takes_values();
            let choices: Vec<String> = if takes_value {
                arg.get_value_parser()
                    .possible_values()
                    .map(|values| values.map(|value| value.get_name().to_owned()).collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let kind = if !takes_value {
                OptionType::Boolean
            } else if !choices.is_empty() {
                OptionType::Enum
            } else {
                OptionType::String
            };
            let value_name = arg
                .get_value_names()
                .and_then(|names| names.first())
                .map(|name| name.as_str())
                .unwrap_or("value");
            Some(OptionManifest {
                flag: if takes_value {
                    format!("--{long} <{value_name}>")
                } else {
                    format!("--{long}")
                },
                kind,
                choices,
                default: arg
                    .get_default_values()
                    .first()
                    .map(|value| value.to_string_lossy().into_owned()),
                description: arg.get_help().map(ToString::to_string).unwrap_or_default(),
            })
        })
        .collect();
    CommandManifest {
        name: command.get_name().to_owned(),
        description: command.get_about().map(ToString::to_string).unwrap_or_default(),
        arguments, options,
        json: command.get_arguments().any(|arg| arg.get_long() == Some("json")),
        response_types: vec![ResponseType::RenderList, ResponseType::Render],
        examples: vec![
            "gpc-render describe".into(),
            "gpc-render --list --json".into(),
            "gpc-render <id> --json".into(),
            "gpc-render <id> --out preview.png --theme dark --json".into(),
            "gpc-render <id> --pack <theme-id> --theme dark --json".into(),
            "gpc-render <id> --pack-file themes/custom.json --json".into(),
            "gpc-render --check-pack-file themes/custom.json".into(),
            "gpc-render --check --pack <theme-id>".into(),
        ],
        exit_codes: vec![
            ExitCodeDoc { code: 0, when: "Command answered".into() },
            ExitCodeDoc { code: 1, when: "Unknown showcase or theme, invalid theme or failed conformance, unavailable renderer, failed drawing/readback, or failed output write".into() },
            ExitCodeDoc { code: 2, when: "Missing or invalid arguments".into() },
        ],
        external: true,
    }
}

/// Serve the external `gpc-render` CLI using the caller's showcase and theme registries.
pub fn main_with(registry: Registry, themes: &[gc_themes::Theme]) -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    let json = args
        .iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == "--json");
    let result = execute(args, registry, themes);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let exit = ExitCode::from(error.code.exit_code() as u8);
            if json {
                if let Err(write_error) = print_json(&error.into_envelope()) {
                    eprintln!("{write_error}");
                }
            } else {
                eprintln!("{error}");
                for suggestion in &error.suggestions {
                    eprintln!("  {}: {}", suggestion.name, suggestion.reason);
                }
            }
            exit
        }
    }
}

fn execute(
    args: Vec<OsString>,
    registry: Registry,
    themes: &[gc_themes::Theme],
) -> Result<(), GpcError> {
    let matches = match command().try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            return print_text(&error.to_string());
        }
        Err(error) => {
            let missing_value = matches!(error.get(ContextKind::InvalidValue), Some(ContextValue::String(value)) if value.is_empty());
            let code = if missing_value
                || matches!(
                    error.kind(),
                    ErrorKind::MissingRequiredArgument
                        | ErrorKind::MissingSubcommand
                        | ErrorKind::TooFewValues
                ) {
                ErrorCode::MissingArgument
            } else {
                ErrorCode::InvalidArgument
            };
            return Err(GpcError::new(code, error.to_string()));
        }
    };
    if matches.subcommand_name() == Some("describe") {
        return print_json(&describe());
    }
    let json = matches.get_flag("json");
    let showcases = registry();
    if matches.get_flag("list") {
        if json {
            return print_json(&Envelope::new(
                ResponseType::RenderList,
                RenderListData {
                    showcases: showcases.iter().map(|showcase| showcase.meta()).collect(),
                },
                env!("CARGO_PKG_VERSION"),
            ));
        }
        let mut stdout = std::io::stdout().lock();
        for showcase in &showcases {
            writeln!(stdout, "{}\t{}", showcase.id, showcase.title).map_err(output_error)?;
        }
        return Ok(());
    }
    let source;
    let pack = if let Some(id) = matches.get_one::<String>("pack") {
        let theme = themes.iter().find(|theme| theme.id == id).ok_or_else(|| {
            let mut nearest: Vec<_> = themes
                .iter()
                .map(|theme| (strsim::levenshtein(id, theme.id), theme.id))
                .collect();
            nearest.sort_unstable();
            GpcError::new(ErrorCode::UnknownTheme, format!("Unknown theme '{id}'"))
                .with_suggestions(
                    nearest
                        .into_iter()
                        .take(3)
                        .map(|(_, name)| Suggestion {
                            name: name.to_owned(),
                            reason: "Nearest theme id".into(),
                        })
                        .collect(),
                )
        })?;
        RenderPack::Source {
            source: theme.source,
            label: theme.id,
        }
    } else if let Some(path) = matches.get_one::<String>("pack-file")
        .or_else(|| matches.get_one::<String>("check-pack-file")) {
        source = std::fs::read_to_string(path).map_err(|error| {
            GpcError::new(
                ErrorCode::InvalidArgument,
                format!("Reading theme file '{path}': {error}"),
            )
        })?;
        RenderPack::Source {
            source: &source,
            label: path,
        }
    } else {
        RenderPack::BuiltIn
    };
    if matches.get_flag("check") || matches.contains_id("check-pack-file") {
        if let RenderPack::Source { source, label } = pack {
            crate::conformance::check_pack(source, label)?;
            return print_text(&format!("PASS {label}: light and dark contrast/fonts\n"));
        }
        return Err(GpcError::new(ErrorCode::MissingArgument, "Checking requires a theme"));
    }
    let id = matches.get_one::<String>("id").ok_or_else(|| {
        GpcError::new(
            ErrorCode::MissingArgument,
            "A showcase id or --list is required",
        )
    })?;
    let showcase = showcases
        .iter()
        .find(|showcase| showcase.id == id)
        .ok_or_else(|| {
            let mut nearest: Vec<_> = showcases
                .iter()
                .map(|showcase| (strsim::levenshtein(id, showcase.id), showcase.id))
                .collect();
            nearest.sort_unstable();
            GpcError::new(
                ErrorCode::UnknownShowcase,
                format!("Unknown showcase '{id}'"),
            )
            .with_suggestions(
                nearest
                    .into_iter()
                    .take(3)
                    .map(|(_, name)| Suggestion {
                        name: name.to_owned(),
                        reason: "Nearest showcase id".into(),
                    })
                    .collect(),
            )
        })?;
    let theme_name = matches
        .get_one::<String>("theme")
        .map(String::as_str)
        .unwrap_or("light");
    let theme = match theme_name {
        "light" => ThemeChoice::Light,
        "dark" => ThemeChoice::Dark,
        _ => {
            return Err(GpcError::new(
                ErrorCode::InvalidArgument,
                "Theme must be light or dark",
            ));
        }
    };
    let out = matches
        .get_one::<PathBuf>("out")
        .cloned()
        .unwrap_or_else(|| PathBuf::from("out").join(format!("{id}-{theme_name}.png")));
    let data = render(showcase, &RenderOptions { theme, pack, out })?;
    if json {
        print_json(&Envelope::new(
            ResponseType::Render,
            data,
            env!("CARGO_PKG_VERSION"),
        ))
    } else {
        print_text(&format!(
            "{}\t{}x{}\tscale={}\n",
            data.path, data.width, data.height, data.scale
        ))
    }
}

fn print_json(value: &impl serde::Serialize) -> Result<(), GpcError> {
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, value).map_err(output_error)?;
    writeln!(stdout).map_err(output_error)
}

fn print_text(text: &str) -> Result<(), GpcError> {
    std::io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(output_error)
}

fn output_error(error: impl std::fmt::Display) -> GpcError {
    GpcError::new(ErrorCode::WriteFailed, format!("Writing stdout: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_flags_are_exclusive_and_checks_do_not_require_showcases() {
        for args in [
            vec!["gpc-render", "sample", "--pack", "x", "--pack-file", "x.json"],
            vec!["gpc-render", "--list", "--pack", "x"],
            vec!["gpc-render", "sample", "--check-pack-file", "x.json"],
            vec!["gpc-render", "--check", "--pack", "x", "--json"],
        ] {
            assert_eq!(command().try_get_matches_from(args).unwrap_err().kind(), ErrorKind::ArgumentConflict);
        }
        for args in [
            vec!["gpc-render", "--check-pack-file", "x.json"],
            vec!["gpc-render", "--check", "--pack", "x"],
            vec!["gpc-render", "sample", "--pack-file", "x.json"],
        ] {
            assert!(command().try_get_matches_from(args).is_ok());
        }
    }

    #[test]
    fn manifest_includes_theme_options() {
        let manifest = describe();
        for flag in ["--pack <id>", "--pack-file <path>", "--check-pack-file <path>", "--check"] {
            assert!(manifest.options.iter().any(|option| option.flag == flag));
        }
    }
}
