//! The signature subset of rustdoc JSON format 61. Unknown syntax is an error, not an ellipsis.
use crate::invalid;
use gc_contract::GpcError;
use serde_json::Value;

type Result<T, E = GpcError> = std::result::Result<T, E>;

pub(crate) fn array<'a>(value: &'a Value, field: &str) -> Result<&'a [Value]> {
    value
        .get(field)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| invalid(format!("Rustdoc field {field} must be an array")))
}

pub(crate) fn string<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(format!("Rustdoc field {field} must be a string")))
}

pub(crate) fn id(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| invalid("Rustdoc item ID must be an integer"))
}

fn joined(
    values: &[Value],
    separator: &str,
    render: impl Fn(&Value) -> Result<String>,
) -> Result<String> {
    values
        .iter()
        .map(render)
        .collect::<Result<Vec<_>>>()
        .map(|values| values.join(separator))
}

pub(crate) fn signature(name: &str, function: &Value, public: bool) -> Result<String> {
    let mut signature = String::new();
    if public {
        signature.push_str("pub ");
    }
    signature.push_str(&header(&function["header"])?);
    signature.push_str("fn ");
    signature.push_str(name);
    signature.push_str(&parameters(array(&function["generics"], "params")?)?);
    signature.push_str(&function_sig(&function["sig"], true)?);
    let predicates = array(&function["generics"], "where_predicates")?;
    if !predicates.is_empty() {
        signature.push_str(" where ");
        signature.push_str(&joined(predicates, ", ", predicate)?);
    }
    Ok(signature)
}

fn header(value: &Value) -> Result<String> {
    let mut result = String::new();
    for (field, keyword) in [
        ("is_const", "const "),
        ("is_async", "async "),
        ("is_unsafe", "unsafe "),
    ] {
        if value[field] == true {
            result.push_str(keyword);
        }
    }
    match value.get("abi") {
        Some(Value::String(abi)) if abi == "Rust" => {}
        Some(Value::String(abi)) => {
            result.push_str(&format!("extern \"{abi}\" "));
        }
        Some(Value::Object(abi)) if abi.len() == 1 => {
            let (name, details) = abi.iter().next().unwrap();
            let name = if name == "Other" {
                details
                    .as_str()
                    .ok_or_else(|| invalid("Invalid ABI name"))?
            } else {
                name
            };
            let unwind = if details.get("unwind") == Some(&Value::Bool(true)) {
                "-unwind"
            } else {
                ""
            };
            result.push_str(&format!("extern \"{name}{unwind}\" "));
        }
        _ => return Err(invalid("Unsupported rustdoc function ABI")),
    }
    Ok(result)
}

fn function_sig(value: &Value, named: bool) -> Result<String> {
    let mut inputs = Vec::new();
    for input in array(value, "inputs")? {
        let name = input[0]
            .as_str()
            .ok_or_else(|| invalid("Missing function parameter name"))?;
        let ty = &input[1];
        let rendered = render_type(ty)?;
        inputs.push(if named && name == "self" {
            if rendered == "Self" {
                "self".into()
            } else if let Some(prefix) = rendered
                .strip_suffix("Self")
                .filter(|prefix| prefix.starts_with('&'))
            {
                format!("{prefix}self")
            } else {
                format!("self: {rendered}")
            }
        } else if named && name != "_" {
            format!("{name}: {rendered}")
        } else {
            rendered
        });
    }
    if value["is_c_variadic"] == true {
        inputs.push("...".into());
    }
    let mut result = format!("({})", inputs.join(", "));
    if !value["output"].is_null() {
        result.push_str(" -> ");
        result.push_str(&render_type(&value["output"])?);
    }
    Ok(result)
}

fn render_type(value: &Value) -> Result<String> {
    if value == "infer" {
        return Ok("_".into());
    }
    let object = value
        .as_object()
        .filter(|object| object.len() == 1)
        .ok_or_else(|| invalid(format!("Unsupported rustdoc type: {value}")))?;
    let (kind, inner) = object.iter().next().unwrap();
    Ok(match kind.as_str() {
        "generic" | "primitive" => inner
            .as_str()
            .ok_or_else(|| invalid("Invalid named type"))?
            .to_owned(),
        "resolved_path" => path(inner)?,
        "borrowed_ref" => {
            let lifetime = inner["lifetime"]
                .as_str()
                .map(|value| format!("{value} "))
                .unwrap_or_default();
            format!(
                "&{lifetime}{}{}",
                if inner["is_mutable"] == true {
                    "mut "
                } else {
                    ""
                },
                render_type(&inner["type"])?
            )
        }
        "raw_pointer" => format!(
            "*{} {}",
            if inner["is_mutable"] == true {
                "mut"
            } else {
                "const"
            },
            render_type(&inner["type"])?
        ),
        "tuple" => {
            let elements = inner
                .as_array()
                .ok_or_else(|| invalid("Invalid tuple type"))?;
            format!(
                "({}{})",
                joined(elements, ", ", render_type)?,
                if elements.len() == 1 { "," } else { "" }
            )
        }
        "slice" => format!("[{}]", render_type(inner)?),
        "array" => format!(
            "[{}; {}]",
            render_type(&inner["type"])?,
            string(inner, "len")?
        ),
        "impl_trait" => format!(
            "impl {}",
            bounds(
                inner
                    .as_array()
                    .ok_or_else(|| invalid("Invalid impl Trait bounds"))?
            )?
        ),
        "dyn_trait" => {
            let mut result = format!(
                "dyn {}",
                joined(array(inner, "traits")?, " + ", |poly| {
                    Ok(format!(
                        "{}{}",
                        higher_ranked(array(poly, "generic_params")?)?,
                        path(&poly["trait"])?
                    ))
                })?
            );
            if let Some(lifetime) = inner["lifetime"].as_str() {
                result.push_str(" + ");
                result.push_str(lifetime);
            }
            result
        }
        "function_pointer" => format!(
            "{}{}fn{}",
            higher_ranked(array(inner, "generic_params")?)?,
            header(&inner["header"])?,
            function_sig(&inner["sig"], false)?
        ),
        "qualified_path" => {
            let self_type = render_type(&inner["self_type"])?;
            let prefix = if inner["trait"].is_null() {
                self_type
            } else {
                format!("<{self_type} as {}>", path(&inner["trait"])?)
            };
            format!(
                "{prefix}::{}{}",
                string(inner, "name")?,
                arguments(&inner["args"])?
            )
        }
        _ => return Err(invalid(format!("Unsupported rustdoc type kind: {kind}"))),
    })
}

fn path(value: &Value) -> Result<String> {
    Ok(format!(
        "{}{}",
        string(value, "path")?
            .replace("gpui_component::", "gpui_kit::component::")
            .replace("gpui_base::", "gpui_kit::base::"),
        arguments(&value["args"])?
    ))
}

fn arguments(value: &Value) -> Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    if let Some(args) = value.get("angle_bracketed") {
        let mut rendered = array(args, "args")?
            .iter()
            .map(argument)
            .collect::<Result<Vec<_>>>()?;
        for constraint in array(args, "constraints")? {
            let name = format!(
                "{}{}",
                string(constraint, "name")?,
                arguments(&constraint["args"])?
            );
            let binding = &constraint["binding"];
            rendered.push(if let Some(equality) = binding.get("equality") {
                format!("{name} = {}", term(equality)?)
            } else if let Some(bound) = binding.get("constraint").and_then(Value::as_array) {
                format!("{name}: {}", bounds(bound)?)
            } else {
                return Err(invalid("Unsupported associated item constraint"));
            });
        }
        return Ok(if rendered.is_empty() {
            String::new()
        } else {
            format!("<{}>", rendered.join(", "))
        });
    }
    if let Some(args) = value.get("parenthesized") {
        let mut result = format!("({})", joined(array(args, "inputs")?, ", ", render_type)?);
        if !args["output"].is_null() {
            result.push_str(&format!(" -> {}", render_type(&args["output"])?));
        }
        return Ok(result);
    }
    Err(invalid(format!("Unsupported generic arguments: {value}")))
}

fn argument(value: &Value) -> Result<String> {
    if value == "infer" {
        return Ok("_".into());
    }
    if let Some(lifetime) = value.get("lifetime").and_then(Value::as_str) {
        return Ok(lifetime.into());
    }
    term(value)
}

fn term(value: &Value) -> Result<String> {
    if let Some(ty) = value.get("type") {
        return render_type(ty);
    }
    if let Some(constant) = value.get("constant").or_else(|| value.get("const")) {
        return Ok(string(constant, "expr")?.to_owned());
    }
    Err(invalid(format!("Unsupported generic term: {value}")))
}

fn bounds(values: &[Value]) -> Result<String> {
    joined(values, " + ", |value| {
        if let Some(lifetime) = value.get("outlives").and_then(Value::as_str) {
            return Ok(lifetime.into());
        }
        if let Some(bound) = value.get("trait_bound") {
            let modifier = match string(bound, "modifier")? {
                "none" => "",
                "maybe" => "?",
                "maybe_const" => "~const ",
                modifier => {
                    return Err(invalid(format!(
                        "Unsupported trait bound modifier: {modifier}"
                    )));
                }
            };
            return Ok(format!(
                "{}{modifier}{}",
                higher_ranked(array(bound, "generic_params")?)?,
                path(&bound["trait"])?
            ));
        }
        if let Some(captures) = value.get("use").and_then(Value::as_array) {
            return Ok(format!(
                "use<{}>",
                joined(captures, ", ", |capture| {
                    capture
                        .get("lifetime")
                        .or_else(|| capture.get("param"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("Unsupported precise capturing argument"))
                })?
            ));
        }
        Err(invalid(format!("Unsupported generic bound: {value}")))
    })
}

fn parameters(values: &[Value]) -> Result<String> {
    let values = values
        .iter()
        .filter(|parameter| parameter["kind"]["type"]["is_synthetic"] != true)
        .map(parameter)
        .collect::<Result<Vec<_>>>()?;
    Ok(if values.is_empty() {
        String::new()
    } else {
        format!("<{}>", values.join(", "))
    })
}

fn higher_ranked(values: &[Value]) -> Result<String> {
    let parameters = parameters(values)?;
    Ok(if parameters.is_empty() {
        parameters
    } else {
        format!("for{parameters} ")
    })
}

fn parameter(value: &Value) -> Result<String> {
    let mut name = string(value, "name")?.to_owned();
    let kind = &value["kind"];
    if let Some(lifetime) = kind.get("lifetime") {
        let outlives = array(lifetime, "outlives")?;
        if !outlives.is_empty() {
            name.push_str(": ");
            name.push_str(&joined(outlives, " + ", |value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid("Invalid lifetime bound"))
            })?);
        }
    } else if let Some(ty) = kind.get("type") {
        let bound = bounds(array(ty, "bounds")?)?;
        if !bound.is_empty() {
            name.push_str(": ");
            name.push_str(&bound);
        }
        if !ty["default"].is_null() {
            name.push_str(&format!(" = {}", render_type(&ty["default"])?));
        }
    } else if let Some(constant) = kind.get("const") {
        name = format!("const {name}: {}", render_type(&constant["type"])?);
        if let Some(default) = constant["default"].as_str() {
            name.push_str(" = ");
            name.push_str(default);
        }
    } else {
        return Err(invalid("Unsupported generic parameter"));
    }
    Ok(name)
}

fn predicate(value: &Value) -> Result<String> {
    if let Some(bound) = value.get("bound_predicate") {
        return Ok(format!(
            "{}{}: {}",
            higher_ranked(array(bound, "generic_params")?)?,
            render_type(&bound["type"])?,
            bounds(array(bound, "bounds")?)?
        ));
    }
    if let Some(lifetime) = value.get("lifetime_predicate") {
        return Ok(format!(
            "{}: {}",
            string(lifetime, "lifetime")?,
            joined(array(lifetime, "outlives")?, " + ", |value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid("Invalid lifetime predicate"))
            })?
        ));
    }
    if let Some(equality) = value.get("eq_predicate") {
        return Ok(format!(
            "{} = {}",
            render_type(&equality["lhs"])?,
            term(&equality["rhs"])?
        ));
    }
    Err(invalid(format!("Unsupported where predicate: {value}")))
}
