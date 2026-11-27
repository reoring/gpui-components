//! A terminal in two halves (docs/DESIGN.md §16).
//!
//! - The emulator: bytes in, a finished screen out. It knows no GPUI and is `Send`, so an
//!   application feeds it off the UI thread.
//! - The view: draws the screen it is given, reports what the person types as the bytes a
//!   terminal sends, and reports its size in cells.
//!
//! It is the one part of this repository an application links instead of copying: it needs a
//! terminal-emulation crate, which a template may not (rule 1 of `gc-templates`).
