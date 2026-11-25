//! The Kit's `Tree`: a virtualized tree over a `TreeState` of nested `TreeItem`s, each row drawn
//! by the caller as a `ListItem` (indent, chevron, icon). Expanded and collapsed folders, a
//! disabled entry and a selected file. Click a folder to expand or collapse it and any entry to
//! select it, or use the arrow keys; the line above follows the selection.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::list::ListItem;
use gc_showcase::gpui_kit::component::tree::{TreeItem, TreeState, tree};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

fn file(path: &str) -> TreeItem {
    TreeItem::new(
        path.to_owned(),
        path.rsplit('/').next().unwrap_or(path).to_owned(),
    )
}

fn folder(path: &str, expanded: bool, children: impl IntoIterator<Item = TreeItem>) -> TreeItem {
    file(path).expanded(expanded).children(children)
}

fn project() -> Vec<TreeItem> {
    vec![
        folder(
            "src",
            true,
            [
                folder(
                    "src/ui",
                    true,
                    [file("src/ui/mod.rs"), file("src/ui/toolbar.rs")],
                ),
                folder(
                    "src/core",
                    false,
                    [file("src/core/mod.rs"), file("src/core/storage.rs")],
                ),
                file("src/app.rs"),
                file("src/main.rs"),
            ],
        ),
        folder(
            "docs",
            false,
            [file("docs/architecture.md"), file("docs/changelog.md")],
        ),
        folder("target", false, [file("target/debug")]).disabled(true),
        file("Cargo.toml"),
        file("README.md"),
    ]
}

struct TreeFiles {
    tree: Entity<TreeState>,
    _observe: Subscription,
}

impl Render for TreeFiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.tree.read(cx).selected_item() {
            Some(item) => format!("Selected: {}", item.id),
            None => "Nothing selected".to_owned(),
        };
        let theme = cx.theme();
        let muted = theme.muted_foreground;

        let view = tree(&self.tree, move |ix, entry, _selected, _, _| {
            let (chevron, icon) = match (entry.is_folder(), entry.is_expanded()) {
                (true, true) => (Some(IconName::ChevronDown), IconName::FolderOpen),
                (true, false) => (Some(IconName::ChevronRight), IconName::Folder),
                (false, _) => (None, IconName::File),
            };
            ListItem::new(ix)
                .pl(px(8. + 16. * entry.depth() as f32))
                .child(
                    h_flex()
                        .gap_1p5()
                        .text_sm()
                        .child(div().w_4().children(chevron.map(|c| Icon::new(c).xsmall())))
                        .child(Icon::new(icon).small().text_color(muted))
                        .child(entry.item().label.clone()),
                )
        });

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(div().text_sm().text_color(muted).child(status))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_1()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .child(view),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let tree = cx.new(|cx| {
            let mut state = TreeState::new(cx).items(project());
            let selected = state.index_of(&"src/app.rs".into());
            state.set_selected_index(selected, cx);
            state
        });
        let _observe = cx.observe(&tree, |_, _, cx| cx.notify());
        TreeFiles { tree, _observe }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "tree-files",
        title: "Tree of files",
        subject: Subject::Component("Tree"),
        size: (380, 448),
        source: include_str!("tree_files.rs"),
        build,
    }
}
