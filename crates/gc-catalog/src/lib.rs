//! Rustdoc-derived component documentation. No toolkit or display is needed.
//!
//! Generation accepts one explicitly supported rustdoc format; unsupported shapes fail rather
//! than silently dropping signatures. The checked-in catalog is loaded by the CLI with `load`.

mod derive;
mod rustdoc;

pub use derive::derive_catalog;
use gc_contract::{
    Catalog, ComponentDoc, ErrorCode, GpcError, KIT_VERSION, SearchData, SearchDomain, SearchHit,
    Suggestion,
};

pub fn load(json: &str) -> Result<Catalog, GpcError> {
    let catalog: Catalog = serde_json::from_str(json)
        .map_err(|error| invalid(format!("Cannot parse catalog: {error}")))?;
    if catalog.kit_version != KIT_VERSION {
        return Err(invalid(format!(
            "Catalog Kit version {} does not match {KIT_VERSION}",
            catalog.kit_version
        )));
    }
    if catalog
        .components
        .windows(2)
        .any(|pair| pair[0].name >= pair[1].name)
    {
        return Err(invalid("Catalog component names must be unique and sorted"));
    }
    Ok(catalog)
}

pub fn lookup<'a>(catalog: &'a Catalog, name: &str) -> Result<&'a ComponentDoc, GpcError> {
    catalog
        .components
        .iter()
        .find(|component| component.name == name)
        .or_else(|| {
            catalog
                .components
                .iter()
                .find(|component| component.name.eq_ignore_ascii_case(name))
        })
        .ok_or_else(|| {
            GpcError::new(
                ErrorCode::UnknownComponent,
                format!("Unknown component: {name}"),
            )
            .with_suggestions(nearest_names(
                name,
                catalog
                    .components
                    .iter()
                    .map(|component| component.name.as_str()),
            ))
        })
}

/// Stable nearest-name ordering: edit distance, then name. Suggestions are not limited to hits.
pub fn nearest_names<'a>(query: &str, names: impl Iterator<Item = &'a str>) -> Vec<Suggestion> {
    let query = query.to_lowercase();
    let mut ranked: Vec<_> = names
        .map(|name| (edit_distance(&query, &name.to_lowercase()), name))
        .collect();
    ranked.sort_unstable();
    ranked
        .into_iter()
        .take(3)
        .map(|(distance, name)| Suggestion {
            name: name.to_owned(),
            reason: format!("Name differs by {distance} edit(s)"),
        })
        .collect()
}

/// Rank a normalized query against a name, then searchable documentation. Scores are ordinal.
/// Exact > prefix > substring > a small edit distance > documentation/method match.
pub fn match_score(
    query: &str,
    name: &str,
    text: impl Iterator<Item = impl AsRef<str>>,
) -> Option<f32> {
    let name = name.to_lowercase();
    if query.is_empty() {
        return None;
    }
    if name == query {
        return Some(500.0);
    }
    if name.starts_with(query) {
        return Some(400.0);
    }
    if name.contains(query) {
        return Some(300.0);
    }
    let max_distance = if query.chars().count() >= 5 { 2 } else { 1 };
    if name.chars().count().abs_diff(query.chars().count()) <= max_distance {
        let distance = edit_distance(query, &name);
        if distance <= max_distance {
            return Some(200.0 - distance as f32);
        }
    }
    if text
        .into_iter()
        .any(|part| part.as_ref().to_lowercase().contains(query))
    {
        Some(100.0)
    } else {
        None
    }
}

pub fn search(catalog: &Catalog, query: &str, limit: usize) -> Result<SearchData, GpcError> {
    let normalized = query.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(GpcError::new(
            ErrorCode::InvalidArgument,
            "Search query must not be blank",
        ));
    }
    let results =
        catalog
            .components
            .iter()
            .filter_map(|component| {
                let text =
                    std::iter::once(component.summary.as_str())
                        .chain(component.builders.iter().map(|method| method.name.as_str()))
                        .chain(component.traits.iter().flat_map(|item| {
                            item.methods.iter().map(|method| method.name.as_str())
                        }));
                match_score(&normalized, &component.name, text).map(|score| SearchHit {
                    domain: SearchDomain::Component,
                    name: component.name.clone(),
                    summary: component.summary.clone(),
                    score,
                    follow_up: format!("gpc component {}", component.name),
                })
            })
            .collect();
    Ok(rank_results(query, results, limit))
}

pub fn rank_results(query: &str, mut results: Vec<SearchHit>, limit: usize) -> SearchData {
    results.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.follow_up.cmp(&b.follow_up))
    });
    let match_count = results.len();
    results.truncate(limit);
    SearchData {
        query: query.to_owned(),
        match_count,
        results,
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<_> = b.chars().collect();
    let mut row: Vec<_> = (0..=b.len()).collect();
    for (i, left) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = (row[j] + 1)
                .min(old + 1)
                .min(diagonal + usize::from(left != *right));
            diagonal = old;
        }
    }
    row[b.len()]
}

pub(crate) fn invalid(message: impl Into<String>) -> GpcError {
    GpcError::new(ErrorCode::CatalogInvalid, message)
}

/// Generate deterministic pretty JSON, ending in a newline, from a primary crate and extras.
pub fn generate(inputs: &[std::path::PathBuf], output: &std::path::Path) -> Result<(), GpcError> {
    let sources = inputs
        .iter()
        .map(|path| {
            std::fs::read_to_string(path)
                .map_err(|error| invalid(format!("Cannot read {}: {error}", path.display())))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (primary, extras) = sources.split_first().ok_or_else(|| {
        GpcError::new(
            ErrorCode::MissingArgument,
            "A primary rustdoc JSON file is required",
        )
    })?;
    let extras: Vec<_> = extras.iter().map(String::as_str).collect();
    let catalog = derive_catalog(primary, &extras)?;
    let mut bytes =
        serde_json::to_vec_pretty(&catalog).map_err(|error| invalid(error.to_string()))?;
    bytes.push(b'\n');
    if let Some(parent) = output.parent().filter(|path| !path.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| {
            GpcError::new(
                ErrorCode::WriteFailed,
                format!("Cannot create {}: {error}", parent.display()),
            )
        })?;
    }
    std::fs::write(output, bytes).map_err(|error| {
        GpcError::new(
            ErrorCode::WriteFailed,
            format!("Cannot write {}: {error}", output.display()),
        )
    })
}
