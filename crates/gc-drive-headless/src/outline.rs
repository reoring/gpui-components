use std::fmt::Write as _;

use gc_contract::{ActData, IssueCode, Node, SnapshotData, Toggled};
use gc_drive::DriveAnswer;

pub(crate) fn answer_text(answer: &DriveAnswer) -> String {
    let mut text = String::new();
    match answer {
        DriveAnswer::Snapshot(snapshot) => snapshot_text(&mut text, snapshot),
        DriveAnswer::Act(act) => act_text(&mut text, act),
        DriveAnswer::Surfaces(list) => {
            for surface in &list.surfaces {
                writeln!(
                    text,
                    "{}\t{}\t{}x{}",
                    surface.id, surface.title, surface.width, surface.height
                )
                .unwrap();
            }
        }
    }
    text
}

fn act_text(text: &mut String, act: &ActData) {
    for step in &act.steps {
        write!(text, "{} {} -> ", step.index, step.kind).unwrap();
        if let Some(node) = &step.node {
            node_line(text, node);
        } else {
            text.push_str("ok");
        }
        text.push('\n');
    }
    snapshot_text(text, &act.snapshot);
    if let Some(render) = &act.render {
        writeln!(text, "{}", render.path).unwrap();
    }
}

fn snapshot_text(text: &mut String, snapshot: &SnapshotData) {
    outline(text, &snapshot.root, 0);
    for issue in &snapshot.issues {
        let code = match issue.code {
            IssueCode::Unnamed => "unnamed",
            IssueCode::DuplicateId => "duplicateId",
            IssueCode::Inert => "inert",
        };
        writeln!(
            text,
            "issue: {code} @{} {}",
            issue.node_ref,
            issue.message.escape_debug()
        )
        .unwrap();
    }
}

fn outline(text: &mut String, node: &Node, depth: usize) {
    for _ in 0..depth {
        text.push_str("  ");
    }
    node_line(text, node);
    text.push('\n');
    for child in &node.children {
        outline(text, child, depth + 1);
    }
}

fn node_line(text: &mut String, node: &Node) {
    text.push_str(&node.role);
    if let Some(name) = &node.name {
        write!(text, " {name:?}").unwrap();
    }
    if let Some(id) = &node.id {
        write!(text, " #{}", id.escape_debug()).unwrap();
    }
    if let Some(value) = &node.value {
        write!(text, " = {value:?}").unwrap();
    }
    if let Some(toggled) = node.toggled {
        text.push_str(match toggled {
            Toggled::True => " on",
            Toggled::False => " off",
            Toggled::Mixed => " mixed",
        });
    }
    if node.selected == Some(true) {
        text.push_str(" selected");
    }
    if let Some(expanded) = node.expanded {
        text.push_str(if expanded { " expanded" } else { " collapsed" });
    }
    if node.disabled {
        text.push_str(" disabled");
    }
    if node.focused {
        text.push_str(" focused");
    }
    if !node.actions.is_empty() {
        text.push_str(" [");
        for (index, action) in node.actions.iter().enumerate() {
            if index > 0 {
                text.push(' ');
            }
            text.push_str(action.as_str());
        }
        text.push(']');
    }
    write!(text, " @{}", node.node_ref).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_contract::{
        Issue, NodeAction, RenderData, StepOutcome, SurfaceInfo, SurfaceKind, ThemeChoice,
    };

    fn snapshot(root: Node) -> SnapshotData {
        SnapshotData {
            surface: SurfaceInfo {
                kind: SurfaceKind::Showcase,
                id: "sample".into(),
                title: "Sample".into(),
                width: 480,
                height: 320,
            },
            focus: None,
            root,
            issues: Vec::new(),
        }
    }

    #[test]
    fn an_outline_shows_every_decoration_at_its_tree_depth() {
        let mut snapshot = snapshot(Node {
            node_ref: "n0".into(),
            role: "window".into(),
            name: Some("Settings".into()),
            children: vec![
                Node {
                    node_ref: "n1".into(),
                    role: "textInput".into(),
                    name: Some("Project \"name\"".into()),
                    id: Some("settings.name".into()),
                    value: Some("Apollo\nAtlas".into()),
                    toggled: Some(Toggled::True),
                    selected: Some(true),
                    expanded: Some(true),
                    disabled: true,
                    focused: true,
                    actions: vec![NodeAction::Focus, NodeAction::SetValue],
                    children: vec![Node {
                        node_ref: "n2".into(),
                        role: "switch".into(),
                        toggled: Some(Toggled::False),
                        selected: Some(false),
                        expanded: Some(false),
                        ..Node::default()
                    }],
                    ..Node::default()
                },
                Node {
                    node_ref: "n3".into(),
                    role: "checkBox".into(),
                    toggled: Some(Toggled::Mixed),
                    ..Node::default()
                },
            ],
            ..Node::default()
        });
        snapshot.issues = vec![
            Issue {
                code: IssueCode::Unnamed,
                node_ref: "n1".into(),
                message: "missing name".into(),
            },
            Issue {
                code: IssueCode::DuplicateId,
                node_ref: "n2".into(),
                message: "duplicate id".into(),
            },
            Issue {
                code: IssueCode::Inert,
                node_ref: "n3".into(),
                message: "no action".into(),
            },
        ];
        assert_eq!(
            answer_text(&DriveAnswer::Snapshot(snapshot)),
            concat!(
                "window \"Settings\" @n0\n",
                "  textInput \"Project \\\"name\\\"\" #settings.name = \"Apollo\\nAtlas\" on selected expanded disabled focused [focus setValue] @n1\n",
                "    switch off collapsed @n2\n",
                "  checkBox mixed @n3\n",
                "issue: unnamed @n1 missing name\n",
                "issue: duplicateId @n2 duplicate id\n",
                "issue: inert @n3 no action\n",
            )
        );
    }

    #[test]
    fn actions_precede_the_final_outline_and_picture_path() {
        let snapshot = snapshot(Node {
            role: "window".into(),
            node_ref: "n0".into(),
            ..Node::default()
        });
        let act = ActData {
            surface: snapshot.surface.clone(),
            steps: vec![
                StepOutcome {
                    index: 0,
                    kind: "wait".into(),
                    node: None,
                },
                StepOutcome {
                    index: 1,
                    kind: "press".into(),
                    node: Some(Node {
                        role: "switch".into(),
                        node_ref: "n1".into(),
                        toggled: Some(Toggled::True),
                        ..Node::default()
                    }),
                },
            ],
            snapshot,
            render: Some(RenderData {
                id: "sample".into(),
                path: "/tmp/sample.png".into(),
                width: 960,
                height: 640,
                scale: 2.,
                theme: ThemeChoice::Light,
                pack: None,
            }),
        };
        assert_eq!(
            answer_text(&DriveAnswer::Act(act)),
            "0 wait -> ok\n1 press -> switch on @n1\nwindow @n0\n/tmp/sample.png\n"
        );
    }
}
