use std::collections::HashMap;

use gc_contract::{
    ErrorCode, Expected, GpcError, Issue, IssueCode, Node, NodeAction, NumericValue, Scope,
    SnapshotData, Suggestion, SurfaceInfo, Target, Toggled,
};
use gpui_kit::accesskit::{self, Action, NodeId, Role, TreeUpdate};

pub(crate) const ROOT: NodeId = NodeId(0);

pub(crate) fn node_ref(id: NodeId) -> String {
    format!("n{:x}", id.0)
}

fn role_name(role: Role) -> String {
    let mut name = format!("{role:?}");
    name[..1].make_ascii_lowercase();
    name
}

pub(crate) fn action(action: NodeAction) -> Action {
    match action {
        NodeAction::Press => Action::Click,
        NodeAction::Focus => Action::Focus,
        NodeAction::SetValue => Action::SetValue,
        NodeAction::Increment => Action::Increment,
        NodeAction::Decrement => Action::Decrement,
        NodeAction::Expand => Action::Expand,
        NodeAction::Collapse => Action::Collapse,
        NodeAction::ScrollIntoView => Action::ScrollIntoView,
    }
}

// Individual operable widgets, including selectable items, links, editable fields and range
// controls. Containers (listBox, tree, menu, grid, tabList, radioGroup), structural roles and
// read-only indicators (meter, progressIndicator) need not themselves accept an action.
fn control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::DefaultButton
            | Role::CheckBox
            | Role::RadioButton
            | Role::Switch
            | Role::Link
            | Role::TreeItem
            | Role::ListBoxOption
            | Role::MenuListOption
            | Role::MenuItem
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Tab
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::SearchInput
            | Role::DateInput
            | Role::DateTimeInput
            | Role::WeekInput
            | Role::MonthInput
            | Role::TimeInput
            | Role::EmailInput
            | Role::NumberInput
            | Role::PasswordInput
            | Role::PhoneNumberInput
            | Role::UrlInput
            | Role::ColorWell
            | Role::ComboBox
            | Role::EditableComboBox
            | Role::DisclosureTriangle
            | Role::ScrollBar
            | Role::Slider
            | Role::SpinButton
            | Role::Splitter
            | Role::PdfActionableHighlight
            | Role::DocBackLink
            | Role::DocBiblioRef
            | Role::DocGlossRef
            | Role::DocNoteRef
    )
}

fn has_name(node: &accesskit::Node) -> bool {
    node.label().is_some_and(|name| !name.is_empty())
}

fn has_action(node: &accesskit::Node) -> bool {
    NodeAction::ALL
        .into_iter()
        .any(|item| node.supports_action(action(item)))
}

/// A borrowed full frame; index once, and materialize only the nodes a caller will return.
pub(crate) struct Frame<'a> {
    update: &'a TreeUpdate,
    nodes: HashMap<NodeId, &'a accesskit::Node>,
    scale: f64,
}

impl<'a> Frame<'a> {
    pub(crate) fn new(update: &'a TreeUpdate, scale: f32) -> Result<Self, GpcError> {
        let nodes: HashMap<_, _> = update.nodes.iter().map(|(id, node)| (*id, node)).collect();
        if !nodes.contains_key(&ROOT) {
            return Err(GpcError::new(
                ErrorCode::DriveUnavailable,
                "The window has not drawn an accessibility tree",
            ));
        }
        Ok(Self {
            update,
            nodes,
            scale: f64::from(scale),
        })
    }

    fn walk(&self, root: NodeId, visit: &mut impl FnMut(NodeId, &accesskit::Node)) {
        if let Some(node) = self.nodes.get(&root) {
            visit(root, node);
            for child in node.children() {
                self.walk(*child, visit);
            }
        }
    }

    pub(crate) fn node(&self, id: NodeId) -> Node {
        let node = self.nodes[&id];
        let numeric = NumericValue {
            value: node.numeric_value(),
            min: node.min_numeric_value(),
            max: node.max_numeric_value(),
            step: node.numeric_value_step(),
        };
        Node {
            node_ref: node_ref(id),
            role: role_name(node.role()),
            name: node.label().map(str::to_owned),
            id: node.author_id().map(str::to_owned),
            value: node.value().map(str::to_owned),
            description: node.description().map(str::to_owned),
            placeholder: node.placeholder().map(str::to_owned),
            toggled: node.toggled().map(|value| match value {
                accesskit::Toggled::True => Toggled::True,
                accesskit::Toggled::False => Toggled::False,
                accesskit::Toggled::Mixed => Toggled::Mixed,
            }),
            selected: node.is_selected(),
            expanded: node.is_expanded(),
            disabled: node.is_disabled(),
            focused: id != ROOT && id == self.update.focus,
            numeric: (numeric != NumericValue::default()).then_some(numeric),
            level: node.level().map(|level| level as u32),
            actions: NodeAction::ALL
                .into_iter()
                .filter(|item| node.supports_action(action(*item)))
                .collect(),
            bounds: node.bounds().map(|bounds| {
                [
                    (bounds.x0 / self.scale) as f32,
                    (bounds.y0 / self.scale) as f32,
                    ((bounds.x1 - bounds.x0) / self.scale) as f32,
                    ((bounds.y1 - bounds.y0) / self.scale) as f32,
                ]
            }),
            children: Vec::new(),
        }
    }

    fn subtree(&self, id: NodeId, interactive: bool) -> Node {
        let mut root = self.node(id);
        self.children(id, interactive, &mut root.children);
        root
    }

    fn children(&self, id: NodeId, interactive: bool, children: &mut Vec<Node>) {
        for child in self.nodes[&id].children() {
            if let Some(node) = self.nodes.get(child) {
                if interactive && !has_name(node) && !has_action(node) {
                    self.children(*child, interactive, children);
                } else {
                    children.push(self.subtree(*child, interactive));
                }
            }
        }
    }

    fn id_counts(&self) -> HashMap<&str, usize> {
        // Borrow strings from the frame, not from the traversal callback's shorter borrow.
        let mut counts = HashMap::new();
        self.walk(ROOT, &mut |id, _| {
            if let Some(author_id) = self.nodes[&id].author_id() {
                *counts.entry(author_id).or_insert(0) += 1;
            }
        });
        counts
    }

    fn issues(&self) -> Vec<Issue> {
        let counts = self.id_counts();
        let mut issues = Vec::new();
        self.walk(ROOT, &mut |id, node| {
            let mut issue = |code, message| {
                issues.push(Issue {
                    code,
                    node_ref: node_ref(id),
                    message,
                })
            };
            if !has_name(node)
                && (node.supports_action(Action::Click) || node.supports_action(Action::SetValue))
            {
                issue(
                    IssueCode::Unnamed,
                    format!(
                        "{} offers press or setValue but has no name",
                        role_name(node.role())
                    ),
                );
            }
            if let Some(author_id) = node.author_id().filter(|id| counts[id] > 1) {
                issue(
                    IssueCode::DuplicateId,
                    format!("id {author_id:?} is used by more than one node"),
                );
            }
            // A disabled control offers nothing on purpose.
            if control(node.role()) && !has_action(node) && !node.is_disabled() {
                issue(
                    IssueCode::Inert,
                    format!("{} offers no action", role_name(node.role())),
                );
            }
        });
        issues
    }

    pub(crate) fn snapshot(
        &self,
        surface: &SurfaceInfo,
        scope: &Scope,
    ) -> Result<SnapshotData, GpcError> {
        let root = scope
            .within
            .as_ref()
            .map(|target| self.resolve(target))
            .transpose()?
            .unwrap_or(ROOT);
        Ok(SnapshotData {
            surface: surface.clone(),
            focus: (self.update.focus != ROOT).then(|| node_ref(self.update.focus)),
            root: self.subtree(root, scope.interactive),
            issues: self.issues(),
        })
    }

    pub(crate) fn resolve(&self, target: &Target) -> Result<NodeId, GpcError> {
        let root = target
            .within
            .as_ref()
            .map(|within| self.resolve(within))
            .transpose()?
            .unwrap_or(ROOT);
        if usize::from(target.node_ref.is_some())
            + usize::from(target.id.is_some())
            + usize::from(target.name.is_some())
            != 1
            || (target.role.is_some() && target.name.is_none())
        {
            return Err(GpcError::new(
                ErrorCode::InvalidArgument,
                "A target needs exactly one of ref, id or name; role can only narrow a name",
            ));
        }
        let mut first = None;
        let mut candidates = Vec::new();
        let mut search = |folded: Option<&str>| {
            self.walk(root, &mut |id, node| {
                let matches = if let Some(reference) = &target.node_ref {
                    // Only canonical lowercase hex refs are addresses exposed by snapshots.
                    reference
                        .strip_prefix('n')
                        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
                        == Some(id.0)
                        && reference == &node_ref(id)
                } else if let Some(author_id) = &target.id {
                    node.author_id() == Some(author_id.as_str())
                } else {
                    node.label().is_some_and(|label| match folded {
                        Some(name) => label.to_lowercase() == name,
                        None => Some(label) == target.name.as_deref(),
                    }) && target
                        .role
                        .as_ref()
                        .is_none_or(|role| role_name(node.role()) == *role)
                };
                if matches {
                    if let Some(previous) = first {
                        if candidates.is_empty() {
                            candidates.push(previous);
                        }
                        candidates.push(id);
                    } else {
                        first = Some(id);
                    }
                }
            });
            first.is_some()
        };
        if !search(None) {
            if let Some(name) = &target.name {
                search(Some(&name.to_lowercase()));
            }
        }
        if !candidates.is_empty() {
            let counts = self.id_counts();
            let suggestions = candidates
                .into_iter()
                .map(|id| {
                    let node = self.nodes[&id];
                    let address = match node.author_id().filter(|id| counts[id] == 1) {
                        Some(author_id) => Target::id(author_id),
                        None => Target::node_ref(node_ref(id)),
                    };
                    Suggestion {
                        name: serde_json::to_string(&address)
                            .expect("a target contains only strings"),
                        reason: format!(
                            "{} {:?}",
                            role_name(node.role()),
                            node.label().unwrap_or("")
                        ),
                    }
                })
                .collect();
            return Err(GpcError::new(
                ErrorCode::TargetAmbiguous,
                "Target matches more than one node",
            )
            .with_suggestions(suggestions));
        }
        first.ok_or_else(|| GpcError::new(ErrorCode::TargetNotFound, "Target matches no node"))
    }
}

fn compare<T: serde::Serialize + PartialEq>(
    field: &str,
    expected: &T,
    actual: &T,
) -> Result<(), GpcError> {
    if expected == actual {
        return Ok(());
    }
    Err(GpcError::new(
        ErrorCode::ExpectationFailed,
        format!(
            "{field}: expected {}, read {}",
            serde_json::to_string(expected).expect("expected fields are serializable"),
            serde_json::to_string(actual).expect("node fields are serializable"),
        ),
    ))
}

pub(crate) fn check_expected(expected: &Expected, node: Option<&Node>) -> Result<(), GpcError> {
    if let Some(absent) = expected.absent {
        compare("absent", &absent, &node.is_none())?;
    }
    if node.is_none() && expected.absent.is_none() {
        return Err(GpcError::new(
            ErrorCode::TargetNotFound,
            "Target matches no node",
        ));
    }
    if let Some(value) = expected.name.as_deref() {
        compare(
            "name",
            &Some(value),
            &node.and_then(|node| node.name.as_deref()),
        )?;
    }
    if let Some(value) = expected.value.as_deref() {
        compare(
            "value",
            &Some(value),
            &node.and_then(|node| node.value.as_deref()),
        )?;
    }
    if let Some(value) = expected.toggled {
        compare("toggled", &Some(value), &node.and_then(|node| node.toggled))?;
    }
    if let Some(value) = expected.selected {
        compare(
            "selected",
            &Some(value),
            &node.and_then(|node| node.selected),
        )?;
    }
    if let Some(value) = expected.expanded {
        compare(
            "expanded",
            &Some(value),
            &node.and_then(|node| node.expanded),
        )?;
    }
    if let Some(value) = expected.disabled {
        compare("disabled", &Some(value), &node.map(|node| node.disabled))?;
    }
    if let Some(value) = expected.focused {
        compare("focused", &Some(value), &node.map(|node| node.focused))?;
    }
    Ok(())
}
