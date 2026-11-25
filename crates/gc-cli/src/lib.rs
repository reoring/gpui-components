//! Toolkit-free `gpc` commands and the sibling executable protocol.
mod commands;
mod external;
mod templates;
mod text;
mod themes;

use clap::error::ErrorKind;
use gc_contract::{
    ComponentListData, ComponentSummary, Envelope, ErrorCode, GpcError, KIT_VERSION, Manifest,
    ResponseType, SearchDomain, SearchHit, Subject,
};
use serde::Serialize;
use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
};

const CATALOG: &str = include_str!("../../../catalog/gpui-component.json");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Execute arguments including argv[0]. External arguments and exit status pass through unchanged.
pub fn run(args: Vec<OsString>) -> Result<i32, GpcError> {
    let builtins = commands::builtins();
    let directory = external::directory()?;
    if let Some(name) = args
        .get(1)
        .and_then(|name| name.to_str())
        .filter(|name| !name.starts_with('-'))
    {
        if !builtins
            .iter()
            .any(|builtin| builtin.command.get_name() == name)
        {
            if let Some(path) = external::sibling(&directory, name) {
                return external::dispatch(&path, &args[2..]);
            }
            let siblings = external::siblings(&directory)?;
            let names = builtins
                .iter()
                .map(|builtin| builtin.command.get_name())
                .chain(siblings.iter().map(|(name, _)| name.as_str()));
            return Err(GpcError::new(
                ErrorCode::UnknownCommand,
                format!("Unknown command: {name}"),
            )
            .with_suggestions(gc_catalog::nearest_names(name, names)));
        }
    }
    let matches = match commands::parser(&builtins).try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            write_stdout(error.to_string().as_bytes())?;
            return Ok(0);
        }
        Err(error) => {
            let message = error.to_string();
            let code = match error.kind() {
                ErrorKind::MissingRequiredArgument
                | ErrorKind::MissingSubcommand
                | ErrorKind::TooFewValues => ErrorCode::MissingArgument,
                ErrorKind::InvalidSubcommand => ErrorCode::UnknownCommand,
                ErrorKind::InvalidValue if message.contains("a value is required") => {
                    ErrorCode::MissingArgument
                }
                _ => ErrorCode::InvalidArgument,
            };
            return Err(GpcError::new(code, message.trim()));
        }
    };
    let json = matches.get_flag("json");
    let (name, args) = matches
        .subcommand()
        .ok_or_else(|| GpcError::new(ErrorCode::MissingArgument, "A command is required"))?;
    match name {
        "component" => {
            let catalog = gc_catalog::load(CATALOG)?;
            if let Some(name) = args.get_one::<String>("Name") {
                let mut component = gc_catalog::lookup(&catalog, name)?.clone();
                component.examples = external::showcases(&directory)?
                    .into_iter()
                    .filter(|showcase| {
                        matches!(&showcase.subject, Subject::Component(name) if name == &component.name)
                    })
                    .collect();
                for template in gc_templates::TEMPLATES {
                    if templates::uses(template.source, &catalog)?
                        .iter()
                        .any(|name| name == &component.name)
                    {
                        component.templates.push(template.id.into());
                    }
                }
                answer(ResponseType::ComponentDetail, &component, json, || {
                    text::component(&component)
                })?;
            } else {
                let data = ComponentListData {
                    components: catalog
                        .components
                        .into_iter()
                        .map(|component| ComponentSummary {
                            name: component.name,
                            path: component.path,
                            kind: component.kind,
                            summary: component.summary,
                        })
                        .collect(),
                };
                answer(ResponseType::ComponentList, &data, json, || {
                    text::list(&data)
                })?;
            }
        }
        "template" => {
            if let Some(id) = args.get_one::<String>("id") {
                let template = templates::lookup(id)?;
                if let Some(directory) = args.get_one::<PathBuf>("out") {
                    let data = templates::write(template, directory, args.get_flag("force"))?;
                    answer(ResponseType::TemplateWrite, &data, json, || {
                        text::template_write(&data)
                    })?;
                } else {
                    let catalog = gc_catalog::load(CATALOG)?;
                    let data =
                        templates::detail(template, &catalog, external::showcases(&directory)?)?;
                    answer(ResponseType::TemplateDetail, &data, json, || {
                        text::template(&data)
                    })?;
                }
            } else {
                let data = templates::list();
                answer(ResponseType::TemplateList, &data, json, || {
                    text::template_list(&data)
                })?;
            }
        }
        "theme" => {
            if let Some(id) = args.get_one::<String>("id") {
                let theme = themes::lookup(id)?;
                if let Some(directory) = args.get_one::<PathBuf>("out") {
                    let data = themes::write(theme, directory, args.get_flag("force"))?;
                    answer(ResponseType::ThemeWrite, &data, json, || {
                        format!("{}\n", data.path)
                    })?;
                } else {
                    let data = theme.doc()?;
                    answer(ResponseType::ThemeDetail, &data, json, || {
                        text::theme(&data)
                    })?;
                }
            } else {
                let data = themes::list()?;
                answer(ResponseType::ThemeList, &data, json, || {
                    text::theme_list(&data)
                })?;
            }
        }
        "search" => {
            let query = args
                .get_one::<String>("query")
                .ok_or_else(|| GpcError::new(ErrorCode::MissingArgument, "A query is required"))?;
            let limit = *args
                .get_one::<usize>("limit")
                .ok_or_else(|| GpcError::new(ErrorCode::MissingArgument, "A limit is required"))?;
            let catalog = gc_catalog::load(CATALOG)?;
            let mut results = gc_catalog::search(&catalog, query, usize::MAX)?.results;
            let normalized = query.trim().to_lowercase();
            for template in gc_templates::TEMPLATES {
                let summary = templates::summary(template.source);
                let uses = templates::uses(template.source, &catalog)?;
                if let Some(score) = gc_catalog::match_score(
                    &normalized,
                    template.id,
                    [template.title, summary.as_str()]
                        .into_iter()
                        .chain(uses.iter().map(String::as_str)),
                ) {
                    results.push(SearchHit {
                        domain: SearchDomain::Template,
                        name: template.id.into(),
                        summary,
                        score,
                        follow_up: format!("gpc template {}", template.id),
                    });
                }
            }
            for theme in themes::docs()? {
                if let Some(score) = gc_catalog::match_score(
                    &normalized,
                    &theme.id,
                    [
                        &theme.title,
                        &theme.summary,
                        &theme.font_family,
                        &theme.mono_font_family,
                    ]
                    .into_iter()
                    .map(String::as_str),
                ) {
                    results.push(SearchHit {
                        domain: SearchDomain::Theme,
                        follow_up: format!("gpc theme {}", theme.id),
                        name: theme.id,
                        summary: theme.summary,
                        score,
                    });
                }
            }
            for showcase in external::showcases(&directory)? {
                if let Some(score) = gc_catalog::match_score(
                    &normalized,
                    &showcase.id,
                    std::iter::once(showcase.title.as_str()).chain(std::iter::once(
                        match &showcase.subject {
                            Subject::Component(name) | Subject::Template(name) => name.as_str(),
                        },
                    )),
                ) {
                    results.push(SearchHit {
                        domain: SearchDomain::Showcase,
                        follow_up: format!("gpc render {}", showcase.id),
                        name: showcase.id,
                        summary: showcase.title,
                        score,
                    });
                }
            }
            let data = gc_catalog::rank_results(query, results, limit);
            answer(ResponseType::Search, &data, json, || text::search(&data))?;
        }
        "manifest" => {
            let mut commands: Vec<_> = builtins.iter().map(|builtin| builtin.manifest()).collect();
            commands.sort_by(|a, b| a.name.cmp(&b.name));
            for (name, path) in external::siblings(&directory)? {
                commands.push(external::describe(&name, &path)?);
            }
            let data = Manifest {
                name: "gpc".into(),
                version: VERSION.into(),
                kit_version: KIT_VERSION.into(),
                commands,
                error_codes: ErrorCode::ALL
                    .iter()
                    .map(|code| code.as_str().to_owned())
                    .collect(),
            };
            answer(ResponseType::Manifest, &data, json, || {
                text::manifest(&data)
            })?;
        }
        _ => {
            return Err(GpcError::new(
                ErrorCode::UnknownCommand,
                format!("Unknown command: {name}"),
            ));
        }
    }
    Ok(0)
}

fn answer<T: Serialize>(
    kind: ResponseType,
    data: &T,
    json: bool,
    text: impl FnOnce() -> String,
) -> Result<(), GpcError> {
    if json {
        let mut output = serde_json::to_vec(&Envelope::new(kind, data, VERSION))
            .map_err(|error| GpcError::new(ErrorCode::Unknown, error.to_string()))?;
        output.push(b'\n');
        write_stdout(&output)
    } else {
        write_stdout(text().as_bytes())
    }
}

fn write_stdout(bytes: &[u8]) -> Result<(), GpcError> {
    io::stdout().lock().write_all(bytes).map_err(|error| {
        GpcError::new(
            ErrorCode::WriteFailed,
            format!("Cannot write stdout: {error}"),
        )
    })
}

/// Print failures in the same channel and envelope as built-in and external commands.
pub fn report_error(error: GpcError, json: bool) -> i32 {
    let code = error.code.exit_code();
    if json {
        let envelope = error.into_envelope();
        let mut stdout = io::stdout().lock();
        if serde_json::to_writer(&mut stdout, &envelope).is_ok() {
            let _ = stdout.write_all(b"\n");
        }
    } else {
        eprintln!("{error}");
        for suggestion in error.suggestions {
            eprintln!("suggestion: {} ({})", suggestion.name, suggestion.reason);
        }
    }
    code
}
