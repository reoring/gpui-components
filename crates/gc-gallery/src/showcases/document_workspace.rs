//! Usage example of the `document-page` template inside a whole workspace: the Project Atlas
//! reference of Amethyst's design system. The host composes the templates around one fixture
//! state: notes on the left (a searchable folder tree and the `agent-card`), the
//! `workspace-header`, the page or its Markdown source and a status line in the middle, a local
//! graph over the `backlink-list` (or the `activity-feed`) on the right.
//!
//! Reading and editing show the same note: checking a task in the page rewrites its marker in the
//! Markdown, typing a link in the Markdown updates the page, the backlinks and the graph at once.
//! Back and Forward return to a note at its reading position. Links come from the fixture's
//! `[[Title]]` and `[[Title|label]]` forms only, resolved by title; this is not a Markdown parser.
//!
//! The fixture holds fixed people, times and notes: long Japanese text, a note without
//! properties, one nothing links to, one the reader may not open, an offline switch and an agent
//! that fails while offline. Nothing reads a clock, a file or the network.
//!
//! At an inner width of 820 px or less the related column is tucked away and the header's
//! Related action brings it back over the page; at 639 px or less the notes column is tucked away
//! too, behind the Notes action. `document-workspace-narrow` and `document-workspace-compact`
//! mount this example at those widths. Resizing keeps the open note, its text, the selection and
//! the reading position.

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::{PI, TAU};
use std::ops::Range;

use gc_showcase::gpui_kit::accesskit::Action;
use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::checkbox::Checkbox;
use gc_showcase::gpui_kit::component::input::{
    Input, InputEvent, InputState, Textarea, TextareaState,
};
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::tooltip::Tooltip;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, ElementExt as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Bounds, ClickEvent, Context, Entity, EventEmitter,
    FocusHandle, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement as _,
    InteractiveText, IntoElement, KeyDownEvent, ParentElement as _, PathBuilder, Pixels, Point,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, StrikethroughStyle,
    Styled as _, StyledText, Subscription, UnderlineStyle, Window, canvas, div, fill, point, px,
    relative, size,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::activity_feed::{
    ActivityFeed, ActivityFeedEvent, ActivityItem, Actor, ActorKind, More, Navigation,
};
use gc_templates::agent_card::{Agent, AgentCard, AgentCardEvent, AgentStatus, Availability};
use gc_templates::backlink_list::{Backlink, BacklinkList, BacklinkListEvent, Excerpt};
use gc_templates::document_page::{
    Byline, Document, DocumentPage, DocumentPageEvent, Notice, Person, Property, PropertyValue,
    TaskProgress, Tone,
};
use gc_templates::workspace_header::{
    Crumb, HeaderAction, HeaderContent, HeaderMode, HeaderStatus, StatusTone, WorkspaceHeader,
    WorkspaceHeaderEvent,
};

/// The showcase window sizes: the reference's 1024 × 540 inside the stage's 24 px padding, and
/// the two widths at which columns are tucked away.
pub(crate) const WIDE_SIZE: (u32, u32) = (1072, 588);
pub(crate) const NARROW_SIZE: (u32, u32) = (868, 588);
pub(crate) const COMPACT_SIZE: (u32, u32) = (687, 588);

/// The stage's padding on both sides (`p_6` at a 16 px rem).
const STAGE_PADDING: f32 = 48.;
/// At this inner width or less the related column is tucked away; at the second, the notes too.
const NARROW_MAX: f32 = 820.;
const COMPACT_MAX: f32 = 639.;

const NAV_WIDTH: f32 = 232.;
const RELATED_WIDTH: f32 = 272.;
const HEADER_HEIGHT: f32 = 46.;
const STATUS_HEIGHT: f32 = 28.;
const GRAPH_WIDTH: f32 = 272.;
const GRAPH_HEIGHT: f32 = 236.;

/// Navigation rows: type, height, horizontal inset, icon and the indent of a note under its folder.
const ROW_TEXT: f32 = 13.;
const ROW_HEIGHT: f32 = 27.;
const ROW_INSET: f32 = 8.;
const ROW_ICON: f32 = 15.;
const ROW_INDENT: f32 = 18.;
const CHEVRON: f32 = 12.;

/// Body headings (16 and 14 px semibold; a later level-1 heading 20 px bold).
const SECTION_SIZE: f32 = 16.;
const SUBSECTION_SIZE: f32 = 14.;
const LATE_TITLE_SIZE: f32 = 20.;
/// Space before a heading, between list items and between other blocks.
const HEADING_GAP: f32 = 22.;
const ITEM_GAP: f32 = 4.;
const BLOCK_GAP: f32 = 12.;
/// The width of a list item's marker column.
const MARKER_WIDTH: f32 = 18.;

/// Graph labels: the widest label box, type sizes for the centre and the other notes, the
/// share of an em a Latin character is given and the room around the text.
const LABEL_MAX: f32 = 160.;
const CENTER_LABEL: f32 = 11.5;
const LABEL: f32 = 11.;
const LATIN_EM: f32 = 0.6;
const LABEL_PADDING: f32 = 8.;
/// The rings of the local graph, as horizontal and vertical radii.
const RING_ONE: (f32, f32) = (88., 64.);
const RING_TWO: (f32, f32) = (124., 94.);
/// Spacing of the graph's dot field.
const FIELD_STEP: f32 = 16.;

const SPACE: &str = "Design Team";
const SPACE_DETAIL: &str = "3 people, 1 agent";
const AGENT_KEY: &str = "research-agent";
/// The fixture's reader.
const READER: &str = "mk";

// ---------------------------------------------------------------------------------- fixture

struct Member {
    key: &'static str,
    name: &'static str,
    short: &'static str,
    agent: bool,
}

const MEMBERS: [Member; 4] = [
    Member {
        key: "mk",
        name: "Mina Kato",
        short: "Mina",
        agent: false,
    },
    Member {
        key: "jl",
        name: "Jonas Lind",
        short: "Jonas",
        agent: false,
    },
    Member {
        key: "ar",
        name: "Ana Ruiz",
        short: "Ana",
        agent: false,
    },
    Member {
        key: "ra",
        name: "Research Agent",
        short: "Research Agent",
        agent: true,
    },
];

fn member(key: &str) -> Option<&'static Member> {
    MEMBERS.iter().find(|member| member.key == key)
}

/// The member a property value names: by full or short name, ignoring case.
fn member_named(name: &str) -> Option<&'static Member> {
    let name = name.trim();
    MEMBERS.iter().find(|member| {
        member.name.eq_ignore_ascii_case(name) || member.short.eq_ignore_ascii_case(name)
    })
}

fn person(member: &Member) -> Person {
    if member.agent {
        Person::agent(member.key, member.name)
    } else {
        Person::new(member.key, member.name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Write,
    /// The reader may see that the note exists, not its text, links or tasks.
    Denied,
}

struct Seed {
    id: &'static str,
    folder: &'static str,
    title: &'static str,
    by: &'static str,
    edited: &'static str,
    editors: &'static [&'static str],
    access: Access,
    src: &'static str,
}

const FOLDERS: [&str; 7] = [
    "Projects",
    "Research",
    "Design System",
    "Meetings",
    "Agents",
    "Field Notes",
    "Finance",
];

/// Folders that start closed.
const CLOSED: [&str; 1] = ["Agents"];

const SEEDS: [Seed; 11] = [
    Seed {
        id: "atlas",
        folder: "Projects",
        title: "Project Atlas",
        by: "mk",
        edited: "2 min ago",
        editors: &["mk", "jl", "ra"],
        access: Access::Write,
        src: "---\n\
status: In progress\n\
owner: Mina Kato\n\
due: Feb 3, 2027\n\
---\n\
# Project Atlas\n\
\n\
Rebuild first-run onboarding so a new team reaches its first shared note in **under two minutes**. Design owns the flow; the [[Research Agent]] keeps the evidence current.\n\
\n\
## This week\n\
- [x] Synthesize interviews into [[Interview Synthesis]]\n\
- [x] Draft [[Onboarding Flow]] v2 with three screens\n\
- [ ] Check [[Color Tokens]] contrast on the invite sheet\n\
- [ ] Prep the demo for [[Design Sync · Dec 14]]\n\
\n\
> **Decision:** keys never leave the device. Inviting a teammate shares the Space key, not a server password.\n\
\n\
## Goals\n\
- Cut time-to-first-note from 6m 40s to *under 2m*\n\
- Make encrypted Spaces feel effortless, not technical\n\
- Beta with 50 design partners before the [[Q1 Roadmap]] review\n\
\n\
## Open questions\n\
- Do agents get their own seat in a Space, or act on ours?\n\
- How do we explain recovery keys without fear?\n\
\n\
#atlas #onboarding",
    },
    Seed {
        id: "onboarding",
        folder: "Projects",
        title: "Onboarding Flow",
        by: "jl",
        edited: "18 min ago",
        editors: &["jl", "mk"],
        access: Access::Write,
        src: "---\n\
status: Review\n\
owner: Jonas Lind\n\
---\n\
# Onboarding Flow\n\
\n\
Three screens, one decision each. Part of [[Project Atlas]].\n\
\n\
## Screens\n\
1. **Name your Space** — prefilled from the team name\n\
2. **Invite** — paste emails or share a one-time link\n\
3. **First note** — opens a template, never an empty page\n\
\n\
## Notes\n\
- [[Recovery Keys]] appear *after* the first note, never before\n\
- Copy checked against [[Interview Synthesis]]\n\
- [ ] Motion spec for the key handoff\n\
- [ ] Empty states use [[Color Tokens]] v3\n\
\n\
#onboarding #flows",
    },
    Seed {
        id: "roadmap",
        folder: "Projects",
        title: "Q1 Roadmap",
        by: "mk",
        edited: "Yesterday",
        editors: &["mk"],
        access: Access::Write,
        src: "---\n\
status: Draft\n\
owner: Mina Kato\n\
---\n\
# Q1 Roadmap\n\
\n\
## January\n\
- [[Project Atlas]] beta with design partners\n\
- Shared templates for meeting notes\n\
\n\
## February\n\
- Agent seats in Spaces, scoped by folder\n\
- Offline conflict review\n\
- [[Recovery Keys]] flow, if research lands in time\n\
\n\
> Everything ships local-first. If it needs a server to work, it is not done.\n\
\n\
#roadmap",
    },
    Seed {
        id: "synthesis",
        folder: "Research",
        title: "Interview Synthesis",
        by: "ra",
        edited: "1 hr ago",
        editors: &["ra", "ar"],
        access: Access::Write,
        src: "---\n\
status: Done\n\
owner: Research Agent\n\
---\n\
# Interview Synthesis\n\
\n\
12 interviews with design leads, summarized by the [[Research Agent]] and reviewed by Ana.\n\
\n\
## Patterns\n\
- 9 of 12 stall at setup when asked to **choose a server**\n\
- “Encrypted” reads as *slow* until people see it work offline\n\
- Teams want agents to draft, and humans to publish\n\
\n\
> “I just want the doc to be there when I open my laptop on the plane.” — P7\n\
\n\
## Feeds into\n\
- Goals for [[Project Atlas]]\n\
- Copy in [[Onboarding Flow]]\n\
\n\
#research",
    },
    Seed {
        id: "recovery",
        folder: "Research",
        title: "Recovery Keys",
        by: "ar",
        edited: "3 hr ago",
        editors: &["ar", "ra"],
        access: Access::Write,
        src: "---\n\
status: Exploring\n\
owner: Ana Ruiz\n\
---\n\
# Recovery Keys\n\
\n\
How we explain the one thing we cannot reset for you.\n\
\n\
## Principles\n\
- Show it once the Space holds something worth protecting\n\
- Offer print, save to Keychain, or hand to a teammate\n\
- Never say “lost forever” — say what still works\n\
\n\
## Related\n\
- Tested in [[Onboarding Flow]] prototypes\n\
- Raised in [[Interview Synthesis]], P4 and P9\n\
\n\
#security",
    },
    Seed {
        id: "tokens",
        folder: "Design System",
        title: "Color Tokens",
        by: "ar",
        edited: "Today, 9:12",
        editors: &["ar", "jl"],
        access: Access::Write,
        src: "---\n\
status: v3\n\
owner: Ana Ruiz\n\
---\n\
# Color Tokens\n\
\n\
Amethyst palette for UI chrome. Text pairs must pass **WCAG AA** at 13px.\n\
\n\
## Core\n\
- `ink.900` `#1D1B26` for body text\n\
- `violet.600` `#4314DB` for links and focus\n\
- `lavender.100` `#ECE8FF` for selection\n\
\n\
## Checks\n\
- [x] Sidebar selection on white\n\
- [ ] Invite sheet buttons, flagged in [[Project Atlas]]\n\
- [ ] Dark variant for [[Onboarding Flow]] illustrations\n\
\n\
#design-system",
    },
    Seed {
        id: "sync14",
        folder: "Meetings",
        title: "Design Sync · Dec 14",
        by: "ra",
        edited: "25 min ago",
        editors: &["ra", "mk"],
        access: Access::Write,
        src: "---\n\
date: Dec 14, 2026\n\
attendees: Mina, Jonas, Ana\n\
---\n\
# Design Sync · Dec 14\n\
\n\
## Agenda\n\
- Walkthrough of [[Onboarding Flow]] v2 (Jonas)\n\
- Contrast fixes from [[Color Tokens]] (Ana)\n\
- Scope check against [[Q1 Roadmap]]\n\
\n\
## Action items\n\
- [ ] Mina — record the two-minute demo for [[Project Atlas]]\n\
- [ ] Jonas — ship the motion spec by Friday\n\
- [x] Research Agent — tag quotes in [[Interview Synthesis]]\n\
\n\
#meetings",
    },
    Seed {
        id: "sync7",
        folder: "Meetings",
        title: "Design Sync · Dec 7",
        by: "mk",
        edited: "Dec 7",
        editors: &["mk", "ar"],
        access: Access::Write,
        src: "---\n\
date: Dec 7, 2026\n\
attendees: Mina, Ana\n\
---\n\
# Design Sync · Dec 7\n\
\n\
## Notes\n\
- Agreed on the three-screen [[Onboarding Flow]]\n\
- [[Color Tokens]] v3 approved, pending contrast checks\n\
- [x] Ana — audit focus rings\n\
- [x] Mina — share recordings with the agent\n\
\n\
#meetings",
    },
    Seed {
        id: "agent",
        folder: "Agents",
        title: "Research Agent",
        by: "mk",
        edited: "Mon",
        editors: &["mk", "ra"],
        access: Access::Write,
        src: "---\n\
role: AI agent\n\
access: Research, Projects\n\
---\n\
# Research Agent\n\
\n\
Lives in the **Design Team** Space with its own key. It reads, drafts, and proposes; people approve.\n\
\n\
## Standing tasks\n\
- Keep [[Interview Synthesis]] current as new calls land\n\
- Flag claims in [[Project Atlas]] that lack evidence\n\
- Draft the recap after each [[Design Sync · Dec 14|design sync]]\n\
\n\
## Boundaries\n\
- Cannot invite members or export keys\n\
- Every edit is signed and shows up in history\n\
\n\
#agents",
    },
    Seed {
        id: "interviews-ja",
        folder: "Field Notes",
        title: "オンボーディング調査：東京と大阪のデザインチーム十二社へのインタビュー記録",
        by: "ar",
        edited: "Dec 11",
        editors: &["ar", "mk"],
        access: Access::Write,
        src: "# オンボーディング調査：東京と大阪のデザインチーム十二社へのインタビュー記録\n\
\n\
二〇二六年十一月に、東京と大阪のデザインチーム十二社へ聞き取りを行いました。初めて起動してからチームで最初のノートを共有するまでのあいだに、多くの参加者が「サーバーを選んでください」という画面で手を止めています。「暗号化」という言葉は安全そうに聞こえる一方で、遅そう、難しそうという印象も同時に与えていました。\n\
\n\
## 気づいたこと\n\
- 招待の画面では、メールアドレスを一件ずつ貼り付けるよりも、一度だけ使えるリンクを共有したいという声が多かった。\n\
- 回復キーの説明は、最初のノートを書き終えた後に出したほうが怖くないと感じられる。詳しくは [[Recovery Keys]] を参照。\n\
- 長い社名や部署名（例：株式会社サンプル・プロダクトデザイン本部第二グループ）が途中で切れると、どのスペースなのか見分けられなくなる。\n\
\n\
> 「飛行機の中でノートパソコンを開いたときに、ちゃんとドキュメントがそこにあってほしい。」——参加者七\n\
\n\
#research #日本語",
    },
    Seed {
        id: "budget",
        folder: "Finance",
        title: "Budget 2027",
        by: "jl",
        edited: "Yesterday",
        editors: &["jl"],
        access: Access::Denied,
        src: "",
    },
];

fn slug(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

// ------------------------------------------------------------------------- the fixture state

struct Note {
    seed: &'static Seed,
    /// The Markdown: what the page reads and the source view edits.
    src: String,
}

/// The one state the page, the Markdown source, the backlinks and the graph are views of.
struct Vault {
    notes: Vec<Note>,
}

impl Vault {
    fn new() -> Self {
        Self {
            notes: SEEDS
                .iter()
                .map(|seed| Note {
                    seed,
                    src: seed.src.to_owned(),
                })
                .collect(),
        }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.notes.iter().position(|note| note.seed.id == id)
    }

    fn readable(&self, ix: usize) -> bool {
        self.notes[ix].seed.access == Access::Write
    }

    /// The note a link names: by title, ignoring case.
    fn resolve(&self, target: &str) -> Option<usize> {
        let target = target.trim().to_lowercase();
        self.notes
            .iter()
            .position(|note| note.seed.title.to_lowercase() == target)
    }

    /// The notes `ix` links to, each once, in the order they are first named. A note the reader
    /// cannot open contributes no links.
    fn links(&self, ix: usize) -> Vec<usize> {
        if !self.readable(ix) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for target in wikilinks(&self.notes[ix].src) {
            let Some(to) = self.resolve(target) else {
                continue;
            };
            if to != ix && !out.contains(&to) {
                out.push(to);
            }
        }
        out
    }

    /// The notes that link to `ix`, one per source, in fixture order.
    fn incoming(&self, ix: usize) -> Vec<usize> {
        (0..self.notes.len())
            .filter(|&source| source != ix && self.links(source).contains(&ix))
            .collect()
    }

    /// The notes joined to `ix` in either direction, in fixture order.
    fn neighbors(&self, ix: usize) -> Vec<usize> {
        let out = self.links(ix);
        let inbound = self.incoming(ix);
        (0..self.notes.len())
            .filter(|other| out.contains(other) || inbound.contains(other))
            .collect()
    }

    /// Done and total tasks of the note's body.
    fn tasks(&self, ix: usize) -> (usize, usize) {
        if !self.readable(ix) {
            return (0, 0);
        }
        let lines: Vec<&str> = self.notes[ix].src.split('\n').collect();
        let (_, start) = frontmatter(&lines);
        lines[start..]
            .iter()
            .filter_map(|line| task(line.trim_start()))
            .fold((0, 0), |(done, total), (checked, _)| {
                (done + usize::from(checked), total + 1)
            })
    }

    /// Sets the task on source line `line` of note `ix`, rewriting only its marker. Returns
    /// whether the text changed: an unchanged state or a line that is not a task is a no-op.
    fn set_task(&mut self, ix: usize, line: usize, checked: bool, cx: &mut Context<Self>) -> bool {
        if !self.readable(ix) {
            return false;
        }
        let src = &mut self.notes[ix].src;
        let mut offset = 0;
        let mut marker = None;
        for (number, text) in src.split('\n').enumerate() {
            if number == line {
                let indent = text.len() - text.trim_start().len();
                // `- [` or `* [` precedes the marker.
                marker = task(&text[indent..])
                    .filter(|(done, _)| *done != checked)
                    .map(|_| offset + indent + 3);
                break;
            }
            offset += text.len() + 1;
        }
        let Some(at) = marker else {
            return false;
        };
        src.replace_range(at..at + 1, if checked { "x" } else { " " });
        cx.notify();
        true
    }

    fn set_src(&mut self, ix: usize, text: String, cx: &mut Context<Self>) {
        if self.readable(ix) && self.notes[ix].src != text {
            self.notes[ix].src = text;
            cx.notify();
        }
    }
}

/// The targets of `[[Target]]` and `[[Target|label]]` in `text`, in order.
fn wikilinks(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            break;
        };
        let inner = &after[..end];
        out.push(inner.split('|').next().unwrap_or(inner).trim());
        rest = &after[end + 2..];
    }
    out
}

/// The `key: value` lines between leading `---` rules, and the first line after them.
fn frontmatter<'a>(lines: &[&'a str]) -> (Vec<(&'a str, &'a str)>, usize) {
    if lines.first().map(|line| line.trim()) != Some("---") {
        return (Vec::new(), 0);
    }
    let Some(end) = lines.iter().skip(1).position(|line| line.trim() == "---") else {
        return (Vec::new(), 0);
    };
    let end = end + 1;
    let properties = lines[1..end]
        .iter()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim(), value.trim()))
        .filter(|(key, _)| !key.is_empty())
        .collect();
    (properties, end + 1)
}

/// The body's leading level-1 heading, promoted to the title: its line and text.
fn leading_title<'a>(lines: &[&'a str], start: usize) -> Option<(usize, &'a str)> {
    let (ix, line) = lines
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, line)| !line.trim().is_empty())?;
    line.trim()
        .strip_prefix("# ")
        .map(|title| (ix, title.trim()))
}

/// A task line (`- [ ] text`, `- [x] text`): whether it is done, and its text.
fn task(line: &str) -> Option<(bool, &str)> {
    let rest = line
        .strip_prefix("- [")
        .or_else(|| line.strip_prefix("* ["))?;
    let mut chars = rest.chars();
    let mark = chars.next()?;
    let text = chars.as_str().strip_prefix("] ")?;
    match mark {
        ' ' => Some((false, text)),
        'x' | 'X' => Some((true, text)),
        _ => None,
    }
}

/// A numbered item (`1. text`): its number with the dot, and its text.
fn numbered(line: &str) -> Option<(&str, &str)> {
    let dot = line.find(". ")?;
    let number = &line[..dot];
    (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
        .then(|| (&line[..dot + 1], &line[dot + 2..]))
}

/// A line without its list, task, quote or heading marker.
fn without_marker(line: &str) -> &str {
    let line = line.trim();
    if let Some((_, text)) = task(line) {
        return text;
    }
    if let Some((_, text)) = numbered(line) {
        return text;
    }
    if let Some(text) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return text;
    }
    if let Some(text) = line.strip_prefix('>') {
        return text.trim_start();
    }
    line.trim_start_matches('#').trim_start()
}

/// Characters that take a full em, for label widths and for counting Japanese text.
fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3040..=0xA4CF | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6)
}

/// How long the note is: words, or characters for text written without spaces.
fn length_text(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    let (_, start) = frontmatter(&lines);
    let body = lines[start..].join("\n");
    if body.chars().any(is_wide) {
        let count = body.chars().filter(|c| !c.is_whitespace()).count();
        format!("{count} characters")
    } else {
        let count = body
            .split_whitespace()
            .filter(|word| word.chars().any(char::is_alphanumeric))
            .count();
        format!("{count} {}", if count == 1 { "word" } else { "words" })
    }
}

// --------------------------------------------------------------------------- inline text

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Link { resolved: bool },
    Bold,
    Italic,
    Code,
    Tag,
}

/// A line with its markup taken out: the text, styled spans and the links' targets.
struct Inline {
    text: String,
    spans: Vec<(Range<usize>, Span)>,
    links: Vec<(Range<usize>, usize)>,
}

fn inline(src: &str, vault: &Vault) -> Inline {
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut links = Vec::new();
    let mut rest = src;
    while !rest.is_empty() {
        let link = rest.strip_prefix("[[").and_then(|after| {
            after
                .find("]]")
                .map(|end| (&after[..end], &after[end + 2..]))
        });
        if let Some((inner, after)) = link {
            let (target, label) = inner.split_once('|').unwrap_or((inner, inner));
            let start = text.len();
            text.push_str(label.trim());
            let range = start..text.len();
            let to = vault.resolve(target);
            spans.push((
                range.clone(),
                Span::Link {
                    resolved: to.is_some(),
                },
            ));
            if let Some(to) = to {
                links.push((range, to));
            }
            rest = after;
            continue;
        }
        let delimited = [("**", Span::Bold), ("`", Span::Code), ("*", Span::Italic)]
            .into_iter()
            .find_map(|(mark, span)| {
                let after = rest.strip_prefix(mark)?;
                if after.starts_with(' ') {
                    return None;
                }
                let end = after.find(mark).filter(|&end| end > 0)?;
                Some((&after[..end], &after[end + mark.len()..], span))
            });
        if let Some((inner, after, span)) = delimited {
            let start = text.len();
            text.push_str(inner);
            spans.push((start..text.len(), span));
            rest = after;
            continue;
        }
        if rest.starts_with('#') && (text.is_empty() || text.ends_with(char::is_whitespace)) {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            if end > 1 {
                let start = text.len();
                text.push_str(&rest[..end]);
                spans.push((start..text.len(), Span::Tag));
                rest = &rest[end..];
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Inline { text, spans, links }
}

// ----------------------------------------------------------------------------- the page

/// The status pill's tone for a status word.
fn status_tone(value: &str) -> Tone {
    let value = value.to_lowercase();
    let version = value
        .strip_prefix('v')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()));
    if value.contains("done") {
        Tone::Positive
    } else if value.contains("review") {
        Tone::Warning
    } else if value.contains("progress") || version {
        Tone::Accent
    } else {
        Tone::Neutral
    }
}

fn property(key: &str, value: &str) -> Property {
    let mut label = key.to_owned();
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let people: Option<Vec<Person>> = value
        .split(',')
        .map(|name| member_named(name).map(person))
        .collect();
    let value = if key.eq_ignore_ascii_case("status") {
        PropertyValue::Status {
            text: value.to_owned().into(),
            tone: status_tone(value),
        }
    } else if let Some(people) = people.filter(|people| !people.is_empty()) {
        PropertyValue::People(people)
    } else {
        PropertyValue::Text(value.to_owned().into())
    };
    Property::new(key.to_lowercase(), label, value)
}

/// Where a property goes: status, owner and due first, the rest in the note's order.
fn property_rank(key: &str) -> usize {
    ["status", "owner", "due"]
        .iter()
        .position(|first| key.eq_ignore_ascii_case(first))
        .unwrap_or(3)
}

fn document_for(vault: &Vault, ix: usize) -> Document {
    let note = &vault.notes[ix];
    if !vault.readable(ix) {
        let owner = member(note.seed.by).map_or("its owner", |member| member.name);
        return Document {
            title: note.seed.title.into(),
            notice: Some(Notice {
                text: format!(
                    "You don't have access to this note. Ask {owner} to share it with you."
                )
                .into(),
                tone: Tone::Critical,
            }),
            ..Document::default()
        };
    }
    let lines: Vec<&str> = note.src.split('\n').collect();
    let (fields, start) = frontmatter(&lines);
    let title = leading_title(&lines, start)
        .map(|(_, title)| SharedString::from(inline(title, vault).text))
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| note.seed.title.into());
    let mut properties: Vec<Property> = fields
        .iter()
        .map(|(key, value)| property(key, value))
        .collect();
    properties.sort_by_key(|property| property_rank(&property.key));
    let (done, total) = vault.tasks(ix);
    Document {
        title,
        byline: Some(Byline {
            people: note
                .seed
                .editors
                .iter()
                .filter_map(|key| member(key))
                .map(person)
                .collect(),
            lead: "Edited by".into(),
            when: note.seed.edited.into(),
        }),
        notice: None,
        properties,
        progress: (total > 0).then(|| TaskProgress {
            label: "Tasks".into(),
            done,
            total,
        }),
        actions: Vec::new(),
    }
}

/// The first line of `source` that links to `target`, without its markup, the link highlighted.
fn excerpt(vault: &Vault, source: usize, target: usize) -> Excerpt {
    let lines: Vec<&str> = vault.notes[source].src.split('\n').collect();
    let (_, start) = frontmatter(&lines);
    for line in &lines[start..] {
        let text = inline(without_marker(line), vault);
        if let Some((range, _)) = text.links.iter().find(|(_, to)| *to == target) {
            return Excerpt::Text {
                text: text.text.clone().into(),
                highlight: Some(range.clone()),
            };
        }
    }
    Excerpt::Unavailable("The reference is no longer in this note".into())
}

fn backlinks_for(vault: &Vault, ix: usize) -> Vec<Backlink> {
    vault
        .incoming(ix)
        .into_iter()
        .map(|source| {
            let seed = vault.notes[source].seed;
            Backlink {
                key: seed.id.into(),
                title: seed.title.into(),
                path: seed.folder.into(),
                excerpt: excerpt(vault, source, ix),
            }
        })
        .collect()
}

// ------------------------------------------------------------------------------ the graph

struct Placed {
    note: usize,
    x: f32,
    y: f32,
    ring: u8,
}

/// The local graph around `center`: its neighbours on a first ring and, at depth 2, theirs on a
/// second, each in the slot nearest its parent. Fixed geometry, no simulation.
fn graph_layout(vault: &Vault, center: usize, depth: usize) -> Vec<Placed> {
    let (cx, cy) = (GRAPH_WIDTH / 2., GRAPH_HEIGHT / 2.);
    let mut placed = vec![Placed {
        note: center,
        x: cx,
        y: cy,
        ring: 0,
    }];
    let first = vault.neighbors(center);
    let count = first.len();
    let start = -PI / 2. + 0.32;
    let angles: Vec<f32> = (0..count)
        .map(|k| start + k as f32 * (TAU / count.max(1) as f32))
        .collect();
    for (&note, &angle) in first.iter().zip(&angles) {
        placed.push(Placed {
            note,
            x: cx + angle.cos() * RING_ONE.0,
            y: cy + angle.sin() * RING_ONE.1,
            ring: 1,
        });
    }
    if depth > 1 && count > 0 {
        let arc = TAU / count as f32;
        let mut slots: Vec<f32> = (0..count).map(|k| start + (k as f32 + 0.5) * arc).collect();
        if count < 4 {
            for &angle in &angles {
                slots.push(angle - 0.5);
                slots.push(angle + 0.5);
            }
        }
        let distance = |u: f32, v: f32| (u - v).sin().atan2((u - v).cos()).abs();
        for (&parent, &parent_angle) in first.iter().zip(&angles) {
            for note in vault.neighbors(parent) {
                if slots.is_empty() || placed.iter().any(|placed| placed.note == note) {
                    continue;
                }
                let mut best = 0;
                for (ix, &slot) in slots.iter().enumerate() {
                    if distance(slot, parent_angle) < distance(slots[best], parent_angle) {
                        best = ix;
                    }
                }
                let angle = slots.remove(best);
                placed.push(Placed {
                    note,
                    x: cx + angle.cos() * RING_TWO.0,
                    y: cy + angle.sin() * RING_TWO.1,
                    ring: 2,
                });
            }
        }
    }
    placed
}

/// The links between placed notes, each pair once whichever way it points: indices into
/// `placed`.
fn graph_edges(vault: &Vault, placed: &[Placed]) -> Vec<(usize, usize)> {
    let mut seen = BTreeSet::new();
    let mut edges = Vec::new();
    for (a, from) in placed.iter().enumerate() {
        for to in vault.links(from.note) {
            let Some(b) = placed.iter().position(|placed| placed.note == to) else {
                continue;
            };
            if seen.insert((a.min(b), a.max(b))) {
                edges.push((a, b));
            }
        }
    }
    edges
}

fn node_radius(ring: u8) -> f32 {
    match ring {
        0 => 7.,
        1 => 4.75,
        _ => 3.5,
    }
}

/// A label's box: about 0.6 em for most characters (wider than the average Latin letter, so a
/// short name is never cut), a full em for wide ones, and a little room on both sides.
fn label_width(title: &str, ring: u8) -> f32 {
    let size = if ring == 0 { CENTER_LABEL } else { LABEL };
    let width: f32 = title
        .chars()
        .map(|c| if is_wide(c) { size } else { size * LATIN_EM })
        .sum();
    (width + LABEL_PADDING).min(LABEL_MAX)
}

#[derive(Clone, Copy)]
struct Area {
    l: f32,
    r: f32,
    t: f32,
    b: f32,
}

fn overlap(a: Area, b: Area) -> f32 {
    let w = a.r.min(b.r) - a.l.max(b.l);
    let h = a.b.min(b.b) - a.t.max(b.t);
    if w > 0. && h > 0. { w * h } else { 0. }
}

/// Where each label goes, as its centre's horizontal offset from the node and its baseline's
/// vertical offset: below or above the node, whichever overlaps less of the other labels, the
/// nodes and the summary in the corner.
fn place_labels(placed: &[Placed], widths: &[f32]) -> Vec<(f32, f32)> {
    let mut taken = vec![Area {
        l: 0.,
        r: 96.,
        t: GRAPH_HEIGHT - 16.,
        b: GRAPH_HEIGHT,
    }];
    for node in placed {
        let r = node_radius(node.ring) + 1.5;
        taken.push(Area {
            l: node.x - r,
            r: node.x + r,
            t: node.y - r,
            b: node.y + r,
        });
    }
    placed
        .iter()
        .zip(widths)
        .map(|(node, &width)| {
            let r = node_radius(node.ring);
            let x = node
                .x
                .min(GRAPH_WIDTH - width / 2. - 3.)
                .max(width / 2. + 3.);
            let mut options = [r + 11.5, -(r + 5.)];
            if node.ring > 0 && node.y < GRAPH_HEIGHT / 2. - 4. {
                options.reverse();
            }
            let mut best = (options[0], taken[0]);
            let mut best_cost = f32::INFINITY;
            for (ix, &dy) in options.iter().enumerate() {
                let base = node.y + dy;
                let area = Area {
                    l: x - width / 2.,
                    r: x + width / 2.,
                    t: base - 9.,
                    b: base + 2.5,
                };
                let outside = area.t < 0. || area.b > GRAPH_HEIGHT;
                let cost = ix as f32 * 0.5
                    + if outside { 1e4 } else { 0. }
                    + taken.iter().map(|other| overlap(area, *other)).sum::<f32>();
                if cost < best_cost {
                    best_cost = cost;
                    best = (dy, area);
                }
            }
            taken.push(best.1);
            (x - node.x, best.0)
        })
        .collect()
}

fn graph_summary(notes: usize, links: usize) -> String {
    format!(
        "{notes} {} · {links} {}",
        if notes == 1 { "note" } else { "notes" },
        if links == 1 { "link" } else { "links" }
    )
}

// ------------------------------------------------------------------------- the note body

enum Block {
    Heading(usize, String),
    Paragraph(String),
    Bullet(String),
    Numbered(String, String),
    Task {
        line: usize,
        done: bool,
        text: String,
    },
    Quote(String),
}

impl Block {
    fn listed(&self) -> bool {
        matches!(
            self,
            Self::Bullet(_) | Self::Numbered(..) | Self::Task { .. }
        )
    }
}

/// The body's blocks after the properties and the promoted title. Consecutive lines join into
/// one paragraph or quote; a blank line ends them.
fn blocks(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.split('\n').collect();
    let (_, start) = frontmatter(&lines);
    let title = leading_title(&lines, start).map(|(ix, _)| ix);
    let mut out = Vec::new();
    let mut open: Option<Block> = None;
    for (ix, raw) in lines.iter().enumerate().skip(start) {
        if Some(ix) == title {
            continue;
        }
        let line = raw.trim();
        let block = if line.is_empty() {
            None
        } else if let Some(text) = line.strip_prefix("### ") {
            Some(Block::Heading(3, text.to_owned()))
        } else if let Some(text) = line.strip_prefix("## ") {
            Some(Block::Heading(2, text.to_owned()))
        } else if let Some(text) = line.strip_prefix("# ") {
            Some(Block::Heading(1, text.to_owned()))
        } else if let Some((done, text)) = task(line) {
            Some(Block::Task {
                line: ix,
                done,
                text: text.to_owned(),
            })
        } else if let Some(text) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            Some(Block::Bullet(text.to_owned()))
        } else if let Some((number, text)) = numbered(line) {
            Some(Block::Numbered(number.to_owned(), text.to_owned()))
        } else if let Some(text) = line.strip_prefix('>') {
            match &mut open {
                Some(Block::Quote(quote)) => {
                    quote.push(' ');
                    quote.push_str(text.trim_start());
                    continue;
                }
                _ => {
                    out.extend(open.take());
                    open = Some(Block::Quote(text.trim_start().to_owned()));
                    continue;
                }
            }
        } else {
            match &mut open {
                Some(Block::Paragraph(paragraph)) => {
                    paragraph.push(' ');
                    paragraph.push_str(line);
                    continue;
                }
                _ => {
                    out.extend(open.take());
                    open = Some(Block::Paragraph(line.to_owned()));
                    continue;
                }
            }
        };
        out.extend(open.take());
        out.extend(block);
    }
    out.extend(open);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum BodyEvent {
    /// A link to this note was clicked.
    Open(usize),
    /// The task on this source line was checked or cleared.
    Task { line: usize, checked: bool },
}

/// The page's body: the current note's Markdown drawn from the shared fixture state. Its own
/// view, so the page lays it out at its natural height and the host keeps its events.
struct NoteBody {
    vault: Entity<Vault>,
    note: usize,
    _changes: Subscription,
}

impl EventEmitter<BodyEvent> for NoteBody {}

impl NoteBody {
    fn new(vault: Entity<Vault>, note: usize, cx: &mut Context<Self>) -> Self {
        let _changes = cx.observe(&vault, |_, _, cx| cx.notify());
        Self {
            vault,
            note,
            _changes,
        }
    }

    fn show(&mut self, note: usize, cx: &mut Context<Self>) {
        if self.note != note {
            self.note = note;
            cx.notify();
        }
    }
}

/// The colours inline text uses.
#[derive(Clone, Copy)]
struct Ink {
    link: Hsla,
    muted: Hsla,
    code: Hsla,
}

impl Ink {
    fn style(self, span: Span, done: bool) -> HighlightStyle {
        let mut style = match span {
            Span::Link { resolved: true } => HighlightStyle {
                color: Some(if done {
                    self.link.opacity(0.7)
                } else {
                    self.link
                }),
                underline: Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(self.link.opacity(0.45)),
                    wavy: false,
                }),
                ..HighlightStyle::default()
            },
            Span::Link { resolved: false } => HighlightStyle {
                color: Some(self.muted),
                underline: Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(self.muted.opacity(0.6)),
                    wavy: true,
                }),
                ..HighlightStyle::default()
            },
            Span::Bold => HighlightStyle {
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            },
            Span::Italic => HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..HighlightStyle::default()
            },
            Span::Code => HighlightStyle {
                background_color: Some(self.code),
                ..HighlightStyle::default()
            },
            Span::Tag => HighlightStyle {
                color: Some(self.muted),
                ..HighlightStyle::default()
            },
        };
        if done {
            style.strikethrough = Some(self.strike());
            style.color = style.color.or(Some(self.muted));
        }
        style
    }

    fn plain(self, done: bool) -> HighlightStyle {
        if done {
            HighlightStyle {
                color: Some(self.muted),
                strikethrough: Some(self.strike()),
                ..HighlightStyle::default()
            }
        } else {
            HighlightStyle::default()
        }
    }

    fn strike(self) -> StrikethroughStyle {
        StrikethroughStyle {
            thickness: px(1.),
            color: Some(self.muted),
        }
    }
}

impl NoteBody {
    /// One line of inline text; its links open their notes.
    fn rich(
        &self,
        id: (&'static str, usize),
        text: &Inline,
        done: bool,
        ink: Ink,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut highlights = Vec::new();
        let mut at = 0;
        for (range, span) in &text.spans {
            if at < range.start {
                highlights.push((at..range.start, ink.plain(done)));
            }
            highlights.push((range.clone(), ink.style(*span, done)));
            at = range.end;
        }
        if at < text.text.len() {
            highlights.push((at..text.text.len(), ink.plain(done)));
        }
        let styled = StyledText::new(text.text.clone()).with_highlights(highlights);
        if text.links.is_empty() {
            return styled.into_any_element();
        }
        let ranges = text.links.iter().map(|(range, _)| range.clone()).collect();
        let targets: Vec<usize> = text.links.iter().map(|(_, to)| *to).collect();
        let body = cx.entity().downgrade();
        InteractiveText::new(id, styled)
            .on_click(ranges, move |ix, _, cx| {
                if let Some(&to) = targets.get(ix) {
                    body.update(cx, |_, cx| cx.emit(BodyEvent::Open(to))).ok();
                }
            })
            .into_any_element()
    }
}

impl Render for NoteBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cx: &Context<Self> = cx;
        let theme = cx.theme();
        let ink = Ink {
            link: theme.link,
            muted: theme.muted_foreground,
            code: theme.muted,
        };
        let (rule, foreground) = (theme.border, theme.foreground);
        let vault = self.vault.read(cx);
        let note = &vault.notes[self.note];
        let mut column = v_flex().id("note-body").w_full();
        if note.seed.access != Access::Write {
            return column;
        }
        let mut previous: Option<&Block> = None;
        let blocks = blocks(&note.src);
        let rich = |id: (&'static str, usize), text: &str| {
            self.rich(id, &inline(text, vault), false, ink, cx)
        };
        let marker = |text: SharedString| {
            div()
                .w(px(MARKER_WIDTH))
                .flex_shrink_0()
                .text_color(ink.muted)
                .child(text)
        };
        for (ix, block) in blocks.iter().enumerate() {
            let gap = match (previous, block) {
                (None, _) => 0.,
                (_, Block::Heading(..)) => HEADING_GAP,
                (Some(before), now) if before.listed() && now.listed() => ITEM_GAP,
                _ => BLOCK_GAP,
            };
            let element = match block {
                Block::Heading(level, text) => {
                    let (size, weight) = match level {
                        1 => (LATE_TITLE_SIZE, FontWeight::BOLD),
                        2 => (SECTION_SIZE, FontWeight::SEMIBOLD),
                        _ => (SUBSECTION_SIZE, FontWeight::SEMIBOLD),
                    };
                    div()
                        .text_size(px(size))
                        .line_height(relative(1.35))
                        .font_weight(weight)
                        .text_color(foreground)
                        .child(rich(("heading", ix), text))
                        .into_any_element()
                }
                Block::Paragraph(text) => div()
                    .child(rich(("paragraph", ix), text))
                    .into_any_element(),
                Block::Quote(text) => div()
                    .border_l_2()
                    .border_color(rule)
                    .pl(px(14.))
                    .child(rich(("quote", ix), text))
                    .into_any_element(),
                Block::Bullet(text) => h_flex()
                    .items_start()
                    .child(marker("•".into()))
                    .child(div().flex_1().min_w_0().child(rich(("bullet", ix), text)))
                    .into_any_element(),
                Block::Numbered(number, text) => h_flex()
                    .items_start()
                    .child(marker(number.clone().into()))
                    .child(div().flex_1().min_w_0().child(rich(("numbered", ix), text)))
                    .into_any_element(),
                Block::Task { line, done, text } => {
                    let line = *line;
                    let text = inline(text, vault);
                    h_flex()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            div().pt(px(3.)).flex_shrink_0().child(
                                Checkbox::new(("task", line))
                                    .checked(*done)
                                    .accessibility_label(text.text.clone())
                                    .on_click(cx.listener(move |_, checked: &bool, _, cx| {
                                        cx.emit(BodyEvent::Task {
                                            line,
                                            checked: *checked,
                                        })
                                    })),
                            ),
                        )
                        .child(div().flex_1().min_w_0().child(self.rich(
                            ("task-text", line),
                            &text,
                            *done,
                            ink,
                            cx,
                        )))
                        .into_any_element()
                }
            };
            column = column.child(div().mt(px(gap)).child(element));
            previous = Some(block);
        }
        column
    }
}

// --------------------------------------------------------------------------- the workspace

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    /// Notes, page and related information side by side.
    Wide,
    /// Related information tucked away.
    Narrow,
    /// Notes tucked away too.
    Compact,
}

impl Tier {
    fn for_width(width: f32) -> Self {
        if width <= COMPACT_MAX + 0.5 {
            Self::Compact
        } else if width <= NARROW_MAX + 0.5 {
            Self::Narrow
        } else {
            Self::Wide
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Read,
    Markdown,
}

/// What the lower part of the related column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Related {
    Backlinks,
    Activity,
}

/// The fixture agent's run. It fails when the workspace goes offline; it never starts itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AgentRun {
    Working,
    Stopped,
    Failed,
    Ready,
}

fn agent_for(run: AgentRun) -> Agent {
    let agent = Agent::new(AGENT_KEY, "Research Agent").icon(IconName::Sparkles);
    match run {
        AgentRun::Working => agent
            .status(AgentStatus::Working)
            .description("Summarizing 3 new calls")
            .stop(Availability::Available),
        AgentRun::Stopped => agent
            .status(AgentStatus::Idle)
            .description("Stopped · 3 calls not summarized"),
        AgentRun::Failed => agent
            .status(AgentStatus::Failed)
            .description("Couldn't reach the call recordings while offline"),
        AgentRun::Ready => agent
            .status(AgentStatus::Idle)
            .description("Back online · 3 calls waiting"),
    }
}

/// An activity entry and the note it opens.
struct Entry {
    item: ActivityItem,
    note: Option<usize>,
}

fn entry(
    vault: &Vault,
    id: &str,
    actor: &str,
    summary: &str,
    time: &str,
    note: Option<&str>,
) -> Entry {
    let member = member(actor);
    let note = note.and_then(|id| vault.index(id));
    let navigation = match note {
        Some(ix) if vault.readable(ix) => Navigation::Available,
        Some(_) => Navigation::Unavailable("No access".into()),
        None => Navigation::None,
    };
    Entry {
        item: ActivityItem {
            id: id.to_owned().into(),
            actor: Actor {
                name: member.map_or(actor, |member| member.name).into(),
                kind: if member.is_some_and(|member| member.agent) {
                    ActorKind::Agent
                } else {
                    ActorKind::Person
                },
            },
            summary: summary.to_owned().into(),
            time: time.to_owned().into(),
            navigation,
        },
        note: note.filter(|&ix| vault.readable(ix)),
    }
}

/// Fixture activity: id, actor, summary, time and the note it is about, newest first.
type Logged = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

const RECENT: [Logged; 5] = [
    (
        "atlas-edit",
        "mk",
        "edited Project Atlas",
        "2 min ago",
        "atlas",
    ),
    (
        "onboarding-edit",
        "jl",
        "edited Onboarding Flow",
        "18 min ago",
        "onboarding",
    ),
    (
        "quotes",
        "ra",
        "tagged quotes in Interview Synthesis",
        "25 min ago",
        "synthesis",
    ),
    (
        "tokens-edit",
        "ar",
        "edited Color Tokens",
        "Today, 9:12",
        "tokens",
    ),
    (
        "budget-edit",
        "jl",
        "updated Budget 2027",
        "Yesterday",
        "budget",
    ),
];

/// What Show more brings.
const OLDER: [Logged; 2] = [
    (
        "sync7-notes",
        "mk",
        "edited Design Sync · Dec 7",
        "Dec 7",
        "sync7",
    ),
    (
        "recovery-draft",
        "ar",
        "drafted Recovery Keys",
        "Dec 5",
        "recovery",
    ),
];

fn logged(vault: &Vault, entries: &[Logged]) -> Vec<Entry> {
    entries
        .iter()
        .map(|&(id, actor, summary, time, note)| entry(vault, id, actor, summary, time, Some(note)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TreeRow {
    Folder {
        folder: usize,
        open: bool,
        count: usize,
    },
    Note(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TreeKey {
    Folder(usize),
    Note(usize),
}

impl TreeRow {
    fn key(self) -> TreeKey {
        match self {
            Self::Folder { folder, .. } => TreeKey::Folder(folder),
            Self::Note(note) => TreeKey::Note(note),
        }
    }
}

/// One place visited, and where the page was scrolled when it was left.
#[derive(Clone, Copy)]
struct Visit {
    note: usize,
    scroll: Point<Pixels>,
}

struct DocumentWorkspace {
    vault: Entity<Vault>,
    body: Entity<NoteBody>,
    header: Entity<WorkspaceHeader>,
    page: Entity<DocumentPage>,
    editor: Entity<TextareaState>,
    search: Entity<InputState>,
    backlinks: Entity<BacklinkList>,
    activity: Entity<ActivityFeed>,
    agent: Entity<AgentCard>,
    tree_focus: FocusHandle,
    tree_scroll: ScrollHandle,
    current: usize,
    history: Vec<Visit>,
    at: usize,
    mode: Mode,
    depth: usize,
    query: String,
    closed: BTreeSet<usize>,
    cursor: Option<TreeKey>,
    /// Each note's selection in the Markdown source, kept across notes and modes.
    selections: HashMap<usize, Range<usize>>,
    /// The inner width, measured each frame.
    width: f32,
    /// The columns at full width, as the reader left them.
    show_nav: bool,
    show_related: bool,
    /// A tucked-away column brought back over the page.
    peek_nav: bool,
    peek_related: bool,
    related: Related,
    offline: bool,
    agent_run: AgentRun,
    feed: Vec<Entry>,
    more: More,
    local_edits: usize,
    _subscriptions: Vec<Subscription>,
}

impl DocumentWorkspace {
    fn new(width: f32, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let vault = cx.new(|_| Vault::new());
        let current = vault.read(cx).index("atlas").unwrap_or_default();
        let body = cx.new(|cx| NoteBody::new(vault.clone(), current, cx));
        let page_body = AnyView::from(body.clone());
        let page = cx.new(|_| DocumentPage::new(Document::default(), page_body));
        let header = cx.new(|_| WorkspaceHeader::new(HeaderContent::default()));
        let editor = cx.new(|cx| TextareaState::new(window, cx).placeholder("Write in Markdown"));
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search notes")
                .clean_on_escape()
        });
        let backlinks = cx.new(|cx| BacklinkList::new(Vec::new(), cx));
        let activity = cx.new(ActivityFeed::new);
        let agent = cx.new(|_| AgentCard::new(agent_for(AgentRun::Working)));
        let feed = logged(vault.read(cx), &RECENT);
        let closed = CLOSED
            .iter()
            .filter_map(|name| FOLDERS.iter().position(|folder| folder == name))
            .collect();
        let _subscriptions = vec![
            cx.observe(&vault, |this, _, cx| this.sync(cx)),
            cx.subscribe_in(&body, window, Self::on_body),
            cx.subscribe_in(&header, window, Self::on_header),
            cx.subscribe_in(&page, window, Self::on_page),
            cx.subscribe_in(&backlinks, window, Self::on_backlinks),
            cx.subscribe_in(&activity, window, Self::on_activity),
            cx.subscribe_in(&agent, window, Self::on_agent),
            cx.subscribe_in(&search, window, |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = input.read(cx).value().to_string();
                    cx.notify();
                }
            }),
            cx.subscribe_in(&editor, window, |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    let note = this.current;
                    this.vault
                        .update(cx, |vault, cx| vault.set_src(note, text, cx));
                }
            }),
        ];
        let mut this = Self {
            vault,
            body,
            header,
            page,
            editor,
            search,
            backlinks,
            activity,
            agent,
            tree_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            tree_scroll: ScrollHandle::new(),
            current,
            history: vec![Visit {
                note: current,
                scroll: Point::default(),
            }],
            at: 0,
            mode: Mode::Read,
            depth: 2,
            query: String::new(),
            closed,
            cursor: Some(TreeKey::Note(current)),
            selections: HashMap::new(),
            width,
            show_nav: true,
            show_related: true,
            peek_nav: false,
            peek_related: false,
            related: Related::Backlinks,
            offline: false,
            agent_run: AgentRun::Working,
            feed,
            more: More::Available,
            local_edits: 0,
            _subscriptions,
        };
        this.sync(cx);
        this
    }

    fn tier(&self) -> Tier {
        Tier::for_width(self.width)
    }

    fn nav_visible(&self) -> bool {
        match self.tier() {
            Tier::Wide | Tier::Narrow => self.show_nav,
            Tier::Compact => self.peek_nav,
        }
    }

    fn related_visible(&self) -> bool {
        match self.tier() {
            Tier::Wide => self.show_related,
            Tier::Narrow | Tier::Compact => self.peek_related,
        }
    }

    /// Records the measured inner width. Crossing a breakpoint drops columns brought back over
    /// the page; the note, its text, the selection and the scroll positions stay.
    fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if (width - self.width).abs() < 0.5 {
            return;
        }
        let before = self.tier();
        self.width = width;
        if self.tier() != before {
            self.peek_nav = false;
            self.peek_related = false;
            self.sync(cx);
        }
        cx.notify();
    }

    /// Hands every template the current state.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let vault = self.vault.read(cx);
        let document = document_for(vault, self.current);
        let backlinks = backlinks_for(vault, self.current);
        let header = self.header_content(vault);
        let items: Vec<ActivityItem> = self.feed.iter().map(|entry| entry.item.clone()).collect();
        let current_item = self
            .feed
            .iter()
            .find(|entry| entry.note == Some(self.current))
            .map(|entry| entry.item.id.clone());
        let (note, more, agent) = (self.current, self.more.clone(), agent_for(self.agent_run));
        self.page
            .update(cx, |page, cx| page.set_document(document, cx));
        self.body.update(cx, |body, cx| body.show(note, cx));
        self.backlinks
            .update(cx, |list, cx| list.set_backlinks(backlinks, cx));
        self.header
            .update(cx, |view, cx| view.set_content(header, cx));
        self.activity.update(cx, |feed, cx| {
            feed.set_heading(None, cx);
            feed.set_items(items, cx);
            feed.set_more(more, cx);
            feed.set_current(current_item, cx);
        });
        self.agent.update(cx, |card, cx| card.set_agent(agent, cx));
        cx.notify();
    }

    fn header_content(&self, vault: &Vault) -> HeaderContent {
        let seed = vault.notes[self.current].seed;
        let markdown = HeaderMode::new("markdown", "Markdown").icon(IconName::Code);
        HeaderContent {
            back: self.at > 0,
            forward: self.at + 1 < self.history.len(),
            // The Space is named at the top of the notes; the crumbs start at the folder.
            crumbs: vec![
                Crumb::new(format!("folder.{}", slug(seed.folder)), seed.folder),
                Crumb::new(format!("note.{}", seed.id), seed.title),
            ],
            modes: vec![
                HeaderMode::new("read", "Read").icon(IconName::Eye),
                if vault.readable(self.current) {
                    markdown
                } else {
                    markdown.disabled("You don't have access to this note's text")
                },
            ],
            mode: Some(
                match self.mode {
                    Mode::Read => "read",
                    Mode::Markdown => "markdown",
                }
                .into(),
            ),
            leading: vec![
                HeaderAction::new("notes", "Notes", IconName::PanelLeft)
                    .pressed(self.nav_visible()),
            ],
            actions: vec![
                HeaderAction::new("related", "Related", IconName::Waypoints)
                    .pressed(self.related_visible()),
            ],
            status: self.offline.then(|| HeaderStatus {
                text: "Offline".into(),
                tone: StatusTone::Warning,
            }),
        }
    }

    // ------------------------------------------------------------------------- navigation

    /// Opens `note` as a new place: Forward is dropped. The same note is not a new place.
    fn go(&mut self, note: usize, window: &mut Window, cx: &mut Context<Self>) {
        if note == self.current {
            if self.tier() != Tier::Wide {
                self.peek_nav = false;
                self.peek_related = false;
            }
            self.sync(cx);
            return;
        }
        self.remember(cx);
        self.history.truncate(self.at + 1);
        self.history.push(Visit {
            note,
            scroll: Point::default(),
        });
        self.at = self.history.len() - 1;
        self.show(note, Point::default(), window, cx);
    }

    /// Back (`-1`) or Forward (`1`), to where the page was left.
    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self
            .at
            .checked_add_signed(delta)
            .filter(|&at| at < self.history.len())
        else {
            return;
        };
        self.remember(cx);
        self.at = at;
        let visit = self.history[at];
        self.show(visit.note, visit.scroll, window, cx);
    }

    /// Keeps the reading position and the source selection of the note being left.
    fn remember(&mut self, cx: &App) {
        self.history[self.at].scroll = self.page.read(cx).scroll_handle().offset();
        if self.mode == Mode::Markdown {
            let selection = self.editor.read(cx).selected_range();
            self.selections.insert(self.current, selection);
        }
    }

    fn show(
        &mut self,
        note: usize,
        scroll: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let vault = self.vault.read(cx);
        let folder = folder_index(vault.notes[note].seed.folder);
        let readable = vault.readable(note);
        self.current = note;
        if let Some(folder) = folder {
            self.closed.remove(&folder);
        }
        self.cursor = Some(TreeKey::Note(note));
        if self.tier() != Tier::Wide {
            self.peek_nav = false;
            self.peek_related = false;
        }
        if self.mode == Mode::Markdown {
            if readable {
                self.load_editor(window, cx);
            } else {
                self.mode = Mode::Read;
            }
        }
        self.page.read(cx).scroll_handle().set_offset(scroll);
        self.sync(cx);
        self.reveal_cursor(cx);
    }

    /// Puts the current note's Markdown in the source view, with its last selection or the
    /// caret at the end.
    fn load_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.vault.read(cx).notes[self.current].src.clone();
        let end = text.len();
        let selection = self
            .selections
            .get(&self.current)
            .filter(|selection| selection.end <= end)
            .cloned()
            .unwrap_or(end..end);
        self.editor.update(cx, |editor, cx| {
            editor.set_value(text, window, cx);
            editor.set_selected_range(selection, cx);
        });
    }

    fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if mode == self.mode {
            return;
        }
        match mode {
            Mode::Markdown => {
                if !self.vault.read(cx).readable(self.current) {
                    return;
                }
                self.mode = mode;
                self.load_editor(window, cx);
                self.editor
                    .update(cx, |editor, cx| editor.focus(window, cx));
            }
            Mode::Read => {
                let selection = self.editor.read(cx).selected_range();
                self.selections.insert(self.current, selection);
                self.mode = mode;
            }
        }
        self.sync(cx);
    }

    fn set_depth(&mut self, depth: usize, cx: &mut Context<Self>) {
        if self.depth != depth {
            self.depth = depth;
            cx.notify();
        }
    }

    fn open_nav(&mut self) {
        match self.tier() {
            Tier::Wide | Tier::Narrow => self.show_nav = true,
            Tier::Compact => {
                self.peek_nav = true;
                self.peek_related = false;
            }
        }
    }

    fn toggle_nav(&mut self, cx: &mut Context<Self>) {
        match self.tier() {
            Tier::Wide | Tier::Narrow => self.show_nav = !self.show_nav,
            Tier::Compact => {
                self.peek_nav = !self.peek_nav;
                self.peek_related = false;
            }
        }
        self.sync(cx);
    }

    fn toggle_related(&mut self, cx: &mut Context<Self>) {
        match self.tier() {
            Tier::Wide => self.show_related = !self.show_related,
            Tier::Narrow | Tier::Compact => {
                self.peek_related = !self.peek_related;
                self.peek_nav = false;
            }
        }
        self.sync(cx);
    }

    fn open_related(&mut self, related: Related, cx: &mut Context<Self>) {
        self.related = related;
        match self.tier() {
            Tier::Wide => self.show_related = true,
            Tier::Narrow | Tier::Compact => {
                self.peek_related = true;
                self.peek_nav = false;
            }
        }
        self.sync(cx);
    }

    fn close_peeks(&mut self, cx: &mut Context<Self>) {
        if self.peek_nav || self.peek_related {
            self.peek_nav = false;
            self.peek_related = false;
            self.sync(cx);
        }
    }

    /// Offline: the agent's run fails and older activity cannot load; back online, both may be
    /// asked for again. Nothing restarts by itself.
    fn toggle_offline(&mut self, cx: &mut Context<Self>) {
        self.offline = !self.offline;
        if self.offline && self.agent_run == AgentRun::Working {
            self.agent_run = AgentRun::Failed;
            self.push_activity("ra", "couldn't reach the call recordings", None, cx);
        } else if !self.offline && self.agent_run == AgentRun::Failed {
            self.agent_run = AgentRun::Ready;
        }
        if !self.offline && matches!(self.more, More::Failed(_)) {
            self.more = More::Available;
        }
        self.sync(cx);
    }

    /// A new entry at the top of the activity, from this session.
    fn push_activity(&mut self, actor: &str, summary: &str, note: Option<&str>, cx: &App) {
        self.local_edits += 1;
        let id = format!("local-{}", self.local_edits);
        let entry = entry(self.vault.read(cx), &id, actor, summary, "Just now", note);
        self.feed.insert(0, entry);
    }

    fn set_task(&mut self, line: usize, checked: bool, cx: &mut Context<Self>) {
        let note = self.current;
        let changed = self
            .vault
            .update(cx, |vault, cx| vault.set_task(note, line, checked, cx));
        if !changed {
            // Stale or repeated input: draw the state again, change nothing.
            self.body.update(cx, |_, cx| cx.notify());
            return;
        }
        let vault = self.vault.read(cx);
        let seed = vault.notes[note].seed;
        let text = vault.notes[note]
            .src
            .split('\n')
            .nth(line)
            .and_then(|line| task(line.trim_start()))
            .map(|(_, text)| inline(text, vault).text)
            .unwrap_or_default();
        let verb = if checked { "checked" } else { "cleared" };
        let summary = format!("{verb} “{text}” in {}", seed.title);
        self.push_activity(READER, &summary, Some(seed.id), cx);
        // The vault's notification brings every view up to date.
    }

    // ---------------------------------------------------------------------------- events

    fn on_body(
        &mut self,
        _: &Entity<NoteBody>,
        event: &BodyEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            BodyEvent::Open(note) => self.go(note, window, cx),
            BodyEvent::Task { line, checked } => self.set_task(line, checked, cx),
        }
    }

    fn on_header(
        &mut self,
        _: &Entity<WorkspaceHeader>,
        event: &WorkspaceHeaderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            WorkspaceHeaderEvent::Back => self.step(-1, window, cx),
            WorkspaceHeaderEvent::Forward => self.step(1, window, cx),
            WorkspaceHeaderEvent::PathSelected(key) => self.reveal_path(key, window, cx),
            WorkspaceHeaderEvent::ModeSelected(id) => {
                let mode = if &**id == "markdown" {
                    Mode::Markdown
                } else {
                    Mode::Read
                };
                self.set_mode(mode, window, cx);
            }
            WorkspaceHeaderEvent::ActionInvoked(id) => match &**id {
                "notes" => self.toggle_nav(cx),
                "related" => self.toggle_related(cx),
                _ => {}
            },
        }
    }

    /// A parent crumb shows its folder among the notes.
    fn reveal_path(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = key
            .strip_prefix("folder.")
            .and_then(|name| FOLDERS.iter().position(|folder| slug(folder) == name))
        {
            self.closed.remove(&folder);
            self.cursor = Some(TreeKey::Folder(folder));
        }
        self.open_nav();
        window.focus(&self.tree_focus, cx);
        self.sync(cx);
        self.reveal_cursor(cx);
    }

    fn on_page(
        &mut self,
        _: &Entity<DocumentPage>,
        event: &DocumentPageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            DocumentPageEvent::PersonSelected(key) => {
                let Some(member) = member(key) else {
                    return;
                };
                if member.agent {
                    if let Some(note) = self.vault.read(cx).index("agent") {
                        self.go(note, window, cx);
                    }
                    return;
                }
                // A person: the notes that mention them.
                self.search
                    .update(cx, |input, cx| input.set_value(member.name, window, cx));
                self.query = member.name.to_owned();
                self.open_nav();
                self.sync(cx);
            }
            DocumentPageEvent::PropertiesToggled(_) | DocumentPageEvent::Action(_) => {}
        }
    }

    fn on_backlinks(
        &mut self,
        _: &Entity<BacklinkList>,
        event: &BacklinkListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            BacklinkListEvent::Open(key) => {
                if let Some(note) = self.vault.read(cx).index(key) {
                    self.go(note, window, cx);
                }
            }
        }
    }

    fn on_activity(
        &mut self,
        _: &Entity<ActivityFeed>,
        event: &ActivityFeedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ActivityFeedEvent::Open(id) => {
                let note = self
                    .feed
                    .iter()
                    .find(|entry| entry.item.id == *id)
                    .and_then(|entry| entry.note);
                if let Some(note) = note {
                    self.go(note, window, cx);
                }
            }
            ActivityFeedEvent::RequestMore => {
                if self.offline {
                    self.more = More::Failed("Older activity needs a connection".into());
                } else {
                    let older = logged(self.vault.read(cx), &OLDER);
                    self.feed.extend(older);
                    self.more = More::None;
                }
                self.sync(cx);
            }
        }
    }

    fn on_agent(
        &mut self,
        _: &Entity<AgentCard>,
        event: &AgentCardEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            AgentCardEvent::OpenRequested(_) => self.open_related(Related::Activity, cx),
            AgentCardEvent::StopRequested(_) => {
                if self.agent_run == AgentRun::Working {
                    self.agent_run = AgentRun::Stopped;
                    self.push_activity(READER, "stopped Research Agent", None, cx);
                }
                self.sync(cx);
            }
        }
    }

    // -------------------------------------------------------------------------- the tree

    /// The rows to draw. A query keeps the notes whose title or readable text contains it, in
    /// open folders; otherwise closed folders hide their notes.
    fn tree_rows(&self, vault: &Vault) -> Vec<TreeRow> {
        let query = self.query.trim().to_lowercase();
        let mut rows = Vec::new();
        for (folder, name) in FOLDERS.iter().enumerate() {
            let notes: Vec<usize> = vault
                .notes
                .iter()
                .enumerate()
                .filter(|(_, note)| note.seed.folder == *name)
                .filter(|(_, note)| {
                    query.is_empty()
                        || note.seed.title.to_lowercase().contains(&query)
                        || (note.seed.access == Access::Write
                            && note.src.to_lowercase().contains(&query))
                })
                .map(|(ix, _)| ix)
                .collect();
            if !query.is_empty() && notes.is_empty() {
                continue;
            }
            let open = !query.is_empty() || !self.closed.contains(&folder);
            rows.push(TreeRow::Folder {
                folder,
                open,
                count: notes.len(),
            });
            if open {
                rows.extend(notes.into_iter().map(TreeRow::Note));
            }
        }
        rows
    }

    fn toggle_folder(&mut self, folder: usize, cx: &mut Context<Self>) {
        if !self.query.trim().is_empty() {
            return;
        }
        if !self.closed.remove(&folder) {
            self.closed.insert(folder);
        }
        cx.notify();
    }

    fn reveal_cursor(&self, cx: &App) {
        let rows = self.tree_rows(self.vault.read(cx));
        if let Some(ix) = rows.iter().position(|row| Some(row.key()) == self.cursor) {
            self.tree_scroll.scroll_to_item(ix);
        }
    }

    /// Up and Down move the cursor, Left closes a folder or goes to it, Right opens one, Enter
    /// and Space open the note or toggle the folder.
    fn tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let vault = self.vault.read(cx);
        let rows = self.tree_rows(vault);
        if rows.is_empty() {
            return;
        }
        let at = self
            .cursor
            .and_then(|cursor| rows.iter().position(|row| row.key() == cursor));
        let row = at.map(|at| rows[at]);
        let last = rows.len() - 1;
        let next = at.map_or(0, |at| (at + 1).min(last));
        let target = match event.keystroke.key.as_str() {
            "up" => at.map_or(0, |at| at.saturating_sub(1)),
            "down" => next,
            "home" => 0,
            "end" => last,
            "left" => match row {
                Some(TreeRow::Folder {
                    folder, open: true, ..
                }) => {
                    self.toggle_folder(folder, cx);
                    cx.stop_propagation();
                    return;
                }
                Some(TreeRow::Note(note)) => {
                    let folder = folder_index(vault.notes[note].seed.folder);
                    let Some(ix) = rows
                        .iter()
                        .position(|row| folder.is_some_and(|f| row.key() == TreeKey::Folder(f)))
                    else {
                        return;
                    };
                    ix
                }
                _ => return,
            },
            "right" => match row {
                Some(TreeRow::Folder {
                    folder,
                    open: false,
                    ..
                }) => {
                    self.toggle_folder(folder, cx);
                    cx.stop_propagation();
                    return;
                }
                Some(TreeRow::Folder { .. }) => next,
                _ => return,
            },
            "enter" | "space" => {
                match row {
                    Some(TreeRow::Folder { folder, .. }) => self.toggle_folder(folder, cx),
                    Some(TreeRow::Note(note)) => self.go(note, window, cx),
                    None => {}
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.cursor = Some(rows[target].key());
        self.tree_scroll.scroll_to_item(target);
        cx.stop_propagation();
        cx.notify();
    }

    // --------------------------------------------------------------------------- drawing

    fn render_nav(&self, vault: &Vault, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let rows = self.tree_rows(vault);
        let focused = self.tree_focus.is_focused(window);
        let query = self.query.trim().to_owned();
        let tree = div()
            .id("notes-tree")
            .role(Role::Tree)
            .accessibility_id("notes")
            .aria_label("Notes")
            .flex_1()
            .min_h_0()
            .px(px(8.))
            .pb(px(8.))
            .track_focus(&self.tree_focus)
            .on_key_down(cx.listener(Self::tree_key))
            .track_scroll(&self.tree_scroll)
            .overflow_y_scroll()
            .children(rows.iter().map(|row| {
                let cursor = focused && Some(row.key()) == self.cursor;
                self.tree_row(*row, cursor, vault, cx)
            }))
            .when(rows.is_empty(), |tree| {
                tree.child(
                    div()
                        .px(px(ROW_INSET))
                        .py(px(6.))
                        .text_size(px(ROW_TEXT))
                        .text_color(muted)
                        .child(format!("No notes match “{query}”")),
                )
            })
            .vertical_scrollbar(&self.tree_scroll);
        v_flex()
            .id("notes-column")
            .w(px(NAV_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(space_row(cx))
            .child(
                div().px(px(10.)).pb(px(8.)).child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).size(px(14.)).text_color(muted))
                        .accessibility_id("notes.search")
                        .aria_label("Search notes"),
                ),
            )
            .child(
                div()
                    .px(px(16.))
                    .py(px(4.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child("Notes"),
            )
            .child(tree)
            .child(div().flex_shrink_0().p(px(8.)).child(self.agent.clone()))
            .into_any_element()
    }

    fn tree_row(
        &self,
        row: TreeRow,
        cursor: bool,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, radius, hover) = (
            theme.muted_foreground,
            theme.radius,
            theme.sidebar_accent.opacity(0.5),
        );
        let ring = cursor.then(|| {
            div()
                .absolute()
                .inset_0()
                .border_1()
                .border_color(theme.ring)
                .rounded(radius)
        });
        let base = h_flex()
            .relative()
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .pr(px(ROW_INSET))
            .rounded(radius)
            .text_size(px(ROW_TEXT))
            .cursor_pointer();
        // Accessibility actions reach the row itself, not the point under its centre: a row
        // scrolled out of the tree's view still opens or toggles.
        let workspace = cx.entity().downgrade();
        match row {
            TreeRow::Folder {
                folder,
                open,
                count,
            } => {
                let name = FOLDERS[folder];
                base.id(("notes-folder", folder))
                    .role(Role::TreeItem)
                    .accessibility_id(SharedString::from(format!("notes.folder.{}", slug(name))))
                    .aria_label(name)
                    .aria_level(1)
                    .aria_expanded(open)
                    .pl(px(ROW_INSET))
                    .gap(px(6.))
                    .hover(move |row| row.bg(hover))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(px(CHEVRON))
                        .text_color(muted),
                    )
                    .child(
                        Icon::new(IconName::Folder)
                            .size(px(ROW_ICON))
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .text_color(muted)
                            .child(count.to_string()),
                    )
                    .children(ring)
                    .on_a11y_action(
                        if open {
                            Action::Collapse
                        } else {
                            Action::Expand
                        },
                        {
                            let workspace = workspace.clone();
                            move |_, _, cx| {
                                workspace
                                    .update(cx, |this, cx| this.toggle_folder(folder, cx))
                                    .ok();
                            }
                        },
                    )
                    .on_a11y_action(Action::Click, move |_, _, cx| {
                        workspace
                            .update(cx, |this, cx| {
                                this.cursor = Some(TreeKey::Folder(folder));
                                this.toggle_folder(folder, cx);
                            })
                            .ok();
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        window.focus(&this.tree_focus, cx);
                        this.cursor = Some(TreeKey::Folder(folder));
                        this.toggle_folder(folder, cx);
                    }))
                    .into_any_element()
            }
            TreeRow::Note(note) => {
                let seed = vault.notes[note].seed;
                let selected = note == self.current;
                let denied = seed.access == Access::Denied;
                let icon = if denied {
                    IconName::Lock
                } else if seed.id == "agent" {
                    IconName::Sparkles
                } else {
                    IconName::FileText
                };
                let (text, icon_color) = if selected {
                    (
                        theme.sidebar_accent_foreground,
                        theme.sidebar_accent_foreground,
                    )
                } else {
                    (theme.sidebar_foreground, muted)
                };
                let fill = theme.sidebar_accent;
                let title = SharedString::from(seed.title);
                let tip = title.clone();
                base.id(("notes-note", note))
                    .role(Role::TreeItem)
                    .accessibility_id(SharedString::from(format!("notes.note.{}", seed.id)))
                    .aria_label(title.clone())
                    .aria_level(2)
                    .aria_selected(selected)
                    .when(denied, |row| row.aria_description("No access"))
                    .pl(px(ROW_INSET + ROW_INDENT))
                    .gap(px(8.))
                    .text_color(text)
                    .map(|row| {
                        if selected {
                            row.bg(fill).font_weight(FontWeight::MEDIUM)
                        } else {
                            row.hover(move |row| row.bg(hover))
                        }
                    })
                    .child(Icon::new(icon).size(px(ROW_ICON)).text_color(icon_color))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .children(ring)
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_a11y_action(Action::Click, move |_, window, cx| {
                        workspace
                            .update(cx, |this, cx| {
                                this.cursor = Some(TreeKey::Note(note));
                                this.go(note, window, cx);
                            })
                            .ok();
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        window.focus(&this.tree_focus, cx);
                        this.cursor = Some(TreeKey::Note(note));
                        this.go(note, window, cx);
                    }))
                    .into_any_element()
            }
        }
    }

    fn render_center(&self, vault: &Vault, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let content = match self.mode {
            Mode::Read => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.page.clone())
                .into_any_element(),
            Mode::Markdown => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .px(px(24.))
                .py(px(16.))
                .font_family(theme.mono_font_family.clone())
                .text_size(theme.mono_font_size)
                .child(
                    Textarea::new(&self.editor)
                        .appearance(false)
                        .h(relative(1.))
                        .accessibility_id("workspace.markdown")
                        .aria_label("Markdown source"),
                )
                .into_any_element(),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.background)
            .child(div().w_full().flex_shrink_0().child(self.header.clone()))
            .child(content)
            .child(self.status_bar(vault, cx))
            .into_any_element()
    }

    /// The connection, which also switches it, and the note's length and mode.
    fn status_bar(&self, vault: &Vault, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (dot, state) = if self.offline {
            (theme.warning, "Offline · edits stay on this device")
        } else {
            (theme.success, "Synced")
        };
        let length = if vault.readable(self.current) {
            length_text(&vault.notes[self.current].src)
        } else {
            "No access".to_owned()
        };
        let mode = match self.mode {
            Mode::Read => "Reading",
            Mode::Markdown => "Editing Markdown",
        };
        h_flex()
            .h(px(STATUS_HEIGHT))
            .flex_shrink_0()
            .px(px(8.))
            .gap(px(8.))
            .border_t_1()
            .border_color(theme.border)
            .text_size(px(11.5))
            .text_color(theme.muted_foreground)
            .child(
                Button::new("workspace-sync")
                    .ghost()
                    .xsmall()
                    .accessibility_id("workspace.sync")
                    .accessibility_label("Offline mode")
                    .toggled(self.offline)
                    .tooltip(if self.offline {
                        "Reconnect"
                    } else {
                        "Work offline"
                    })
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(div().size(px(6.)).rounded_full().bg(dot))
                            .child(state),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_offline(cx))),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("workspace-length")
                    .role(Role::Status)
                    .accessibility_id("workspace.length")
                    .aria_label(SharedString::from(format!("{length} · {mode}")))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(format!("{length} · {mode}")),
            )
            .into_any_element()
    }

    fn render_related(&self, vault: &Vault, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let depths = [1usize, 2].map(|depth| {
            let on = self.depth == depth;
            Button::new(("graph-depth", depth))
                .ghost()
                .xsmall()
                .label(if depth == 1 { "1 hop" } else { "2 hops" })
                .selected(on)
                .toggled(on)
                .accessibility_id(SharedString::from(format!("graph.depth.{depth}")))
                .tooltip(if depth == 1 {
                    "Direct links"
                } else {
                    "Links of links"
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_depth(depth, cx)))
        });
        let title = |text: &'static str| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
        };
        let header = h_flex()
            .h(px(HEADER_HEIGHT))
            .flex_shrink_0()
            .px(px(12.))
            .gap(px(8.));
        let column = v_flex()
            .id("related-column")
            .w(px(RELATED_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(theme.group_box)
            .border_l_1()
            .border_color(theme.border);
        match self.related {
            Related::Backlinks => column
                .child(
                    header
                        .child(
                            Icon::new(IconName::Waypoints)
                                .size(px(16.))
                                .text_color(theme.link),
                        )
                        .child(title("Local graph"))
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .p(px(2.))
                                .gap(px(2.))
                                .rounded(theme.radius)
                                .bg(theme.muted)
                                .children(depths),
                        ),
                )
                .child(self.render_graph(vault, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(self.backlinks.clone()),
                )
                .into_any_element(),
            // The agent's activity takes the whole column, so its entries and Show more stay
            // in view even when the column is brought back over a short page.
            Related::Activity => column
                .child(
                    header
                        .pl(px(6.))
                        .child(
                            Button::new("related-backlinks")
                                .ghost()
                                .xsmall()
                                .icon(IconName::ChevronLeft)
                                .accessibility_id("related.backlinks")
                                .accessibility_label("Local graph and backlinks")
                                .tooltip("Local graph and backlinks")
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.related = Related::Backlinks;
                                    this.sync(cx);
                                })),
                        )
                        .child(title("Activity")),
                )
                .child(
                    div()
                        .id("activity-column")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .border_t_1()
                        .border_color(theme.border)
                        .overflow_y_scroll()
                        .px(px(12.))
                        .py(px(8.))
                        .child(self.activity.clone()),
                )
                .into_any_element(),
        }
    }

    /// The local graph: a dot field, a soft light behind the centre, curved links, the notes
    /// as buttons and their labels, and the counts in the corner.
    fn render_graph(&self, vault: &Vault, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (link, muted, foreground) = (theme.link, theme.muted_foreground, theme.foreground);
        let placed = graph_layout(vault, self.current, self.depth);
        let edges = graph_edges(vault, &placed);
        let widths: Vec<f32> = placed
            .iter()
            .map(|node| label_width(vault.notes[node.note].seed.title, node.ring))
            .collect();
        let labels = place_labels(&placed, &widths);
        let summary = graph_summary(placed.len(), edges.len());
        let lines: Vec<_> = edges
            .iter()
            .map(|&(a, b)| {
                (
                    (placed[a].x, placed[a].y),
                    (placed[b].x, placed[b].y),
                    placed[a].ring == 0 || placed[b].ring == 0,
                )
            })
            .collect();
        let center = (placed[0].x, placed[0].y);
        let (primary, secondary, field) =
            (link.opacity(0.5), muted.opacity(0.28), muted.opacity(0.2));
        let paint = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, _, window, _| {
                let origin = bounds.origin;
                let at = |x: f32, y: f32| origin + point(px(x), px(y));
                let mut y = FIELD_STEP / 2.;
                while y < GRAPH_HEIGHT {
                    let mut x = FIELD_STEP / 2.;
                    while x < GRAPH_WIDTH {
                        let dot = Bounds::new(at(x - 0.75, y - 0.75), size(px(1.5), px(1.5)));
                        window.paint_quad(fill(dot, field));
                        x += FIELD_STEP;
                    }
                    y += FIELD_STEP;
                }
                for (radius, alpha) in [(84., 0.04), (56., 0.05), (30., 0.06)] {
                    let light = Bounds::new(
                        at(center.0 - radius, center.1 - radius),
                        size(px(2. * radius), px(2. * radius)),
                    );
                    window.paint_quad(fill(light, link.opacity(alpha)).corner_radii(px(radius)));
                }
                for &((ax, ay), (bx, by), main) in &lines {
                    let (mx, my) = ((ax + bx) / 2., (ay + by) / 2.);
                    let control = at(mx - (by - ay) * 0.08, my + (bx - ax) * 0.08);
                    let mut path = PathBuilder::stroke(px(if main { 1.25 } else { 1. }));
                    path.move_to(at(ax, ay));
                    path.curve_to(at(bx, by), control);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, if main { primary } else { secondary });
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let title = vault.notes[self.current].seed.title;
        let mut graph = div()
            .id("graph")
            .relative()
            .w(px(GRAPH_WIDTH))
            .h(px(GRAPH_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .role(Role::Group)
            .aria_label(SharedString::from(format!("Local graph of {title}")))
            .child(paint);
        for (node, (&(dx, dy), &width)) in placed.iter().zip(labels.iter().zip(&widths)) {
            let seed = vault.notes[node.note].seed;
            let note = node.note;
            let r = node_radius(node.ring);
            let (dot, ink, type_size, weight) = match node.ring {
                0 => (link, foreground, CENTER_LABEL, FontWeight::SEMIBOLD),
                1 => (link, foreground.opacity(0.85), LABEL, FontWeight::NORMAL),
                _ => (link.opacity(0.5), muted, LABEL, FontWeight::NORMAL),
            };
            if node.ring == 0 {
                graph = graph.child(
                    div()
                        .absolute()
                        .left(px(node.x - 13.))
                        .top(px(node.y - 13.))
                        .size(px(26.))
                        .rounded_full()
                        .bg(link.opacity(0.16)),
                );
            }
            let label = width;
            let workspace = cx.entity().downgrade();
            graph = graph
                .child(
                    div()
                        .absolute()
                        .left(px(node.x - r))
                        .top(px(node.y - r))
                        .size(px(2. * r))
                        .rounded_full()
                        .bg(dot),
                )
                .child(
                    div()
                        .id(("graph-label", note))
                        .absolute()
                        .left(px(node.x + dx - label / 2.))
                        .top(px(node.y + dy - 10.))
                        .w(px(label))
                        .h(px(13.))
                        .text_center()
                        .truncate()
                        .text_size(px(type_size))
                        .line_height(px(13.))
                        .font_weight(weight)
                        .text_color(ink)
                        .cursor_pointer()
                        .child(seed.title)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.go(note, window, cx)
                        })),
                )
                .child(
                    div()
                        .id(("graph-node", note))
                        .absolute()
                        .left(px(node.x - 11.))
                        .top(px(node.y - 11.))
                        .size(px(22.))
                        .rounded_full()
                        .role(Role::Button)
                        .accessibility_id(SharedString::from(format!("graph.node.{}", seed.id)))
                        .aria_label(seed.title)
                        .cursor_pointer()
                        .hover(move |node| node.bg(link.opacity(0.12)))
                        .on_a11y_action(Action::Click, move |_, window, cx| {
                            workspace
                                .update(cx, |this, cx| this.go(note, window, cx))
                                .ok();
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.go(note, window, cx)
                        })),
                );
        }
        graph
            .child(
                div()
                    .id("graph-summary")
                    .absolute()
                    .left(px(12.))
                    .bottom(px(4.))
                    .role(Role::Status)
                    .accessibility_id("graph.summary")
                    .aria_label(SharedString::from(summary.clone()))
                    .text_size(px(11.))
                    .text_color(muted)
                    .child(summary),
            )
            .into_any_element()
    }
}

fn folder_index(name: &str) -> Option<usize> {
    FOLDERS.iter().position(|folder| *folder == name)
}

/// The Space at the top of the notes: its mark, name and who is in it.
fn space_row(cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .h(px(HEADER_HEIGHT))
        .flex_shrink_0()
        .px(px(12.))
        .gap(px(10.))
        .child(
            h_flex()
                .size(px(28.))
                .flex_shrink_0()
                .justify_center()
                .rounded(theme.radius_lg)
                .bg(theme.primary)
                .child(
                    Icon::new(IconName::Gem)
                        .size(px(ROW_ICON))
                        .text_color(theme.primary_foreground),
                ),
        )
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SPACE),
                )
                .child(
                    h_flex()
                        .gap(px(4.))
                        .text_size(px(11.5))
                        .text_color(theme.muted_foreground)
                        .child(Icon::new(IconName::Lock).size(px(11.)))
                        .child(SPACE_DETAIL),
                ),
        )
}

impl Render for DocumentWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tier = self.tier();
        let workspace = cx.entity().downgrade();
        let vault = self.vault.read(cx);
        let center = self.render_center(vault, cx);
        let nav = self
            .nav_visible()
            .then(|| self.render_nav(vault, window, cx));
        let related = self
            .related_visible()
            .then(|| self.render_related(vault, cx));
        // Docked columns sit beside the page. A tucked-away one comes back as a drawer over
        // the page, between the header and the status line, so the header's toggles, the
        // connection and the page beside it stay reachable; Escape or its toggle puts it away.
        let (docked_nav, floating_nav) = if tier == Tier::Compact {
            (None, nav)
        } else {
            (nav, None)
        };
        let (docked_related, floating_related) = if tier == Tier::Wide {
            (related, None)
        } else {
            (None, related)
        };
        let theme = cx.theme();
        let drawer = || {
            div()
                .absolute()
                .top(px(HEADER_HEIGHT))
                .bottom(px(STATUS_HEIGHT))
                .occlude()
                .shadow_lg()
        };
        let frame = h_flex()
            .id("document-workspace")
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(theme.radius_lg)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && (this.peek_nav || this.peek_related) {
                    this.close_peeks(cx);
                    cx.stop_propagation();
                }
            }))
            .children(docked_nav)
            .child(center)
            .children(docked_related)
            .children(floating_nav.map(|nav| drawer().left_0().child(nav)))
            .children(floating_related.map(|related| drawer().right_0().child(related)))
            .on_prepaint(move |bounds, _, cx| {
                let width = f32::from(bounds.size.width);
                workspace
                    .update(cx, |this, cx| this.set_width(width, cx))
                    .ok();
            });
        stage(cx).child(frame)
    }
}

pub(crate) fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let width = f32::from(window.viewport_size().width) - STAGE_PADDING;
    cx.new(|cx| DocumentWorkspace::new(width, window, cx))
        .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "document-workspace",
        title: "Document workspace",
        subject: Subject::Template("document-page"),
        size: WIDE_SIZE,
        source: include_str!("document_workspace.rs"),
        build,
    }
}
