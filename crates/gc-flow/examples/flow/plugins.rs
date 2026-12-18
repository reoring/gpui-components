//! Trusted extensions. A saved card names a registration; it never supplies code.
use std::sync::{Arc, LazyLock};

use super::Example;
use super::catalog::{
    self, Draft, NUMBER, Operation, Payload, Spec, TEXT, input, output, type_name,
};
use gc_flow::{NodeContent, NodeId, NodePlugin, NodeView, PluginRegistry, PluginValue, Vec2};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{App, ClickEvent, Context, FontWeight, SharedString, Window, div, prelude::*, px};
use serde_json::{Value, json};

const FACTORS: [(f64, &str, &str); 4] = [
    (0.5, "0.5×", "Multiply by 0.5"),
    (1., "1×", "Multiply by 1"),
    (2., "2×", "Multiply by 2"),
    (4., "4×", "Multiply by 4"),
];

fn factor(config: &Value) -> Result<f64, &'static str> {
    config
        .as_object()
        .filter(|object| object.len() == 1)
        .and_then(|object| object.get("factor"))
        .and_then(Value::as_f64)
        .filter(|n| FACTORS.iter().any(|(choice, ..)| choice == n))
        .ok_or("Scale needs a factor of 0.5, 1, 2 or 4")
}

const SCALE: NodePlugin = NodePlugin {
    kind: "Scale",
    version: 1,
    description: "Multiply a number",
    input: NUMBER,
    output: NUMBER,
    converter: false,
    defaults: || json!({"factor": 2.0}),
    validate: |config| factor(config).map(|_| ()),
    evaluate: |config, input| {
        let PluginValue::Number(n) = input else {
            return Err("Expected a number");
        };
        Ok(PluginValue::Number(n * factor(config)?))
    },
};

fn no_config(config: &Value) -> Result<(), &'static str> {
    if config.is_null() {
        Ok(())
    } else {
        Err("Converter configuration must be null")
    }
}

const FORMAT: NodePlugin = NodePlugin {
    kind: "Format",
    version: 1,
    description: "Number → Text",
    input: NUMBER,
    output: TEXT,
    converter: true,
    defaults: || Value::Null,
    validate: no_config,
    evaluate: |_, input| {
        let PluginValue::Number(n) = input else {
            return Err("Expected a number");
        };
        Ok(PluginValue::Text(Arc::new(n.to_string())))
    },
};

const PARSE: NodePlugin = NodePlugin {
    kind: "Parse",
    version: 1,
    description: "Text → Number",
    input: TEXT,
    output: NUMBER,
    converter: true,
    defaults: || Value::Null,
    validate: no_config,
    evaluate: |_, input| {
        let PluginValue::Text(text) = input else {
            return Err("Expected text");
        };
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(PluginValue::Number)
            .ok_or("Expected a finite number")
    },
};

// Spec borrows static slices. Build them at compile time from the very same
// declaration the worker will use, without leaking allocations or repeating types.
macro_rules! card {
    ($plugin:ident, $render:expr, $size:expr, $min:expr) => {{
        const SPEC: Spec = Spec {
            name: $plugin.kind,
            operation: Operation::Plugin($plugin.kind),
            payload: Payload::Plugin($plugin.kind),
            ports: &[input($plugin.input), output($plugin.output, 0, 0.5)],
            labels: &[type_name($plugin.input), type_name($plugin.output)],
            render: $render,
            size: $size,
            min: $min,
        };
        ($plugin, SPEC)
    }};
}

fn register(
    registry: &mut PluginRegistry<Spec>,
    (plugin, spec): (NodePlugin, Spec),
) -> Result<(), &'static str> {
    if matches!(plugin.kind, "Group" | "Reroute")
        || catalog::CATALOG.iter().any(|spec| spec.name == plugin.kind)
    {
        return Err("Plug-in kind conflicts with a built-in node");
    }
    registry.register(plugin, spec)
}

pub(super) fn registry() -> &'static PluginRegistry<Spec> {
    static REGISTRY: LazyLock<PluginRegistry<Spec>> = LazyLock::new(|| {
        let mut registry = PluginRegistry::default();
        for entry in [
            card!(SCALE, scale, Vec2::new(248., 152.), Vec2::new(232., 136.)),
            card!(
                FORMAT,
                converter,
                Vec2::new(184., 128.),
                Vec2::new(160., 120.)
            ),
            card!(
                PARSE,
                converter,
                Vec2::new(184., 128.),
                Vec2::new(160., 120.)
            ),
        ] {
            register(&mut registry, entry).expect("invalid example plug-in registration");
        }
        registry
    });
    &REGISTRY
}

pub(super) fn specs() -> impl Iterator<Item = &'static Spec> {
    registry().entries().map(|(_, spec)| spec)
}

fn preview(
    host: &Example,
    node: NodeId,
    plugin: &NodePlugin,
    config: &Value,
    cx: &App,
) -> Result<SharedString, &'static str> {
    let from = host.source(node).ok_or("Disconnected")?;
    let input = host.preview_value(from, cx)?;
    Ok(match plugin.run(config, input)? {
        PluginValue::Number(n) => n.to_string().into(),
        PluginValue::Text(text) => Arc::unwrap_or_clone(text).into(),
    })
}

fn converter(
    host: &Example,
    view: NodeView<'_, Option<Draft>>,
    _: &mut Window,
    cx: &mut Context<Example>,
) -> NodeContent {
    let (plugin, _) = registry().get(&view.node.kind).unwrap();
    let draft = view.node.data.as_ref().expect("plug-in owns a draft");
    let config = draft.plugin_config(cx).unwrap();
    let result = preview(host, view.node.id, plugin, &config, cx);
    catalog::readout(view, plugin.description, result, cx)
}

fn scale(
    host: &Example,
    view: NodeView<'_, Option<Draft>>,
    _: &mut Window,
    cx: &mut Context<Example>,
) -> NodeContent {
    let (plugin, _) = registry().get(&view.node.kind).unwrap();
    let draft = view.node.data.as_ref().expect("plug-in owns a draft");
    let config = draft.plugin_config(cx).unwrap();
    let selected = factor(&config).expect("validated multiplier");
    let result = preview(host, view.node.id, plugin, &config, cx);
    let zoom = view.zoom;
    let font = catalog::body_font(zoom);
    let muted = cx.theme().muted_foreground;
    let base = host.visible().revision();
    let mut buttons = ButtonGroup::new(("gc-flow-scale", view.node.id.0)).w_full();
    for (value, label, action) in FACTORS {
        let draft = draft.clone();
        let active = selected == value;
        // Kit's group callback only receives pointer clicks. Bind each native
        // button instead so Enter, Space and accessible clicks edit the same draft.
        buttons = buttons.child(
            Button::new(label)
                .flex_1()
                .min_w_0()
                .px_0()
                .h(px((32. * zoom).clamp(20., 48.)))
                .cursor_pointer()
                .selected(active)
                .when(active, |button| button.primary())
                .accessibility_label(action)
                .child(
                    div()
                        .text_size(px((14. * zoom).clamp(9., 22.)))
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
                .on_click(cx.listener(move |host, _: &ClickEvent, _, cx| {
                    if !active
                        && host.visible().revision() == base
                        && draft.set_plugin_config(json!({"factor": value}), cx)
                    {
                        host.draft_revision += 1;
                        cx.notify();
                    }
                })),
        );
    }
    let reading = match result {
        Ok(value) => h_flex()
            .justify_between()
            .gap(px(6. * zoom))
            .child(div().flex_none().text_color(muted).child("Output"))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(value),
            ),
        Err(reason) => h_flex()
            .text_color(muted)
            .child(div().min_w_0().truncate().child(reason)),
    };
    let body = v_flex()
        .size_full()
        .justify_center()
        .px(px((14. * zoom).max(11.)))
        .gap(px(8. * zoom))
        .text_size(font)
        .line_height(font * 1.2)
        .when(view.frame.y >= 120., |body| {
            body.child(div().text_color(muted).child("Multiplier"))
        })
        .child(buttons)
        .child(reading);
    NodeContent {
        title: plugin.kind.into(),
        body: body.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::{SCALE, register, registry, scale};
    use crate::catalog::{DraftValue, Operation, Payload, Spec, input, output, type_name};
    use gc_flow::{NodePlugin, PluginRegistry, PluginValue, Vec2};
    use serde_json::{Value, json};
    use std::sync::Arc;

    fn text(s: &str) -> PluginValue {
        PluginValue::Text(Arc::new(s.to_owned()))
    }

    #[test]
    fn scale_respects_half_steps_and_rejects_overflow() {
        let (scale, _) = registry().get("Scale").unwrap();
        for (factor, expected) in [(0.5, -1.25), (1., -2.5), (2., -5.), (4., -10.)] {
            assert_eq!(
                scale.run(&json!({"factor": factor}), PluginValue::Number(-2.5)),
                Ok(PluginValue::Number(expected))
            );
        }
        let defaults = (scale.defaults)();
        assert_eq!(
            scale.run(&defaults, PluginValue::Number(3.)),
            Ok(PluginValue::Number(6.))
        );
        assert!(scale.run(&defaults, PluginValue::Number(f64::MAX)).is_err());
        assert!(scale.run(&defaults, text("3")).is_err());
    }

    #[test]
    fn converters_preserve_finite_numbers_and_reject_bad_text() {
        let (format, _) = registry().get("Format").unwrap();
        let (parse, _) = registry().get("Parse").unwrap();
        let null = &Value::Null;
        assert_eq!(
            format.run(null, PluginValue::Number(12.5)),
            Ok(text("12.5"))
        );
        assert_eq!(
            parse.run(null, text(" \t-1.25e1\n")),
            Ok(PluginValue::Number(-12.5))
        );
        for n in [f64::MIN, -0., f64::from_bits(1), f64::MAX] {
            let formatted = format.run(null, PluginValue::Number(n)).unwrap();
            let PluginValue::Number(value) = parse.run(null, formatted).unwrap() else {
                panic!("Parse must return a number");
            };
            assert_eq!(value.to_bits(), n.to_bits());
        }
        for invalid in [
            "",
            "   ",
            "12 kg",
            "1 2",
            "NaN",
            "inf",
            "-Infinity",
            "1e999",
        ] {
            assert!(parse.run(null, text(invalid)).is_err(), "{invalid}");
        }
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(format.run(null, PluginValue::Number(invalid)).is_err());
        }
    }

    #[test]
    fn portable_drafts_require_the_matching_kind_version_and_exact_config() {
        let (_, scale) = registry().get("Scale").unwrap();
        let draft = |kind: &str, version, config| DraftValue::Plugin {
            plugin: kind.to_owned(),
            version,
            config,
        };
        let valid = draft("Scale", 1, json!({"factor": 0.5}));
        let restored: DraftValue =
            serde_json::from_value(serde_json::to_value(&valid).unwrap()).unwrap();
        assert_eq!(valid, restored);
        assert!(scale.accepts(Some(&restored)));
        assert!(!scale.accepts(Some(&draft("Scale", 2, json!({"factor": 2.0})))));
        assert!(!scale.accepts(Some(&draft("Other", 1, json!({"factor": 2.0})))));
        for config in [
            Value::Null,
            json!({}),
            json!(2.0),
            json!({"factor": "2"}),
            json!({"factor": 3.0}),
            json!({"factor": 2.0, "extra": true}),
        ] {
            assert!(!scale.accepts(Some(&draft("Scale", 1, config))));
        }
        for kind in ["Format", "Parse"] {
            let (_, spec) = registry().get(kind).unwrap();
            assert!(spec.accepts(Some(&draft(kind, 1, Value::Null))));
            assert!(!spec.accepts(None));
            assert!(!spec.accepts(Some(&draft(kind, 1, json!({})))));
            assert!(
                serde_json::from_value::<DraftValue>(json!({"plugin": kind, "version": 1}))
                    .is_err()
            );
        }
    }

    #[test]
    fn extensions_cannot_shadow_a_builtin_card() {
        const SHADOW: NodePlugin = NodePlugin {
            kind: "Number",
            ..SCALE
        };
        let mut registry = PluginRegistry::default();
        let shadow = card!(SHADOW, scale, Vec2::new(248., 152.), Vec2::new(232., 136.));
        assert!(register(&mut registry, shadow).is_err());
        assert!(registry.get("Number").is_none());
    }
}
