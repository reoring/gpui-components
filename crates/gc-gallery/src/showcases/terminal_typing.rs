//! `TerminalView` taking the keyboard: what is typed goes, as the bytes a terminal sends, to a
//! tiny far end in this file, which echoes it, answers each line and turns on bracketed paste.
//! Try keys (Backspace, Control+C, Control+L, arrows), paste (Control+Shift+V, Command+V on
//! macOS), a drag or a double click to select and Control+Shift+C (Command+C) to copy, the
//! wheel, and resizing the window. The line under the terminal says the last event.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_terminal::{Emulator, TerminalEvent, TerminalView};

const PROMPT: &str = "\x1b[1;32mdemo\x1b[0m$ ";

/// The far end: a line discipline and a shell that answers each line with what it read.
#[derive(Default)]
struct FarEnd {
    line: String,
}

impl FarEnd {
    /// What it writes when the terminal opens.
    fn greeting() -> String {
        format!(
            "\x1b[?2004hThis far end echoes what you type and answers each line.\r\n\
             \x1b[2mEnter answers, Backspace erases, Ctrl+C cancels, Ctrl+L clears.\x1b[0m\r\n{PROMPT}"
        )
    }

    /// What it writes back for `input`. Escape sequences (arrows, function keys) and the
    /// brackets of a paste are read and dropped; a pasted line break answers the line.
    fn receive(&mut self, input: &[u8]) -> String {
        let text = String::from_utf8_lossy(input);
        let mut chars = text.chars().peekable();
        let mut out = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\x1b' => skip_escape(&mut chars),
                '\r' => {
                    out.push_str("\r\n");
                    let line = std::mem::take(&mut self.line);
                    if !line.trim().is_empty() {
                        out.push_str(&format!("\x1b[36mread:\x1b[0m {line}\r\n"));
                    }
                    out.push_str(PROMPT);
                }
                '\x7f' | '\x08' => {
                    if self.line.pop().is_some() {
                        out.push_str("\x08 \x08");
                    }
                }
                '\x03' => {
                    self.line.clear();
                    out.push_str("^C\r\n");
                    out.push_str(PROMPT);
                }
                '\x0c' => {
                    out.push_str("\x1b[H\x1b[2J");
                    out.push_str(PROMPT);
                    out.push_str(&self.line);
                }
                c if c.is_control() => {}
                c => {
                    self.line.push(c);
                    out.push(c);
                }
            }
        }
        out
    }
}

/// Drops the rest of an escape sequence: `CSI … final`, `SS3 x`, or `ESC x`.
fn skip_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.next() {
        Some('[') => {
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
        Some('O') => {
            chars.next();
        }
        _ => {}
    }
}

/// The line under the terminal for an event.
fn describe(event: &TerminalEvent) -> String {
    match event {
        TerminalEvent::Input(bytes) => {
            let hex: Vec<String> = bytes.iter().take(12).map(|b| format!("{b:02x}")).collect();
            let more = if bytes.len() > 12 { " …" } else { "" };
            let count = bytes.len();
            let unit = if count == 1 { "byte" } else { "bytes" };
            format!("Input: {count} {unit}: {}{more}", hex.join(" "))
        }
        TerminalEvent::Resized { columns, rows } => format!("Resized to {columns} × {rows} cells"),
        TerminalEvent::ScrollRequested(lines) if *lines > 0 => {
            format!("Scroll requested: {lines} lines back")
        }
        TerminalEvent::ScrollRequested(lines) => {
            format!("Scroll requested: {} lines forward", lines.unsigned_abs())
        }
        TerminalEvent::Copied => "Copied the selection".into(),
    }
}

struct TerminalTyping {
    terminal: Entity<TerminalView>,
    emulator: Emulator,
    far_end: FarEnd,
    last: SharedString,
    _events: Subscription,
}

impl TerminalTyping {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let terminal = cx.new(TerminalView::new);
        let _events = cx.subscribe(&terminal, |this, _, event: &TerminalEvent, cx| {
            match event {
                TerminalEvent::Input(bytes) => {
                    let answer = this.far_end.receive(bytes);
                    this.emulator.feed(answer.as_bytes());
                }
                TerminalEvent::Resized { columns, rows } => this.emulator.resize(*columns, *rows),
                TerminalEvent::ScrollRequested(lines) => this.emulator.scroll(*lines),
                TerminalEvent::Copied => {}
            }
            this.last = describe(event).into();
            this.show(cx);
            cx.notify();
        });
        let focus = terminal.downgrade();
        window.defer(cx, move |window, cx| {
            focus
                .update(cx, |terminal, cx| terminal.focus(window, cx))
                .ok();
        });
        let mut emulator = Emulator::new(80, 24, 1_000);
        emulator.feed(FarEnd::greeting().as_bytes());
        let typing = Self {
            terminal,
            emulator,
            far_end: FarEnd::default(),
            last: "Nothing typed yet.".into(),
            _events,
        };
        typing.show(cx);
        typing
    }

    fn show(&self, cx: &mut Context<Self>) {
        let screen = self.emulator.screen();
        self.terminal
            .update(cx, |terminal, cx| terminal.set_screen(screen, cx));
    }
}

impl Render for TerminalTyping {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .rounded(theme.radius)
                        .overflow_hidden()
                        .child(self.terminal.clone()),
                )
                .child(
                    div()
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(self.last.clone()),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| TerminalTyping::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "terminal-typing",
        title: "Terminal taking the keyboard",
        subject: Subject::Component("TerminalView"),
        size: (760, 440),
        source: include_str!("terminal_typing.rs"),
        build,
    }
}

#[cfg(test)]
mod tests {
    use super::{FarEnd, PROMPT};

    #[test]
    fn the_far_end_echoes_and_answers_a_line() {
        let mut far_end = FarEnd::default();
        assert_eq!(far_end.receive(b"ls"), "ls");
        assert_eq!(far_end.receive(b"\x7f"), "\x08 \x08");
        let answer = far_end.receive(b"\r");
        assert_eq!(answer, format!("\r\n\x1b[36mread:\x1b[0m l\r\n{PROMPT}"));
    }

    #[test]
    fn the_far_end_drops_escape_sequences_and_paste_brackets() {
        let mut far_end = FarEnd::default();
        assert_eq!(far_end.receive(b"\x1b[A\x1bOP\x1b[1;5C"), "");
        assert_eq!(far_end.receive(b"\x1b[200~hi\x1b[201~"), "hi");
    }
}
