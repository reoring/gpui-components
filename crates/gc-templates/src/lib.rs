//! The template registry.
//!
//! A template is one Rust module that an application copies and then owns: a command palette, a
//! settings page, an application shell. It is not a library API; nothing depends on it after the
//! copy, so it can be changed freely where it lands.
//!
//! Every template is one file of this crate, `src/<module>.rs`, registered in [`TEMPLATES`] by one
//! line of the `templates!` list below. With the `views` feature the modules are compiled, which
//! is what proves each one builds against `gpui-kit` alone; without it this crate is the registry
//! only and has no GPUI dependency.
//!
//! # Rules for a template file
//!
//! 1. **One file, `gpui_kit` only.** Imports name `std` and `gpui_kit` and nothing else: no
//!    `crate::`, no `super::` (outside its own `mod tests`), no other crate. The file compiles
//!    unchanged as a module of an application that depends on `gpui-kit`.
//! 2. **Module documentation is the manual.** The first paragraph says what the template is (it
//!    becomes the summary agents search). `# Use` shows how to mount it: the type, its
//!    constructor, the events to subscribe to, and what the host window must provide. `# Adapt`
//!    lists what an application is expected to change. `# Keys` lists keyboard and focus
//!    behaviour when the template has any.
//! 3. **Plain data in, events out.** The public surface is a view type with a `new`, input types
//!    defined in the file (`pub struct`s of `SharedString`, numbers, enums), and an event enum
//!    emitted through `EventEmitter`. A template never performs the application's action itself
//!    and never names an application type. An overlay opened by a function rather than held as a
//!    view (a dialog) reports through a callback that receives a plain choice or value type.
//! 4. **No fixture data.** Sample content lives in the template's showcase, not in the template.
//! 5. **Theme tokens only.** Colours come from `cx.theme()`; sizes that are not Kit helpers are
//!    named constants at the top of the file.
//! 6. **Deterministic.** No file, network, clock or random input.
//! 7. **Logic is testable without a window.** Ranking, matching and parsing are free functions
//!    with unit tests in the file's own `#[cfg(test)] mod tests`.
//! 8. **Nothing dead.** A feature of the application a template was extracted from that does not
//!    generalise is left out, not kept behind an option.

use gc_contract::TemplateKind;

/// One registered template.
pub struct Template {
    /// Kebab-case, unique, e.g. `command-palette`; the module name with `-` for `_`.
    pub id: &'static str,
    pub title: &'static str,
    pub kind: TemplateKind,
    /// Module name and file stem, e.g. `command_palette`.
    pub module: &'static str,
    /// The module's source, exactly as an application receives it.
    pub source: &'static str,
}

macro_rules! templates {
    ($($module:ident: $id:literal, $title:literal, $kind:ident;)*) => {
        $(
            #[cfg(feature = "views")]
            pub mod $module;
        )*

        /// Every template, in display order.
        pub static TEMPLATES: &[Template] = &[
            $(Template {
                id: $id,
                title: $title,
                kind: TemplateKind::$kind,
                module: stringify!($module),
                source: include_str!(concat!(stringify!($module), ".rs")),
            },)*
        ];
    };
}

templates! {
    settings_page: "settings-page", "Settings page", Page;
    app_shell: "app-shell", "Application shell", Page;
    tab_strip: "tab-strip", "Tab strip", Block;
    find_bar: "find-bar", "Find bar", Block;
    command_palette: "command-palette", "Command palette", Overlay;
    confirm_dialog: "confirm-dialog", "Confirm dialog", Overlay;
    form_dialog: "form-dialog", "Form dialog", Overlay;
    chat_panel: "chat-panel", "Chat panel", Page;
    welcome_page: "welcome-page", "Welcome page", Page;
    data_table_page: "data-table-page", "Data table page", Page;
    file_tree: "file-tree", "File tree", Block;
    kanban_board: "kanban-board", "Kanban board", Page;
    notification_center: "notification-center", "Notification center", Page;
    sign_in_page: "sign-in-page", "Sign-in page", Page;
    dashboard_page: "dashboard-page", "Dashboard page", Page;
    master_detail: "master-detail", "Master-detail page", Page;
    empty_and_error_states: "empty-and-error-states", "Empty and error states", Block;
    profile_page: "profile-page", "Profile page", Page;
    shortcuts_page: "shortcuts-page", "Shortcuts page", Page;
    icon_picker: "icon-picker", "Icon picker", Block;
    about_dialog: "about-dialog", "About dialog", Overlay;
    settings_form: "settings-form", "Settings form", Page;
}
