//! A Kit `Stepper`: a horizontal checkout flow driven by Back / Next buttons, a vertical
//! stepper with an icon per step, and a small disabled stepper. Each enabled stepper reads its
//! current step from the view and `on_click` writes it back, so clicking a step (or the
//! buttons) moves the progress: the current step and those before it are filled, and so is the
//! line between them.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::stepper::{Stepper, StepperItem};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const CHECKOUT: [(&str, &str); 4] = [
    ("Cart", "2 items"),
    ("Shipping", "Address"),
    ("Payment", "Card"),
    ("Review", "Confirm"),
];
const SETUP: [(IconName, &str); 3] = [
    (IconName::User, "Create account"),
    (IconName::Users, "Invite team"),
    (IconName::Rocket, "Deploy"),
];

struct StepperSteps {
    checkout: usize,
    setup: usize,
}

/// A step labelled with a title and a muted detail line.
fn titled(title: &'static str, detail: &'static str, cx: &App) -> StepperItem {
    StepperItem::new().child(
        v_flex().child(div().text_sm().child(title)).child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(detail),
        ),
    )
}

/// A titled section: a muted caption above its content.
fn section(caption: &'static str, content: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap_3()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(content)
}

impl Render for StepperSteps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let last = CHECKOUT.len() - 1;
        let checkout = Stepper::new("checkout")
            .selected_index(self.checkout)
            .items(CHECKOUT.map(|(title, detail)| titled(title, detail, cx)))
            .on_click(cx.listener(|this, step: &usize, _, cx| {
                this.checkout = *step;
                cx.notify();
            }));
        let controls = h_flex()
            .gap_2()
            .child(
                Button::new("back")
                    .outline()
                    .small()
                    .label("Back")
                    .disabled(self.checkout == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.checkout = this.checkout.saturating_sub(1);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("next")
                    .primary()
                    .small()
                    .label(if self.checkout == last {
                        "Done"
                    } else {
                        "Next"
                    })
                    .disabled(self.checkout == last)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.checkout = (this.checkout + 1).min(last);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Step {} of {}", self.checkout + 1, CHECKOUT.len())),
            );

        let setup = Stepper::new("setup")
            .vertical()
            .selected_index(self.setup)
            .items(SETUP.map(|(icon, title)| {
                StepperItem::new()
                    .icon(icon)
                    .pb_4()
                    .child(div().text_sm().child(title))
            }))
            .on_click(cx.listener(|this, step: &usize, _, cx| {
                this.setup = *step;
                cx.notify();
            }));

        let disabled = Stepper::new("disabled")
            .small()
            .disabled(true)
            .selected_index(1)
            .items(["Draft", "Review", "Publish"].map(|label| StepperItem::new().child(label)));

        stage(cx).child(
            v_flex()
                .gap_8()
                .child(section(
                    "Horizontal, with titles",
                    v_flex().gap_4().child(checkout).child(controls),
                    cx,
                ))
                .child(
                    h_flex()
                        .items_start()
                        .gap_10()
                        .child(section("Vertical, with icons", setup.w_48(), cx))
                        .child(section("Small, disabled", disabled.w_72(), cx)),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| StepperSteps {
        checkout: 1,
        setup: 1,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "stepper-steps",
        title: "Stepper",
        subject: Subject::Component("Stepper"),
        size: (620, 376),
        source: include_str!("stepper_steps.rs"),
        build,
    }
}
