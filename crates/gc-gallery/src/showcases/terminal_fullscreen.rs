//! A full-screen program in `TerminalView`: on the alternate screen, with the cursor hidden,
//! a `kubetop`-like monitor draws a title bar, a box-drawn table of pods with a selected row,
//! CPU bars of line characters, and a status line of key hints on the last row. The program
//! here is [`frame`], which draws for the size the view reports, as a full-screen program
//! redraws when its terminal is resized. Its fills are reverse video of a colour (`ESC [7;34m`):
//! the fill is the colour and the text the theme's background, which reads in a light and a
//! dark theme alike. On the alternate screen the wheel sends Up and Down.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_terminal::{Emulator, TerminalEvent, TerminalView};

/// Name, ready, status, restarts, CPU (eighths of a core).
const PODS: [(&str, &str, &str, u8, u8); 7] = [
    ("cart-7d9f8b6c4d-x2kqp", "1/1", "Running", 0, 3),
    ("catalog-5c6b7d8f9-mtz7l", "1/1", "Running", 0, 5),
    ("checkout-6f7c8d9b5-q9wrd", "0/1", "CrashLoopBackOff", 12, 0),
    ("payments-84c9d7f6b-2lkzj", "1/1", "Running", 2, 7),
    ("search-6b8d9c7f5-hh2vn", "1/1", "Running", 0, 2),
    ("web-000016", "1/1", "Running", 1, 4),
    ("worker-0", "0/1", "Pending", 0, 0),
];

/// The fixed columns after the name: ready, status, restarts, CPU.
const WIDTHS: [usize; 4] = [7, 18, 10, 10];

/// The row the person moved to.
const SELECTED: usize = 2;

/// One table row: cells padded to their widths between `│`.
fn row(name: &str, cells: [String; 4], name_width: usize) -> String {
    let mut out = format!("│ {name:<name_width$} ");
    for (cell, width) in cells.iter().zip(WIDTHS) {
        out.push_str(&format!("│ {cell:<width$} ", width = width - 2));
    }
    out.push('│');
    out
}

/// A rule of the table: `left`, `middle` and `right` joints over `─`.
fn rule(left: char, middle: char, right: char, name_width: usize) -> String {
    let mut out = String::from(left);
    out.push_str(&"─".repeat(name_width + 2));
    for width in WIDTHS {
        out.push(middle);
        out.push_str(&"─".repeat(width));
    }
    out.push(right);
    out
}

/// A CPU bar of `eighths` of a core, eight cells wide.
fn bar(eighths: u8) -> String {
    let used = usize::from(eighths);
    format!("{}{}", "━".repeat(used), "─".repeat(8 - used))
}

/// What the program writes to draw itself `columns` × `rows`.
fn frame(columns: u16, rows: u16) -> String {
    let columns = usize::from(columns);
    let fixed: usize = WIDTHS.iter().sum::<usize>() + WIDTHS.len() + 4;
    let name_width = columns.saturating_sub(fixed).clamp(8, 32);
    let mut out = String::from("\x1b]0;kubetop\x07\x1b[?1049h\x1b[?25l\x1b[H\x1b[2J");
    let title = format!(" kubetop · shop · {} pods · every 2 s", PODS.len());
    out.push_str(&format!("\x1b[1;7m{title:<columns$}\x1b[0m\r\n\r\n"));
    out.push_str(&rule('┌', '┬', '┐', name_width));
    out.push_str("\r\n");
    let header = ["READY", "STATUS", "RESTARTS", "CPU"].map(String::from);
    out.push_str(&format!(
        "\x1b[1m{}\x1b[0m\r\n",
        row("NAME", header, name_width)
    ));
    out.push_str(&rule('├', '┼', '┤', name_width));
    out.push_str("\r\n");
    for (ix, (name, ready, status, restarts, cpu)) in PODS.iter().enumerate() {
        let cells = [
            ready.to_string(),
            status.to_string(),
            restarts.to_string(),
            bar(*cpu),
        ];
        let line = row(name, cells, name_width);
        if ix == SELECTED {
            out.push_str(&format!("\x1b[7;34m{line}\x1b[0m\r\n"));
            continue;
        }
        let tone = match *status {
            "Running" => "\x1b[32m",
            "Pending" => "\x1b[33m",
            _ => "\x1b[1;31m",
        };
        let line = line.replacen(status, &format!("{tone}{status}\x1b[39;22m"), 1);
        let line = line
            .replace('━', "\x1b[36m━\x1b[39m")
            .replace('─', "\x1b[2m─\x1b[22m");
        out.push_str(&format!("{line}\r\n"));
    }
    out.push_str(&rule('└', '┴', '┘', name_width));
    let hints = [
        ("F1", "Help"),
        ("F3", "Find"),
        ("F5", "Logs"),
        ("F6", "Sort"),
        ("F10", "Quit"),
    ];
    let mut status = String::new();
    let mut width = 0;
    for (key, action) in hints {
        status.push_str(&format!("\x1b[0;1m{key}\x1b[0;7;36m{action:<6}"));
        width += key.len() + 6;
    }
    let rest = columns.saturating_sub(width);
    out.push_str(&format!("\x1b[{rows};1H{status}{:rest$}\x1b[0m", ""));
    out
}

fn emulator(columns: u16, rows: u16) -> Emulator {
    let mut emulator = Emulator::new(columns, rows, 0);
    emulator.feed(frame(columns, rows).as_bytes());
    emulator
}

struct TerminalFullscreen {
    terminal: Entity<TerminalView>,
    emulator: Emulator,
    _events: Subscription,
}

impl TerminalFullscreen {
    fn new(cx: &mut Context<Self>) -> Self {
        let terminal = cx.new(TerminalView::new);
        let _events = cx.subscribe(&terminal, |this, _, event: &TerminalEvent, cx| {
            if let TerminalEvent::Resized { columns, rows } = event {
                this.emulator = emulator(*columns, *rows);
                this.show(cx);
            }
        });
        let fullscreen = Self {
            terminal,
            emulator: emulator(80, 24),
            _events,
        };
        fullscreen.show(cx);
        fullscreen
    }

    fn show(&self, cx: &mut Context<Self>) {
        let screen = self.emulator.screen();
        self.terminal
            .update(cx, |terminal, cx| terminal.set_screen(screen, cx));
    }
}

impl Render for TerminalFullscreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius)
                .overflow_hidden()
                .child(self.terminal.clone()),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(TerminalFullscreen::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "terminal-fullscreen",
        title: "Terminal running a full-screen program",
        subject: Subject::Component("TerminalView"),
        size: (760, 400),
        source: include_str!("terminal_fullscreen.rs"),
        build,
    }
}
