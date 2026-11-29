# An in-process client for the accessibility tree

For the maintainers of **gpui-pre 0.3.14** (the crate names zed-industries/zed as its repository).
Proposed by GPUI Components, which carries the change as `vendor/gpui-pre.patch` until a release
has an equivalent.

## What is missing

GPUI builds a complete AccessKit tree (`Window::draw`, `window/a11y.rs`) and can deliver AccessKit
actions to elements (`Window::handle_a11y_action`). Both are reachable only through a platform
adapter:

- the tree is built only while `A11y::active_flag` is set, and only a platform adapter's
  activation callback sets it (`window.rs`, `platform_window.a11y_init`);
- `handle_a11y_action` is `pub(crate)`, fed only by the adapter's action callback;
- the finished `TreeUpdate` goes to `platform_window.a11y_tree_update` and is otherwise kept only
  for `Window::debug_a11y_tree_json`, whose node ids are ephemeral letters.

So code inside the application cannot read the tree or use it, in three cases that matter:

1. **Headless windows** (`HeadlessAppContext`, the test platform) have no adapter. Measured on
   0.3.14 with a form of five controls: `is_a11y_enabled() == true`, `is_a11y_active() == false`,
   `debug_a11y_tree_json() == None`. A test or a tool that wants to assert what assistive
   technology would see, or press a control the way it would, cannot.
2. **An agent bridge in a running application**: an application that wants to let an automation
   client read and operate its window by role, name and author id has to go out through the
   operating system's accessibility API and back (macOS AX, UIA, AT-SPI), with that API's
   permissions and losses, although the tree and the action dispatch are in its own process.
3. **Linux without a running AT-SPI bus**, CI in particular.

## The change (40 added lines, no behaviour change unless called)

Three public functions on `Window`, and one flag in `A11y`:

```rust
/// Attach or detach an in-process accessibility client. While one is attached the
/// accessibility tree is built every frame, as it is while a screen reader is connected,
/// and `is_a11y_active` is true. No effect when accessibility is disabled for the application.
pub fn set_a11y_in_process_client(&mut self, attached: bool);

/// The accessibility tree of the last frame drawn while a client was attached.
pub fn a11y_tree_update(&self) -> Option<&accesskit::TreeUpdate>;

/// Perform an accessibility action as a platform adapter delivers one: the node's
/// `on_a11y_action` listeners, else the built-in handling of `Click`, `Focus` and `Blur`.
#[cfg(not(target_family = "wasm"))]
pub fn dispatch_a11y_action(&mut self, request: accesskit::ActionRequest, cx: &mut App);
```

`A11y::sync_active_flag` becomes
`is_enabled() && (in_process_client || active_flag.load(SeqCst))`. One side effect: while a client
is attached, the finished tree is also handed to the platform window, whether or not its adapter
is active; see "Open question" below.

The patch: `vendor/gpui-pre.patch` in this repository.

## Evidence

With the patch, in a headless window (`HeadlessAppContext::with_platform`, no renderer), Kit
0.11.0, one view holding a `Switch`, a `Checkbox`, an `Input`, a `Button` and a plain
`div().id(..).role(Role::Button).aria_label(..).on_click(..)`:

- after `set_a11y_in_process_client(true)` and one frame: `is_a11y_active() == true`, seven nodes
  (the window, the five controls, the input's text run), each with role, label, value or toggled
  state, author id where one was set, and the actions it accepts;
- `dispatch_a11y_action(Click)` on the switch, the Kit button and the plain div, and
  `dispatch_a11y_action(SetValue)` on the input, each changed the view's own state (read from the
  entity, not from the tree);
- after `set_a11y_in_process_client(false)` and one frame: `is_a11y_active() == false`.

## Open question for the maintainers

While an in-process client is attached and no platform adapter is active, `Window::draw` computes
`should_send_a11y_update` from `A11y::is_active()` and calls
`platform_window.a11y_tree_update(tree_update)`. Platform windows whose adapter is inactive
ignore or drop the update today (the test window's implementation is the trait's empty default),
but an upstream version should probably send only when the adapter's own flag is set. The patch
leaves that call as it is, to stay minimal.

## Alternatives considered

- **`TestAppContext::enable_accessibility`** (a test-only switch that starts windows active): does
  not serve a running application, and leaves the tree readable only as debug JSON.
- **Wrapping the platform** (`Application::with_platform` with a `Platform` and `PlatformWindow`
  that intercept `a11y_init` / `a11y_tree_update`): needs no change to GPUI, but about 190
  forwarding methods, and the headless platform cannot be wrapped from outside.
- **Going through the operating system's API**: what applications do today; not available
  headless, and the round trip loses information (on macOS, AccessKit's adapter has no expanded
  state and no selected-text setter).
