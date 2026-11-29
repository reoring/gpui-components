//! Wire contract of the `gpc` CLI.
//!
//! Every command, built in or external, answers `--json` with an [`Envelope`] on success and an
//! [`ErrorEnvelope`] on failure, both on stdout. Field names are camelCase on the wire. The types
//! here are the only shapes commands may emit; the text output of a command is its owner's choice.
//!
//! This crate has no GPUI dependency so the catalog and the CLI build without the toolkit.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Version of the envelope shape. Raised only for a breaking change to an existing field.
pub const API_VERSION: u32 = 1;

/// The GPUI Kit release the catalog and the showcases are built against.
pub const KIT_VERSION: &str = "0.11.0";

/// Process exit codes shared by every command.
pub mod exit {
    /// The command answered.
    pub const OK: i32 = 0;
    /// The command failed; an [`super::ErrorEnvelope`] (with `--json`) or a message was printed.
    pub const FAILED: i32 = 1;
    /// The arguments were not understood; nothing was done.
    pub const USAGE: i32 = 2;
}

// ---------------------------------------------------------------------------------------------
// Envelopes
// ---------------------------------------------------------------------------------------------

/// Discriminator of a successful response. Append-only: a shipped value never changes meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResponseType {
    #[serde(rename = "component.list")]
    ComponentList,
    #[serde(rename = "component.detail")]
    ComponentDetail,
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "manifest")]
    Manifest,
    #[serde(rename = "render")]
    Render,
    #[serde(rename = "render.list")]
    RenderList,
    #[serde(rename = "template.list")]
    TemplateList,
    #[serde(rename = "template.detail")]
    TemplateDetail,
    #[serde(rename = "template.write")]
    TemplateWrite,
    #[serde(rename = "theme.list")]
    ThemeList,
    #[serde(rename = "theme.detail")]
    ThemeDetail,
    #[serde(rename = "theme.write")]
    ThemeWrite,
    #[serde(rename = "snapshot")]
    Snapshot,
    #[serde(rename = "act")]
    Act,
    #[serde(rename = "surface.list")]
    SurfaceList,
}

/// Successful response: `{ apiVersion, type, data, meta }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope<T> {
    pub api_version: u32,
    #[serde(rename = "type")]
    pub kind: ResponseType,
    pub data: T,
    pub meta: Meta,
}

impl<T> Envelope<T> {
    /// `cli_version` is the answering binary's `CARGO_PKG_VERSION`.
    pub fn new(kind: ResponseType, data: T, cli_version: &str) -> Self {
        Self {
            api_version: API_VERSION,
            kind,
            data,
            meta: Meta {
                answered_by: AnsweredBy {
                    cli: cli_version.to_owned(),
                    kit: KIT_VERSION.to_owned(),
                },
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub answered_by: AnsweredBy,
}

/// Which release answered: the binary's version and the GPUI Kit release its data describes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsweredBy {
    pub cli: String,
    pub kit: String,
}

/// Failed response: `{ apiVersion, error, code, suggestions? }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEnvelope {
    pub api_version: u32,
    /// Human-readable; wording may change freely. Branch on `code`.
    pub error: String,
    pub code: ErrorCode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Suggestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub name: String,
    pub reason: String,
}

/// Stable, machine-readable failure identifier. Append-only: a code is never removed and its
/// meaning never changes; a new condition gets a new code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ErrorCode {
    /// Fallback for a failure without a more specific code.
    #[serde(rename = "ERR_UNKNOWN")]
    Unknown,
    /// A command name matched neither a built-in command nor a `gpc-<name>` executable.
    #[serde(rename = "ERR_UNKNOWN_COMMAND")]
    UnknownCommand,
    /// An argument or option value is invalid, or an unknown option was passed.
    #[serde(rename = "ERR_INVALID_ARGUMENT")]
    InvalidArgument,
    /// A required argument or option value was omitted.
    #[serde(rename = "ERR_MISSING_ARGUMENT")]
    MissingArgument,
    /// No component matched the requested name.
    #[serde(rename = "ERR_UNKNOWN_COMPONENT")]
    UnknownComponent,
    /// No showcase matched the requested id.
    #[serde(rename = "ERR_UNKNOWN_SHOWCASE")]
    UnknownShowcase,
    /// The catalog could not be parsed or does not match this release.
    #[serde(rename = "ERR_CATALOG_INVALID")]
    CatalogInvalid,
    /// No headless renderer could be created on this host (no usable GPU adapter).
    #[serde(rename = "ERR_RENDER_UNAVAILABLE")]
    RenderUnavailable,
    /// A renderer exists but drawing or reading back the frame failed.
    #[serde(rename = "ERR_RENDER_FAILED")]
    RenderFailed,
    /// Writing an output file failed.
    #[serde(rename = "ERR_WRITE_FAILED")]
    WriteFailed,
    /// An external command ran but did not answer in the contract's shape.
    #[serde(rename = "ERR_EXTERNAL_COMMAND")]
    ExternalCommand,
    /// A windowed command was run without a display server.
    #[serde(rename = "ERR_DISPLAY_UNAVAILABLE")]
    DisplayUnavailable,
    /// No template matched the requested id.
    #[serde(rename = "ERR_UNKNOWN_TEMPLATE")]
    UnknownTemplate,
    /// Refused to overwrite an existing file.
    #[serde(rename = "ERR_FILE_EXISTS")]
    FileExists,
    /// No theme matched the requested id.
    #[serde(rename = "ERR_UNKNOWN_THEME")]
    UnknownTheme,
    /// A theme file is not valid JSON, or breaks a rule every theme obeys.
    #[serde(rename = "ERR_THEME_INVALID")]
    ThemeInvalid,
    /// The surface offers no accessibility tree: accessibility is disabled, or the target is wasm.
    #[serde(rename = "ERR_DRIVE_UNAVAILABLE")]
    DriveUnavailable,
    /// No running application answered for the app id, or it has no such window.
    #[serde(rename = "ERR_UNKNOWN_SURFACE")]
    UnknownSurface,
    /// A step's target matched no node.
    #[serde(rename = "ERR_TARGET_NOT_FOUND")]
    TargetNotFound,
    /// A step's target matched several nodes; the suggestions are the candidates.
    #[serde(rename = "ERR_TARGET_AMBIGUOUS")]
    TargetAmbiguous,
    /// The node does not offer the action; the suggestions are the actions it does offer.
    #[serde(rename = "ERR_ACTION_UNSUPPORTED")]
    ActionUnsupported,
    /// The surface's policy refused to be read or refused the step; the message is its reason.
    #[serde(rename = "ERR_ACTION_DENIED")]
    ActionDenied,
    /// An `expect` step did not hold; the message says what was read.
    #[serde(rename = "ERR_EXPECTATION_FAILED")]
    ExpectationFailed,
    /// The window kept drawing after a step.
    #[serde(rename = "ERR_NOT_SETTLED")]
    NotSettled,
}

impl ErrorCode {
    /// Every code, in declaration order.
    pub const ALL: [ErrorCode; 24] = [
        Self::Unknown,
        Self::UnknownCommand,
        Self::InvalidArgument,
        Self::MissingArgument,
        Self::UnknownComponent,
        Self::UnknownShowcase,
        Self::CatalogInvalid,
        Self::RenderUnavailable,
        Self::RenderFailed,
        Self::WriteFailed,
        Self::ExternalCommand,
        Self::DisplayUnavailable,
        Self::UnknownTemplate,
        Self::FileExists,
        Self::UnknownTheme,
        Self::ThemeInvalid,
        Self::DriveUnavailable,
        Self::UnknownSurface,
        Self::TargetNotFound,
        Self::TargetAmbiguous,
        Self::ActionUnsupported,
        Self::ActionDenied,
        Self::ExpectationFailed,
        Self::NotSettled,
    ];

    /// The wire string, e.g. `ERR_UNKNOWN_COMPONENT`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "ERR_UNKNOWN",
            Self::UnknownCommand => "ERR_UNKNOWN_COMMAND",
            Self::InvalidArgument => "ERR_INVALID_ARGUMENT",
            Self::MissingArgument => "ERR_MISSING_ARGUMENT",
            Self::UnknownComponent => "ERR_UNKNOWN_COMPONENT",
            Self::UnknownShowcase => "ERR_UNKNOWN_SHOWCASE",
            Self::CatalogInvalid => "ERR_CATALOG_INVALID",
            Self::RenderUnavailable => "ERR_RENDER_UNAVAILABLE",
            Self::RenderFailed => "ERR_RENDER_FAILED",
            Self::WriteFailed => "ERR_WRITE_FAILED",
            Self::ExternalCommand => "ERR_EXTERNAL_COMMAND",
            Self::DisplayUnavailable => "ERR_DISPLAY_UNAVAILABLE",
            Self::UnknownTemplate => "ERR_UNKNOWN_TEMPLATE",
            Self::FileExists => "ERR_FILE_EXISTS",
            Self::UnknownTheme => "ERR_UNKNOWN_THEME",
            Self::ThemeInvalid => "ERR_THEME_INVALID",
            Self::DriveUnavailable => "ERR_DRIVE_UNAVAILABLE",
            Self::UnknownSurface => "ERR_UNKNOWN_SURFACE",
            Self::TargetNotFound => "ERR_TARGET_NOT_FOUND",
            Self::TargetAmbiguous => "ERR_TARGET_AMBIGUOUS",
            Self::ActionUnsupported => "ERR_ACTION_UNSUPPORTED",
            Self::ActionDenied => "ERR_ACTION_DENIED",
            Self::ExpectationFailed => "ERR_EXPECTATION_FAILED",
            Self::NotSettled => "ERR_NOT_SETTLED",
        }
    }

    /// Exit code a command returns for this failure.
    pub fn exit_code(self) -> i32 {
        match self {
            Self::UnknownCommand | Self::InvalidArgument | Self::MissingArgument => exit::USAGE,
            _ => exit::FAILED,
        }
    }
}

/// The error every library entry point returns; converts to the wire shape unchanged.
#[derive(Debug, Clone)]
pub struct GpcError {
    pub code: ErrorCode,
    pub message: String,
    pub suggestions: Vec<Suggestion>,
}

impl GpcError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            suggestions: Vec::new(),
        }
    }

    pub fn with_suggestions(mut self, suggestions: Vec<Suggestion>) -> Self {
        self.suggestions = suggestions;
        self
    }

    pub fn into_envelope(self) -> ErrorEnvelope {
        ErrorEnvelope {
            api_version: API_VERSION,
            error: self.message,
            code: self.code,
            suggestions: self.suggestions,
        }
    }
}

impl fmt::Display for GpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code.as_str())
    }
}

impl std::error::Error for GpcError {}

// ---------------------------------------------------------------------------------------------
// Catalog: components of the GPUI Kit release, derived from its rustdoc JSON
// ---------------------------------------------------------------------------------------------

/// The catalog file (`catalog/gpui-component.json`): everything `gpc component` and `gpc search`
/// answer from. Generated, never hand-edited.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    /// GPUI Kit release the rustdoc JSON was produced from; equals [`KIT_VERSION`].
    pub kit_version: String,
    /// `format_version` of the rustdoc JSON the catalog was derived from.
    pub rustdoc_format_version: u32,
    /// Sorted by `name`.
    pub components: Vec<ComponentDoc>,
}

/// How a component is put on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentKind {
    /// Implements GPUI's `IntoElement` (usually through `RenderOnce`): built in `render` and
    /// passed as a child, e.g. `.child(Button::new("save"))`.
    Element,
    /// Implements GPUI's `Render` only: a stateful view held as an `Entity<T>` created with
    /// `cx.new(..)`, e.g. `PopupMenu`.
    View,
}

/// One component: a public element or view type of `gpui-component` and the ways to configure it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentDoc {
    /// Type name, unique in the catalog, e.g. `Button`.
    pub name: String,
    /// Import path through the Kit facade, e.g. `gpui_kit::component::button::Button`.
    pub path: String,
    pub kind: ComponentKind,
    /// First paragraph of the type's documentation; empty when undocumented.
    pub summary: String,
    /// The type's whole documentation as Markdown; empty when undocumented.
    pub docs: String,
    /// Inherent associated functions that do not take `self` and return `Self`.
    pub constructors: Vec<MethodDoc>,
    /// Inherent methods that take `self` by value and return `Self`: the component's "props".
    pub builders: Vec<MethodDoc>,
    /// Non-blanket trait implementations whose trait is defined in the Kit crates, with the
    /// trait's methods (`Sizable`, `Disableable`, `ButtonVariants`, ...).
    pub traits: Vec<TraitDoc>,
    /// Public enums and structs of the component's own module that its signatures mention.
    pub related: Vec<RelatedDoc>,
    /// Showcases whose subject is this component. Filled at answer time from `gpc-render --list`
    /// when that executable is installed; empty in the catalog file.
    #[serde(default)]
    pub examples: Vec<ShowcaseMeta>,
    /// Ids of the templates whose `uses` name this component: where to see it composed with
    /// others. Filled at answer time; empty in the catalog file.
    #[serde(default)]
    pub templates: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodDoc {
    pub name: String,
    /// Rust signature without the body, e.g. `pub fn label(self, label: impl Into<SharedString>) -> Self`.
    pub signature: String,
    /// First paragraph of the method's documentation; empty when undocumented.
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraitDoc {
    pub name: String,
    /// Import path through the Kit facade.
    pub path: String,
    /// The trait's own methods, required and provided.
    pub methods: Vec<MethodDoc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelatedKind {
    Enum,
    Struct,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedDoc {
    pub name: String,
    pub path: String,
    pub kind: RelatedKind,
    pub summary: String,
    /// Variant names for an enum; empty for a struct.
    pub variants: Vec<String>,
}

/// `component.list` data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentListData {
    pub components: Vec<ComponentSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentSummary {
    pub name: String,
    pub path: String,
    pub kind: ComponentKind,
    pub summary: String,
}

// ---------------------------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchDomain {
    Component,
    Showcase,
    Template,
    Theme,
}

/// `search` data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchData {
    pub query: String,
    /// Candidates that matched in total; `results` is the slice `--limit` allowed.
    pub match_count: usize,
    pub results: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub domain: SearchDomain,
    pub name: String,
    pub summary: String,
    /// Higher is better; comparable only within one response.
    pub score: f32,
    /// The command that prints this entry, e.g. `gpc component Button`.
    pub follow_up: String,
}

// ---------------------------------------------------------------------------------------------
// Showcases and rendering
// ---------------------------------------------------------------------------------------------

/// What a showcase demonstrates. On the wire: `{"component": "Button"}` or
/// `{"template": "settings-page"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    /// Variants and states of one component, by [`ComponentDoc::name`].
    Component(String),
    /// One template mounted with fixture data, by [`TemplateDoc::id`]: the template's usage
    /// example.
    Template(String),
}

/// The serializable part of a showcase (`gc_showcase::Showcase`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowcaseMeta {
    /// Kebab-case, unique, e.g. `button-variants`.
    pub id: String,
    pub title: String,
    pub subject: Subject,
    /// Logical size of the window the showcase is designed for.
    pub width: u32,
    pub height: u32,
    /// The Rust source of the showcase, complete and compilable as a module.
    pub source: String,
}

// ---------------------------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------------------------

/// How a template is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemplateKind {
    /// Fills a window or a main region: an application shell, a settings page.
    Page,
    /// Opened above the window's content and dismissed: a dialog, a command palette.
    Overlay,
    /// A part placed inside a page, with a size of its own along one axis: a find bar, a tab strip.
    Block,
}

/// `template.list` data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateListData {
    pub templates: Vec<TemplateSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSummary {
    pub id: String,
    pub title: String,
    pub kind: TemplateKind,
    pub summary: String,
}

/// `template.detail` data: one template, a single Rust module that depends on `gpui_kit` alone and
/// is copied into an application to be adapted there.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateDoc {
    /// Kebab-case, unique, e.g. `command-palette`.
    pub id: String,
    pub title: String,
    pub kind: TemplateKind,
    /// Module name and file stem the template is written as, e.g. `command_palette`.
    pub module: String,
    /// First paragraph of the module documentation.
    pub summary: String,
    /// The whole module documentation as Markdown: how to mount the template and what to adapt.
    pub docs: String,
    /// [`ComponentDoc::name`] of every catalog component the module's `use` declarations import,
    /// sorted.
    pub uses: Vec<String>,
    /// The module's source, exactly as `template.write` writes it.
    pub source: String,
    /// Showcases whose subject is this template: its usage examples, with fixture data. Filled
    /// from `gpc-render --list` when that executable is installed.
    pub examples: Vec<ShowcaseMeta>,
}

/// `template.write` data: the template's module written into a project.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateWriteData {
    pub id: String,
    /// Module name to declare in the parent module: `mod <module>;`.
    pub module: String,
    /// Absolute path of the file that was written.
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Light,
    Dark,
}

/// `render.list` data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderListData {
    pub showcases: Vec<ShowcaseMeta>,
}

/// `render` data: one showcase drawn off screen into a PNG.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderData {
    pub id: String,
    /// Absolute path of the PNG that was written.
    pub path: String,
    /// Size of the image in pixels (logical size × `scale`).
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub theme: ThemeChoice,
    /// Id of the registered theme, or path of the theme file, the showcase was drawn with;
    /// absent for the Kit's built-in theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Themes
// ---------------------------------------------------------------------------------------------

/// `theme.list` data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeListData {
    pub themes: Vec<ThemeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSummary {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub default: bool,
}

/// `theme.detail` data: one theme, a GPUI Kit theme file (`ThemeSet` JSON) with a light and a dark
/// variant, copied into an application and loaded with the Kit's `ThemeRegistry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDoc {
    /// Kebab-case, unique; the file stem, e.g. `neutral`.
    pub id: String,
    /// The file's `name`.
    pub title: String,
    /// The file's `description`.
    pub summary: String,
    pub author: Option<String>,
    /// Whether this is the theme hosts start with.
    pub default: bool,
    /// UI font family of the light variant.
    pub font_family: String,
    /// Monospace font family of the light variant.
    pub mono_font_family: String,
    /// Corner radius of the light variant, in pixels.
    pub radius: u32,
    /// The file, exactly as `theme.write` writes it.
    pub source: String,
}

/// `theme.write` data: the theme file written into a project.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeWriteData {
    pub id: String,
    /// Absolute path of the file that was written.
    pub path: String,
}

// ---------------------------------------------------------------------------------------------
// Drive: reading and operating a window (docs/DESIGN.md §19)
// ---------------------------------------------------------------------------------------------

/// What kind of window a surface is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceKind {
    /// A showcase mounted off screen for one command.
    Showcase,
    /// A window of a running application.
    Application,
}

/// One window whose meaning can be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceInfo {
    pub kind: SurfaceKind,
    /// The showcase id, or the window's id in its application.
    pub id: String,
    pub title: String,
    /// Logical size of the window.
    pub width: u32,
    pub height: u32,
}

/// `surface.list` data: the windows of a running application.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceListData {
    /// The application's id, as it named itself to the bridge.
    pub app: String,
    /// The active window first.
    pub surfaces: Vec<SurfaceInfo>,
}

/// An action a node offers. Append-only. `press` is AccessKit's `Click`: the control's own action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeAction {
    Press,
    Focus,
    SetValue,
    Increment,
    Decrement,
    Expand,
    Collapse,
    ScrollIntoView,
}

impl NodeAction {
    /// Every action, in declaration order.
    pub const ALL: [NodeAction; 8] = [
        Self::Press,
        Self::Focus,
        Self::SetValue,
        Self::Increment,
        Self::Decrement,
        Self::Expand,
        Self::Collapse,
        Self::ScrollIntoView,
    ];

    /// The wire string, e.g. `setValue`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Press => "press",
            Self::Focus => "focus",
            Self::SetValue => "setValue",
            Self::Increment => "increment",
            Self::Decrement => "decrement",
            Self::Expand => "expand",
            Self::Collapse => "collapse",
            Self::ScrollIntoView => "scrollIntoView",
        }
    }
}

/// The state of a checkbox, a switch or a toggle button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Toggled {
    True,
    False,
    Mixed,
}

/// The number a slider, a progress bar or a number input holds, and its range.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NumericValue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
}

/// One control or piece of text, as assistive technology sees it. A field is present only when
/// the node has it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// Names the node while its element keeps its identity in the running process. Means
    /// nothing in another process: address a node across runs by `id` or `name`.
    #[serde(rename = "ref")]
    pub node_ref: String,
    /// AccessKit's role name in lower camel case (`button`, `textInput`, `checkBox`). Open set.
    pub role: String,
    /// The accessible name: what the control draws, or its label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The author's `accessibility_id`, unique in a surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggled: Option<Toggled>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// Whether this node has the keyboard focus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub focused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric: Option<NumericValue>,
    /// Heading or tree level, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// What a semantic step may ask of this node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<NodeAction>,
    /// `[x, y, width, height]` in logical pixels of the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// What a tree itself shows to be undrivable. Append-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IssueCode {
    /// The node offers `press` or `setValue` and has no name.
    Unnamed,
    /// Another node has the same `id`.
    DuplicateId,
    /// The node's role is a control's and it offers no action.
    Inert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub code: IssueCode,
    #[serde(rename = "ref")]
    pub node_ref: String,
    pub message: String,
}

/// `snapshot` data: the nodes of one drawn frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotData {
    pub surface: SurfaceInfo,
    /// `ref` of the node with the keyboard focus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// The window, or the node the scope's `within` named.
    pub root: Node,
    /// Issues of the whole surface, whatever the scope.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<Issue>,
}

/// How a step names a node: exactly one of `ref`, `id` and `name`; `role` narrows a `name`;
/// `within` restricts the search to the subtree of another target. A target resolves to exactly
/// one node or the step fails. A name matches exactly, or failing that without regard to case.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub node_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Box<Target>>,
}

impl Target {
    pub fn node_ref(node_ref: impl Into<String>) -> Self {
        Self {
            node_ref: Some(node_ref.into()),
            ..Self::default()
        }
    }

    pub fn id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            ..Self::default()
        }
    }

    pub fn name(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }
}

/// The value of a `setValue` step: text, or a number for a node with a numeric value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StepValue {
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerButton {
    #[default]
    Left,
    Right,
    Middle,
}

/// What an `expect` step requires of its target. Every field given must hold.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expected {
    /// `true`: the target matches no node. `false`: it matches one. Checked before the rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absent: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggled: Option<Toggled>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused: Option<bool>,
}

/// The grant a step needs from a surface's policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepClass {
    /// An action the node offers.
    Semantic,
    /// What a hand does: keys, text, the pointer.
    Input,
    /// `wait` and `expect`: nothing reaches the application.
    Control,
}

/// One thing to do. On the wire: `{ "do": "<kind>", … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum Step {
    Press {
        target: Target,
    },
    Focus {
        target: Target,
    },
    SetValue {
        target: Target,
        value: StepValue,
    },
    Increment {
        target: Target,
    },
    Decrement {
        target: Target,
    },
    Expand {
        target: Target,
    },
    Collapse {
        target: Target,
    },
    ScrollIntoView {
        target: Target,
    },
    /// Keystrokes to the focus, in GPUI's syntax (`secondary-s`, `enter`); a sequence is
    /// separated by spaces.
    Key {
        keys: String,
    },
    /// Text to the focus, as an input method commits it.
    Type {
        text: String,
    },
    /// A pointer press and release at the node's centre.
    Click {
        target: Target,
        #[serde(default)]
        button: PointerButton,
        /// 2 is a double click.
        #[serde(default = "one")]
        count: u32,
        /// Modifiers held, in GPUI's syntax joined by `-` (`shift`, `secondary-shift`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        modifiers: Option<String>,
    },
    /// Moves the pointer to the node's centre.
    Hover {
        target: Target,
    },
    /// A wheel event over the node, in logical pixels.
    Scroll {
        target: Target,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
    },
    /// Press at one node's centre, move, release at the other's.
    Drag {
        from: Target,
        to: Target,
    },
    /// Lets time pass: simulated off screen, real in an application.
    Wait {
        ms: u64,
    },
    /// Fails with `ERR_EXPECTATION_FAILED` unless the target reads as given.
    Expect {
        target: Target,
        #[serde(flatten)]
        expected: Expected,
    },
}

fn one() -> u32 {
    1
}

impl Step {
    /// The wire value of `do`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Press { .. } => "press",
            Self::Focus { .. } => "focus",
            Self::SetValue { .. } => "setValue",
            Self::Increment { .. } => "increment",
            Self::Decrement { .. } => "decrement",
            Self::Expand { .. } => "expand",
            Self::Collapse { .. } => "collapse",
            Self::ScrollIntoView { .. } => "scrollIntoView",
            Self::Key { .. } => "key",
            Self::Type { .. } => "type",
            Self::Click { .. } => "click",
            Self::Hover { .. } => "hover",
            Self::Scroll { .. } => "scroll",
            Self::Drag { .. } => "drag",
            Self::Wait { .. } => "wait",
            Self::Expect { .. } => "expect",
        }
    }

    /// The action a semantic step asks of its node.
    pub fn action(&self) -> Option<NodeAction> {
        Some(match self {
            Self::Press { .. } => NodeAction::Press,
            Self::Focus { .. } => NodeAction::Focus,
            Self::SetValue { .. } => NodeAction::SetValue,
            Self::Increment { .. } => NodeAction::Increment,
            Self::Decrement { .. } => NodeAction::Decrement,
            Self::Expand { .. } => NodeAction::Expand,
            Self::Collapse { .. } => NodeAction::Collapse,
            Self::ScrollIntoView { .. } => NodeAction::ScrollIntoView,
            _ => return None,
        })
    }

    pub fn class(&self) -> StepClass {
        match self {
            Self::Wait { .. } | Self::Expect { .. } => StepClass::Control,
            Self::Key { .. }
            | Self::Type { .. }
            | Self::Click { .. }
            | Self::Hover { .. }
            | Self::Scroll { .. }
            | Self::Drag { .. } => StepClass::Input,
            _ => StepClass::Semantic,
        }
    }
}

/// What a step did: the node it addressed, read after the window settled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepOutcome {
    /// Position of the step in the request, from 0.
    pub index: usize,
    /// The step's `do`.
    #[serde(rename = "do")]
    pub kind: String,
    /// The addressed node without its children; absent for a step without a target, and when
    /// the node is gone after the step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<Node>,
}

/// `act` data: what the steps did and the surface they left.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActData {
    pub surface: SurfaceInfo,
    pub steps: Vec<StepOutcome>,
    /// The surface after the last step.
    pub snapshot: SnapshotData,
    /// The picture of that state, when one was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render: Option<RenderData>,
}

/// Which part of a surface a snapshot returns.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    /// Return this node's subtree instead of the window's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Target>,
    /// Leave out nodes that offer no action and have no name, keeping their descendants.
    #[serde(default, skip_serializing_if = "is_false")]
    pub interactive: bool,
}

/// A request to the driver of a running application: one JSON document per line. The answer is
/// the [`Envelope`] (`surface.list`, `snapshot`, `act`) or the [`ErrorEnvelope`] the command
/// would print.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum DriveRequest {
    /// The application's windows.
    Surfaces,
    Snapshot {
        /// A [`SurfaceInfo::id`]; the active window when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        surface: Option<String>,
        #[serde(default)]
        scope: Scope,
    },
    Act {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        surface: Option<String>,
        steps: Vec<Step>,
        #[serde(default)]
        scope: Scope,
    },
}

// ---------------------------------------------------------------------------------------------
// Capability manifest
// ---------------------------------------------------------------------------------------------

/// `manifest` data: every command an agent can run, so it never has to scrape `--help`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub kit_version: String,
    /// Built-in commands first, then external commands, each group sorted by name.
    pub commands: Vec<CommandManifest>,
    /// Every [`ErrorCode`] wire string.
    pub error_codes: Vec<String>,
}

/// One command. An external command (`gpc-<name>`) prints exactly this, as JSON, for
/// `gpc-<name> describe`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandManifest {
    pub name: String,
    pub description: String,
    pub arguments: Vec<ArgumentManifest>,
    pub options: Vec<OptionManifest>,
    /// Whether the command accepts `--json`.
    pub json: bool,
    pub response_types: Vec<ResponseType>,
    pub examples: Vec<String>,
    pub exit_codes: Vec<ExitCodeDoc>,
    /// True when a `gpc-<name>` executable serves the command.
    pub external: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArgumentManifest {
    pub name: String,
    pub required: bool,
    pub variadic: bool,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptionType {
    Boolean,
    String,
    Number,
    Enum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionManifest {
    /// As typed, e.g. `--limit <n>`.
    pub flag: String,
    #[serde(rename = "type")]
    pub kind: OptionType,
    /// Allowed values for [`OptionType::Enum`]; empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitCodeDoc {
    pub code: i32,
    pub when: String,
}
