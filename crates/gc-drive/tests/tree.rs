// Test the pure model directly without making it a public API or opening a window.

use gc_contract::{
    ErrorCode, Expected, IssueCode, NodeAction, NumericValue, Scope, SurfaceInfo, SurfaceKind,
    Target, Toggled,
};
use gpui_kit::accesskit::{Action, Node, NodeId, Rect, Role, Tree, TreeId, TreeUpdate};

#[path = "../src/tree.rs"]
mod tree;
use tree::Frame;

fn surface() -> SurfaceInfo {
    SurfaceInfo {
        kind: SurfaceKind::Showcase,
        id: "test".into(),
        title: "Test".into(),
        width: 400,
        height: 300,
    }
}

fn update(children: Vec<(u64, Node)>) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_children(
        children
            .iter()
            .map(|(id, _)| NodeId(*id))
            .collect::<Vec<_>>(),
    );
    TreeUpdate {
        nodes: std::iter::once((NodeId(0), root))
            .chain(children.into_iter().map(|(id, node)| (NodeId(id), node)))
            .collect(),
        tree: Some(Tree::new(NodeId(0))),
        tree_id: TreeId::ROOT,
        focus: NodeId(0),
    }
}

fn named(role: Role, name: &str) -> Node {
    let mut node = Node::new(role);
    node.set_label(name);
    node
}

#[test]
fn every_node_field_and_device_pixel_bounds_reach_the_snapshot() {
    let mut input = named(Role::TextInput, "Project");
    input.set_author_id("form.project");
    input.set_value("Apollo");
    input.set_description("Project title");
    input.set_placeholder("Name");
    input.set_toggled(gpui_kit::accesskit::Toggled::Mixed);
    input.set_selected(false);
    input.set_expanded(true);
    input.set_disabled();
    input.set_numeric_value(5.);
    input.set_min_numeric_value(1.);
    input.set_max_numeric_value(10.);
    input.set_numeric_value_step(0.5);
    input.set_level(3);
    input.set_bounds(Rect::new(20., 40., 220., 100.));
    for action in [
        Action::Click,
        Action::Focus,
        Action::SetValue,
        Action::Increment,
        Action::Decrement,
        Action::Expand,
        Action::Collapse,
        Action::ScrollIntoView,
    ] {
        input.add_action(action);
    }
    let mut update = update(vec![
        (0xabc, input),
        (2, Node::new(Role::CheckBox)),
        (3, Node::new(Role::Button)),
    ]);
    update.focus = NodeId(0xabc);
    let snapshot = Frame::new(&update, 2.)
        .unwrap()
        .snapshot(&surface(), &Scope::default())
        .unwrap();
    assert_eq!(snapshot.focus.as_deref(), Some("nabc"));
    assert_eq!(snapshot.root.node_ref, "n0");
    assert_eq!(snapshot.root.role, "window");
    assert!(!snapshot.root.focused);
    let node = &snapshot.root.children[0];
    assert_eq!(node.node_ref, "nabc");
    assert_eq!(node.role, "textInput");
    assert_eq!(node.name.as_deref(), Some("Project"));
    assert_eq!(node.id.as_deref(), Some("form.project"));
    assert_eq!(node.value.as_deref(), Some("Apollo"));
    assert_eq!(node.description.as_deref(), Some("Project title"));
    assert_eq!(node.placeholder.as_deref(), Some("Name"));
    assert_eq!(node.toggled, Some(Toggled::Mixed));
    assert_eq!(node.selected, Some(false));
    assert_eq!(node.expanded, Some(true));
    assert!(node.disabled && node.focused);
    assert_eq!(
        node.numeric,
        Some(NumericValue {
            value: Some(5.),
            min: Some(1.),
            max: Some(10.),
            step: Some(0.5)
        })
    );
    assert_eq!(node.level, Some(3));
    assert_eq!(node.bounds, Some([10., 20., 100., 30.]));
    assert_eq!(node.actions, NodeAction::ALL);
    assert_eq!(snapshot.root.children[1].role, "checkBox");
    assert_eq!(snapshot.root.children[2].role, "button");
}

#[test]
fn missing_properties_stay_absent_and_root_focus_means_no_focus() {
    let update = update(vec![(1, Node::new(Role::Label))]);
    let frame = Frame::new(&update, 1.).unwrap();
    let snapshot = frame.snapshot(&surface(), &Scope::default()).unwrap();
    assert_eq!(snapshot.focus, None);
    assert_eq!(
        frame.node(NodeId(1)),
        gc_contract::Node {
            node_ref: "n1".into(),
            role: "label".into(),
            ..Default::default()
        }
    );
    for (state, expected) in [
        (gpui_kit::accesskit::Toggled::True, Toggled::True),
        (gpui_kit::accesskit::Toggled::False, Toggled::False),
    ] {
        let mut node = Node::new(Role::Switch);
        node.set_toggled(state);
        node.set_numeric_value_step(1.);
        let update = self::update(vec![(1, node)]);
        let node = Frame::new(&update, 1.).unwrap().node(NodeId(1));
        assert_eq!(node.toggled, Some(expected));
        assert_eq!(node.numeric.unwrap().value, None);
    }
}

#[test]
fn names_prefer_exact_matches_then_ignore_case_and_role_narrows_names() {
    let update = update(vec![
        (1, named(Role::Button, "Save")),
        (2, named(Role::Label, "SAVE")),
        (3, named(Role::Button, "École")),
    ]);
    let frame = Frame::new(&update, 1.).unwrap();
    assert_eq!(frame.resolve(&Target::name("Save")).unwrap(), NodeId(1));
    assert_eq!(frame.resolve(&Target::name("éCOLE")).unwrap(), NodeId(3));
    assert_eq!(
        frame
            .resolve(&Target {
                role: Some("button".into()),
                ..Target::name("save")
            })
            .unwrap(),
        NodeId(1)
    );
    assert_eq!(
        frame.resolve(&Target::name("save")).unwrap_err().code,
        ErrorCode::TargetAmbiguous
    );
}

#[test]
fn invalid_missing_and_ambiguous_targets_never_select_the_first_candidate() {
    let mut first = named(Role::Button, "Save");
    first.set_author_id("form.save");
    let update = update(vec![(1, first), (2, named(Role::Button, "Save"))]);
    let frame = Frame::new(&update, 1.).unwrap();
    for target in [
        Target::default(),
        Target {
            id: Some("x".into()),
            ..Target::name("Save")
        },
        Target {
            role: Some("button".into()),
            ..Target::node_ref("n1")
        },
    ] {
        let error = frame.resolve(&target).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert!(error.suggestions.is_empty());
    }
    for target in [
        Target::id("missing"),
        Target::node_ref("nfff"),
        Target::name("missing"),
    ] {
        let error = frame.resolve(&target).unwrap_err();
        assert_eq!(error.code, ErrorCode::TargetNotFound);
        assert!(error.suggestions.is_empty());
    }
    assert_eq!(frame.resolve(&Target::id("form.save")).unwrap(), NodeId(1));
    assert_eq!(frame.resolve(&Target::node_ref("n2")).unwrap(), NodeId(2));
    let error = frame.resolve(&Target::name("Save")).unwrap_err();
    assert_eq!(error.code, ErrorCode::TargetAmbiguous);
    assert_eq!(error.suggestions.len(), 2);
    assert_eq!(error.suggestions[0].name, r#"{"id":"form.save"}"#);
    assert_eq!(error.suggestions[1].name, r#"{"ref":"n2"}"#);
    for suggestion in error.suggestions {
        assert_eq!(suggestion.reason, "button \"Save\"");
        let target: Target = serde_json::from_str(&suggestion.name).unwrap();
        assert!(frame.resolve(&target).is_ok());
    }
}

#[test]
fn scope_keeps_descendants_in_tree_order_and_issues_cover_the_whole_surface() {
    let mut group = Node::new(Role::Group);
    group.set_author_id("group");
    group.set_children([NodeId(4), NodeId(3)]);
    let mut first = named(Role::Button, "Save");
    first.set_author_id("duplicate");
    first.add_action(Action::Click);
    let mut second = Node::new(Role::TextInput);
    second.set_author_id("duplicate");
    second.add_action(Action::SetValue);
    let mut root = Node::new(Role::Window);
    root.set_children([NodeId(1), NodeId(2)]);
    let update = TreeUpdate {
        nodes: vec![
            (NodeId(0), root),
            (NodeId(3), first),
            (NodeId(4), second),
            (NodeId(1), group),
            (NodeId(2), named(Role::CheckBox, "Inert")),
        ],
        tree: Some(Tree::new(NodeId(0))),
        tree_id: TreeId::ROOT,
        focus: NodeId(3),
    };
    let frame = Frame::new(&update, 1.).unwrap();
    let scope = Scope {
        within: Some(Target::id("group")),
        interactive: true,
    };
    let scoped = frame.snapshot(&surface(), &scope).unwrap();
    assert_eq!(scoped.root.node_ref, "n1");
    assert_eq!(
        scoped
            .root
            .children
            .iter()
            .map(|node| node.node_ref.as_str())
            .collect::<Vec<_>>(),
        ["n4", "n3"]
    );
    let full = frame
        .snapshot(
            &surface(),
            &Scope {
                interactive: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        full.root
            .children
            .iter()
            .map(|node| node.node_ref.as_str())
            .collect::<Vec<_>>(),
        ["n4", "n3", "n2"]
    );
    assert_eq!(scoped.issues, full.issues);
    assert_eq!(
        frame
            .snapshot(
                &surface(),
                &Scope {
                    within: Some(Target::name("Inert")),
                    interactive: false
                }
            )
            .unwrap()
            .focus
            .as_deref(),
        Some("n3")
    );
    assert_eq!(
        full.issues
            .iter()
            .map(|issue| (issue.node_ref.as_str(), issue.code))
            .collect::<Vec<_>>(),
        [
            ("n4", IssueCode::Unnamed),
            ("n4", IssueCode::DuplicateId),
            ("n3", IssueCode::DuplicateId),
            ("n2", IssueCode::Inert)
        ]
    );
    assert_eq!(
        frame
            .resolve(&Target {
                within: Some(Box::new(Target::id("group"))),
                ..Target::name("Save")
            })
            .unwrap(),
        NodeId(3)
    );
    assert_eq!(
        frame
            .resolve(&Target {
                within: Some(Box::new(Target::id("group"))),
                ..Target::name("Inert")
            })
            .unwrap_err()
            .code,
        ErrorCode::TargetNotFound
    );
    assert_eq!(
        frame
            .resolve(&Target {
                within: Some(Box::new(Target::name("missing"))),
                ..Target::default()
            })
            .unwrap_err()
            .code,
        ErrorCode::TargetNotFound
    );
    let error = frame.resolve(&Target::id("duplicate")).unwrap_err();
    assert_eq!(
        error
            .suggestions
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        [r#"{"ref":"n4"}"#, r#"{"ref":"n3"}"#]
    );
}

#[test]
fn every_expected_field_is_checked_and_mismatches_describe_both_values() {
    let node = gc_contract::Node {
        name: Some("Name".into()),
        value: Some("Value".into()),
        toggled: Some(Toggled::True),
        selected: Some(true),
        expanded: Some(true),
        disabled: true,
        focused: true,
        ..Default::default()
    };
    for (field, passing, failing) in [
        ("absent", serde_json::json!(false), serde_json::json!(true)),
        (
            "name",
            serde_json::json!("Name"),
            serde_json::json!("Other"),
        ),
        (
            "value",
            serde_json::json!("Value"),
            serde_json::json!("Other"),
        ),
        (
            "toggled",
            serde_json::json!("true"),
            serde_json::json!("false"),
        ),
        (
            "selected",
            serde_json::json!(true),
            serde_json::json!(false),
        ),
        (
            "expanded",
            serde_json::json!(true),
            serde_json::json!(false),
        ),
        (
            "disabled",
            serde_json::json!(true),
            serde_json::json!(false),
        ),
        ("focused", serde_json::json!(true), serde_json::json!(false)),
    ] {
        let expected: Expected =
            serde_json::from_value(serde_json::json!({field: passing})).unwrap();
        tree::check_expected(&expected, Some(&node)).unwrap();
        let expected: Expected =
            serde_json::from_value(serde_json::json!({field: failing})).unwrap();
        let error = tree::check_expected(&expected, Some(&node)).unwrap_err();
        assert_eq!(error.code, ErrorCode::ExpectationFailed);
        assert!(
            error.message.contains(field)
                && error.message.contains("expected")
                && error.message.contains("read"),
            "{}",
            error.message
        );
        assert!(
            error.message.contains(&passing.to_string())
                && error.message.contains(&failing.to_string()),
            "{}",
            error.message
        );
    }
    tree::check_expected(
        &Expected {
            absent: Some(true),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(
        tree::check_expected(
            &Expected {
                absent: Some(false),
                ..Default::default()
            },
            None
        )
        .unwrap_err()
        .code,
        ErrorCode::ExpectationFailed
    );
    assert_eq!(
        tree::check_expected(
            &Expected {
                name: Some("Name".into()),
                ..Default::default()
            },
            None
        )
        .unwrap_err()
        .code,
        ErrorCode::TargetNotFound
    );
    assert_eq!(
        tree::check_expected(
            &Expected {
                absent: Some(true),
                name: Some("Name".into()),
                ..Default::default()
            },
            None
        )
        .unwrap_err()
        .code,
        ErrorCode::ExpectationFailed
    );
}

#[test]
fn unnamed_actions_and_inert_widgets_do_not_flag_structural_or_named_nodes() {
    let mut press = named(Role::Button, "");
    press.add_action(Action::Click);
    let mut focus = Node::new(Role::TextInput);
    focus.add_action(Action::Focus);
    let mut named_press = named(Role::Button, "Run");
    named_press.add_action(Action::Click);
    let mut disabled = Node::new(Role::Switch);
    disabled.set_disabled();
    let update = update(vec![
        (1, press),
        (2, focus),
        (3, named_press),
        (4, Node::new(Role::Slider)),
        (5, Node::new(Role::Menu)),
        (6, Node::new(Role::ProgressIndicator)),
        (7, disabled),
    ]);
    let snapshot = Frame::new(&update, 1.)
        .unwrap()
        .snapshot(&surface(), &Scope::default())
        .unwrap();
    assert_eq!(
        snapshot
            .issues
            .iter()
            .map(|issue| (issue.node_ref.as_str(), issue.code))
            .collect::<Vec<_>>(),
        [("n1", IssueCode::Unnamed), ("n4", IssueCode::Inert)],
    );
}

#[test]
fn expectations_distinguish_missing_states_from_false_and_check_all_given_fields() {
    let node = gc_contract::Node {
        name: Some("Name".into()),
        ..Default::default()
    };
    for field in ["value", "toggled", "selected", "expanded"] {
        let value = match field {
            "value" => serde_json::json!(""),
            "toggled" => serde_json::json!("false"),
            _ => serde_json::json!(false),
        };
        let expected: Expected =
            serde_json::from_value(serde_json::json!({ "name": "Name", field: value })).unwrap();
        let error = tree::check_expected(&expected, Some(&node)).unwrap_err();
        assert_eq!(error.code, ErrorCode::ExpectationFailed);
        assert!(error.message.starts_with(field));
        assert!(error.message.ends_with("read null"));
    }
    tree::check_expected(
        &Expected {
            name: Some("Name".into()),
            disabled: Some(false),
            focused: Some(false),
            ..Default::default()
        },
        Some(&node),
    )
    .unwrap();
}
