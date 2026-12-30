//! `TextField`, with the `TextFieldState` that keeps its text, and `Switch`.

use super::describe_to_mods::{
    describe_component, describe_component_of_state, describe_disabled_method, describe_method,
    describe_method_with_listener, describe_method_with_switch, describe_method_with_text,
    finish_without_children, read_changes, read_made,
};
use gpui::{AnyElement, AppContext as _, Entity, ParentElement as _, Styled, Window, div, px};
use gpui_component::{
    Disableable as _,
    input::{self, InputMode, InputState},
    switch,
};
use gpui_shell::{
    ArgumentDescriptor, ArgumentSchema, ComponentArgument, ComponentCallbackArgument,
    ComponentDataValue, ComponentDescriptor, MaterializeRequest, StateDescriptor,
    StateMethodDescriptor, anyhow,
};

const TEXT_FIELD_HEIGHT: f32 = 32.;
const TEXT_FIELD_PADDING: f32 = 10.;
const TEXT_FIELD_CORNERS: f32 = 8.;

const STATE_OF_TEXT_FIELD: &str = "TextFieldState";

pub(super) fn describe_state_of_text_field() -> StateDescriptor {
    let placeholder = ArgumentSchema::Optional(Box::new(ArgumentSchema::String));
    let arguments = vec![ArgumentDescriptor::new("placeholder", placeholder)];
    StateDescriptor::new(
        STATE_OF_TEXT_FIELD,
        STATE_OF_TEXT_FIELD,
        arguments,
        |given, window, cx| {
            let placeholder = match given.first() {
                Some(ComponentArgument::Optional(Some(text))) => match text.as_ref() {
                    ComponentArgument::String(text) => text.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            Ok(Box::new(cx.new(|cx| {
                InputState::new(window, cx).placeholder(placeholder)
            })))
        },
    )
    .with_methods(vec![
        describe_state_method("value", "(): string", |state, _, _, cx| {
            let text = state.read(cx).value().to_string();
            Ok(ComponentDataValue::String(text))
        }),
        // Views fill in text while they draw, such as the address of another tab.
        describe_state_method(
            "set_value",
            "(text: string): void",
            |state, given, window, cx| {
                let [ComponentDataValue::String(text)] = given else {
                    anyhow::bail!("set_value() needs text");
                };
                state.update(cx, |state, cx| state.set_value(text.clone(), window, cx));
                Ok(ComponentDataValue::Null)
            },
        ),
        describe_state_method("focus", "(): void", |state, _, window, cx| {
            state.update(cx, |state, cx| state.focus(window, cx));
            Ok(ComponentDataValue::Null)
        }),
        describe_state_method("select_all", "(): void", |state, _, _, cx| {
            state.update(cx, |state, cx| {
                // In UTF-8, unlike in JavaScript.
                let end = state.value().len();
                state.set_selected_range(0..end, cx);
            });
            Ok(ComponentDataValue::Null)
        }),
    ])
    .with_input_events::<InputMode>()
    .with_documentation(
        "The text in a `TextField`. Make it in `init()` and keep it on `this`: \
         `this.name = TextFieldState.new(\"Name\")`, with the text to show while it is empty. \
         `value()` reads the text. `set_value()` changes it, sends no event, and also works in \
         `render()`. `focus()` gives it the keyboard. `select_all()` selects everything.",
    )
}

/// What every text field calls itself for shortcuts, ours and gpui-shell's own.
const KEY_CONTEXT_OF_TEXT_FIELDS: &str = "Input";

/// Whether what you type goes into a text field.
pub fn is_text_field_focused(window: &Window) -> bool {
    let contexts = window.context_stack();
    let innermost = contexts.last();
    innermost.is_some_and(|context| context.contains(KEY_CONTEXT_OF_TEXT_FIELDS))
}

type StateCall = fn(
    &Entity<InputState>,
    &[ComponentDataValue],
    &mut gpui::Window,
    &mut gpui::App,
) -> anyhow::Result<ComponentDataValue>;

fn describe_state_method(
    name: &'static str,
    types: &'static str,
    call: StateCall,
) -> StateMethodDescriptor {
    // gpui-shell lets only these run in `render()`. Filling in text there is fine,
    // because it doesn't draw the mod again.
    let works_in_render = matches!(name, "value" | "set_value");
    StateMethodDescriptor::new::<Entity<InputState>>(name, types, call)
        .with_readonly(works_in_render)
}

pub(super) fn describe_text_field() -> ComponentDescriptor {
    describe_component_of_state(
        "TextField",
        "A field for one line of text: `TextField.new(this.name)`, with a `TextFieldState` that \
         `init()` made.",
        STATE_OF_TEXT_FIELD,
        vec![
            describe_method_with_text(
                "accessibility_label",
                "What VoiceOver says. Give one if nothing beside the field does.",
                |text| Ok(TextFieldChange::AccessibilityLabel(text)),
            ),
            describe_method(
                "plain",
                "Without a border and a background, for a field inside a box that has them.",
                TextFieldChange::Plain,
            ),
            describe_method(
                "hide_what_is_typed",
                "Shows a dot for each letter, for a token or a password. Nobody can copy it from \
                 the field, and VoiceOver doesn't read it. `value()` still has the text.",
                TextFieldChange::HideWhatIsTyped,
            ),
            describe_disabled_method(),
        ],
        draw_text_field,
    )
}

#[derive(Clone)]
enum TextFieldChange {
    AccessibilityLabel(String),
    Plain,
    HideWhatIsTyped,
}

fn draw_text_field(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let state: ComponentArgument = read_made(&request)?;
    let state = request.with_state::<Entity<InputState>, _>(&state, Clone::clone)?;
    let mut drawn = input::Input::new(&state).disabled(request.disabled());
    let mut hides_what_is_typed = false;
    for change in read_changes(&request) {
        drawn = match change {
            TextFieldChange::AccessibilityLabel(text) => drawn.aria_label(text),
            TextFieldChange::Plain => drawn.appearance(false),
            TextFieldChange::HideWhatIsTyped => {
                hides_what_is_typed = true;
                drawn
            }
        };
    }
    // Before the text is drawn, so that it never shows. Only if it changes, because it draws the
    // field again.
    request.with_window_app(|window, cx| {
        if state.read(cx).presentation().is_masked() != hides_what_is_typed {
            state.update(cx, |state, cx| {
                state.set_masked(hides_what_is_typed, window, cx)
            });
        }
        Ok(())
    })?;
    let drawn = Styled::h(drawn, px(TEXT_FIELD_HEIGHT))
        .px(px(TEXT_FIELD_PADDING))
        .rounded(px(TEXT_FIELD_CORNERS));
    finish_without_children(&mut request, drawn)
}

#[derive(Clone)]
struct MadeSwitch {
    id: String,
}

#[derive(Clone)]
enum SwitchChange {
    Label(String),
    Checked(bool),
    OnChange(ComponentArgument),
}

pub(super) fn describe_switch() -> ComponentDescriptor {
    describe_component(
        "Switch",
        "Turns something on or off at once: \
         `Switch.new(\"sound\").label(\"Sound\").checked(this.hasSound).on_change((isOn, cx) => …)`.",
        &["id"],
        |arguments| {
            Ok(MadeSwitch {
                id: arguments[0].clone(),
            })
        },
        vec![
            describe_method_with_text("label", "The text after it.", |text| {
                Ok(SwitchChange::Label(text))
            }),
            describe_method_with_switch("checked", "Whether it is on.", SwitchChange::Checked),
            describe_method_with_listener(
                "on_change",
                "Called with what it should become. It changes only when `checked()` does, so \
                 keep that on `this` and call `cx.notify()`.",
                "(isOn: boolean, cx: Context) => void",
                SwitchChange::OnChange,
            ),
            describe_disabled_method(),
        ],
        draw_switch,
    )
}

fn draw_switch(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeSwitch { id } = read_made(&request)?;
    let mut drawn = switch::Switch::new(id).disabled(request.disabled());
    for change in read_changes(&request) {
        drawn = match change {
            SwitchChange::Label(text) => drawn.label(text),
            SwitchChange::Checked(is_on) => drawn.checked(is_on),
            SwitchChange::OnChange(listener) => {
                let listener = request.resolve_callback(&listener)?;
                drawn.on_click(move |is_on, window, cx| {
                    let is_on = [ComponentCallbackArgument::Boolean(*is_on)];
                    listener.invoke_and_report_with("Switch.on_change", &is_on, window, cx);
                })
            }
        };
    }
    finish_without_children(&mut request, div().flex_none().child(drawn))
}
