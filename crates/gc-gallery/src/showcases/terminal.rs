//! The `gc-terminal` `TerminalView` showing a shell session: a prompt, `kubectl get pods` and
//! its table, a coloured `git log`, and the prompt again with the cursor after it. The bytes
//! are a fixture fed to an `Emulator` when the showcase is built, and fed again whenever the
//! view reports a new size, as a shell redraws for one; an application feeds its emulator on a
//! background executor and hands the view each finished screen. The wheel scrolls through the
//! scrollback; the cursor is an outline until the terminal is clicked.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_terminal::{Emulator, TerminalEvent, TerminalView};

const PROMPT: &str = "\x1b[1;32mreo@build\x1b[0m:\x1b[1;34m~/shop\x1b[0m$ ";

/// What the shell wrote: two commands and their output, then the prompt.
fn session() -> String {
    [
        PROMPT,
        "kubectl get pods -n shop\r\n",
        "NAME                        READY   STATUS             RESTARTS      AGE\r\n",
        "cart-7d9f8b6c4d-x2kqp       1/1     Running            0             3d4h\r\n",
        "catalog-5c6b7d8f9-mtz7l     1/1     Running            0             3d4h\r\n",
        "checkout-6f7c8d9b5-q9wrd    0/1     CrashLoopBackOff   12 (48s ago)  41m\r\n",
        "web-000016                  1/1     Running            1             2h\r\n",
        PROMPT,
        "git log --oneline --decorate -4\r\n",
        "\x1b[33m732ca32 (\x1b[1;36mHEAD -> \x1b[1;32mmain\x1b[0;33m, \x1b[1;31morigin/main\x1b[0;33m)\x1b[0m \
         gc-terminal: the crate and vt100\r\n",
        "\x1b[33m2c7b375\x1b[0m DESIGN §15: a calmer live-table\r\n",
        "\x1b[33m17d3d03\x1b[0m Merge branch 'x/list': a calmer live-table\r\n",
        "\x1b[33m9f04e1a\x1b[0m live-table: spare width goes to the primary column\r\n",
        PROMPT,
    ]
    .concat()
}

fn emulator(columns: u16, rows: u16) -> Emulator {
    let mut emulator = Emulator::new(columns, rows, 1_000);
    emulator.feed(session().as_bytes());
    emulator
}

struct TerminalDemo {
    terminal: Entity<TerminalView>,
    emulator: Emulator,
    _events: Subscription,
}

impl TerminalDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let terminal = cx.new(TerminalView::new);
        let _events = cx.subscribe(&terminal, |this, _, event: &TerminalEvent, cx| {
            match event {
                TerminalEvent::Resized { columns, rows } => {
                    this.emulator = emulator(*columns, *rows);
                }
                TerminalEvent::ScrollRequested(lines) => this.emulator.scroll(*lines),
                TerminalEvent::Input(_) | TerminalEvent::Copied => return,
            }
            this.show(cx);
        });
        let demo = Self {
            terminal,
            emulator: emulator(80, 24),
            _events,
        };
        demo.show(cx);
        demo
    }

    fn show(&self, cx: &mut Context<Self>) {
        let screen = self.emulator.screen();
        self.terminal
            .update(cx, |terminal, cx| terminal.set_screen(screen, cx));
    }
}

impl Render for TerminalDemo {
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
    cx.new(TerminalDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "terminal",
        title: "Terminal",
        subject: Subject::Component("TerminalView"),
        size: (760, 440),
        source: include_str!("terminal.rs"),
        build,
    }
}
