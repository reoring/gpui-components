//! The Kit's `Diff`: a read-only code review surface for a patch parsed with `DiffFile::parse`,
//! kept in a `DiffState`. One file with two hunks, line numbers, change signs, the file header
//! with its statistics, and folded unchanged lines between the hunks. The segmented control
//! switches the state between unified and split modes; click a line of code to pick it.

use gc_showcase::gpui_kit::component::diff::{Diff, DiffFile, DiffMode, DiffSide, DiffState};
use gc_showcase::gpui_kit::component::tab::TabBar;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// A Git patch, one line per entry so blank context lines keep their leading space; the last
/// entry ends the text with a newline.
const PATCH: [&str; 26] = [
    "diff --git a/src/app.rs b/src/app.rs",
    "index 3b18e51..a1c9f02 100644",
    "--- a/src/app.rs",
    "+++ b/src/app.rs",
    "@@ -1,9 +1,10 @@",
    " use std::collections::HashMap;",
    " ",
    " pub struct App {",
    "-    windows: Vec<Window>,",
    "+    windows: HashMap<WindowId, Window>,",
    "+    active: Option<WindowId>,",
    "     theme: Theme,",
    " }",
    " ",
    " impl App {",
    "     pub fn new(theme: Theme) -> Self {",
    "@@ -14,5 +15,7 @@ impl App {",
    "     pub fn open(&mut self, window: Window) {",
    "-        self.windows.push(window);",
    "+        let id = window.id();",
    "+        self.windows.insert(id, window);",
    "+        self.active = Some(id);",
    "     }",
    " ",
    "     pub fn theme(&self) -> &Theme {",
    "",
];

struct DiffModes {
    state: Entity<DiffState>,
    /// The line last clicked, as `(side, line)`.
    picked: Option<(DiffSide, usize)>,
}

impl Render for DiffModes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.state.read(cx).mode();
        let picked = match self.picked {
            Some((DiffSide::Original, line)) => format!("Picked line {line} of the original"),
            Some((DiffSide::Modified, line)) => format!("Picked line {line} of the change"),
            None => "Click a line to pick it".to_owned(),
        };

        let view = cx.entity().downgrade();
        let diff = Diff::new(&self.state).on_line_click(move |position, _, _, cx| {
            let line = (position.side(), position.line());
            view.update(cx, |this, cx| {
                this.picked = Some(line);
                cx.notify();
            })
            .ok();
        });

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(
                    h_flex()
                        .gap_4()
                        .child(
                            TabBar::new("mode")
                                .segmented()
                                .small()
                                .children(["Unified", "Split"])
                                .selected_index(usize::from(mode == DiffMode::Split))
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    let mode = if *ix == 1 {
                                        DiffMode::Split
                                    } else {
                                        DiffMode::Unified
                                    };
                                    this.state.update(cx, |state, cx| state.set_mode(mode, cx));
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(picked),
                        ),
                )
                .child(div().flex_1().min_h_0().child(diff)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    let files = DiffFile::parse(&PATCH.join("\n")).expect("the fixed patch parses");
    let files = files.into_iter().map(|file| file.with_language("rust"));
    let state = cx.new(|cx| DiffState::new(files, cx));
    cx.new(|_| DiffModes {
        state,
        picked: None,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "diff-modes",
        title: "Diff modes",
        subject: Subject::Component("Diff"),
        size: (760, 548),
        source: include_str!("diff_modes.rs"),
        build,
    }
}
