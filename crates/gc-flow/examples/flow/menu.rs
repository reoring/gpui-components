use super::*;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};

pub(super) fn group_fold_label(collapsed: bool) -> &'static str {
    if collapsed { "Expand" } else { "Compact" }
}

pub(super) fn breakpoint_label(marked: bool) -> &'static str {
    if marked {
        "Remove breakpoint"
    } else {
        "Add breakpoint"
    }
}

pub(super) struct OpenMenu {
    position: Point<Pixels>,
    popup: Entity<PopupMenu>,
    _dismiss: Subscription,
}

impl OpenMenu {
    pub(super) fn overlay(&self, window: &Window) -> impl IntoElement + use<> {
        let viewport = window.viewport_size();
        let popup = anchored()
            .position(self.position)
            .snap_to_window_with_margin(px(8.))
            .child(self.popup.clone());
        // A click outside dismisses the popup without also moving a node under it.
        deferred(
            anchored().position(point(px(0.), px(0.))).child(
                div()
                    .w(viewport.width)
                    .h(viewport.height)
                    .occlude()
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .child(popup),
            ),
        )
        .with_priority(gpui_kit::base::POPUP_PRIORITY)
    }
}

impl Example {
    pub(super) fn show_menu(
        &mut self,
        target: MenuTarget,
        world: Vec2,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picker.is_some() || self.state.active() {
            return;
        }
        let visible = self.projection.view(&self.flow);
        let state = &mut self.state;
        match target {
            MenuTarget::Pane => state.clear_selection(),
            MenuTarget::Edge(edge) => {
                if visible.edge(edge).is_none() {
                    return;
                }
                state.press(visible, Press::Edge(edge), state.screen(world));
            }
            MenuTarget::Node(id) => {
                if visible.node(id).is_none() {
                    return;
                }
                if !state.selected(id) {
                    state.select_nodes(visible, [id]);
                }
            }
        }
        let position = window.mouse_position();
        let view = cx.weak_entity();
        // Navigation changes the meaning of a drop point without editing the document.
        let base = visible.revision();
        let item = |label: &'static str, action: Action| {
            let view = view.clone();
            PopupMenuItem::new(label)
                .disabled(self.disabled(action))
                .on_click(move |_, window, cx| {
                    view.update(cx, |host, cx| {
                        if host.visible().revision() == base {
                            host.run_at(action, Some(world), window, cx);
                        }
                    })
                    .ok();
                })
        };
        let popup = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.action_context(self.focus.clone()).min_w(px(172.));
            match target {
                MenuTarget::Pane => menu
                    .item(item("Add node here", Action::Add))
                    .item(item("Paste here", Action::Paste))
                    .separator()
                    .item(item("Auto layout", Action::Layout))
                    .item(item("Fit view", Action::Fit))
                    .separator()
                    .item(item("Undo", Action::Undo))
                    .item(item("Redo", Action::Redo)),
                MenuTarget::Edge(_) => menu
                    .item(item("Insert reroute", Action::Reroute))
                    .item(item("Disconnect", Action::Remove)),
                MenuTarget::Node(id) => {
                    // A projected card still owns group commands, never a card preset.
                    let node = self.flow.node(id).expect("visible node");
                    let mut menu = match node.shape {
                        NodeShape::Group => menu
                            .item(item(group_fold_label(node.collapsed), Action::Fold(id)))
                            .item(item("Open", Action::EnterGroup(id)))
                            .separator()
                            .item(item("Run group", Action::RunGroup(id)))
                            .item(item("Save subflow", Action::SaveGroup(id)))
                            .separator(),
                        NodeShape::Card => menu
                            .item(item(
                                if node.collapsed { "Expand" } else { "Collapse" },
                                Action::Fold(id),
                            ))
                            .item(item("Save preset", Action::SavePreset(id)))
                            .separator(),
                        NodeShape::Reroute => menu,
                    };
                    let multiple = self.state.selection().len() > 1;
                    if self.selected_group().is_some() {
                        menu = menu.item(item("Ungroup", Action::Ungroup));
                    } else if multiple {
                        menu = menu.item(item("Group selection", Action::Group));
                    }
                    menu = menu
                        .item(item(
                            if multiple { "Copy selection" } else { "Copy" },
                            Action::Copy,
                        ))
                        .separator()
                        .item(item(
                            if multiple {
                                "Delete selection"
                            } else {
                                "Delete"
                            },
                            Action::Remove,
                        ));
                    if node.shape != NodeShape::Group {
                        menu = menu.separator().item(item(
                            breakpoint_label(self.has_breakpoint(id)),
                            Action::Breakpoint(id),
                        ));
                    }
                    menu
                }
            }
        });
        let dismiss = cx.subscribe(&popup, |host, popup, _: &DismissEvent, cx| {
            if host.menu.as_ref().is_some_and(|menu| menu.popup == popup) {
                host.menu = None;
                cx.notify();
            }
        });
        window.focus(&popup.focus_handle(cx), cx);
        self.menu = Some(OpenMenu {
            position,
            popup,
            _dismiss: dismiss,
        });
        cx.notify();
    }
}
