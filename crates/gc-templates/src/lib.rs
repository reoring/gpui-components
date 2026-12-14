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
    /// What the template is for: one of [`CATEGORIES`], so a browser of the templates can group
    /// and filter them.
    pub category: &'static str,
    /// The module's source, exactly as an application receives it.
    pub source: &'static str,
}

macro_rules! templates {
    ($($module:ident: $id:literal, $title:literal, $kind:ident, $category:literal;)*) => {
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
                category: $category,
                source: include_str!(concat!(stringify!($module), ".rs")),
            },)*
        ];
    };
}

/// The vocabulary of [`Template::category`], in display order. Every entry has a template.
pub const CATEGORIES: &[&str] = &[
    "Dashboard",
    "Table",
    "Form",
    "Settings",
    "Sign-in",
    "Tools",
    "Content",
    "AI Chat",
    "Shell",
    "Overlay",
];

templates! {
    settings_page: "settings-page", "Settings page", Page, "Settings";
    app_shell: "app-shell", "Application shell", Page, "Shell";
    tab_strip: "tab-strip", "Tab strip", Block, "Shell";
    find_bar: "find-bar", "Find bar", Block, "Tools";
    command_palette: "command-palette", "Command palette", Overlay, "Overlay";
    confirm_dialog: "confirm-dialog", "Confirm dialog", Overlay, "Overlay";
    form_dialog: "form-dialog", "Form dialog", Overlay, "Form";
    review_dialog: "review-dialog", "Review dialog", Overlay, "Overlay";
    chat_panel: "chat-panel", "Chat panel", Page, "AI Chat";
    qa_thread: "qa-thread", "Q&A thread", Block, "AI Chat";
    welcome_page: "welcome-page", "Welcome page", Page, "Content";
    data_table_page: "data-table-page", "Data table page", Page, "Table";
    file_tree: "file-tree", "File tree", Block, "Tools";
    kanban_board: "kanban-board", "Kanban board", Page, "Dashboard";
    notification_center: "notification-center", "Notification center", Page, "Content";
    sign_in_page: "sign-in-page", "Sign-in page", Page, "Sign-in";
    dashboard_page: "dashboard-page", "Dashboard page", Page, "Dashboard";
    master_detail: "master-detail", "Master-detail page", Page, "Table";
    empty_and_error_states: "empty-and-error-states", "Empty and error states", Block, "Content";
    profile_page: "profile-page", "Profile page", Page, "Settings";
    shortcuts_page: "shortcuts-page", "Shortcuts page", Page, "Settings";
    icon_picker: "icon-picker", "Icon picker", Block, "Tools";
    about_dialog: "about-dialog", "About dialog", Overlay, "Overlay";
    settings_form: "settings-form", "Settings form", Page, "Form";
    live_table: "live-table", "Live table", Page, "Table";
    detail_panel: "detail-panel", "Detail panel", Block, "Table";
    nav_list: "nav-list", "Navigation list", Block, "Shell";
    connection_list: "connection-list", "Connection list", Page, "Table";
    list_toolbar: "list-toolbar", "List toolbar", Block, "Table";
    page_header: "page-header", "Page header", Block, "Content";
    theme_menu: "theme-menu", "Theme menu", Block, "Settings";
    property_sheet: "property-sheet", "Property sheet", Block, "Content";
    log_view: "log-view", "Log view", Block, "Tools";
    code_view: "code-view", "Code view", Block, "Tools";
    workspace_header: "workspace-header", "Workspace header", Block, "Shell";
    document_page: "document-page", "Document page", Page, "Content";
    agent_card: "agent-card", "Agent card", Block, "AI Chat";
    activity_feed: "activity-feed", "Activity feed", Block, "Content";
    backlink_list: "backlink-list", "Backlink list", Block, "Content";
}

#[cfg(test)]
mod tests {
    use super::{CATEGORIES, TEMPLATES};

    #[test]
    fn categories_are_the_vocabulary_and_each_one_is_used() {
        for template in TEMPLATES {
            assert!(
                CATEGORIES.contains(&template.category),
                "{}: unknown category {:?}",
                template.id,
                template.category
            );
        }
        for category in CATEGORIES {
            assert!(
                TEMPLATES
                    .iter()
                    .any(|template| template.category == *category),
                "no template in {category:?}"
            );
        }
    }
}
