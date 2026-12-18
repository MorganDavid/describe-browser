//! Short ways to describe a component to gpui-shell: what makes one, and its methods.
//! The descriptions end up in the types, where agents read them.

use gpui::{
    AbsoluteLength, AnyElement, App, DefiniteLength, IntoElement, Length, Pixels, Refineable as _,
    Styled, Window,
};
use gpui_shell::{
    ArgumentDescriptor, ArgumentSchema, ComponentArgument, ComponentDescriptor,
    ComponentMaterializer, ComponentPayload, ConstructorDescriptor, MaterializeRequest,
    MethodDescriptor, anyhow,
};
use std::{any::Any, sync::Arc};

/// What is given to `new()`, as text.
type CheckArguments<Made> = fn(&[String]) -> Result<Made, String>;

struct DrawWith<Draw>(Draw);

impl<Draw> ComponentMaterializer for DrawWith<Draw>
where
    Draw: Fn(MaterializeRequest<'_>) -> anyhow::Result<AnyElement> + Send + Sync + 'static,
{
    fn materialize(&self, request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
        (self.0)(request)
    }
}

/// `name.new(...)`, where every argument is text, and the first one is its ID.
pub fn describe_component<Made: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    arguments: &'static [&'static str],
    check_arguments: CheckArguments<Made>,
    methods: Vec<MethodDescriptor>,
    draw: fn(MaterializeRequest<'_>) -> anyhow::Result<AnyElement>,
) -> ComponentDescriptor {
    let make = move |given: &[ComponentArgument]| {
        let texts = read_texts(name, given)?;
        if texts.first().is_none_or(String::is_empty) {
            return Err(format!("{name}.new() needs an ID, which can't be empty"));
        }
        let made = check_arguments(&texts).map_err(|error| format!("{name}.new(): {error}"))?;
        Ok(ComponentPayload::new(made))
    };
    ComponentDescriptor::new(name, Arc::new(DrawWith(draw)))
        .with_constructors(vec![ConstructorDescriptor::new(
            name,
            expect_texts(arguments),
            make,
        )])
        .with_methods(methods)
        .with_documentation(description)
}

/// The same, for a component that only shows something, so that it needs no ID. Its texts can
/// be empty.
pub fn describe_component_without_id<Made: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    arguments: &'static [&'static str],
    check_arguments: CheckArguments<Made>,
    methods: Vec<MethodDescriptor>,
    draw: fn(MaterializeRequest<'_>) -> anyhow::Result<AnyElement>,
) -> ComponentDescriptor {
    let make = move |given: &[ComponentArgument]| {
        let made = check_arguments(&read_texts(name, given)?);
        let made = made.map_err(|error| format!("{name}.new(): {error}"))?;
        Ok(ComponentPayload::new(made))
    };
    ComponentDescriptor::new(name, Arc::new(DrawWith(draw)))
        .with_constructors(vec![ConstructorDescriptor::new(
            name,
            expect_texts(arguments),
            make,
        )])
        .with_methods(methods)
        .with_documentation(description)
}

fn expect_texts(arguments: &[&'static str]) -> Vec<ArgumentDescriptor> {
    let expected = arguments.iter();
    expected
        .map(|name| ArgumentDescriptor::new(name, ArgumentSchema::String))
        .collect()
}

fn read_texts(name: &str, given: &[ComponentArgument]) -> Result<Vec<String>, String> {
    let texts = given.iter().map(|argument| match argument {
        ComponentArgument::String(text) => Ok(text.clone()),
        _ => Err(format!("{name}.new() needs text")),
    });
    texts.collect()
}

/// `name.new(state)`, for a component whose state the mod keeps.
pub fn describe_component_of_state(
    name: &'static str,
    description: &'static str,
    state: &'static str,
    methods: Vec<MethodDescriptor>,
    draw: fn(MaterializeRequest<'_>) -> anyhow::Result<AnyElement>,
) -> ComponentDescriptor {
    let expected = vec![ArgumentDescriptor::new(
        "state",
        ArgumentSchema::Entity(state),
    )];
    let make = |given: &[ComponentArgument]| Ok(ComponentPayload::new(given[0].clone()));
    ComponentDescriptor::new(name, Arc::new(DrawWith(draw)))
        .with_constructors(vec![ConstructorDescriptor::new(name, expected, make)])
        .with_methods(methods)
        .with_documentation(description)
}

/// A method without arguments, such as `.primary()`.
pub fn describe_method<Change: Any + Clone + Send + Sync>(
    name: &'static str,
    description: &'static str,
    change: Change,
) -> MethodDescriptor {
    MethodDescriptor::new(name, Vec::new(), move |_| {
        Ok(ComponentPayload::new(change.clone()))
    })
    .with_documentation(description)
}

pub fn describe_method_with_text<Change: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    change: fn(String) -> Result<Change, String>,
) -> MethodDescriptor {
    let expected = vec![ArgumentDescriptor::new(name, ArgumentSchema::String)];
    MethodDescriptor::new(name, expected, move |given| match given {
        [ComponentArgument::String(text)] => {
            let change = change(text.clone()).map_err(|error| format!("{name}(): {error}"))?;
            Ok(ComponentPayload::new(change))
        }
        _ => Err(format!("{name}() needs text")),
    })
    .with_documentation(description)
}

pub fn describe_method_with_switch<Change: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    change: fn(bool) -> Change,
) -> MethodDescriptor {
    let expected = vec![ArgumentDescriptor::new(name, ArgumentSchema::Boolean)];
    MethodDescriptor::new(name, expected, move |given| match given {
        [ComponentArgument::Boolean(on)] => Ok(ComponentPayload::new(change(*on))),
        _ => Err(format!("{name}() needs true or false")),
    })
    .with_documentation(description)
}

pub fn describe_method_with_element<Change: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    change: fn(ComponentArgument) -> Change,
) -> MethodDescriptor {
    let expected = vec![ArgumentDescriptor::new("element", ArgumentSchema::Element)];
    MethodDescriptor::new(name, expected, move |given| match given {
        [element @ ComponentArgument::Element(_)] => {
            Ok(ComponentPayload::new(change(element.clone())))
        }
        _ => Err(format!("{name}() needs an element")),
    })
    .with_documentation(description)
}

/// `types` describes the function, such as `(isOn: boolean, cx: Context) => void`.
pub fn describe_method_with_listener<Change: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    types: &'static str,
    change: fn(ComponentArgument) -> Change,
) -> MethodDescriptor {
    let listener = ArgumentSchema::Callback(types);
    let expected = vec![ArgumentDescriptor::new("listener", listener)];
    MethodDescriptor::new(name, expected, move |given| match given {
        [listener @ ComponentArgument::Callback(_)] => {
            Ok(ComponentPayload::new(change(listener.clone())))
        }
        _ => Err(format!("{name}() needs a function")),
    })
    .with_documentation(description)
}

/// gpui-shell handles the next ones itself, and only asks that they are listed.
struct HandledByShell;

pub fn describe_on_click_method(description: &'static str) -> MethodDescriptor {
    let listener = ArgumentSchema::Callback("(event: ClickEvent, cx: Context) => void");
    let expected = vec![ArgumentDescriptor::new("listener", listener)];
    MethodDescriptor::new("on_click", expected, |_| {
        Ok(ComponentPayload::new(HandledByShell))
    })
    .with_documentation(description)
}

pub fn describe_disabled_method() -> MethodDescriptor {
    describe_method_with_switch(
        "disabled",
        "Faded, and can't be clicked. Default: `false`.",
        |_| HandledByShell,
    )
}

pub fn describe_selected_method(description: &'static str) -> MethodDescriptor {
    describe_method_with_switch("selected", description, |_| HandledByShell)
}

/// What was given to `new()`.
pub fn read_made<'a, Made: Any + Clone>(request: &MaterializeRequest<'a>) -> anyhow::Result<Made> {
    let made = request.payload().downcast_ref::<Made>().cloned();
    made.ok_or_else(|| anyhow::anyhow!("this was made by another component"))
}

/// A width or height that the mod asked for. `None` if that depends on what is around it.
pub fn read_length(length: Option<Length>, rem: Pixels) -> Option<Pixels> {
    match length? {
        Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Pixels(length))) => Some(length),
        Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Rems(length))) => {
            Some(length.to_pixels(rem))
        }
        _ => None,
    }
}

/// What the mod asked for with methods, in the order it did.
pub fn read_changes<Change: Any + Clone>(request: &MaterializeRequest<'_>) -> Vec<Change> {
    let changes = request.methods();
    changes
        .filter_map(|method| method.payload().downcast_ref::<Change>().cloned())
        .collect()
}

pub type OnClick = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

pub fn read_on_click(request: &MaterializeRequest<'_>) -> Option<OnClick> {
    let callback = request.on_click()?;
    Some(Box::new(move |event, window, cx| {
        callback.invoke(event, window, cx);
    }))
}

/// Applies the mod's own style. Nothing can be put in any of our components, because that
/// would be hard to take back.
pub fn finish_without_children(
    request: &mut MaterializeRequest<'_>,
    mut drawn: impl Styled + IntoElement,
) -> anyhow::Result<AnyElement> {
    anyhow::ensure!(
        request.children_len() == 0,
        "nothing can be put in this component, so `child` doesn't work"
    );
    drawn.style().refine(&request.take_style());
    Ok(drawn.into_any_element())
}
