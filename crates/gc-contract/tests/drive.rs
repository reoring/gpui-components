//! The Drive wire shapes are written by hand by agents, so their JSON is pinned here.

use gc_contract::{
    DriveRequest, ErrorCode, Expected, Node, NodeAction, PointerButton, Scope, Step, StepClass,
    StepValue, Target, Toggled,
};
use serde_json::json;

fn step(value: serde_json::Value) -> Step {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_step_is_tagged_by_do_and_names_its_target_by_ref_id_or_name() {
    assert_eq!(
        step(json!({"do": "press", "target": {"id": "form.save"}})),
        Step::Press {
            target: Target::id("form.save")
        }
    );
    assert_eq!(
        step(json!({"do": "setValue", "target": {"name": "Project name"}, "value": "Atlas"})),
        Step::SetValue {
            target: Target::name("Project name"),
            value: StepValue::Text("Atlas".into()),
        }
    );
    assert_eq!(
        step(json!({"do": "setValue", "target": {"ref": "n1"}, "value": 40})),
        Step::SetValue {
            target: Target::node_ref("n1"),
            value: StepValue::Number(40.),
        }
    );
    let scoped = step(json!({
        "do": "scrollIntoView",
        "target": {"name": "Save", "role": "button", "within": {"id": "dialog.rename"}}
    }));
    assert_eq!(
        scoped,
        Step::ScrollIntoView {
            target: Target {
                name: Some("Save".into()),
                role: Some("button".into()),
                within: Some(Box::new(Target::id("dialog.rename"))),
                ..Target::default()
            }
        }
    );
    assert_eq!(scoped.action(), Some(NodeAction::ScrollIntoView));
    assert_eq!(scoped.name(), "scrollIntoView");
}

#[test]
fn input_steps_have_defaults_and_expect_is_flat() {
    assert_eq!(
        step(json!({"do": "click", "target": {"id": "row.3"}})),
        Step::Click {
            target: Target::id("row.3"),
            button: PointerButton::Left,
            count: 1,
            modifiers: None,
        }
    );
    assert_eq!(
        step(json!({"do": "scroll", "target": {"id": "list"}, "dy": -120})),
        Step::Scroll {
            target: Target::id("list"),
            dx: 0.,
            dy: -120.,
        }
    );
    let expect = step(json!({
        "do": "expect", "target": {"name": "Wi-Fi"}, "toggled": "true", "disabled": false
    }));
    assert_eq!(
        expect,
        Step::Expect {
            target: Target::name("Wi-Fi"),
            expected: Expected {
                toggled: Some(Toggled::True),
                disabled: Some(false),
                ..Expected::default()
            },
        }
    );
    // What is written comes back as it was written: no nesting, no absent fields.
    assert_eq!(
        serde_json::to_value(&expect).unwrap(),
        json!({"do": "expect", "target": {"name": "Wi-Fi"}, "toggled": "true", "disabled": false})
    );
    assert_eq!(
        [
            step(json!({"do": "key", "keys": "secondary-s"})).class(),
            step(json!({"do": "type", "text": "hello"})).class(),
            step(json!({"do": "wait", "ms": 300})).class(),
            expect.class(),
            step(json!({"do": "focus", "target": {"id": "a"}})).class(),
        ],
        [
            StepClass::Input,
            StepClass::Input,
            StepClass::Control,
            StepClass::Control,
            StepClass::Semantic,
        ]
    );
}

#[test]
fn a_node_writes_only_what_it_has() {
    let node = Node {
        node_ref: "n88a1".into(),
        role: "switch".into(),
        name: Some("Wi-Fi".into()),
        toggled: Some(Toggled::False),
        actions: vec![NodeAction::Press, NodeAction::Focus],
        bounds: Some([24., 128., 96., 24.]),
        ..Node::default()
    };
    assert_eq!(
        serde_json::to_value(&node).unwrap(),
        json!({
            "ref": "n88a1", "role": "switch", "name": "Wi-Fi", "toggled": "false",
            "actions": ["press", "focus"], "bounds": [24.0, 128.0, 96.0, 24.0]
        })
    );
    for action in NodeAction::ALL {
        assert_eq!(
            serde_json::to_value(action).unwrap(),
            json!(action.as_str())
        );
    }
}

#[test]
fn a_request_is_one_document_tagged_by_op() {
    assert_eq!(
        serde_json::from_value::<DriveRequest>(json!({"op": "surfaces"})).unwrap(),
        DriveRequest::Surfaces
    );
    assert_eq!(
        serde_json::from_value::<DriveRequest>(json!({"op": "snapshot"})).unwrap(),
        DriveRequest::Snapshot {
            surface: None,
            scope: Scope::default(),
        }
    );
    assert_eq!(
        serde_json::from_value::<DriveRequest>(json!({
            "op": "act", "surface": "w1",
            "steps": [{"do": "wait", "ms": 10}],
            "scope": {"interactive": true}
        }))
        .unwrap(),
        DriveRequest::Act {
            surface: Some("w1".into()),
            steps: vec![Step::Wait { ms: 10 }],
            scope: Scope {
                within: None,
                interactive: true,
            },
        }
    );
}

#[test]
fn every_error_code_has_its_wire_string() {
    for code in ErrorCode::ALL {
        assert_eq!(serde_json::to_value(code).unwrap(), json!(code.as_str()));
    }
}
