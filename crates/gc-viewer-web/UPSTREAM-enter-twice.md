# Enter is delivered twice after a propagating Kit input action

For the maintainers of **GPUI Kit 0.8.0** and **gpui-pre-web 0.3.9**.
Measured on 2026-11-25 in the GPUI Components wasm viewer, headless WebKit on Linux.
No registry dependency was modified, patched, vendored, or forked.

## Reproduction and result

1. Open the viewer, Templates → Tools → Find bar → Default.
2. Click the input containing `render`. The initial counter is `3/6`.
3. Press Enter once: the counter becomes **`5/6`**, not `4/6`.
4. Press Shift+Enter once: the counter stays **`5/6`**, not `4/6`.

Shift+Enter is not lost: its first delivery goes backward, then a synthetic,
unmodified Enter goes forward again. The same duplication occurs on repeat:
one initial Enter keydown plus one `repeat=true` keydown advances four matches.

The host now finishes propagating Enter keydowns inside GPUI dispatch; see
[Host correction](#host-correction). The underlying upstream interaction remains
relevant to other hosts.

## Measured DOM events, before the correction

Listeners on `window` captured `keydown`, `beforeinput`, `input`, and `keyup`.
`key` and `shiftKey` do not exist on InputEvent; `inputType` does not exist on
KeyboardEvent. Below, `-` means absent, not false. All targets were `TEXTAREA`.
All keyboard events below had `isComposing=false` and `repeat=false`.
The last column is a separate window **bubble** listener, after GPUI's listener.
Capture-time `defaultPrevented` alone cannot show what GPUI subsequently cancels.

```text
Enter:
type         key    inputType        shiftKey  target    defaultPrevented  bubble
keydown      Enter  -                false     TEXTAREA  false             false
beforeinput  -      insertLineBreak  -         TEXTAREA  false             true
keyup        Enter  -                false     TEXTAREA  false             false

Shift+Enter:
type         key    inputType        shiftKey  target    defaultPrevented  bubble
keydown      Shift  -                false     TEXTAREA  false             false
keydown      Enter  -                true      TEXTAREA  false             false
beforeinput  -      insertLineBreak  -         TEXTAREA  false             true
keyup        Enter  -                true      TEXTAREA  false             false
keyup        Shift  -                false     TEXTAREA  false             false
```

There was **no `input` event** in either sequence: GPUI cancelled `beforeinput`.
These were browser keyboard-automation presses, not script-dispatched DOM
KeyboardEvents. User agent:

```text
Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/60.5 Safari/605.1.15
(pointer: coarse) = false
```

Full event samples: `out/ix/webinput/enter-events.json`. Before/after screenshots
are in `out/ix/webinput/`, notably `find-{initial-3-of-6,enter-5-of-6,shift-enter-still-5-of-6}.webp`
and `find-fixed-{initial-3-of-6,enter-4-of-6,shift-enter-3-of-6}.webp`.

A reusable observation-only probe (install before pressing keys):

```js
window.enterEvents = [];
const rows = new WeakMap();
for (const type of ["keydown", "beforeinput", "input", "keyup"]) {
  window.addEventListener(type, event => {
    const row = {
      type, key: event.key ?? null, inputType: event.inputType ?? null,
      shiftKey: event.shiftKey ?? null, target: event.target.tagName,
      defaultPrevented: event.defaultPrevented,
      isComposing: event.isComposing ?? null, repeat: event.repeat ?? null,
    };
    rows.set(event, row);
    window.enterEvents.push(row);
  }, true);
  window.addEventListener(type, event => {
    rows.get(event).defaultPreventedAtWindowBubble = event.defaultPrevented;
  });
}
```

## Source path to both deliveries

The following locations are in the compiled registry versions, not a similarly
named older platform package. Paths are relative to each named package's `src/`.

1. **Mirror:** `gpui-pre-web-0.3.9/ime_mirror.rs:92–111` creates a hidden textarea
   even for single-line inputs, because an HTML input would strip newlines from
   mirrored values. `events.rs:206–211` attaches input listeners to it.
2. **First delivery:** `events.rs:704–750` receives DOM keydown, retains modifiers
   and `repeat`, maps Enter to `enter` (`1218–1221`), and dispatches GPUI KeyDown.
3. **Kit binding:** `gpui-component-0.8.0/input/mod.rs:25–40` re-exports the shared
   input engine. Its actual bindings are in
   `gpui-base-0.8.0/input/base/state.rs:158–173`: Enter maps to `Enter { shift:
   false, secondary: false }`, Shift+Enter to the same action with `shift: true`.
4. **Kit propagation:** `state.rs:2165–2279` runs that action. For single-line
   inputs, `2270–2279` calls `cx.propagate()` and emits `InputEvent::PressEnter`.
   The find bar steps on that event (`gc-templates/src/find_bar.rs:186`). This is
   delivery one, including the original Shift modifier.
5. **DOM default remains enabled:** `gpui-pre-web-0.3.9/events.rs:752–757` cancels
   DOM keydown only when the GPUI dispatch result does not propagate. Enter has
   no `key_char` (`1341–1366`), so it also misses the text-insertion cancellation
   at `765–775`. GPUI action propagation and browser default editing are being
   treated as the same decision, although an action already emitted a signal.
6. **Second delivery:** the textarea's uncancelled Enter default produces
   `beforeinput inputType=insertLineBreak`. At `events.rs:1029–1032`, GPUI cancels
   that event and calls `dispatch_synthetic_keystroke("enter", Modifiers::default())`.
   `545–556` dispatches another GPUI KeyDown and KeyUp, with `is_held=false` and no
   Shift modifier. That repeats the Kit action and its PressEnter event.
7. **Physical keyup:** `events.rs:781–816` dispatches GPUI KeyUp; it is not another
   PressEnter action. The synthetic KeyDown/KeyUp never appear in the DOM log.

`ime_mirror.rs:165–177` maps `TextInputAction::Enter` to `enterkeyhint="enter"`.
This is a keyboard-label hint, **not** an Enter dispatcher or a declaration of
single-line versus multiline semantics. Kit defaults are selected at
`state.rs:1356–1373`: both a single-line input and a submit-on-enter textarea use
`Done`. Consequently, filtering by `enterkeyhint="done"` cannot distinguish them.

### Multiline and dialog distinction

Ordinary multiline Enter, and a submit-on-enter textarea's Shift+Enter, enter
the newline branch at `state.rs:2179` and do not call `cx.propagate()`. GPUI
already cancels their DOM keydown. Their newline is inserted by the Kit, not by
the browser's default editing.

**Submit-on-enter multiline Enter is different:** it shares the propagating
branch with single-line inputs. The chat's observed single submission alone
would not prove single delivery: `chat_panel.rs:235–244` clears the prompt and
ignores empty/busy submissions, masking a second signal. The corrected host's
DOM log proves no second beforeinput path for this case too.

Do not blindly remove the Kit's `cx.propagate()`: parent actions such as a dialog
confirmation can intentionally depend on it. This report asks both owners to
preserve action bubbling while separating it from duplicate browser editing.

## Host correction

`gc-viewer-web/src/lib.rs` now mounts a private `WebRoot` **inside Kit Root and
outside Viewer**. Its bubble-phase `on_key_down` calls `cx.stop_propagation()`
only when `event.keystroke.key == "enter"`. It neither generates an action nor
changes text. No DOM filtering or browser detection is installed.

The source checks that make this safe for the pinned versions:

- `gpui-pre-0.3.9/window.rs:6151–6165` resolves and dispatches bindings first.
  A consumed action returns at `6163`, before raw key listeners.
- Unconsumed keys reach `finish_dispatch_key_event` (`6168–6175`, `6226`);
  raw bubble listeners then run leaf-to-root (`6278–6287`).
  `elements/div.rs:492–505` confirms `on_key_down` is bubble-only. The wrapper
  therefore cannot starve an interested descendant action or key handler.
- Consumed multiline newline actions never reach the wrapper. Propagating chat
  submit actions reach it only after the Kit already emitted PressEnter.
- `gpui-pre-web/events.rs:729–737` intentionally defers some touch/IME keydowns
  without dispatching them. The wrapper cannot intercept those. Standalone
  beforeinput intents still dispatch their synthetic action normally.
- There is no HTML form or native submit button in this canvas host. The only
  tab-focusable DOM node is the IME textarea; the canvas has `tabindex=-1`.
  An unconsumed Enter has no useful browser default outside the GPUI action path.

A DOM capture filter was rejected because it cannot observe the private
input-handler/virtual-keyboard dispatch decision above. The host wrapper does
not need to reproduce it. Kit Root's overlay actions remain outside the wrapper
and retain their own dispatch/consumption behavior.

After the correction, an Enter or Shift+Enter has one DOM keydown and keyup,
**no beforeinput/input**, and `defaultPreventedAtWindowBubble=true` on Enter's
keydown. Find bar goes `3/6 → 4/6 → 3/6`. One initial plus one repeated Enter
keydown goes `3/6 → 5/6`, not four steps.

## Proposed upstream change against gpui-pre-web 0.3.9

This is a proposed patch, **not applied or compiled here**. Once a hardware Enter
has actually been dispatched, cancel the hidden textarea's default regardless
of whether the application lets the action propagate. Keep beforeinput synthesis
for editing intents that arrive without that delivery. The touch early return
and composition guard remain where they are.

```diff
--- a/src/events.rs
+++ b/src/events.rs
@@ -737,6 +737,7 @@
                 return;
             }
 
+            let dispatched_enter = key == "enter";
             let keystroke = Keystroke {
                 modifiers,
                 key,
@@ -762,6 +763,14 @@
                 return;
             }
 
+            // Action propagation does not mean Enter was not delivered. The
+            // hidden textarea's default would emit beforeinput and dispatch
+            // another, unmodified Enter. IME-deferred keydowns returned before
+            // dispatch above and still use the beforeinput path.
+            if dispatched_enter {
+                event.prevent_default();
+            }
+
             if keystroke_inserts_text(&modifiers, this.is_mac)
                 && let Some(text) = key_char
             {
```

Upstream regression coverage should include a propagating PressEnter consumer,
a consuming parent action, plain/multiline/submit-on-enter modes, Shift, repeat,
composition, and standalone beforeinput on a touch device. The current host
correction is scoped to this viewer rather than changing all upstream clients.

## Chromium and Firefox: expectation versus observation

Only headless WebKit was run. Headless Chromium canvas mouse delivery is known
unusable on this host; Chromium and Firefox were not tested. Native GPUI was
not interactively tested (no display).

[UI Events, keydown](https://w3c.github.io/uievents/#event-type-keydown) specifies
keydown before associated beforeinput/input/keyup, and says cancellation
suppresses the associated default events/actions.
[MDN beforeinput](https://developer.mozilla.org/en-US/docs/Web/API/Element/beforeinput_event)
documents beforeinput for textarea edits and warns that IME/autocorrect behavior
can vary with browser and OS. InputEvent has no Shift modifier member.

[INFERENCE] For ordinary desktop textarea Enter, modern Chromium and Firefox
should have the same relevant editing sequence: an uncancelled keydown can
produce a line-break beforeinput, and cancelling keydown removes that path.
Neither engine's documented semantics make GPUI's extra synthetic dispatch safe.
A contenteditable Enter may use `insertParagraph`, but this mirror is a textarea;
GPUI treats both types identically. Exact engine event payloads and real IME
sequences remain unobserved, not claimed as cross-browser passes.

## Keyboard verification after the host correction

Coordinates came from screenshots of the real canvas. Text/selection readings
below are from the platform's mirror after actions, backed by visible changes.
On focus changes and paste, mirror sync can lag the rendered field; focus was
verified visually rather than inferred from a stale mirror value.

| Key / input | Where | Observed | Expected | Verdict |
|---|---|---|---|---|
| Enter | Find bar | `3/6 → 4/6`; no beforeinput | One forward step | Pass |
| Shift+Enter | Find bar | `4/6 → 3/6`; no beforeinput | One backward step | Pass |
| Repeat Enter | Find bar | Two keydowns, second `repeat=true`, advance two | One step per keydown | Pass |
| Repeat character | Settings name | Two `keyboard.down('x')` calls then up produce `xx` | Two characters | Pass; OS hold timing not simulated |
| Escape | Find bar | Bar and highlights disappear | Close | Pass |
| Tab | Settings name → email | Email gets focus; typing edits email | Next Kit input | Pass |
| Shift+Tab | Settings email → name | Name gets focus; email retains edit | Previous Kit input | Pass |
| Ctrl+A | Settings name | `bcde`, selection `0..4` | Select all | Pass |
| Ctrl+C / Ctrl+V | Settings name | Copy selection, End, paste yields `bcdebcde` | Copy and paste once | Pass |
| Ctrl+X | Settings name | Selected `bcdebcde` becomes empty | Cut selection | Pass |
| Ctrl+Z | Settings name | Cut undone to `bcdebcde` | Undo once | Pass |
| Shift+Left / Shift+Right | Chat prompt | `alpha\nbeta`: `10..10 → 9..10 → 10..10` | Extend/retract selection | Pass |
| Shift+Up / Shift+Down | Chat prompt | `10..10 → 5..10 → 10..10` | Extend/retract vertical selection | Pass |
| Home / End | Settings name | Caret moves to `0`, then text length | Line start/end | Pass |
| Delete / Backspace | Settings name | `abcdef → bcdef → bcde` at Home/End respectively | Delete adjacent character | Pass |
| `keyboard.type('é日本')` | Settings name | Value exactly `é日本`; insertText beforeinput/input for each character | Preserve Unicode | Input pass; Japanese glyphs render as boxes in bundled font |
| Synthetic composition | Settings name | start, update `に`, update `日本`, end `日本` yields exactly `日本` | Replace marked text, commit once | Synthetic-path pass only |
| Standalone beforeinput | Find bar | Script-dispatched insertLineBreak then insertParagraph advance `3/6 → 4/6 → 5/6` | Each intent still delivers Enter | Synthetic-path pass only |
| Enter / Shift+Enter | Chat prompt | `first\nsecond`, then one new message, prompt cleared, Thinking/Stop shown | Line break / submit once | Pass |
| Enter while busy | Chat prompt | `alpha\nbeta` retained; no extra message | Ignore without clearing | Pass |
| Enter | Settings name | Value remains `xx`, focus retained; no browser newline | Single-line input unchanged | Pass |
| Enter | Form dialog email | Dialog closes; `Invited grace@example.com as editor.`; one DOM keydown, no beforeinput | One confirmation | Pass; fixture displays last result, not a callback counter |

Cmd shortcuts on macOS were not exercised: the test environment is Linux and
used Ctrl. No real OS IME, candidate popup, trusted composition, dead-key input,
mobile software keyboard, or hardware auto-repeat timing was available.
CompositionEvent dispatch tests the application's handlers, not browser/OS IME
behavior; it does not manufacture trusted events or an actual IME connection.
Japanese glyph coverage is a separate font/rendering limitation, not lost input
or the Enter root cause, and was not changed in this slice.

## Verification and scope

Commands (trimmed output):

```text
$ scripts/build-web-dev.sh webinput
   Compiling gc-viewer-web v0.1.0 (/workspace/wip/gpui-components/crates/gc-viewer-web)
    Finished `release` profile [optimized] target(s) in 3.70s
Built /workspace/wip/gpui-components/out/web-webinput (wasm 39303004 bytes)

$ scripts/cargo.sh build -p gc-viewer-web
   Compiling gc-viewer-web v0.1.0 (/workspace/wip/gpui-components/crates/gc-viewer-web)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.29s
```

Both exited zero, with no warnings from the crate. The native target intentionally
compiles an empty crate; it does not exercise browser dispatch. Browser acceptance
used the rebuilt site with `?v=2`. The checks above are interactive regressions,
not new Rust unit tests: there is no pure logic change, and a string-predicate
test would not prove event ordering or browser default cancellation. No
repo-wide tests, unrelated formatters, renderer builds, or upstream builds ran.

Changed files: `src/lib.rs` and this report. No public signatures, errors,
dependencies, showcases, templates, native viewer code, or HTML changed. The
only new predicate is the web-root bubble handler's `keystroke.key == "enter"`.
No temporary source scripts or filters were left behind; screenshots and JSON
logs intentionally remain under `out/ix/webinput/`. The dedicated browser tab
was closed after verification. Changes remain uncommitted.
