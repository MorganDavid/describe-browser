//! The finished components that mods import from `core/ui`, with the sizes of our design,
//! and the icons and font that ship with the app. It is the only box that knows
//! gpui-component's parts. Their colours come from the theme by themselves. See
//! docs/14-themes-plan.md#styled-components.

mod buttons;
mod describe_to_mods;
mod icons;

pub use icons::Icons;

use gpui::App;
use gpui_shell::{COMPONENT_REGISTRY_API_VERSION, ComponentRegistry, FrozenComponentRegistry};
use std::borrow::Cow;

const MODULE_FOR_MODS: &str = "core/ui";

/// One file for each weight, because macOS sees a font with all weights in one file as
/// only one of them.
const INTER: [&[u8]; 4] = [
    include_bytes!("../fonts/Inter-Regular.ttf"),
    include_bytes!("../fonts/Inter-Medium.ttf"),
    include_bytes!("../fonts/Inter-SemiBold.ttf"),
    include_bytes!("../fonts/Inter-Bold.ttf"),
];

/// Prepares gpui-shell, gpui-component and the font. Call this once, before anything
/// is drawn. The icons also need [`Icons`] as the app's assets.
pub fn init(cx: &mut App) {
    gpui_shell::init_with_components(cx, &make_components_for_mods());
    let fonts = INTER.map(Cow::Borrowed);
    if let Err(error) = cx.text_system().add_fonts(fonts.into()) {
        eprintln!("the font Inter can't be used: {error:#}");
    }
}

/// For [`crate::mod_runtime::ModRuntime::new`]. gpui-shell takes one set.
pub fn make_components_for_mods() -> FrozenComponentRegistry {
    let describe = || {
        let mut components =
            ComponentRegistry::new(COMPONENT_REGISTRY_API_VERSION, MODULE_FOR_MODS)?
                .with_initializer(gpui_component::init);
        components.register(buttons::describe_button())?;
        components.register(buttons::describe_icon_button())?;
        components.freeze()
    };
    describe().expect("a test makes every component")
}
