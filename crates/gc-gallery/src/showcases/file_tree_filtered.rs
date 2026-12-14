//! The file tree with a filter typed: only matches and their ancestors remain, held open. The
//! text beside it observes the template's events.
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, h_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::file_tree::{FileTree, FileTreeEvent, Node, TreeOptions};

const SIDEBAR_WIDTH: f32 = 260.;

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
        let theme = cx.theme();
        stage(cx).child(
            h_flex()
                .size_full()
                .items_start()
                .gap_6()
                .child(
                    div()
                        .w(px(SIDEBAR_WIDTH))
                        .h_full()
                        .flex_shrink_0()
                        .p_2()
                        .rounded(theme.radius_lg)
                        .bg(theme.sidebar)
                        .child(self.tree.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(theme.muted_foreground)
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
        title: "File tree, filtered",
        subject: Subject::Template("file-tree"),
        size: (520, 460),
        source: include_str!("file_tree_filtered.rs"),
        build,
    }
}
