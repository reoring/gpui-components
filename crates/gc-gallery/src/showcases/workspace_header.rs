//! The `workspace-header` block above a note of a shared space: Hide files, Back and Forward
//! over this window's history, the path `Design Team / Projects / Project Atlas`, the Read /
//! Markdown switch, Reload and the related-column toggle. Open another note below and go back
//! and forward; choose a crumb, a mode or an action and the line under the page says what the
//! owner was asked to do. `Weekly Sync` is read-only: its Markdown mode is disabled with the
//! reason. Reload shows a spinner and `Reloading…` until it is finished or fails here. The width
//! buttons narrow the column: at 36 rem the modes keep only their icons, at 22 rem the path
//! folds into its `…` menu as well.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::workspace_header::{
    Crumb, HeaderAction, HeaderContent, HeaderMode, HeaderStatus, StatusTone, WorkspaceHeader,
    WorkspaceHeaderEvent,
};

/// The space and folders, as (key, label).
const SPACE: (&str, &str) = ("space", "Design Team");
const FOLDERS: [(&str, &str); 2] = [("projects", "Projects"), ("meetings", "Meetings")];

struct Note {
    key: &'static str,
    title: &'static str,
    /// Index into `FOLDERS`.
    folder: usize,
    read_only: bool,
}

static NOTES: [Note; 3] = [
    Note {
        key: "atlas",
        title: "Project Atlas",
        folder: 0,
        read_only: false,
    },
    Note {
        key: "onboarding",
        title: "Onboarding Flow",
        folder: 0,
        read_only: false,
    },
    Note {
        key: "weekly",
        title: "Weekly Sync",
        folder: 1,
        read_only: true,
    },
];

/// The column widths offered, in rems; `None` is the whole stage.
const WIDTHS: [(&str, Option<f32>); 3] = [
    ("Full width", None),
    ("36 rem", Some(36.)),
    ("22 rem", Some(22.)),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Read,
    Source,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reload {
    Idle,
    Busy,
    Failed,
}

struct WorkspaceHeaderDemo {
    header: Entity<WorkspaceHeader>,
    /// Indices into `NOTES`, and the position of the open one.
    history: Vec<usize>,
    at: usize,
    mode: Mode,
    files: bool,
    related: bool,
    reload: Reload,
    width: Option<f32>,
    last: SharedString,
    _events: Subscription,
}

fn label_of(key: &str) -> &'static str {
    std::iter::once(SPACE)
        .chain(FOLDERS)
        .chain(NOTES.iter().map(|note| (note.key, note.title)))
        .find(|(id, _)| *id == key)
        .map_or("", |(_, label)| label)
}

impl WorkspaceHeaderDemo {
    fn note(&self) -> &'static Note {
        &NOTES[self.history[self.at]]
    }

    fn content(&self) -> HeaderContent {
        let note = self.note();
        let folder = FOLDERS[note.folder];
        let source = HeaderMode::new("source", "Markdown").icon(IconName::FileText);
        HeaderContent {
            back: self.at > 0,
            forward: self.at + 1 < self.history.len(),
            crumbs: vec![
                Crumb::new(SPACE.0, SPACE.1),
                Crumb::new(folder.0, folder.1),
                Crumb::new(note.key, note.title),
            ],
            modes: vec![
                HeaderMode::new("read", "Read").icon(IconName::Eye),
                if note.read_only {
                    source.disabled(format!("{} is read-only", note.title))
                } else {
                    source
                },
            ],
            mode: Some(
                match self.mode {
                    Mode::Read => "read",
                    Mode::Source => "source",
                }
                .into(),
            ),
            leading: vec![if self.files {
                HeaderAction::new("files", "Hide files", IconName::PanelLeftClose)
            } else {
                HeaderAction::new("files", "Show files", IconName::PanelLeftOpen)
            }],
            actions: vec![
                HeaderAction::new("reload", "Reload", IconName::RefreshCw)
                    .busy(self.reload == Reload::Busy),
                HeaderAction::new("related", "Related notes", IconName::PanelRight)
                    .pressed(self.related),
            ],
            status: match self.reload {
                Reload::Busy => Some(HeaderStatus {
                    text: "Reloading…".into(),
                    tone: StatusTone::Busy,
                }),
                Reload::Failed => Some(HeaderStatus {
                    text: "Couldn't reload".into(),
                    tone: StatusTone::Critical,
                }),
                Reload::Idle => note.read_only.then(|| HeaderStatus {
                    text: "Read-only".into(),
                    tone: StatusTone::Neutral,
                }),
            },
        }
    }

    fn refresh(&mut self, last: impl Into<SharedString>, cx: &mut Context<Self>) {
        // A read-only note cannot show its editable mode.
        if self.note().read_only {
            self.mode = Mode::Read;
        }
        self.last = last.into();
        let content = self.content();
        self.header
            .update(cx, |header, cx| header.set_content(content, cx));
        cx.notify();
    }

    fn open(&mut self, note: usize, cx: &mut Context<Self>) {
        if self.history[self.at] == note {
            return;
        }
        self.history.truncate(self.at + 1);
        self.history.push(note);
        self.at += 1;
        self.reload = Reload::Idle;
        self.refresh(format!("Opened {}", NOTES[note].title), cx);
    }

    fn on_event(&mut self, event: &WorkspaceHeaderEvent, cx: &mut Context<Self>) {
        let last: SharedString = match event {
            WorkspaceHeaderEvent::Back => {
                self.at = self.at.saturating_sub(1);
                format!("Back to {}", self.note().title).into()
            }
            WorkspaceHeaderEvent::Forward => {
                self.at = (self.at + 1).min(self.history.len() - 1);
                format!("Forward to {}", self.note().title).into()
            }
            WorkspaceHeaderEvent::PathSelected(key) => {
                format!("Revealed {} in Files", label_of(key)).into()
            }
            WorkspaceHeaderEvent::ModeSelected(id) => {
                self.mode = if id == "source" {
                    Mode::Source
                } else {
                    Mode::Read
                };
                format!("Mode: {}", if id == "source" { "Markdown" } else { "Read" }).into()
            }
            WorkspaceHeaderEvent::ActionInvoked(id) => match id.as_ref() {
                "files" => {
                    self.files = !self.files;
                    (if self.files {
                        "Files shown"
                    } else {
                        "Files hidden"
                    })
                    .into()
                }
                "related" => {
                    self.related = !self.related;
                    (if self.related {
                        "Related notes shown"
                    } else {
                        "Related notes hidden"
                    })
                    .into()
                }
                "reload" => {
                    self.reload = Reload::Busy;
                    "Reloading".into()
                }
                other => format!("Action: {other}").into(),
            },
        };
        self.refresh(last, cx);
    }

    fn settle(&mut self, ok: bool, cx: &mut Context<Self>) {
        if self.reload != Reload::Busy {
            return;
        }
        self.reload = if ok { Reload::Idle } else { Reload::Failed };
        self.refresh(if ok { "Reloaded" } else { "Reload failed" }, cx);
    }
}

impl Render for WorkspaceHeaderDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let note = self.note();
        let open_ix = self.history[self.at];
        let busy = self.reload == Reload::Busy;
        let frame =
            v_flex()
                .when_some(self.width, |frame, width| frame.w(rems(width)))
                .when(self.width.is_none(), |frame| frame.w_full())
                .flex_1()
                .min_h_0()
                .border_1()
                .border_color(border)
                .overflow_hidden()
                .child(self.header.clone())
                .child(
                    v_flex()
                        .flex_1()
                        .gap_2()
                        .px_6()
                        .py_4()
                        .child(
                            div()
                                .text_2xl()
                                .font_weight(FontWeight::BOLD)
                                .child(note.title),
                        )
                        .child(div().text_sm().text_color(muted).child(match self.mode {
                            Mode::Read => "Reading",
                            Mode::Source => "Editing the Markdown source",
                        }))
                        .child(h_flex().flex_wrap().gap_2().children(
                            NOTES.iter().enumerate().map(|(ix, note)| {
                                Button::new(("open-note", ix))
                                    .outline()
                                    .small()
                                    .label(format!("Open {}", note.title))
                                    .disabled(ix == open_ix)
                                    .on_click(cx.listener(move |this, _, _, cx| this.open(ix, cx)))
                            }),
                        )),
                );
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(frame)
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .children(WIDTHS.iter().enumerate().map(|(ix, (label, width))| {
                            let width = *width;
                            Button::new(("width", ix))
                                .ghost()
                                .xsmall()
                                .label(*label)
                                .selected(self.width == width)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.width = width;
                                    cx.notify();
                                }))
                        }))
                        .child(div().flex_1())
                        .child(
                            Button::new("finish-reload")
                                .ghost()
                                .xsmall()
                                .label("Finish reload")
                                .disabled(!busy)
                                .on_click(cx.listener(|this, _, _, cx| this.settle(true, cx))),
                        )
                        .child(
                            Button::new("fail-reload")
                                .ghost()
                                .xsmall()
                                .label("Fail reload")
                                .disabled(!busy)
                                .on_click(cx.listener(|this, _, _, cx| this.settle(false, cx))),
                        ),
                )
                .child(
                    div()
                        .id("workspace-header-demo-last")
                        .accessibility_id("workspace-header-demo.last")
                        .role(Role::Status)
                        .aria_label(self.last.clone())
                        .h_4()
                        .text_xs()
                        .text_color(muted)
                        .child(self.last.clone()),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let header = cx.new(|_| WorkspaceHeader::new(HeaderContent::default()));
        let _events = cx.subscribe(&header, |this: &mut WorkspaceHeaderDemo, _, event, cx| {
            this.on_event(event, cx);
        });
        let demo = WorkspaceHeaderDemo {
            header,
            // Weekly Sync was open before Project Atlas: Back has somewhere to go.
            history: vec![2, 0],
            at: 1,
            mode: Mode::Read,
            files: true,
            related: true,
            reload: Reload::Idle,
            width: None,
            last: SharedString::default(),
            _events,
        };
        let content = demo.content();
        demo.header
            .update(cx, |header, cx| header.set_content(content, cx));
        demo
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "workspace-header",
        title: "Workspace header",
        subject: Subject::Template("workspace-header"),
        size: (960, 360),
        source: include_str!("workspace_header.rs"),
        build,
    }
}
