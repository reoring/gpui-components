use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use gc_contract::{
    ErrorCode, Expected, GpcError, Node, NodeAction, PointerButton, Scope, SnapshotData, Step,
    StepOutcome, StepValue, SurfaceInfo, SurfaceKind, Target, Toggled,
};
use gc_drive::{AllowAll, Decision, Driver, Next, Policy, ReadOnly};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    StatefulInteractiveElement as _, Styled as _, Window,
    accesskit::{Action, ActionData},
    base::Root,
    component::{
        button::Button,
        checkbox::Checkbox,
        input::{Input, InputState},
        switch::Switch,
        v_flex,
    },
    div, px, size,
};

struct Form {
    wifi: bool,
    terms: bool,
    saves: usize,
    own: usize,
    number: f64,
    pointer: Option<[f32; 2]>,
    drag_moves: usize,
    wheel: [f32; 2],
    name: Entity<InputState>,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = cx.entity().downgrade();
        v_flex()
            .id("form")
            .role(Role::Group)
            .aria_label("Form")
            .size_full()
            .p_4()
            .gap_3()
            .on_mouse_move(cx.listener(|this, event: &gpui_kit::MouseMoveEvent, _, _| {
                this.pointer = Some([event.position.x.into(), event.position.y.into()]);
                if event.dragging() {
                    this.drag_moves += 1;
                }
            }))
            .on_scroll(cx.listener(|this, event: &gpui_kit::ScrollEvent, _, _| {
                if let gpui_kit::ScrollDelta::Pixels(delta) = event.delta {
                    this.wheel = [delta.x.into(), delta.y.into()];
                }
            }))
            .child(
                Switch::new("wifi")
                    .label("Wi-Fi")
                    .checked(self.wifi)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.wifi = *on;
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("terms")
                    .label("Accept terms")
                    .checked(self.terms)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.terms = *on;
                        cx.notify();
                    })),
            )
            .child(
                Input::new(&self.name)
                    .aria_label("Project name")
                    .accessibility_id("form.name"),
            )
            .child(
                Button::new("save")
                    .label("Save")
                    .accessibility_id("form.save")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.saves += 1;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("own")
                    .role(Role::Button)
                    .aria_label("Own control")
                    .child("Own control")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.own += 1;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("other-save")
                    .label("Save")
                    .accessibility_id("form.other-save"),
            )
            .child(
                div()
                    .id("disabled")
                    .role(Role::Button)
                    .aria_label("Disabled")
                    .child("Disabled")
                    .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.own += 100;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("number")
                    .role(Role::Slider)
                    .aria_label("Number")
                    .aria_numeric_value(self.number)
                    .child("Number")
                    .on_a11y_action(Action::SetValue, move |data, _, cx| {
                        if let Some(ActionData::NumericValue(value)) = data {
                            form.update(cx, |this, cx| {
                                this.number = *value;
                                cx.notify();
                            })
                            .unwrap();
                        }
                    }),
            )
            .child(
                div()
                    .id("no-area")
                    .role(Role::Button)
                    .aria_label("No area")
                    .a11y_synthetic_children(|tree| tree.parent_node().clear_bounds()),
            )
    }
}

fn surface() -> SurfaceInfo {
    SurfaceInfo {
        kind: SurfaceKind::Showcase,
        id: "form".into(),
        title: "Form".into(),
        width: 480,
        height: 640,
    }
}

struct Host {
    app: HeadlessAppContext,
    window: AnyWindowHandle,
    form: Entity<Form>,
    driver: Option<Driver>,
}

impl Host {
    fn new() -> Self {
        let mut app = HeadlessAppContext::with_platform(
            gpui_kit::platform::current_platform(true).text_system(),
            Arc::new(gpui_kit::assets::AllAssets),
            || Ok(None),
        );
        app.update(gpui_kit::init);
        let slot = Rc::new(RefCell::new(None));
        let window = app
            .open_window(size(px(480.), px(640.)), {
                let slot = slot.clone();
                move |window, cx| {
                    let view = cx.new(|cx| Form {
                        wifi: false,
                        terms: false,
                        saves: 0,
                        own: 0,
                        number: 0.,
                        pointer: None,
                        drag_moves: 0,
                        wheel: [0., 0.],
                        name: cx.new(|cx| InputState::new(window, cx).default_value("Apollo")),
                    });
                    *slot.borrow_mut() = Some(view.clone());
                    cx.new(|cx| Root::new(view, window, cx))
                }
            })
            .unwrap()
            .into();
        let form = slot.borrow_mut().take().unwrap();
        Self {
            app,
            window,
            form,
            driver: None,
        }
    }

    fn attach(&mut self, policy: Rc<dyn Policy>) {
        if let Some(driver) = self.driver.take() {
            self.app
                .update_window(self.window, |_, window, _| driver.detach(window))
                .unwrap();
        }
        self.driver = Some(
            self.app
                .update_window(self.window, |_, window, _| Driver::attach(window, policy))
                .unwrap()
                .unwrap(),
        );
    }

    fn draw(&mut self) {
        for _ in 0..2 {
            self.app.run_until_parked();
            self.app
                .update_window(self.window, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
        }
        self.app.run_until_parked();
    }

    fn snapshot(&mut self) -> Result<SnapshotData, GpcError> {
        let driver = self.driver.as_ref().unwrap();
        self.app
            .update_window(self.window, |_, window, _| {
                driver.snapshot(&surface(), &Scope::default(), window)
            })
            .unwrap()
    }

    fn run(&mut self, step: Step) -> Result<StepOutcome, GpcError> {
        for phase in 0..32 {
            let driver = self.driver.as_mut().unwrap();
            let next = self
                .app
                .update_window(self.window, |_, window, cx| {
                    driver.perform(&step, phase, &surface(), window, cx)
                })
                .unwrap()?;
            self.draw();
            let reference = match next {
                Next::Again => continue,
                Next::Wait(duration) => {
                    self.app.advance_clock(duration);
                    self.draw();
                    None
                }
                Next::Done { node } => node,
            };
            let driver = self.driver.as_ref().unwrap();
            return Ok(self
                .app
                .update_window(self.window, |_, window, _| {
                    driver.outcome(7, &step, reference.as_deref(), window)
                })
                .unwrap());
        }
        panic!("a bounded input step must finish");
    }

    fn truth<R>(&mut self, read: impl FnOnce(&Form, &App) -> R) -> R {
        self.app.update(|cx| read(self.form.read(cx), cx))
    }

    fn value(&mut self) -> String {
        self.truth(|form, cx| form.name.read(cx).value().to_string())
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(driver) = self.driver.take() {
            self.app
                .update_window(self.window, |_, window, _| driver.detach(window))
                .unwrap();
        }
    }
}

fn click(target: Target) -> Step {
    Step::Click {
        target,
        button: PointerButton::Left,
        count: 1,
        modifiers: None,
    }
}

#[test]
fn a_real_window_reads_and_delivers_semantics_keys_text_and_pointer_input() {
    let mut host = Host::new();
    // HeadlessAppContext flushes the redraw requested by attach after update_window returns.
    // Observe the pre-frame boundary inside that update, not in a later update.
    host.driver = Some(
        host.app
            .update_window(host.window, |_, window, cx| {
                let mut driver = Driver::attach(window, Rc::new(AllowAll)).unwrap();
                assert_eq!(
                    driver
                        .snapshot(&surface(), &Scope::default(), window)
                        .unwrap_err()
                        .code,
                    ErrorCode::DriveUnavailable
                );
                assert_eq!(
                    driver
                        .perform(&Step::Wait { ms: 0 }, 0, &surface(), window, cx)
                        .unwrap_err()
                        .code,
                    ErrorCode::DriveUnavailable
                );
                driver
            })
            .unwrap(),
    );
    host.draw();
    assert_eq!(host.snapshot().unwrap().root.role, "window");

    let outcome = host
        .run(Step::Press {
            target: Target::name("Wi-Fi"),
        })
        .unwrap();
    assert!(host.truth(|form, _| form.wifi));
    assert_eq!(outcome.index, 7);
    assert_eq!(outcome.kind, "press");
    let node = outcome.node.unwrap();
    assert_eq!(node.toggled, Some(Toggled::True));
    assert!(node.children.is_empty());

    host.run(Step::Press {
        target: Target::name("Own control"),
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.own), 1);
    host.run(Step::Press {
        target: Target::id("form.save"),
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.saves), 1);
    host.run(Step::SetValue {
        target: Target::id("form.name"),
        value: StepValue::Text("Borealis".into()),
    })
    .unwrap();
    assert_eq!(host.value(), "Borealis");
    host.run(Step::SetValue {
        target: Target::name("Number"),
        value: StepValue::Number(42.5),
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.number), 42.5);

    host.run(Step::Focus {
        target: Target::id("form.name"),
    })
    .unwrap();
    host.run(Step::Expect {
        target: Target::id("form.name"),
        expected: Expected {
            focused: Some(true),
            ..Default::default()
        },
    })
    .unwrap();
    host.run(Step::Key {
        keys: "secondary-a".into(),
    })
    .unwrap();
    host.run(Step::Type {
        text: "Atlas λ🙂 -".into(),
    })
    .unwrap();
    assert_eq!(host.value(), "Atlas λ🙂 -");
    host.run(Step::Key {
        keys: "backspace".into(),
    })
    .unwrap();
    assert_eq!(host.value(), "Atlas λ🙂 ");
    host.run(Step::Key {
        keys: "enter tab".into(),
    })
    .unwrap();
    assert_eq!(host.value(), "Atlas λ🙂 ");

    host.run(click(Target::name("Accept terms"))).unwrap();
    assert!(host.truth(|form, _| form.terms));
    host.run(Step::Expect {
        target: Target::name("Accept terms"),
        expected: Expected {
            toggled: Some(Toggled::True),
            disabled: Some(false),
            ..Default::default()
        },
    })
    .unwrap();
    let failure = host
        .run(Step::Expect {
            target: Target::name("Accept terms"),
            expected: Expected {
                toggled: Some(Toggled::False),
                ..Default::default()
            },
        })
        .unwrap_err();
    assert_eq!(failure.code, ErrorCode::ExpectationFailed);
    assert_eq!(
        failure.message,
        "toggled: expected \"false\", read \"true\""
    );
    host.run(Step::Expect {
        target: Target::name("Missing"),
        expected: Expected {
            absent: Some(true),
            ..Default::default()
        },
    })
    .unwrap();
    let failure = host
        .run(Step::Expect {
            target: Target::name("Save"),
            expected: Expected {
                absent: Some(true),
                ..Default::default()
            },
        })
        .unwrap_err();
    assert_eq!(failure.code, ErrorCode::TargetAmbiguous);
    assert_eq!(failure.suggestions.len(), 2);

    let unsupported = host
        .run(Step::Increment {
            target: Target::id("form.name"),
        })
        .unwrap_err();
    assert_eq!(unsupported.code, ErrorCode::ActionUnsupported);
    assert!(
        unsupported
            .suggestions
            .iter()
            .any(|suggestion| suggestion.name == NodeAction::SetValue.as_str())
    );
    assert_eq!(
        host.run(Step::Press {
            target: Target::name("Disabled")
        })
        .unwrap_err()
        .code,
        ErrorCode::ActionUnsupported
    );
    assert_eq!(host.truth(|form, _| form.own), 1);
    host.run(Step::Wait { ms: 0 }).unwrap();

    host.attach(Rc::new(ReadOnly));
    host.draw();
    host.snapshot().unwrap();
    assert_eq!(
        host.run(Step::Press {
            target: Target::name("Wi-Fi")
        })
        .unwrap_err()
        .code,
        ErrorCode::ActionDenied
    );
    assert!(host.truth(|form, _| form.wifi));
    host.run(Step::Expect {
        target: Target::name("Wi-Fi"),
        expected: Expected {
            toggled: Some(Toggled::True),
            ..Default::default()
        },
    })
    .unwrap();
    host.run(Step::Wait { ms: 0 }).unwrap();
}

struct CountPolicy {
    reads: Rc<Cell<usize>>,
    steps: Rc<Cell<usize>>,
}

impl Policy for CountPolicy {
    fn read(&self, _: &SurfaceInfo) -> Decision {
        self.reads.set(self.reads.get() + 1);
        Decision::Allow
    }

    fn step(&self, _: &SurfaceInfo, _: &Step, node: Option<&Node>) -> Decision {
        assert!(node.is_some());
        self.steps.set(self.steps.get() + 1);
        Decision::Allow
    }
}

struct Deny;
impl Policy for Deny {
    fn read(&self, _: &SurfaceInfo) -> Decision {
        Decision::Deny("Reading is private".into())
    }
    fn step(&self, _: &SurfaceInfo, _: &Step, _: Option<&Node>) -> Decision {
        Decision::Deny("Ask the owner".into())
    }
}

#[test]
fn permission_is_asked_once_per_step_and_the_client_is_detached() {
    let mut host = Host::new();
    let reads = Rc::new(Cell::new(0));
    let steps = Rc::new(Cell::new(0));
    host.attach(Rc::new(CountPolicy {
        reads: reads.clone(),
        steps: steps.clone(),
    }));
    host.draw();
    host.run(Step::Click {
        target: Target::id("form.save"),
        button: PointerButton::Left,
        count: 2,
        modifiers: Some("secondary-shift".into()),
    })
    .unwrap();
    assert_eq!(steps.get(), 1);
    assert_eq!(host.truth(|form, _| form.saves), 2);
    host.snapshot().unwrap();
    assert_eq!(reads.get(), 1);
    host.app
        .update_window(host.window, |_, window, _| {
            assert_eq!(window.modifiers(), gpui_kit::Modifiers::default())
        })
        .unwrap();
    host.attach(Rc::new(Deny));
    host.draw();
    let error = host.snapshot().unwrap_err();
    assert_eq!(error.code, ErrorCode::ActionDenied);
    assert_eq!(error.message, "Reading is private");
    let error = host
        .run(Step::Press {
            target: Target::id("form.save"),
        })
        .unwrap_err();
    assert_eq!(error.message, "Ask the owner");
    let driver = host.driver.take().unwrap();
    host.app
        .update_window(host.window, |_, window, _| driver.detach(window))
        .unwrap();
    host.draw();
    host.app
        .update_window(host.window, |_, window, _| {
            assert!(!window.is_a11y_active())
        })
        .unwrap();
}

#[test]
fn pointer_gestures_use_logical_coordinates_and_keys_complete_their_release() {
    let mut host = Host::new();
    host.attach(Rc::new(AllowAll));
    host.app
        .simulate_window_scale_factor_change(host.window, 2.);
    host.draw();
    host.run(Step::Hover {
        target: Target::name("Form"),
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.pointer), Some([240., 320.]));
    host.run(Step::Scroll {
        target: Target::name("Form"),
        dx: 12.,
        dy: -34.,
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.wheel), [12., -34.]);
    host.run(Step::Drag {
        from: Target::name("Form"),
        to: Target::name("Number"),
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.drag_moves), 8);
    let error = host.run(click(Target::name("No area"))).unwrap_err();
    assert_eq!(error.code, ErrorCode::ActionUnsupported);
    assert!(error.message.contains("no visible area"));
    host.run(Step::Focus {
        target: Target::id("form.save"),
    })
    .unwrap();
    host.run(Step::Key {
        keys: "enter".into(),
    })
    .unwrap();
    assert_eq!(host.truth(|form, _| form.saves), 1);
    host.run(Step::Wait { ms: 25 }).unwrap();
    assert_eq!(
        host.run(Step::Key {
            keys: "ctrl-invalid-a".into()
        })
        .unwrap_err()
        .code,
        ErrorCode::InvalidArgument
    );
}
