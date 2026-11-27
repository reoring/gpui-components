//! The colours and characters `TerminalView` draws: the sixteen ANSI colours as text and as
//! fills (theme tokens, chosen per mode to read on the theme's background), the xterm 6×6×6
//! cube and its grey ramp, the text attributes and true colour, wide characters in two cells,
//! and box-drawing and block characters, which the view draws as rectangles so that lines
//! join across cells and rows. The bytes are generated here and fed to an `Emulator`.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_terminal::{Emulator, TerminalEvent, TerminalView};

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

/// The sample, line by line.
fn sample() -> String {
    let mut out = String::from("\x1b[?25l");
    let mut line = |text: String| {
        out.push_str(&text);
        out.push_str("\r\n");
    };
    let label = |text: &str| format!("\x1b[2m{text:<8}\x1b[0m");
    for (title, first) in [("normal", 30), ("bright", 90)] {
        let names: String = (0..8)
            .map(|ix| format!("\x1b[{}m{:<8}\x1b[0m", first + ix, NAMES[ix]))
            .collect();
        line(label(title) + &names);
    }
    for (title, first) in [("fill", 40), ("", 100)] {
        let fills: String = (0..8)
            .map(|ix| format!("\x1b[{}m{:7}\x1b[0m ", first + ix, ""))
            .collect();
        line(label(title) + &fills);
    }
    line(String::new());
    for red in 0..6 {
        let title = if red == 0 { "cube" } else { "" };
        let cells: String = (0..36)
            .map(|ix| format!("\x1b[48;5;{}m  ", 16 + 36 * red + ix))
            .collect();
        line(label(title) + &cells + "\x1b[0m");
    }
    let greys: String = (232..=255)
        .map(|ix| format!("\x1b[48;5;{ix}m   "))
        .collect();
    line(label("grey") + &greys + "\x1b[0m");
    line(String::new());
    line(
        label("style")
            + "\x1b[1mbold\x1b[0m  \x1b[2mfaint\x1b[0m  \x1b[3mitalic\x1b[0m  \
               \x1b[4munderline\x1b[0m  \x1b[7minverse\x1b[0m  \
               \x1b[38;2;232;106;51mtrue colour\x1b[0m  \x1b[1;4;31mbold red\x1b[0m",
    );
    line(label("wide") + "日本語のテキスト|한국어|中文|ｗｉｄｅ|e\u{301}");
    line(String::new());
    for row in [
        "┌──┬──┐  ╔══╦══╗  ┏━━┳━━┓  ╭────╮  ▁▂▃▄▅▆▇█",
        "├──┼──┤  ╠══╬══╣  ┣━━╋━━┫  │ ▌▐ │  ░░▒▒▓▓██",
        "└──┴──┘  ╚══╩══╝  ┗━━┻━━┛  ╰────╯  ▖▗▘▝▚▞▙▟",
    ] {
        let title = if row.starts_with('┌') { "boxes" } else { "" };
        line(label(title) + row);
    }
    out
}

fn emulator(columns: u16, rows: u16) -> Emulator {
    let mut emulator = Emulator::new(columns, rows, 0);
    emulator.feed(sample().as_bytes());
    emulator
}

struct TerminalColors {
    terminal: Entity<TerminalView>,
    emulator: Emulator,
    _events: Subscription,
}

impl TerminalColors {
    fn new(cx: &mut Context<Self>) -> Self {
        let terminal = cx.new(TerminalView::new);
        let _events = cx.subscribe(&terminal, |this, _, event: &TerminalEvent, cx| {
            if let TerminalEvent::Resized { columns, rows } = event {
                this.emulator = emulator(*columns, *rows);
                this.show(cx);
            }
        });
        let colors = Self {
            terminal,
            emulator: emulator(80, 24),
            _events,
        };
        colors.show(cx);
        colors
    }

    fn show(&self, cx: &mut Context<Self>) {
        let screen = self.emulator.screen();
        self.terminal
            .update(cx, |terminal, cx| terminal.set_screen(screen, cx));
    }
}

impl Render for TerminalColors {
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
    cx.new(TerminalColors::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "terminal-colors",
        title: "Terminal colours and characters",
        subject: Subject::Component("TerminalView"),
        size: (760, 460),
        source: include_str!("terminal_colors.rs"),
        build,
    }
}
