//! The showcase registry. One module per showcase under [`showcases`]; [`all`] lists them in
//! display order and is the `gc_showcase::Registry` hosts receive.

use gc_showcase::Showcase;

pub mod showcases;

/// Every showcase, in display order. Ids are unique.
pub fn all() -> Vec<Showcase> {
    vec![
        showcases::smoke::showcase(),
        showcases::button_variants::showcase(),
        showcases::input_basic::showcase(),
        showcases::form_controls::showcase(),
        showcases::tag_variants::showcase(),
        showcases::settings_page::showcase(),
    ]
}
