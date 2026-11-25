//! Kit colour pickers: `ColorPicker` as a swatch button, with a label, and as an icon button,
//! then `ColorSelect`, the same picker drawn as a framed field, with a value and empty with a
//! placeholder. Every picker owns a `ColorPickerState` and offers the theme's palette as its
//! featured colours; clicking one opens the palette and HSLA editor, and the column on the
//! right reads the chosen colour back as hex.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::color_picker::{
    ColorPicker, ColorPickerEvent, ColorPickerState, ColorSelect,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Colorize as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, Hsla, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct ColorPickerStates {
    swatch: Entity<ColorPickerState>,
    labelled: Entity<ColorPickerState>,
    icon: Entity<ColorPickerState>,
    field: Entity<ColorPickerState>,
    empty: Entity<ColorPickerState>,
}

impl ColorPickerStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = cx.theme();
        let (blue, green, magenta, yellow) = (theme.blue, theme.green, theme.magenta, theme.yellow);
        let mut picker = |value: Option<Hsla>| {
            let state = cx.new(|cx| {
                let state = ColorPickerState::new(window, cx);
                match value {
                    Some(value) => state.default_value(value),
                    None => state,
                }
            });
            cx.subscribe(&state, |_, _, _: &ColorPickerEvent, cx| cx.notify())
                .detach();
            state
        };
        Self {
            swatch: picker(Some(blue)),
            labelled: picker(Some(green)),
            icon: picker(Some(magenta)),
            field: picker(Some(yellow)),
            empty: picker(None),
        }
    }
}

/// The theme's named hues, offered at the top of every palette.
fn featured(cx: &App) -> Vec<Hsla> {
    let theme = cx.theme();
    vec![
        theme.red,
        theme.yellow,
        theme.green,
        theme.cyan,
        theme.blue,
        theme.magenta,
    ]
}

/// One labelled row: the label, the picker, then the colour it holds.
fn row(
    label: &'static str,
    picker: impl IntoElement,
    state: &Entity<ColorPickerState>,
    cx: &App,
) -> Div {
    let muted = cx.theme().muted_foreground;
    let value: SharedString = state.read(cx).value().map_or("No colour".into(), |color| {
        format!("= {}", color.to_hex()).into()
    });
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(div().w_48().flex_none().child(picker))
        .child(div().text_sm().text_color(muted).child(value))
}

impl Render for ColorPickerStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = featured(cx);
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Swatch",
                    ColorPicker::new(&self.swatch)
                        .featured_colors(colors.clone())
                        .accessibility_label("Link colour"),
                    &self.swatch,
                    cx,
                ))
                .child(row(
                    "Label",
                    ColorPicker::new(&self.labelled)
                        .featured_colors(colors.clone())
                        .label("Accent"),
                    &self.labelled,
                    cx,
                ))
                .child(row(
                    "Icon",
                    ColorPicker::new(&self.icon)
                        .featured_colors(colors.clone())
                        .icon(IconName::Palette)
                        .accessibility_label("Highlight colour"),
                    &self.icon,
                    cx,
                ))
                .child(row(
                    "Field",
                    ColorSelect::new(&self.field)
                        .featured_colors(colors.clone())
                        .accessibility_label("Label colour"),
                    &self.field,
                    cx,
                ))
                .child(row(
                    "Placeholder",
                    ColorSelect::new(&self.empty)
                        .featured_colors(colors)
                        .placeholder("Pick a colour"),
                    &self.empty,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ColorPickerStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "color-picker-states",
        title: "Color picker",
        subject: Subject::Component("ColorPicker"),
        size: (480, 280),
        source: include_str!("color_picker_states.rs"),
        build,
    }
}
