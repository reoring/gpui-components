use std::sync::Arc;

use gc_flow::{NodePlugin, PluginRegistry, PluginValue, Socket};
use serde_json::{Value, json};

const TEXT: Socket = Socket(1);
const NUMBER: Socket = Socket(2);

fn counter() -> NodePlugin {
    NodePlugin {
        kind: "search/count",
        version: 2,
        description: "Count non-overlapping occurrences of a token",
        input: TEXT,
        output: NUMBER,
        converter: false,
        defaults: || json!("#"),
        validate: |config| match config.as_str() {
            Some(token) if !token.is_empty() => Ok(()),
            _ => Err("Choose a nonempty token"),
        },
        evaluate: |config, input| {
            let PluginValue::Text(text) = input else {
                return Err("Expected searchable text");
            };
            let token = config.as_str().ok_or("Missing token")?;
            Ok(PluginValue::Number(text.matches(token).count() as f64))
        },
    }
}

fn rank_label() -> NodePlugin {
    NodePlugin {
        kind: "label/rank",
        version: 1,
        description: "Prefix a positive ranking with #",
        input: NUMBER,
        output: TEXT,
        converter: true,
        defaults: || Value::Null,
        validate: |config| match config {
            Value::Null => Ok(()),
            _ => Err("Rank has no settings"),
        },
        evaluate: |_, input| {
            let PluginValue::Number(rank) = input else {
                return Err("Expected numeric rank");
            };
            if rank <= 0. {
                return Err("Rank must be positive");
            }
            Ok(PluginValue::Text(Arc::new(format!("#{rank}"))))
        },
    }
}

#[test]
fn an_owned_host_picker_configures_an_independent_operation() {
    struct TokenPicker {
        choices: Vec<Value>,
    }

    let mut registry = PluginRegistry::default();
    let picker = TokenPicker {
        choices: vec![json!("#"), json!("::")],
    };
    registry.register(counter(), picker).unwrap();
    let (plugin, picker) = registry.get("search/count").unwrap();
    let config = &picker.choices[1];
    plugin.validate_config(2, config).unwrap();
    assert!(plugin.validate_config(1, config).is_err());
    assert!(plugin.validate_config(3, config).is_err());
    assert_eq!(
        plugin.validate_config(2, &json!("")),
        Err("Choose a nonempty token")
    );

    let input = PluginValue::Text(Arc::new("#net::tx::bytes".into()));
    assert_eq!(
        plugin.run(&(plugin.defaults)(), input.clone()),
        Ok(PluginValue::Number(1.))
    );
    assert_eq!(
        plugin.run(config, input.clone()),
        Ok(PluginValue::Number(2.))
    );
    assert_eq!(
        plugin.run(&json!(""), input),
        Err("Choose a nonempty token")
    );
}

#[test]
fn invalid_declarations_cannot_claim_a_kind_or_replace_its_widget() {
    let mut registry = PluginRegistry::default();
    for invalid in [
        NodePlugin {
            kind: " \t",
            ..counter()
        },
        NodePlugin {
            version: 0,
            ..counter()
        },
        NodePlugin {
            input: Socket(0),
            ..counter()
        },
        NodePlugin {
            output: Socket(0),
            ..counter()
        },
        NodePlugin {
            input: Socket(3),
            ..counter()
        },
        NodePlugin {
            output: Socket(3),
            ..counter()
        },
        NodePlugin {
            converter: true,
            output: TEXT,
            ..counter()
        },
    ] {
        assert!(registry.register(invalid, "invalid").is_err());
    }
    let bad_defaults = NodePlugin {
        defaults: || json!(""),
        ..counter()
    };
    assert_eq!(
        registry.register(bad_defaults, "invalid"),
        Err("Choose a nonempty token")
    );
    assert!(registry.entries().next().is_none());
    registry.register(counter(), "original").unwrap();
    let replacement = NodePlugin {
        version: 3,
        ..counter()
    };
    assert!(registry.register(replacement, "replacement").is_err());
    let (plugin, widget) = registry.get("search/count").unwrap();
    assert_eq!((plugin.version, *widget), (2, "original"));
    assert_eq!(registry.entries().count(), 1);
}

#[test]
fn automatic_conversion_is_opt_in_unique_and_directional() {
    let mut registry = PluginRegistry::default();
    registry.register(counter(), "manual").unwrap();
    assert!(registry.converter(TEXT, NUMBER).is_none());
    registry.register(rank_label(), "rank").unwrap();
    assert!(registry.converter(TEXT, NUMBER).is_none());
    let automatic = |kind| NodePlugin {
        kind,
        converter: true,
        ..counter()
    };
    registry.register(automatic("auto/count"), "count").unwrap();
    assert!(registry.register(automatic("auto/other"), "other").is_err());
    assert!(registry.get("auto/other").is_none());
    assert_eq!(*registry.converter(TEXT, NUMBER).unwrap().1, "count");
    assert_eq!(*registry.converter(NUMBER, TEXT).unwrap().1, "rank");
    assert!(registry.converter(Socket(0), TEXT).is_none());
    assert!(registry.converter(TEXT, TEXT).is_none());
    assert!(
        registry
            .entries()
            .map(|(_, w)| *w)
            .eq(["manual", "rank", "count"])
    );
}

#[test]
fn run_checks_both_sides_of_the_callback_and_preserves_its_errors() {
    let rank = rank_label();
    assert_eq!(
        rank.run(&Value::Null, PluginValue::Number(5.)),
        Ok(PluginValue::Text(Arc::new("#5".into())))
    );
    assert_eq!(
        rank.run(&Value::Null, PluginValue::Number(-1.)),
        Err("Rank must be positive")
    );
    for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            rank.run(&Value::Null, PluginValue::Number(n)),
            Err("Non-finite plug-in number")
        );
    }

    // An unchecked identity would accept the wrong input or emit the wrong output.
    let identity = NodePlugin {
        evaluate: |_, input| Ok(input),
        ..counter()
    };
    let config = (identity.defaults)();
    assert!(identity.run(&config, PluginValue::Number(1.)).is_err());
    let text = PluginValue::Text(Arc::new("#".into()));
    assert!(identity.run(&config, text.clone()).is_err());
    let overflow = NodePlugin {
        evaluate: |_, _| Ok(PluginValue::Number(f64::INFINITY)),
        ..counter()
    };
    assert!(overflow.run(&config, text).is_err());
}
