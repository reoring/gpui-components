use clap::{Arg, ArgAction, Command};
use gc_contract::{
    ArgumentManifest, CommandManifest, ExitCodeDoc, OptionManifest, OptionType, ResponseType,
};

pub(crate) struct Builtin {
    pub command: Command,
    responses: Vec<ResponseType>,
    examples: Vec<String>,
    failure: &'static str,
}

fn json_arg() -> Arg {
    Arg::new("json")
        .long("json")
        .global(true)
        .action(ArgAction::SetTrue)
        .help("Print the typed JSON response")
}

pub(crate) fn builtins() -> Vec<Builtin> {
    vec![
        Builtin {
            command: Command::new("component")
                .about("List components or inspect one component")
                .arg(Arg::new("Name").help("Component type name (case-insensitive fallback)"))
                .arg(json_arg()),
            responses: vec![ResponseType::ComponentList, ResponseType::ComponentDetail],
            examples: vec![
                "gpc component --json".into(),
                "gpc component Button --json".into(),
            ],
            failure: "Unknown component, invalid catalog, or external command failure",
        },
        Builtin {
            command: Command::new("template")
                .about("List, inspect, or copy a standalone GPUI Kit template")
                .arg(Arg::new("id").help("Template id"))
                .arg(
                    Arg::new("out")
                        .long("out")
                        .value_name("dir")
                        .value_parser(clap::value_parser!(std::path::PathBuf))
                        .requires("id")
                        .help("Copy the module into this directory (created if needed)"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .requires("out")
                        .help("Overwrite an existing module; requires --out"),
                )
                .arg(json_arg()),
            responses: vec![
                ResponseType::TemplateList,
                ResponseType::TemplateDetail,
                ResponseType::TemplateWrite,
            ],
            examples: std::iter::once("gpc template --json".into())
                .chain(
                    gc_templates::TEMPLATES
                        .first()
                        .into_iter()
                        .flat_map(|template| {
                            [
                                format!("gpc template {} --json", template.id),
                                format!("gpc template {} --out src --json", template.id),
                            ]
                        }),
                )
                .collect(),
            failure: "Unknown template, existing file, write failure, invalid catalog, or external command failure",
        },
        Builtin {
            command: Command::new("theme")
                .about("List, inspect, or copy a GPUI Kit theme file")
                .arg(Arg::new("id").help("Theme id"))
                .arg(
                    Arg::new("out")
                        .long("out")
                        .value_name("dir")
                        .value_parser(clap::value_parser!(std::path::PathBuf))
                        .requires("id")
                        .help("Copy the theme into this directory (created if needed)"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .requires("out")
                        .help("Overwrite an existing theme file; requires --out"),
                )
                .arg(json_arg()),
            responses: vec![
                ResponseType::ThemeList,
                ResponseType::ThemeDetail,
                ResponseType::ThemeWrite,
            ],
            examples: vec![
                "gpc theme --json".into(),
                "gpc theme <id> --json".into(),
                "gpc theme <id> --out themes --json".into(),
            ],
            failure: "Unknown or invalid theme, existing file, or write failure",
        },
        Builtin {
            command: Command::new("search")
                .about("Search components, showcases, templates, and themes")
                .arg(
                    Arg::new("query")
                        .required(true)
                        .help("Name, typo, or documentation text"),
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .value_name("n")
                        .default_value("20")
                        .value_parser(clap::value_parser!(usize))
                        .help("Maximum number of results"),
                )
                .arg(json_arg()),
            responses: vec![ResponseType::Search],
            examples: vec!["gpc search buton --limit 5 --json".into()],
            failure: "Invalid catalog or external command failure",
        },
        Builtin {
            command: Command::new("manifest")
                .about("Describe built-in and installed sibling commands")
                .arg(json_arg()),
            responses: vec![ResponseType::Manifest],
            examples: vec!["gpc manifest --json".into()],
            failure: "An external command could not describe itself",
        },
    ]
}

pub(crate) fn parser(builtins: &[Builtin]) -> Command {
    Command::new("gpc")
        .version(env!("CARGO_PKG_VERSION"))
        .about("GPUI Kit documentation and showcase commands")
        .subcommand_required(true)
        .disable_help_subcommand(true)
        .arg(json_arg())
        .subcommands(builtins.iter().map(|builtin| builtin.command.clone()))
}

impl Builtin {
    pub fn manifest(&self) -> CommandManifest {
        let mut command = self.command.clone();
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
                let values = if takes_value {
                    arg.get_value_parser()
                        .possible_values()
                        .map(|values| {
                            values
                                .map(|value| value.get_name().to_owned())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let kind = if !takes_value {
                    OptionType::Boolean
                } else if !values.is_empty() {
                    OptionType::Enum
                } else if arg.get_value_parser().type_id() == std::any::TypeId::of::<usize>() {
                    OptionType::Number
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
                    choices: values,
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
            description: command
                .get_about()
                .map(ToString::to_string)
                .unwrap_or_default(),
            arguments,
            options,
            json: command
                .get_arguments()
                .any(|arg| arg.get_long() == Some("json")),
            response_types: self.responses.clone(),
            examples: self.examples.clone(),
            exit_codes: vec![
                ExitCodeDoc {
                    code: 0,
                    when: "Command answered".into(),
                },
                ExitCodeDoc {
                    code: 1,
                    when: self.failure.into(),
                },
                ExitCodeDoc {
                    code: 2,
                    when: "Missing or invalid arguments".into(),
                },
            ],
            external: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_requires_an_id_and_force_requires_an_output_directory() {
        let builtins = builtins();
        for args in [
            vec!["gpc", "template", "--out", "src"],
            vec!["gpc", "template", "example", "--force"],
            vec!["gpc", "template", "--force", "--out", "src"],
            vec!["gpc", "theme", "--out", "themes"],
            vec!["gpc", "theme", "example", "--force"],
            vec!["gpc", "theme", "--force", "--out", "themes"],
        ] {
            assert_eq!(
                parser(&builtins)
                    .try_get_matches_from(args)
                    .unwrap_err()
                    .kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }
        assert!(
            parser(&builtins)
                .try_get_matches_from(["gpc", "template", "example", "--out", "src", "--force"])
                .is_ok()
        );
        assert!(
            parser(&builtins)
                .try_get_matches_from(["gpc", "theme", "example", "--out", "themes", "--force"])
                .is_ok()
        );
    }

    #[test]
    fn theme_manifest_is_derived_from_its_parser() {
        let builtins = builtins();
        let theme = builtins.iter().find(|item| item.command.get_name() == "theme").unwrap();
        let manifest = theme.manifest();
        assert_eq!(manifest.response_types, [
            ResponseType::ThemeList, ResponseType::ThemeDetail, ResponseType::ThemeWrite,
        ]);
        for flag in ["--out <dir>", "--force", "--json"] {
            assert!(manifest.options.iter().any(|option| option.flag == flag));
        }
    }
}
