//! Settings form: settings that apply as they change, each bound to a typed value with a default.
//! A row whose value differs from its default shows a dot and a reset button that names the
//! default it restores; the header counts the modified settings and holds Reset All, which says
//! why it is disabled while every setting is at its default.
//!
//! The form owns the values: plain [`Setting`] descriptors go in; every edit, reset and Reset All
//! comes out as a [`SettingsFormEvent`]. A reset puts the default back into the row's control too.
//! Text that is not a value yet changes nothing while it is typed: a half-typed number, or a
//! number outside the range (`1` may be on its way to `12`). When the
//! input loses the focus or Enter is pressed, a number outside the range applies clamped, and the
//! input shows the value that applies. [`is_modified`] decides the dot. For pages saved with a
//! button instead, see the `settings-page` template.
//!
//! # Use
//!
//! ```ignore
//! let settings = vec![Setting {
//!     id: "font-size".into(),
//!     title: "Font size".into(),
//!     description: "Size of the editor text in pixels.".into(),
//!     kind: SettingKind::Number { min: 8., max: 32., step: 1. },
//!     default: SettingValue::Number(14.),
//!     value: SettingValue::Number(config.font_size),
//! }];
//! let form = cx.new(|cx| SettingsForm::new("Editor", settings, window, cx));
//! cx.subscribe(&form, |this, _, event: &SettingsFormEvent, cx| match event {
//!     SettingsFormEvent::Changed { id, value } => this.store(id, value.clone(), cx),
//!     SettingsFormEvent::Reset { id } => this.store_default(id, cx),
//!     SettingsFormEvent::ResetAll => this.store_all_defaults(cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a dialog body, a column):
//! div().size_full().child(form.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - [`Setting`]: one per setting, `default` from the application's default configuration.
//! - [`SettingKind`]: a new kind (a list, a colour) needs its control in `new` and `control`, its
//!   text in [`parse_input`], [`settle_input`] and `value_text`, and its reset in `restore`.
//! - `CONTROL_WIDTH`, `NUMBER_WIDTH` (in rems, so they follow the theme's type size), `RESET`,
//!   `RESET_ALL`, `ALL_DEFAULT`, `MODIFIED`, [`default_label`]: geometry and wording.
//!
//! # Keys
//!
//! Tab moves between the controls, each row's reset button and Reset All; a disabled Reset All is
//! skipped. Up and Down step a number input; values apply as they change. Enter or leaving a
//! number input clamps what was typed to the range.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, NumberInput};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, IndexPath, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StyleRefinement, Styled as _, Subscription, Window, div, rems,
};

/// The width of a dropdown or a text input, in rems.
const CONTROL_WIDTH: f32 = 10.5;
/// The width of a number input with its steppers, in rems.
const NUMBER_WIDTH: f32 = 7.5;
const RESET: &str = "Reset to default";
const RESET_ALL: &str = "Reset All";
const ALL_DEFAULT: &str = "Every setting is at its default.";
const MODIFIED: &str = "modified";
const ON: &str = "On";
const OFF: &str = "Off";
const EMPTY: &str = "empty";

/// A setting's value.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    /// An index into the options of [`SettingKind::Choice`].
    Choice(usize),
    Number(f64),
    Text(SharedString),
}

/// The control a setting is edited with; it fixes the [`SettingValue`] variant.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingKind {
    /// A switch over [`SettingValue::Bool`].
    Switch,
    /// A dropdown of these labels over [`SettingValue::Choice`].
    Choice(Vec<SharedString>),
    /// A number input with step buttons over [`SettingValue::Number`], clamped to `min..=max`.
    Number { min: f64, max: f64, step: f64 },
    /// A single-line input over [`SettingValue::Text`].
    Text { placeholder: SharedString },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// Comes back in the events.
    pub id: SharedString,
    pub title: SharedString,
    pub description: SharedString,
    pub kind: SettingKind,
    pub default: SettingValue,
    pub value: SettingValue,
}

pub enum SettingsFormEvent {
    /// The user changed a setting to `value`.
    Changed {
        id: SharedString,
        value: SettingValue,
    },
    /// A row's reset button put the setting back to its default.
    Reset { id: SharedString },
    /// Reset All put every modified setting back to its default.
    ResetAll,
}

/// Whether `setting` differs from its default: the row shows its reset button.
pub fn is_modified(setting: &Setting) -> bool {
    setting.value != setting.default
}

/// How many of `settings` differ from their defaults: the header's count.
pub fn modified_count(settings: &[Setting]) -> usize {
    settings
        .iter()
        .filter(|setting| is_modified(setting))
        .count()
}

/// The value an input's `text` stands for while it is typed: a number within the kind's range, or
/// the text itself. `None` for text that is not a value yet, which changes nothing: `""`, `"-"`,
/// `"1e"` in a number input, or a number outside the range (`"1"` may be on its way to `"12"`).
pub fn parse_input(kind: &SettingKind, text: &str) -> Option<SettingValue> {
    match kind {
        SettingKind::Number { min, max, .. } => parse_number(text)
            .filter(|number| (*min..=*max).contains(number))
            .map(SettingValue::Number),
        SettingKind::Text { .. } => Some(SettingValue::Text(text.to_owned().into())),
        SettingKind::Switch | SettingKind::Choice(_) => None,
    }
}

/// The value an input settles on when it loses the focus or Enter is pressed: a typed number
/// clamped to the kind's range, the text itself, or `current` for text that is not a number.
pub fn settle_input(kind: &SettingKind, text: &str, current: &SettingValue) -> SettingValue {
    match kind {
        SettingKind::Number { min, max, .. } => parse_number(text)
            .map(|number| SettingValue::Number(number.clamp(*min, *max)))
            .unwrap_or_else(|| current.clone()),
        SettingKind::Text { .. } => SettingValue::Text(text.to_owned().into()),
        SettingKind::Switch | SettingKind::Choice(_) => current.clone(),
    }
}

fn parse_number(text: &str) -> Option<f64> {
    (text.trim().parse::<f64>().ok()).filter(|number| number.is_finite())
}

/// The text an input shows for `value` (`f64`'s `Display` writes `14.0` as `14`).
fn value_text(value: &SettingValue) -> SharedString {
    match value {
        SettingValue::Number(n) => n.to_string().into(),
        SettingValue::Text(text) => text.clone(),
        SettingValue::Bool(_) | SettingValue::Choice(_) => SharedString::default(),
    }
}

/// How a row's reset button names `setting`'s default: `On` or `Off`, the option's label, the
/// number, the text in quotes, or `empty`.
pub fn default_label(setting: &Setting) -> SharedString {
    match (&setting.default, &setting.kind) {
        (SettingValue::Bool(on), _) => (if *on { ON } else { OFF }).into(),
        (SettingValue::Choice(choice), SettingKind::Choice(options)) => {
            options.get(*choice).cloned().unwrap_or_default()
        }
        (SettingValue::Text(text), _) if text.is_empty() => EMPTY.into(),
        (SettingValue::Text(text), _) => format!("“{text}”").into(),
        (value, _) => value_text(value),
    }
}

/// The stateful part of a row's control.
enum Control {
    Switch,
    Input(Entity<InputState>),
    Select(Entity<SelectState<Vec<SharedString>>>),
}

pub struct SettingsForm {
    title: SharedString,
    settings: Vec<Setting>,
    controls: Vec<Control>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SettingsFormEvent> for SettingsForm {}

impl SettingsForm {
    pub fn new(
        title: impl Into<SharedString>,
        settings: Vec<Setting>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mut controls, mut subscriptions) = (Vec::new(), Vec::new());
        for (ix, setting) in settings.iter().enumerate() {
            controls.push(match &setting.kind {
                SettingKind::Switch => Control::Switch,
                SettingKind::Choice(options) => {
                    let selected = match setting.value {
                        SettingValue::Choice(choice) => Some(IndexPath::new(choice)),
                        _ => None,
                    };
                    let state =
                        cx.new(|cx| SelectState::new(options.clone(), selected, window, cx));
                    subscriptions.push(cx.subscribe(
                        &state,
                        move |this, _, event: &SelectEvent<Vec<SharedString>>, cx| {
                            if let SelectEvent::Confirm(Some(label)) = event
                                && let SettingKind::Choice(options) = &this.settings[ix].kind
                                && let Some(choice) = options.iter().position(|o| o == label)
                            {
                                this.change(ix, SettingValue::Choice(choice), cx);
                            }
                        },
                    ));
                    Control::Select(state)
                }
                kind => {
                    let text = value_text(&setting.value);
                    let state = cx.new(|cx| {
                        let state = InputState::new(window, cx).default_value(text);
                        match kind {
                            SettingKind::Number { min, max, step } => {
                                state.step(*step).min(*min).max(*max)
                            }
                            SettingKind::Text { placeholder } => {
                                state.placeholder(placeholder.clone())
                            }
                            SettingKind::Switch | SettingKind::Choice(_) => state,
                        }
                    });
                    subscriptions.push(cx.subscribe_in(
                        &state,
                        window,
                        move |this, input, event: &InputEvent, window, cx| match event {
                            InputEvent::Change => {
                                let text = input.read(cx).value();
                                if let Some(value) = parse_input(&this.settings[ix].kind, &text) {
                                    this.change(ix, value, cx);
                                }
                            }
                            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                                this.settle(ix, input, window, cx)
                            }
                            InputEvent::Focus => {}
                        },
                    ));
                    Control::Input(state)
                }
            });
        }
        Self {
            title: title.into(),
            settings,
            controls,
            _subscriptions: subscriptions,
        }
    }

    fn change(&mut self, ix: usize, value: SettingValue, cx: &mut Context<Self>) {
        let setting = &mut self.settings[ix];
        if setting.value != value {
            setting.value = value.clone();
            let id = setting.id.clone();
            cx.emit(SettingsFormEvent::Changed { id, value });
            cx.notify();
        }
    }

    /// Apply what input `ix` holds as [`settle_input`] reads it, and show that value in the input.
    fn settle(
        &mut self,
        ix: usize,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = input.read(cx).value();
        let setting = &self.settings[ix];
        let value = settle_input(&setting.kind, &text, &setting.value);
        let shown = value_text(&value);
        if shown != text {
            input.update(cx, |input, cx| input.set_value(shown, window, cx));
        }
        self.change(ix, value, cx);
    }

    /// Put setting `ix` back to its default, in the value and in its control, without emitting
    /// the control's change; `false` when it already was.
    fn restore(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let setting = &mut self.settings[ix];
        if !is_modified(setting) {
            return false;
        }
        setting.value = setting.default.clone();
        match (&self.controls[ix], &setting.value) {
            (Control::Input(input), value) => {
                let text = value_text(value);
                input.update(cx, |input, cx| input.set_value(text, window, cx));
            }
            (Control::Select(select), SettingValue::Choice(choice)) => {
                let index = Some(IndexPath::new(*choice));
                select.update(cx, |select, cx| {
                    select.set_selected_index(index, window, cx)
                });
            }
            _ => {}
        }
        cx.notify();
        true
    }

    fn reset(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.restore(ix, window, cx) {
            let id = self.settings[ix].id.clone();
            cx.emit(SettingsFormEvent::Reset { id });
        }
    }

    fn reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut any = false;
        for ix in 0..self.settings.len() {
            any |= self.restore(ix, window, cx);
        }
        if any {
            cx.emit(SettingsFormEvent::ResetAll);
        }
    }

    fn control(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let setting = &self.settings[ix];
        match (&self.controls[ix], &setting.kind) {
            (Control::Switch, _) => Switch::new(("setting-switch", ix))
                .checked(setting.value == SettingValue::Bool(true))
                .accessibility_label(setting.title.clone())
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    this.change(ix, SettingValue::Bool(*on), cx)
                }))
                .into_any_element(),
            (Control::Select(select), _) => (div().w(rems(CONTROL_WIDTH)))
                .child(
                    Select::new(select)
                        .small()
                        .accessibility_label(setting.title.clone()),
                )
                .into_any_element(),
            (Control::Input(input), SettingKind::Number { .. }) => (div().w(rems(NUMBER_WIDTH)))
                .child(
                    NumberInput::new(input)
                        .small()
                        .accessibility_label(setting.title.clone()),
                )
                .into_any_element(),
            (Control::Input(input), _) => (div().w(rems(CONTROL_WIDTH)))
                .child(Input::new(input).small().aria_label(setting.title.clone()))
                .into_any_element(),
        }
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, mark, border) = (theme.muted_foreground, theme.foreground, theme.border);
        let setting = &self.settings[ix];
        let modified = is_modified(setting);
        let reset = modified.then(|| {
            // Named after its row, so each reset button is told apart; the tooltip, also its
            // description, says what it restores.
            Button::new(("setting-reset", ix))
                .ghost()
                .xsmall()
                .icon(IconName::Undo2)
                .accessibility_label(format!("Reset {}", setting.title))
                .tooltip(format!("{RESET}: {}", default_label(setting)))
                .on_click(cx.listener(move |this, _, window, cx| this.reset(ix, window, cx)))
        });
        // The dot is a shape beside the title, not a colour change of it.
        let title = (h_flex().gap_1p5().text_sm().font_weight(FontWeight::MEDIUM))
            .child(setting.title.clone())
            .when(modified, |title| {
                title.child(div().flex_none().size_1p5().rounded_full().bg(mark))
            });
        let description = (div().text_xs().text_color(muted)).child(setting.description.clone());
        h_flex()
            .gap_4()
            .py_3()
            .when(ix > 0, |row| row.border_t_1().border_color(border))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(title)
                    .child(description),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    // The reset button's slot is kept, so the control does not move.
                    .child(div().size_6().flex_none().children(reset))
                    .child(self.control(ix, cx)),
            )
    }
}

impl Render for SettingsForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = modified_count(&self.settings);
        let rows: Vec<Div> = (0..self.settings.len())
            .map(|ix| self.row(ix, cx))
            .collect();
        let title = (div().text_lg().font_weight(FontWeight::SEMIBOLD)).child(self.title.clone());
        let count_tag = (count > 0).then(|| {
            (Tag::secondary().small().rounded_full()).child(format!("{count} {MODIFIED}"))
        });
        v_flex()
            .size_full()
            .gap_4()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_between()
                    .child(h_flex().gap_2().child(title).children(count_tag))
                    .child(
                        Button::new("settings-reset-all")
                            .outline()
                            .small()
                            .icon(IconName::Undo2)
                            .label(RESET_ALL)
                            .disabled(count == 0)
                            .when(count == 0, |button| button.tooltip(ALL_DEFAULT))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.reset_all(window, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .id("settings-form-body")
                    .flex_1()
                    .min_h_0()
                    .child(
                        GroupBox::new()
                            .outline()
                            // Rows bring their own spacing and separators.
                            .content_style(StyleRefinement::default().gap_0().py_1())
                            .children(rows),
                    )
                    .overflow_y_scrollbar(),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        Setting, SettingKind, SettingValue, default_label, is_modified, modified_count,
        parse_input, settle_input, value_text,
    };

    const NUMBER: SettingKind = SettingKind::Number {
        min: 8.,
        max: 32.,
        step: 1.,
    };

    fn setting(kind: SettingKind, default: SettingValue, value: SettingValue) -> Setting {
        let (id, title, description) = ("id".into(), "Title".into(), "".into());
        Setting {
            id,
            title,
            description,
            kind,
            default,
            value,
        }
    }

    #[test]
    fn a_reset_button_names_the_default_it_restores() {
        use SettingValue::{Bool, Choice, Number, Text};
        let label = |kind, default| default_label(&setting(kind, default, Bool(true)));
        assert_eq!(label(SettingKind::Switch, Bool(false)), "Off");
        assert_eq!(label(SettingKind::Switch, Bool(true)), "On");
        let choice = SettingKind::Choice(vec!["System".into(), "Light".into()]);
        assert_eq!(label(choice, Choice(1)), "Light");
        assert_eq!(label(NUMBER, Number(14.)), "14");
        let text = || SettingKind::Text {
            placeholder: "Guest".into(),
        };
        assert_eq!(label(text(), Text("".into())), "empty");
        assert_eq!(label(text(), Text("Ada".into())), "“Ada”");
    }

    #[test]
    fn a_setting_is_modified_when_its_value_differs_from_its_default() {
        use SettingValue::{Bool, Number};
        let settings = [
            setting(SettingKind::Switch, Bool(false), Bool(true)),
            setting(NUMBER, Number(14.), Number(14.)),
            setting(NUMBER, Number(14.), Number(14.5)),
            setting(SettingKind::Switch, Bool(true), Bool(true)),
        ];
        let modified: Vec<bool> = settings.iter().map(is_modified).collect();
        assert_eq!(modified, [true, false, true, false]);
        assert_eq!(modified_count(&settings), 2);
    }

    #[test]
    fn numbers_apply_while_typed_only_within_the_range() {
        for text in [
            "", " ", "-", "1e", ".", "NaN", "inf", "1e400", "12px", "1", "40", "-3",
        ] {
            assert_eq!(parse_input(&NUMBER, text), None, "{text:?}");
        }
        let number = |text| parse_input(&NUMBER, text);
        assert_eq!(number(" 12 "), Some(SettingValue::Number(12.)));
        assert_eq!(number("8"), Some(SettingValue::Number(8.)));
        assert_eq!(number("32"), Some(SettingValue::Number(32.)));
        assert_eq!(number("12.5"), Some(SettingValue::Number(12.5)));
    }

    #[test]
    fn a_settled_number_is_clamped_and_other_text_keeps_the_value() {
        let current = SettingValue::Number(16.);
        let settle = |text| settle_input(&NUMBER, text, &current);
        assert_eq!(settle("40"), SettingValue::Number(32.));
        assert_eq!(settle("3"), SettingValue::Number(8.));
        assert_eq!(settle(" 12.5 "), SettingValue::Number(12.5));
        for text in ["", "-", "1e", "12px", "inf"] {
            assert_eq!(settle(text), current, "{text:?}");
        }
        let text = SettingKind::Text {
            placeholder: "Guest".into(),
        };
        assert_eq!(
            settle_input(&text, "Ada", &SettingValue::Text("".into())),
            SettingValue::Text("Ada".into())
        );
    }

    #[test]
    fn inputs_show_whole_numbers_without_a_fraction() {
        assert_eq!(value_text(&SettingValue::Number(14.)), "14");
        assert_eq!(value_text(&SettingValue::Number(1.25)), "1.25");
    }
}
