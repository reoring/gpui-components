//! The `workspace-header` block in a column 26 rem wide (a window narrowed until navigation and
//! related information are tucked away) over a note with a long Japanese title while the space
//! is offline: the modes show only their icons, the space and folder fold into the `…` menu,
//! the title is cut at its end and whole in its tooltip, and the Offline status, Back, Forward
//! and both panel toggles stay. Choose a mode, a folded crumb or a toggle: the line under the
//! page says what the owner was asked to do.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::workspace_header::{
    Crumb, HeaderAction, HeaderContent, HeaderMode, HeaderStatus, StatusTone, WorkspaceHeader,
    WorkspaceHeaderEvent,
};

const CRUMBS: [(&str, &str); 3] = [
    ("space", "デザインチーム"),
    ("folder", "プロジェクト"),
    ("note", "新しいオンボーディング体験の設計メモ（2026年版）"),
];

fn content(source: bool, files: bool, related: bool) -> HeaderContent {
    HeaderContent {
        back: true,
        forward: true,
        crumbs: CRUMBS
            .iter()
            .map(|(key, label)| Crumb::new(*key, *label))
            .collect(),
        modes: vec![
            HeaderMode::new("read", "Read").icon(IconName::Eye),
            HeaderMode::new("source", "Markdown").icon(IconName::FileText),
        ],
        mode: Some(if source { "source" } else { "read" }.into()),
        leading: vec![if files {
            HeaderAction::new("files", "Hide files", IconName::PanelLeftClose)
        } else {
            HeaderAction::new("files", "Show files", IconName::PanelLeftOpen)
        }],
        actions: vec![if related {
            HeaderAction::new("related", "Hide related", IconName::PanelRightClose)
        } else {
            HeaderAction::new("related", "Show related", IconName::PanelRightOpen)
        }],
        status: Some(HeaderStatus {
            text: "Offline".into(),
            tone: StatusTone::Warning,
        }),
    }
}

struct NarrowDemo {
    header: Entity<WorkspaceHeader>,
    source: bool,
    files: bool,
    related: bool,
    last: SharedString,
    _events: Subscription,
}

impl NarrowDemo {
    fn on_event(&mut self, event: &WorkspaceHeaderEvent, cx: &mut Context<Self>) {
        self.last = match event {
            WorkspaceHeaderEvent::Back => "Back".into(),
            WorkspaceHeaderEvent::Forward => "Forward".into(),
            WorkspaceHeaderEvent::PathSelected(key) => {
                let label = CRUMBS
                    .iter()
                    .find(|(id, _)| *id == key.as_ref())
                    .map_or("", |(_, label)| *label);
                format!("Revealed {label} in Files").into()
            }
            WorkspaceHeaderEvent::ModeSelected(id) => {
                self.source = id == "source";
                format!("Mode: {id}").into()
            }
            WorkspaceHeaderEvent::ActionInvoked(id) => {
                match id.as_ref() {
                    "files" => self.files = !self.files,
                    "related" => self.related = !self.related,
                    _ => {}
                }
                format!("Action: {id}").into()
            }
        };
        let content = content(self.source, self.files, self.related);
        self.header
            .update(cx, |header, cx| header.set_content(content, cx));
        cx.notify();
    }
}

impl Render for NarrowDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.header.clone())
                        .child(div().flex_1()),
                )
                .child(
                    div()
                        .id("workspace-header-narrow-last")
                        .accessibility_id("workspace-header-narrow.last")
                        .role(Role::Status)
                        .aria_label(self.last.clone())
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(self.last.clone()),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let header = cx.new(|_| WorkspaceHeader::new(content(false, true, true)));
        let _events = cx.subscribe(&header, |this: &mut NarrowDemo, _, event, cx| {
            this.on_event(event, cx);
        });
        NarrowDemo {
            header,
            source: false,
            files: true,
            related: true,
            last: SharedString::default(),
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "workspace-header-narrow",
        title: "Workspace header, narrow",
        subject: Subject::Template("workspace-header"),
        // The stage's padding leaves a column 416 px (26 rem) wide.
        size: (464, 200),
        source: include_str!("workspace_header_narrow.rs"),
        build,
    }
}
