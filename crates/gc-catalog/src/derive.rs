use std::collections::{BTreeMap, BTreeSet, VecDeque};

use gc_contract::{
    Catalog, ComponentDoc, ComponentKind, GpcError, KIT_VERSION, MethodDoc, RelatedDoc,
    RelatedKind, TraitDoc,
};
use serde::Deserialize;
use serde_json::Value;

use crate::{invalid, rustdoc};

pub const FORMAT_VERSION: u32 = 61;

#[derive(Deserialize)]
struct Document {
    format_version: u32,
    crate_version: Option<String>,
    root: u64,
    index: BTreeMap<u64, Item>,
    paths: BTreeMap<u64, ItemPath>,
}

#[derive(Deserialize)]
struct Item {
    id: u64,
    crate_id: u64,
    name: Option<String>,
    visibility: Value,
    docs: Option<String>,
    inner: Value,
}

#[derive(Deserialize)]
struct ItemPath {
    path: Vec<String>,
}

type PublicPaths = BTreeMap<u64, Vec<String>>;

/// Derive from rustdoc format 61. Extra crates resolve foreign definitions by their canonical
/// crate-qualified paths; numeric item IDs are never shared between rustdoc documents.
pub fn derive_catalog(json: &str, extra_json: &[&str]) -> Result<Catalog, GpcError> {
    let document = parse_document(json)?;
    let extras = extra_json
        .iter()
        .map(|json| parse_document(json))
        .collect::<Result<Vec<_>, _>>()?;
    let mut definitions = BTreeMap::new();
    for extra in &extras {
        for (id, path) in &extra.paths {
            if extra.index.contains_key(id) {
                if definitions
                    .insert(path.path.as_slice(), (extra, *id))
                    .is_some()
                {
                    return Err(invalid(format!(
                        "Duplicate extra definition: {}",
                        path.path.join("::")
                    )));
                }
            }
        }
    }
    let root = document.item(document.root)?;
    if root.name.as_deref() != Some("gpui_component") {
        return Err(invalid("Rustdoc root must be gpui_component"));
    }
    let paths = document.public_paths()?;
    let mut candidates = Vec::new();
    for item in document.index.values() {
        if item.crate_id != root.crate_id
            || item.visibility != "public"
            || !paths.contains_key(&item.id)
        {
            continue;
        }
        let Some(structure) = item.inner.get("struct") else {
            continue;
        };
        let impls = rustdoc::array(structure, "impls")?;
        let mut kind = None;
        for id in impls {
            let implementation = &document.item(rustdoc::id(id)?)?.inner["impl"];
            if !concrete_impl(implementation) {
                continue;
            }
            let Some(path) = implementation["trait"]["id"]
                .as_u64()
                .and_then(|id| document.paths.get(&id))
            else {
                continue;
            };
            if !path
                .path
                .first()
                .is_some_and(|name| name == "gpui" || name == "gpui_pre")
            {
                continue;
            }
            match path.path.last().map(String::as_str) {
                // GPUI 0.3.14 gives every `Element` its `IntoElement` through a blanket impl,
                // so a type that implements `Element` itself has no concrete `IntoElement`.
                Some("IntoElement" | "RenderOnce" | "Element") => {
                    kind = Some(ComponentKind::Element);
                    break;
                }
                Some("Render") => kind = Some(ComponentKind::View),
                _ => {}
            }
        }
        if let Some(kind) = kind {
            candidates.push((item, kind));
        }
    }
    candidates
        .sort_by(|(a, _), (b, _)| path_order(&paths[&a.id], &paths[&b.id]).then(a.id.cmp(&b.id)));
    let mut names = BTreeSet::new();
    let mut components = Vec::with_capacity(candidates.len());
    for (item, kind) in candidates {
        let path = &paths[&item.id];
        let type_name = item
            .name
            .as_deref()
            .ok_or_else(|| invalid("Component has no name"))?;
        let name = if names.insert(type_name.to_owned()) {
            type_name.to_owned()
        } else {
            let module = path
                .get(path.len().saturating_sub(2))
                .ok_or_else(|| invalid("Component path has no module"))?;
            let name = format!("{module}::{type_name}");
            if !names.insert(name.clone()) {
                return Err(invalid(format!(
                    "Component name collision cannot be disambiguated: {name}"
                )));
            }
            name
        };
        components.push(document.component(item, name, kind, &paths, &definitions)?);
    }
    components.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Catalog {
        kit_version: KIT_VERSION.into(),
        rustdoc_format_version: document.format_version,
        components,
    })
}

fn parse_document(json: &str) -> Result<Document, GpcError> {
    #[derive(Deserialize)]
    struct Version {
        format_version: u32,
    }
    let version: Version = serde_json::from_str(json)
        .map_err(|error| invalid(format!("Invalid rustdoc JSON: {error}")))?;
    if version.format_version != FORMAT_VERSION {
        return Err(invalid(format!(
            "Unsupported rustdoc format_version {}; expected {FORMAT_VERSION}",
            version.format_version
        )));
    }
    let document: Document = serde_json::from_str(json)
        .map_err(|error| invalid(format!("Invalid rustdoc format {FORMAT_VERSION}: {error}")))?;
    if document.crate_version.as_deref() != Some(KIT_VERSION) {
        return Err(invalid(format!(
            "Expected Kit crate version {KIT_VERSION}, got {:?}",
            document.crate_version
        )));
    }
    Ok(document)
}

type Definitions<'a> = BTreeMap<&'a [String], (&'a Document, u64)>;

fn concrete_impl(value: &Value) -> bool {
    value.get("blanket_impl").is_some_and(Value::is_null)
        && value.get("is_synthetic") == Some(&Value::Bool(false))
        && value.get("is_negative") == Some(&Value::Bool(false))
}

fn path_order(a: &[String], b: &[String]) -> std::cmp::Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| {
            a.iter()
                .map(String::len)
                .sum::<usize>()
                .cmp(&b.iter().map(String::len).sum::<usize>())
        })
        .then_with(|| a.cmp(b))
}

fn record(paths: &mut PublicPaths, id: u64, path: Vec<String>) -> bool {
    if paths
        .get(&id)
        .is_some_and(|old| !path_order(&path, old).is_lt())
    {
        return false;
    }
    paths.insert(id, path);
    true
}

impl Document {
    fn item(&self, id: u64) -> Result<&Item, GpcError> {
        self.index
            .get(&id)
            .ok_or_else(|| invalid(format!("Rustdoc index is missing item {id}")))
    }

    fn public_paths(&self) -> Result<PublicPaths, GpcError> {
        let mut paths = BTreeMap::new();
        let mut modules = BTreeMap::new();
        let mut queue = VecDeque::from([(self.root, vec!["gpui_component".into()])]);
        while let Some((id, prefix)) = queue.pop_front() {
            if !record(&mut modules, id, prefix.clone()) {
                continue;
            }
            let module = &self.item(id)?.inner["module"];
            for child in rustdoc::array(module, "items")? {
                let item = self.item(rustdoc::id(child)?)?;
                if item.visibility != "public" {
                    continue;
                }
                if let Some(import) = item.inner.get("use") {
                    let Some(target) = import.get("id").and_then(Value::as_u64) else {
                        continue;
                    };
                    if import.get("is_glob") == Some(&Value::Bool(true)) {
                        if self
                            .index
                            .get(&target)
                            .is_some_and(|item| item.inner.get("module").is_some())
                        {
                            queue.push_back((target, prefix.clone()));
                        }
                    } else {
                        let mut path = prefix.clone();
                        path.push(rustdoc::string(import, "name")?.to_owned());
                        record(&mut paths, target, path.clone());
                        if self
                            .index
                            .get(&target)
                            .is_some_and(|item| item.inner.get("module").is_some())
                        {
                            queue.push_back((target, path));
                        }
                    }
                } else if let Some(name) = &item.name {
                    let mut path = prefix.clone();
                    path.push(name.clone());
                    record(&mut paths, item.id, path.clone());
                    if item.inner.get("module").is_some() {
                        queue.push_back((item.id, path));
                    }
                }
            }
        }
        Ok(paths)
    }

    fn method(&self, item: &Item) -> Result<MethodDoc, GpcError> {
        let name = item
            .name
            .as_deref()
            .ok_or_else(|| invalid("Function has no name"))?;
        Ok(MethodDoc {
            name: name.into(),
            signature: rustdoc::signature(
                name,
                &item.inner["function"],
                item.visibility == "public",
            )?,
            summary: summary(item.docs.as_deref().unwrap_or_default()),
        })
    }

    fn resolve<'a>(
        &'a self,
        id: u64,
        definitions: &Definitions<'a>,
    ) -> Result<(&'a Document, &'a Item), GpcError> {
        if let Some(item) = self.index.get(&id) {
            return Ok((self, item));
        }
        let path = self
            .paths
            .get(&id)
            .ok_or_else(|| invalid(format!("Missing external item path {id}")))?;
        let (document, id) = definitions.get(path.path.as_slice()).ok_or_else(|| {
            invalid(format!(
                "Missing definition {}; supply rustdoc JSON for crate {}",
                path.path.join("::"),
                path.path[0]
            ))
        })?;
        Ok((document, document.item(*id)?))
    }

    fn component(
        &self,
        item: &Item,
        name: String,
        kind: ComponentKind,
        paths: &PublicPaths,
        definitions: &Definitions<'_>,
    ) -> Result<ComponentDoc, GpcError> {
        let mut constructors = Vec::new();
        let mut builders = Vec::new();
        let mut traits = BTreeMap::new();
        let mut referenced = BTreeSet::new();
        for id in rustdoc::array(&item.inner["struct"], "impls")? {
            let implementation = &self.item(rustdoc::id(id)?)?.inner["impl"];
            if !concrete_impl(implementation) {
                continue;
            }
            if implementation["trait"].is_null() {
                for id in rustdoc::array(implementation, "items")? {
                    let method = self.item(rustdoc::id(id)?)?;
                    let Some(function) = method.inner.get("function") else {
                        continue;
                    };
                    if method.visibility != "public"
                        || !is_self(&function["sig"]["output"], item.id)
                    {
                        continue;
                    }
                    let inputs = rustdoc::array(&function["sig"], "inputs")?;
                    let receiver = inputs.first().filter(|input| input[0] == "self");
                    if let Some(receiver) = receiver {
                        if !is_self(&receiver[1], item.id) {
                            continue;
                        }
                        builders.push(self.method(method)?);
                    } else {
                        constructors.push(self.method(method)?);
                    }
                    referenced_types(function, self, &mut referenced);
                }
            } else {
                let trait_id = rustdoc::id(&implementation["trait"]["id"])?;
                let Some(trait_path) = self.paths.get(&trait_id) else {
                    return Err(invalid(format!("Missing trait path {trait_id}")));
                };
                if !matches!(
                    trait_path.path.first().map(String::as_str),
                    Some("gpui_component" | "gpui_base")
                ) {
                    continue;
                }
                let mut methods = Vec::new();
                let (owner, definition) = self.resolve(trait_id, definitions)?;
                if definition.inner["trait"]["is_auto"] == true {
                    continue;
                }
                for id in rustdoc::array(&definition.inner["trait"], "items")? {
                    let method = owner.item(rustdoc::id(id)?)?;
                    if let Some(function) = method.inner.get("function") {
                        methods.push(owner.method(method)?);
                        referenced_types(function, owner, &mut referenced);
                    }
                }
                methods.sort_by(|a, b| a.name.cmp(&b.name).then(a.signature.cmp(&b.signature)));
                let path = facade(paths.get(&trait_id).unwrap_or(&trait_path.path));
                let name = trait_path
                    .path
                    .last()
                    .ok_or_else(|| invalid("Empty trait path"))?
                    .clone();
                traits.insert(
                    path.clone(),
                    TraitDoc {
                        name,
                        path,
                        methods,
                    },
                );
            }
        }
        constructors.sort_by(|a, b| a.name.cmp(&b.name).then(a.signature.cmp(&b.signature)));
        builders.sort_by(|a, b| a.name.cmp(&b.name).then(a.signature.cmp(&b.signature)));
        let mut traits: Vec<_> = traits.into_values().collect();
        traits.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
        let mut related = Vec::new();
        let definition_path = self
            .paths
            .get(&item.id)
            .ok_or_else(|| invalid(format!("Missing component definition path {}", item.id)))?;
        for (id, path) in &self.paths {
            if *id == item.id || !referenced.contains(&path.path) {
                continue;
            }
            let Some(public) = paths.get(id) else {
                continue;
            };
            if parent(&path.path) != parent(&definition_path.path)
                && parent(public) != parent(&paths[&item.id])
            {
                continue;
            }
            let (owner, target) = self.resolve(*id, definitions)?;
            if target.visibility != "public" {
                continue;
            }
            let (kind, variants) = if let Some(enumeration) = target.inner.get("enum") {
                let variants = rustdoc::array(enumeration, "variants")?
                    .iter()
                    .map(|id| {
                        owner
                            .item(rustdoc::id(id)?)?
                            .name
                            .clone()
                            .ok_or_else(|| invalid("Enum variant has no name"))
                    })
                    .collect::<Result<_, _>>()?;
                (RelatedKind::Enum, variants)
            } else if target.inner.get("struct").is_some() {
                (RelatedKind::Struct, Vec::new())
            } else {
                continue;
            };
            related.push(RelatedDoc {
                name: target
                    .name
                    .clone()
                    .ok_or_else(|| invalid("Related type has no name"))?,
                path: facade(public),
                kind,
                summary: summary(target.docs.as_deref().unwrap_or_default()),
                variants,
            });
        }
        related.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
        let docs = item.docs.clone().unwrap_or_default();
        Ok(ComponentDoc {
            name,
            path: facade(&paths[&item.id]),
            kind,
            summary: summary(&docs),
            docs,
            constructors,
            builders,
            traits,
            related,
            examples: Vec::new(),
            templates: Vec::new(),
        })
    }
}

fn is_self(value: &Value, id: u64) -> bool {
    value.get("generic").is_some_and(|name| name == "Self")
        || value["resolved_path"]["id"].as_u64() == Some(id)
}

fn referenced_types(value: &Value, document: &Document, result: &mut BTreeSet<Vec<String>>) {
    match value {
        Value::Object(fields) => {
            if let Some(path) = fields
                .get("resolved_path")
                .and_then(|path| path["id"].as_u64())
                .and_then(|id| document.paths.get(&id))
            {
                result.insert(path.path.clone());
            }
            for value in fields.values() {
                referenced_types(value, document, result);
            }
        }
        Value::Array(items) => {
            for item in items {
                referenced_types(item, document, result);
            }
        }
        _ => {}
    }
}

fn parent(path: &[String]) -> &[String] {
    &path[..path.len().saturating_sub(1)]
}

fn facade(path: &[String]) -> String {
    match path.split_first() {
        Some((root, rest)) if root == "gpui_component" => {
            format!("gpui_kit::component::{}", rest.join("::"))
        }
        Some((root, rest)) if root == "gpui_base" => format!("gpui_kit::base::{}", rest.join("::")),
        _ => path.join("::"),
    }
}

fn summary(docs: &str) -> String {
    docs.trim()
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}
