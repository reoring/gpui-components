use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::NamedTempFile;

use super::*;
use catalog::DraftValue;

pub(super) const MAX_BYTES: usize = 8 * 1024 * 1024;
pub(super) type Portable = Fragment<Option<DraftValue>, ()>;

/// Heap storage retained by a preset or template, excluding the inline draft itself.
pub(super) fn payload_bytes(data: Option<&DraftValue>) -> usize {
    use serde_json::Value;

    fn config_bytes(value: &Value) -> usize {
        match value {
            Value::String(text) => text.capacity(),
            Value::Array(items) => {
                items.capacity() * size_of::<Value>()
                    + items.iter().map(config_bytes).sum::<usize>()
            }
            Value::Object(fields) => fields
                .iter()
                .map(|(key, value)| {
                    size_of::<(String, Value)>() + key.capacity() + config_bytes(value)
                })
                .sum(),
            Value::Bool(_) | Value::Number(_) | Value::Null => 0,
        }
    }

    match data {
        Some(DraftValue::Text(s) | DraftValue::Choice { choice: s }) => s.capacity(),
        Some(DraftValue::Plugin { plugin, config, .. }) => plugin.capacity() + config_bytes(config),
        Some(DraftValue::Number { .. }) | None => 0,
    }
}

/// One explicit file per editor. A first save never overwrites an existing file.
pub(super) struct FileSlot {
    path: PathBuf,
    previous: Option<Arc<String>>,
    pub busy: bool,
}

impl FileSlot {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            previous: None,
            busy: false,
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Not a regular file".into());
    }
    file.take((MAX_BYTES + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() > MAX_BYTES {
        return Err("Document exceeds 8 MiB".into());
    }
    Ok(text)
}

fn save(path: &Path, previous: Option<&String>, text: &str) -> Result<(), String> {
    if text.len() > MAX_BYTES {
        return Err("Document exceeds 8 MiB".into());
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes())
        .and_then(|_| file.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    if let Some(expected) = previous {
        if read(path)? != *expected {
            return Err("File changed on disk; load before saving".into());
        }
        file.persist(path).map_err(|e| e.error.to_string())?;
    } else {
        file.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "File already exists; load before saving".to_owned()
            } else {
                e.error.to_string()
            }
        })?;
    }
    Ok(())
}

pub(super) fn card_spec(node: &Node<Option<DraftValue>>) -> Option<&'static catalog::Spec> {
    catalog::spec(&node.kind).filter(|spec| {
        node.handles == spec.ports && node.min_size == spec.min && spec.accepts(node.data.as_ref())
    })
}

/// A graph can be structurally valid yet not be a document this catalog can render.
fn validate(graph: &Portable) -> Result<(), String> {
    let groups: std::collections::HashSet<_> = graph
        .nodes
        .iter()
        .filter(|n| n.shape == NodeShape::Group)
        .map(|n| n.id)
        .collect();
    for node in &graph.nodes {
        if node.parent.is_some_and(|p| !groups.contains(&p)) {
            return Err("Parent must be a group".into());
        }
        let valid = match node.shape {
            NodeShape::Group => node.kind == "Group" && node.data.is_none(),
            NodeShape::Reroute => {
                node.kind == "Reroute"
                    && node.data.is_none()
                    && node
                        .handles
                        .iter()
                        .all(|p| matches!(p.socket, TEXT | NUMBER))
            }
            NodeShape::Card => card_spec(node).is_some(),
        };
        if !valid {
            return Err(format!("Invalid type or payload on node {}", node.id.0));
        }
    }
    Ok(())
}

fn decode_document(text: &str) -> Result<(Portable, Viewport), String> {
    let (graph, viewport) = Portable::from_document_json(text)?;
    validate(&graph)?;
    Ok((graph, viewport))
}

fn decode_clipboard(text: &str) -> Result<Portable, String> {
    if text.len() > MAX_BYTES {
        return Err("Clipboard exceeds 8 MiB".into());
    }
    let graph = Portable::from_clipboard_json(text)
        .map_err(|_| "Clipboard does not contain a flow selection")?;
    validate(&graph)?;
    Ok(graph)
}

pub(super) fn freeze(graph: Fragment<Option<Draft>, ()>, cx: &App) -> Portable {
    Portable {
        nodes: graph
            .nodes
            .into_iter()
            .map(|n| n.map_data(|data| data.map(|d| d.save(cx))))
            .collect(),
        edges: graph.edges,
    }
}

pub(super) fn hydrate(
    graph: Portable,
    window: &mut Window,
    cx: &mut Context<Example>,
) -> Fragment<Option<Draft>, ()> {
    Fragment {
        nodes: graph
            .nodes
            .into_iter()
            .map(|n| n.map_data(|data| data.map(|value| Draft::new(value, window, cx))))
            .collect(),
        edges: graph.edges,
    }
}

impl Example {
    pub(super) fn copy(&mut self, cx: &mut Context<Self>) -> Result<&'static str, String> {
        let fragment = Fragment::from_selection(&self.flow, self.state.selection())
            .map_err(|_| "Select nodes to copy")?;
        let text = freeze(fragment, cx).to_clipboard_json()?;
        if text.len() > MAX_BYTES {
            return Err("Selection exceeds 8 MiB".into());
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.paste_count = 0;
        Ok("Copied selection")
    }

    pub(super) fn paste(
        &mut self,
        world: Option<Vec2>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<&'static str, String> {
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .ok_or("No copied nodes")?;
        let fragment = decode_clipboard(&text)?;
        if self.locked && !fragment.edges.is_empty() {
            return Err("Connections locked".into());
        }
        let offset = if let Some(at) = world {
            let top_left = fragment
                .nodes
                .iter()
                .filter(|n| n.parent.is_none())
                .map(|n| n.position)
                .reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.min(b.y)))
                .ok_or("No copied nodes")?;
            at - top_left
        } else {
            let d = 32. * (self.paste_count + 1) as f32 / self.state.zoom();
            Vec2::new(d, d)
        };
        let (fragment, next) = fragment
            .remap(self.next_id, offset)
            .map_err(|e| format!("Cannot paste: {e:?}"))?;
        let roots: Vec<_> = fragment
            .nodes
            .iter()
            .filter(|n| n.parent.is_none())
            .map(|n| n.id)
            .collect();
        let mut change = Change::new(self.flow.revision());
        change.add = hydrate(fragment, window, cx);
        self.change(change, next, roots)?;
        self.paste_count = (self.paste_count + 1) % 6;
        Ok("Pasted selection")
    }

    pub(super) fn file_action(&mut self, write: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.file.busy {
            return;
        }
        self.file.busy = true;
        self.status = if write { "Saving…" } else { "Loading…" }.into();
        let path = self.file.path.clone();
        let previous = self.file.previous.clone();
        let base = (self.flow.revision(), self.draft_revision);
        let snapshot = write.then(|| {
            let graph = Fragment {
                nodes: self.flow.nodes().to_vec(),
                edges: self.flow.edges().to_vec(),
            };
            (freeze(graph, cx), self.root_viewport())
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if let Some((graph, viewport)) = snapshot {
                        let text = graph.to_document_json(viewport)?;
                        save(&path, previous.as_deref(), &text)?;
                        Ok::<_, String>((text, None))
                    } else {
                        let text = read(&path)?;
                        let (graph, viewport) = decode_document(&text)?;
                        Ok((text, Some((graph, viewport))))
                    }
                })
                .await;
            this.update_in(cx, |editor, window, cx| {
                editor.file.busy = false;
                let outcome = result.and_then(|(text, loaded)| {
                    if let Some((graph, viewport)) = loaded {
                        if base != (editor.flow.revision(), editor.draft_revision)
                            || editor.state.active()
                            || editor.picker.is_some()
                            || editor.menu.is_some()
                        {
                            return Err("Load cancelled: editor changed".into());
                        }
                        editor.restore(graph, viewport, window, cx)?;
                    }
                    editor.file.previous = Some(Arc::new(text));
                    Ok(())
                });
                let filename = editor.file.path.display();
                editor.status = match outcome {
                    Ok(()) => {
                        format!("{} {filename}", if write { "Saved" } else { "Loaded" }).into()
                    }
                    Err(error) => format!("{filename}: {error}").into(),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn restore(
        &mut self,
        graph: Portable,
        viewport: Viewport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let max = graph
            .nodes
            .iter()
            .map(|n| n.id.0)
            .chain(graph.edges.iter().map(|e| e.id.0))
            .max()
            .unwrap_or(0);
        let next = max.checked_add(1).ok_or("No free identifiers")?;
        let restored = hydrate(graph, window, cx);
        let flow = Flow::try_new(restored.nodes, restored.edges)
            .map_err(|err| format!("Invalid document: {err:?}"))?;
        self.replace_document(flow, next);
        self.state.zoom_at(Vec2::ZERO, viewport.zoom);
        self.state.pan_by(viewport.translation);
        self.route = viewport.route;
        window.focus(&self.focus, cx);
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn plugin_cards() -> impl Iterator<Item = Node<Option<DraftValue>>> {
    plugins::registry()
        .entries()
        .enumerate()
        .map(|(index, (plugin, spec))| Node {
            shape: NodeShape::Card,
            collapsed: false,
            id: NodeId(index as u64 + 1),
            kind: spec.name.into(),
            parent: None,
            min_size: spec.min,
            position: Vec2::ZERO,
            size: spec.size,
            handles: spec.ports.to_vec(),
            data: Some(DraftValue::Plugin {
                plugin: plugin.kind.into(),
                version: plugin.version,
                config: (plugin.defaults)(),
            }),
        })
}

#[cfg(test)]
mod tests {
    use super::{
        DraftValue, Portable, Route, Vec2, Viewport, decode_clipboard, decode_document,
        plugin_cards, read, save,
    };
    use serde_json::{Value, json};

    const VIEW: Viewport = Viewport {
        translation: Vec2::ZERO,
        zoom: 1.,
        route: Route::SmoothStep,
    };

    #[test]
    fn configured_and_stateless_extensions_round_trip_in_files_and_selections() {
        let mut graph = Portable {
            nodes: plugin_cards().collect(),
            edges: Vec::new(),
        };
        let factor = graph
            .nodes
            .iter_mut()
            .find_map(|node| match &mut node.data {
                Some(DraftValue::Plugin { config, .. }) => config.get_mut("factor"),
                _ => None,
            });
        *factor.unwrap() = json!(4.0);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("extensions.json");
        save(&path, None, &graph.to_document_json(VIEW).unwrap()).unwrap();
        let (loaded, _) = decode_document(&read(&path).unwrap()).unwrap();
        let pasted = decode_clipboard(&loaded.to_clipboard_json().unwrap()).unwrap();
        let (pasted, _) = pasted.remap(100, Vec2::ZERO).unwrap();
        for (original, copy) in graph.nodes.iter().zip(&pasted.nodes) {
            assert_ne!(copy.id, original.id);
            assert_eq!(copy.kind, original.kind);
            assert_eq!(copy.handles, original.handles);
            assert_eq!(copy.data, original.data);
        }
    }

    #[test]
    fn malformed_extensions_reject_the_whole_document_and_clipboard() {
        let graph = Portable {
            nodes: plugin_cards().collect(),
            edges: Vec::new(),
        };
        let document: Value = serde_json::from_str(&graph.to_document_json(VIEW).unwrap()).unwrap();
        let clipboard: Value = serde_json::from_str(&graph.to_clipboard_json().unwrap()).unwrap();
        let reject = |corrupt: fn(&mut Value)| {
            let invalid = |mut envelope: Value| {
                let nodes = envelope["graph"]["nodes"].as_array_mut().unwrap();
                corrupt(nodes.last_mut().unwrap());
                envelope.to_string()
            };
            assert!(decode_document(&invalid(document.clone())).is_err());
            assert!(decode_clipboard(&invalid(clipboard.clone())).is_err());
        };
        reject(|node| node["kind"] = json!("unregistered"));
        reject(|node| node["data"]["plugin"] = json!("unregistered"));
        reject(|node| {
            let version = node["data"]["version"].as_u64().unwrap();
            node["data"]["version"] = json!(version ^ 1);
        });
        reject(|node| node["data"] = Value::Null);
        reject(|node| {
            node["data"].as_object_mut().unwrap().remove("config");
        });
        reject(|node| node["data"]["config"] = json!({"factor": -1.0}));
        reject(|node| node["data"]["code"] = json!("not portable"));
        reject(|node| node["handles"][0]["offset"] = json!(0.125));
    }

    #[test]
    fn first_save_and_external_edits_never_overwrite_unknown_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("graph.json");
        save(&path, None, "first").unwrap();
        assert!(save(&path, None, "second").is_err());
        let first = read(&path).unwrap();
        assert_eq!(first, "first");
        save(&path, Some(&first), "second").unwrap();
        assert!(save(&path, Some(&first), "third").is_err());
        assert_eq!(read(&path).unwrap(), "second");
    }
}
