//! A two-column frontmatter table and its independently renderable value cells.
//! The host describes one node at a time, borrowing the original value tree.

use gpui_kit::component::{Theme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

/// The presentation of one property. Lists and maps retain their source order.
pub enum Value<'a, T> {
    Inline(&'a str),
    Null,
    List(&'a [T]),
    Map(&'a [(String, T)]),
}

/// Adapt a host's property model and scalar interactions to the table layout.
pub trait Renderer {
    type Data;

    fn theme(&self) -> &Theme;
    fn value(data: &Self::Data) -> Value<'_, Self::Data>;

    /// Whether to wrap the inline values of this key in chips.
    fn chips(_key: &str, count: usize) -> bool {
        count > 1
    }

    /// Add content and any interactions to the styled scalar. `path` identifies the
    /// cell (row, then nested indices separated by `-`); `ix` is its inline item index.
    fn scalar(&self, item: Div, _path: &str, _ix: usize, text: &str) -> AnyElement {
        item.child(text.to_owned()).into_any_element()
    }

    /// Render a titled table with dimmed keys and wrapping values.
    fn table<'a>(
        &self,
        title: impl Into<SharedString>,
        entries: impl IntoIterator<Item = (&'a str, &'a Self::Data)>,
    ) -> AnyElement
    where
        Self::Data: 'a,
    {
        let theme = self.theme();
        let rows = entries.into_iter().enumerate().map(|(row, (key, value))| {
            h_flex()
                .w_full()
                .items_start()
                .gap_3()
                .child(
                    div()
                        .w(px(120.))
                        .flex_shrink_0()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(key.to_owned()),
                )
                .child(self.property(&row.to_string(), key, value))
        });
        v_flex()
            .w_full()
            .gap_1()
            .px_3()
            .py_2()
            .text_sm()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(title.into()),
            )
            .children(rows)
            .into_any_element()
    }

    /// Number of rows for a value that needs its own indented block. Hosts can
    /// use the same classification for a disclosure without building its children.
    fn nested_len(&self, data: &Self::Data) -> Option<usize> {
        match Self::value(data) {
            Value::Map(entries) if !entries.is_empty() => Some(entries.len()),
            Value::List(items) if !all_inline::<Self>(items) => Some(items.len()),
            _ => None,
        }
    }

    /// Render one cell. Null and empty collections show a dash; lists of inline
    /// values wrap together, while other lists and maps have a row per child.
    fn property(&self, path: &str, key: &str, data: &Self::Data) -> AnyElement {
        let theme = self.theme();
        let cell = || h_flex().flex_1().min_w_0().flex_wrap().gap_1();
        match Self::value(data) {
            Value::Null | Value::List([]) | Value::Map([]) => cell()
                .text_color(theme.muted_foreground)
                .child("—")
                .into_any_element(),
            Value::Inline(text) => cell()
                .child(self.property_item(path, 0, Self::chips(key, 1), text))
                .into_any_element(),
            Value::List(items) if all_inline::<Self>(items) => {
                let chips = Self::chips(key, items.len());
                let items = items.iter().enumerate().map(|(ix, item)| {
                    let Value::Inline(text) = Self::value(item) else {
                        unreachable!("all_inline checked every item")
                    };
                    self.property_item(path, ix, chips, text)
                });
                cell().children(items).into_any_element()
            }
            Value::List(items) => {
                let rows = items.iter().enumerate().map(|(ix, item)| {
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_1()
                        .child(div().text_color(theme.muted_foreground).child("-"))
                        .child(self.property(&format!("{path}-{ix}"), key, item))
                });
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .children(rows)
                    .into_any_element()
            }
            Value::Map(entries) => {
                let rows = entries.iter().enumerate().map(|(ix, (name, value))| {
                    let label = div()
                        .flex_shrink_0()
                        .max_w(px(120.))
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(format!("{name}:"));
                    let nested = self.nested_len(value).is_some();
                    let value = self.property(&format!("{path}-{ix}"), name, value);
                    if nested {
                        v_flex()
                            .w_full()
                            .gap_0p5()
                            .child(label)
                            .child(h_flex().w_full().pl_3().child(value))
                    } else {
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap_1()
                            .child(label)
                            .child(value)
                    }
                });
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .children(rows)
                    .into_any_element()
            }
        }
    }

    /// Render one inline item, optionally as a chip, without a cell wrapper.
    fn property_item(&self, path: &str, ix: usize, chip: bool, text: &str) -> AnyElement {
        let theme = self.theme();
        let item = div().min_w_0().when(chip, |item| {
            item.px_1p5()
                .rounded(theme.radius)
                .bg(theme.muted)
                .text_color(theme.foreground)
        });
        self.scalar(item, path, ix, text)
    }
}

fn all_inline<R: Renderer + ?Sized>(items: &[R::Data]) -> bool {
    items
        .iter()
        .all(|item| matches!(R::value(item), Value::Inline(_)))
}
