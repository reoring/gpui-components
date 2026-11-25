//! File navigation with folders, icons and selection. The footer observes the template's events.
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::file_tree::{FileTree, FileTreeEvent, Node, TreeOptions};

struct Demo {
    tree: Entity<FileTree>,
    status: SharedString,
    _events: Subscription,
}
fn file(id: u64, name: &'static str) -> Node {
    Node {
        id,
        name: name.into(),
        children: None,
        icon: None,
    }
}
fn folder(id: u64, name: &'static str, children: Vec<Node>) -> Node {
    Node {
        id,
        name: name.into(),
        children: Some(children),
        icon: None,
    }
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Project files"),
                )
                .child(div().flex_1().min_h_0().child(self.tree.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.status.clone()),
                ),
        )
    }
}
fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let nodes = vec![
        folder(
            1,
            "project",
            vec![
                folder(
                    2,
                    "src",
                    vec![
                        folder(
                            3,
                            "components",
                            vec![file(4, "button.rs"), file(5, "input.rs")],
                        ),
                        file(6, "lib.rs"),
                        file(7, "theme.rs"),
                    ],
                ),
                folder(
                    10,
                    "docs",
                    vec![file(11, "getting-started.md"), file(12, "design.md")],
                ),
            ],
        ),
        folder(
            20,
            "tests",
            vec![file(21, "button_test.rs"), file(22, "input_test.rs")],
        ),
        folder(30, "assets", vec![]),
        Node {
            icon: Some(IconName::BookOpen),
            ..file(40, "README.md")
        },
    ];
    cx.new(|cx| {
        let tree = cx.new(|cx| {
            FileTree::new(
                nodes,
                TreeOptions {
                    expanded: [1, 2, 3, 10].into(),
                    selected: Some(4),
                    query: "button".into(),
                },
                window,
                cx,
            )
        });
        let _events = cx.subscribe(&tree, |this: &mut Demo, _, event: &FileTreeEvent, cx| {
            this.status = match event {
                FileTreeEvent::Selected(id) => format!("Selected node {id} · Enter to activate"),
                FileTreeEvent::Activated(id) => format!("Activated node {id}"),
                FileTreeEvent::Toggled { id, expanded } => format!(
                    "Folder {id} {}",
                    if *expanded { "expanded" } else { "collapsed" }
                ),
            }
            .into();
            cx.notify();
        });
        Demo {
            tree,
            status: "Arrow keys navigate · Enter activates · double-click opens".into(),
            _events,
        }
    })
    .into()
}
pub fn showcase() -> Showcase {
    Showcase {
        id: "file-tree-filtered",
        title: "File tree · matches and ancestors",
        subject: Subject::Template("file-tree"),
        size: (520, 460),
        source: include_str!("file_tree_filtered.rs"),
        build,
    }
}
