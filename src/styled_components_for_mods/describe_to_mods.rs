//! Short ways to describe a component to gpui-shell: what makes one, and its methods.
//! The descriptions end up in the types, where agents read them.

use gpui::{AnyElement, App, Window};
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
pub fn component<Made: Any + Send + Sync>(
    name: &'static str,
    description: &'static str,
    arguments: &'static [&'static str],
    check_arguments: CheckArguments<Made>,
    methods: Vec<MethodDescriptor>,
    draw: fn(MaterializeRequest<'_>) -> anyhow::Result<AnyElement>,
) -> ComponentDescriptor {
    let expected = arguments.iter();
    let expected = expected.map(|name| ArgumentDescriptor::new(name, ArgumentSchema::String));
    let make = move |given: &[ComponentArgument]| {
        let texts = given.iter().map(|argument| match argument {
            ComponentArgument::String(text) => Ok(text.clone()),
            _ => Err(format!("{name}.new() needs text")),
        });
        let texts = texts.collect::<Result<Vec<_>, _>>()?;
        if texts.first().is_none_or(String::is_empty) {
            return Err(format!("{name}.new() needs an ID, which can't be empty"));
        }
        let made = check_arguments(&texts).map_err(|error| format!("{name}.new(): {error}"))?;
        Ok(ComponentPayload::new(made))
    };
    ComponentDescriptor::new(name, Arc::new(DrawWith(draw)))
        .with_constructors(vec![ConstructorDescriptor::new(
            name,
            expected.collect(),
            make,
        )])
        .with_methods(methods)
        .with_documentation(description)
}

/// A method without arguments, such as `.primary()`.
pub fn method<Change: Any + Clone + Send + Sync>(
    name: &'static str,
    description: &'static str,
    change: Change,
) -> MethodDescriptor {
    MethodDescriptor::new(name, Vec::new(), move |_| {
        Ok(ComponentPayload::new(change.clone()))
    })
    .with_documentation(description)
}

pub fn method_with_text<Change: Any + Send + Sync>(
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

pub fn method_with_switch<Change: Any + Send + Sync>(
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

/// gpui-shell handles the next ones itself, and only asks that they are listed.
struct HandledByShell;

pub fn on_click_method() -> MethodDescriptor {
    let listener = ArgumentSchema::Callback("(event: ClickEvent, cx: Context) => void");
    let expected = vec![ArgumentDescriptor::new("listener", listener)];
    MethodDescriptor::new("on_click", expected, |_| {
        Ok(ComponentPayload::new(HandledByShell))
    })
    .with_documentation("Called when it is clicked, or pressed with Enter or Space.")
}

pub fn disabled_method() -> MethodDescriptor {
    method_with_switch(
        "disabled",
        "Faded, and can't be clicked. Default: `false`.",
        |_| HandledByShell,
    )
}

/// What was given to `new()`.
pub fn read_made<'a, Made: Any + Clone>(request: &MaterializeRequest<'a>) -> anyhow::Result<Made> {
    let made = request.payload().downcast_ref::<Made>().cloned();
    made.ok_or_else(|| anyhow::anyhow!("this was made by another component"))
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
