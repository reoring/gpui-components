//! The showcase registry. One module per showcase under [`showcases`]; [`all`] lists them in
//! display order and is the `gc_showcase::Registry` hosts receive. [`component_categories`]
//! groups the components the showcases are about, for hosts that browse them by kind.

use gc_showcase::Showcase;

pub mod showcases;

/// Every showcase, in display order. Ids are unique.
pub fn all() -> Vec<Showcase> {
    vec![
        showcases::button_variants::showcase(),
        showcases::smoke::showcase(),
        showcases::input_basic::showcase(),
        showcases::form_controls::showcase(),
        showcases::tag_variants::showcase(),
        showcases::quartz_controls::showcase(),
        showcases::settings_page::showcase(),
        showcases::app_shell::showcase(),
        showcases::app_shell_rail::showcase(),
        showcases::app_shell_detail::showcase(),
        showcases::app_shell_search::showcase(),
        showcases::app_shell_home::showcase(),
        showcases::app_shell_dock::showcase(),
        showcases::tab_strip::showcase(),
        showcases::find_bar::showcase(),
        showcases::find_bar_empty::showcase(),
        showcases::find_bar_searching::showcase(),
        showcases::command_palette::showcase(),
        showcases::command_palette_query::showcase(),
        showcases::confirm_dialog::showcase(),
        showcases::confirm_dialog_danger::showcase(),
        showcases::form_dialog::showcase(),
        showcases::review_dialog::showcase(),
        showcases::review_dialog_long::showcase(),
        showcases::review_dialog_reading::showcase(),
        showcases::review_dialog_unavailable::showcase(),
        showcases::review_dialog_blocked::showcase(),
        showcases::review_dialog_delete::showcase(),
        showcases::review_dialog_scale::showcase(),
        showcases::review_dialog_invalid::showcase(),
        showcases::review_dialog_inputs::showcase(),
        showcases::chat_panel::showcase(),
        showcases::chat_panel_busy::showcase(),
        showcases::chat_panel_empty::showcase(),
        showcases::qa_thread::showcase(),
        showcases::qa_thread_working::showcase(),
        showcases::qa_thread_sources::showcase(),
        showcases::welcome_page::showcase(),
        showcases::data_table_page::showcase(),
        showcases::data_table_page_filtered::showcase(),
        showcases::file_tree::showcase(),
        showcases::file_tree_filtered::showcase(),
        showcases::kanban_board::showcase(),
        showcases::notification_center::showcase(),
        showcases::notification_center_empty::showcase(),
        showcases::sign_in_page::showcase(),
        showcases::sign_in_page_error::showcase(),
        showcases::dashboard_page::showcase(),
        showcases::master_detail::showcase(),
        showcases::master_detail_empty::showcase(),
        showcases::empty_and_error_states::showcase(),
        showcases::empty_and_error_states_loading::showcase(),
        showcases::profile_page::showcase(),
        showcases::shortcuts_page::showcase(),
        showcases::shortcuts_page_filtered::showcase(),
        showcases::icon_picker::showcase(),
        showcases::icon_picker_query::showcase(),
        showcases::about_dialog::showcase(),
        showcases::settings_form::showcase(),
        showcases::live_table::showcase(),
        showcases::live_table_100k::showcase(),
        showcases::live_table_every_queue::showcase(),
        showcases::live_table_tones::showcase(),
        showcases::live_table_long_names::showcase(),
        showcases::live_table_beside_panel::showcase(),
        showcases::live_table_pods_beside_panel::showcase(),
        showcases::live_table_pods_wide::showcase(),
        showcases::live_table_links::showcase(),
        showcases::live_table_narrow::showcase(),
        showcases::live_table_dragged::showcase(),
        showcases::live_table_loading::showcase(),
        showcases::live_table_empty::showcase(),
        showcases::live_table_no_match::showcase(),
        showcases::detail_panel::showcase(),
        showcases::detail_panel_long::showcase(),
        showcases::detail_panel_pending::showcase(),
        showcases::detail_panel_unreadable::showcase(),
        showcases::detail_panel_commands::showcase(),
        showcases::detail_panel_destructive::showcase(),
        showcases::nav_list::showcase(),
        showcases::nav_list_filtered::showcase(),
        showcases::nav_list_compact::showcase(),
        showcases::connection_list::showcase(),
        showcases::connection_list_empty::showcase(),
        showcases::list_toolbar::showcase(),
        showcases::list_toolbar_loading::showcase(),
        showcases::list_toolbar_failed::showcase(),
        showcases::list_toolbar_narrow::showcase(),
        showcases::list_toolbar_unscoped::showcase(),
        showcases::page_header::showcase(),
        showcases::page_header_notice::showcase(),
        showcases::page_header_narrow::showcase(),
        showcases::page_header_actions::showcase(),
        showcases::theme_menu::showcase(),
        showcases::property_sheet::showcase(),
        showcases::property_sheet_minimal::showcase(),
        showcases::property_sheet_values::showcase(),
        showcases::code_view::showcase(),
        showcases::code_view_large::showcase(),
        showcases::log_view::showcase(),
        showcases::log_view_following::showcase(),
        showcases::log_view_ended::showcase(),
        showcases::log_view_marks::showcase(),
        showcases::workspace_header::showcase(),
        showcases::workspace_header_narrow::showcase(),
        showcases::document_page::showcase(),
        showcases::document_workspace::showcase(),
        showcases::document_workspace_narrow::showcase(),
        showcases::document_workspace_compact::showcase(),
        showcases::agent_card::showcase(),
        showcases::activity_feed::showcase(),
        showcases::activity_feed_loading::showcase(),
        showcases::backlink_list::showcase(),
        showcases::flow::showcase(),
        showcases::terminal::showcase(),
        showcases::terminal_colors::showcase(),
        showcases::terminal_fullscreen::showcase(),
        showcases::terminal_typing::showcase(),
        showcases::select_states::showcase(),
        showcases::combobox_states::showcase(),
        showcases::dropdown_button_variants::showcase(),
        showcases::textarea_states::showcase(),
        showcases::number_input_states::showcase(),
        showcases::otp_input_states::showcase(),
        showcases::slider_values::showcase(),
        showcases::switch_states::showcase(),
        showcases::toggle_group::showcase(),
        showcases::rating_values::showcase(),
        showcases::date_picker_states::showcase(),
        showcases::calendar_dates::showcase(),
        showcases::time_field_states::showcase(),
        showcases::color_picker_states::showcase(),
        showcases::input_group_addons::showcase(),
        showcases::form_fields::showcase(),
        showcases::stepper_steps::showcase(),
        showcases::alert_variants::showcase(),
        showcases::badge_variants::showcase(),
        showcases::progress_values::showcase(),
        showcases::progress_circle_values::showcase(),
        showcases::skeleton_loading::showcase(),
        showcases::spinner_variants::showcase(),
        showcases::empty_state::showcase(),
        showcases::accordion_items::showcase(),
        showcases::collapsible_sections::showcase(),
        showcases::link_states::showcase(),
        showcases::separator_variants::showcase(),
        showcases::kbd_keys::showcase(),
        showcases::label_variants::showcase(),
        showcases::popover_open::showcase(),
        showcases::hover_card_profile::showcase(),
        showcases::sheet_filters::showcase(),
        showcases::dialog_parts::showcase(),
        showcases::alert_dialog_confirm::showcase(),
        showcases::context_menu_area::showcase(),
        showcases::tooltip_triggers::showcase(),
        showcases::plot_tooltip_datum::showcase(),
        showcases::carousel_slides::showcase(),
        showcases::clipboard_copy::showcase(),
        showcases::table_parts::showcase(),
        showcases::pagination_states::showcase(),
        showcases::breadcrumb_path::showcase(),
        showcases::description_list_layouts::showcase(),
        showcases::tab_bar_variants::showcase(),
        showcases::avatar_initials::showcase(),
        showcases::group_box_variants::showcase(),
        showcases::icon_gallery::showcase(),
        showcases::button_group_modes::showcase(),
        showcases::toolbar_groups::showcase(),
        showcases::data_table_sortable::showcase(),
        showcases::list_sections::showcase(),
        showcases::tree_files::showcase(),
        showcases::sidebar_collapsible::showcase(),
        showcases::scrollable_axes::showcase(),
        showcases::text_view_markdown::showcase(),
        showcases::diff_modes::showcase(),
        showcases::bar_chart_monthly::showcase(),
        showcases::line_chart_curves::showcase(),
        showcases::area_chart_series::showcase(),
        showcases::pie_chart_share::showcase(),
    ]
}

/// The components that have a showcase, grouped: category title → catalog component names
/// (`Subject::Component`), both in display order. Every such component appears exactly once.
pub fn component_categories() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        (
            "Action",
            vec![
                "Button",
                "ButtonGroup",
                "DropdownButton",
                "Link",
                "Clipboard",
                "Toolbar",
            ],
        ),
        (
            "Input",
            vec![
                "Input",
                "Textarea",
                "NumberInput",
                "OtpInput",
                "InputGroup",
                "Form",
                "Slider",
                "Rating",
                "ColorPicker",
            ],
        ),
        (
            "Selection",
            vec![
                "Checkbox",
                "Switch",
                "Select",
                "Combobox",
                "ToggleGroup",
                "DatePicker",
                "Calendar",
                "TimeField",
            ],
        ),
        (
            "Feedback",
            vec![
                "Alert",
                "Badge",
                "Tag",
                "Progress",
                "ProgressCircle",
                "Skeleton",
                "Spinner",
                "Empty",
            ],
        ),
        (
            "Overlay",
            vec![
                "Dialog",
                "AlertDialog",
                "Sheet",
                "Popover",
                "HoverCard",
                "Tooltip",
                "ContextMenu",
            ],
        ),
        (
            "Data display",
            vec![
                "Table",
                "DataTable",
                "List",
                "DescriptionList",
                "Avatar",
                "Icon",
                "Carousel",
                "Flow",
                "TerminalView",
            ],
        ),
        (
            "Navigation",
            vec![
                "TabBar",
                "Breadcrumb",
                "Pagination",
                "Sidebar",
                "Stepper",
                "Tree",
            ],
        ),
        (
            "Layout",
            vec![
                "Accordion",
                "Collapsible",
                "GroupBox",
                "Separator",
                "Scrollable",
            ],
        ),
        (
            "Charts",
            vec![
                "BarChart",
                "LineChart",
                "AreaChart",
                "PieChart",
                "tooltip::Tooltip",
            ],
        ),
        ("Typography", vec!["TextView", "Diff", "Label", "Kbd"]),
    ]
}

/// Showcase ids that show a theme off, in display order: a spread of surfaces, text, form
/// controls, semantic colours and charts. Hosts with a theme page mount these live.
pub fn theme_board() -> Vec<&'static str> {
    vec![
        "dashboard-page",
        "sign-in-page",
        "settings-form",
        "chat-panel",
        "alert-variants",
        "button-variants",
        "data-table-page",
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gc_showcase::Subject;

    use super::{all, component_categories, theme_board};

    #[test]
    fn every_showcased_component_is_in_exactly_one_category() {
        let showcased: BTreeSet<&str> = all()
            .iter()
            .filter_map(|showcase| match showcase.subject {
                Subject::Component(name) => Some(name),
                Subject::Template(_) => None,
            })
            .collect();
        let listed: Vec<&str> = component_categories()
            .into_iter()
            .flat_map(|(_, names)| names)
            .collect();
        let unique: BTreeSet<&str> = listed.iter().copied().collect();
        assert_eq!(unique.len(), listed.len(), "a component is listed twice");
        assert_eq!(unique, showcased);
    }

    #[test]
    fn categories_have_unique_titles_and_members() {
        let categories = component_categories();
        let titles: BTreeSet<&str> = categories.iter().map(|(title, _)| *title).collect();
        assert_eq!(titles.len(), categories.len());
        assert!(categories.iter().all(|(_, names)| !names.is_empty()));
    }

    #[test]
    fn the_theme_board_names_registered_showcases_once() {
        let ids: BTreeSet<&str> = all().iter().map(|showcase| showcase.id).collect();
        let board = theme_board();
        let unique: BTreeSet<&str> = board.iter().copied().collect();
        assert_eq!(unique.len(), board.len());
        assert!(unique.is_subset(&ids), "{:?}", unique.difference(&ids));
    }

    #[test]
    fn showcase_ids_are_unique_and_every_template_has_one() {
        let showcases = all();
        let ids: BTreeSet<&str> = showcases.iter().map(|showcase| showcase.id).collect();
        assert_eq!(
            ids.len(),
            showcases.len(),
            "a showcase id is registered twice"
        );
        let registered: BTreeSet<&str> = gc_templates::TEMPLATES
            .iter()
            .map(|template| template.id)
            .collect();
        let shown: BTreeSet<&str> = showcases
            .iter()
            .filter_map(|showcase| match showcase.subject {
                Subject::Template(id) => Some(id),
                Subject::Component(_) => None,
            })
            .collect();
        assert_eq!(shown, registered);
        for template in gc_templates::TEMPLATES {
            assert!(
                ids.contains(template.id),
                "{}: no showcase with the template's own id",
                template.id
            );
        }
        for id in [
            "document-workspace",
            "document-workspace-narrow",
            "document-workspace-compact",
        ] {
            assert!(ids.contains(id), "{id} is not registered");
        }
    }
}
