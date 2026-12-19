//! The finished components that mods import from `core/ui`, with the sizes of our design,
//! and the icons and font that ship with the app. Also the box around a floating panel, which
//! the browser draws itself from the same parts. It is the only box that knows
//! gpui-component's parts. Their colours come from the theme by themselves. See
//! plans/14-themes-plan.md#styled-components.

mod buttons;
mod describe_to_mods;
mod icons;
mod image;
mod inputs;
mod list_row;
mod panel_header;
mod rotating_icon;
mod site_icon;
mod system_traffic_light_buttons;
mod tab_page;

pub use icons::Icons;
pub use inputs::is_text_field_focused;
pub use panel_header::draw_floating_panel;

use gpui::{App, KeyBinding};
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
    forget_repeated_keys(cx);
    let fonts = INTER.map(Cow::Borrowed);
    if let Err(error) = cx.text_system().add_fonts(fonts.into()) {
        eprintln!("the font Inter can't be used: {error:#}");
    }
}

/// gpui-shell and gpui-component both prepare gpui-base, so each of its keys is there twice.
/// Then Enter in a text field would open what you typed twice.
fn forget_repeated_keys(cx: &mut App) {
    let mut kept: Vec<KeyBinding> = Vec::new();
    for binding in cx.key_bindings().borrow().bindings() {
        let is_the_same = |other: &KeyBinding| {
            other.keystrokes() == binding.keystrokes()
                && other.predicate() == binding.predicate()
                && other.action().partial_eq(binding.action())
        };
        // The last one wins, so that one stays.
        kept.retain(|other| !is_the_same(other));
        kept.push(binding.clone());
    }
    cx.clear_key_bindings();
    cx.bind_keys(kept);
}

/// For [`crate::mod_runtime::ModRuntime::new`]. gpui-shell takes one set.
pub fn make_components_for_mods() -> FrozenComponentRegistry {
    let describe = || {
        let mut components =
            ComponentRegistry::new(COMPONENT_REGISTRY_API_VERSION, MODULE_FOR_MODS)?
                .with_initializer(gpui_component::init);
        components.register(buttons::describe_button())?;
        components.register(buttons::describe_icon_button())?;
        components.register(rotating_icon::describe_icon())?;
        components.register(list_row::describe_list_row())?;
        components.register(site_icon::describe_site_icon())?;
        components.register(image::describe_image())?;
        components.register(tab_page::describe_tab_page())?;
        components.register(
            system_traffic_light_buttons::describe_system_traffic_light_buttons(),
        )?;
        components.register_state(inputs::describe_state_of_text_field())?;
        components.register(inputs::describe_text_field())?;
        components.register(inputs::describe_switch())?;
        components.freeze()
    };
    describe().expect("a test makes every component")
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    /// Agents copy from them. Theirs may have colours and signs of their own.
    #[test]
    fn our_views_take_their_colours_and_icons_from_here() {
        let mut views = 0;
        for mods in [
            "mods",
            "examples/bookmarks-test/configs/bookmarks-test/mods",
            "test-config/configs/checklist/mods",
        ] {
            let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join(mods);
            for folder in fs::read_dir(mods).unwrap() {
                let read = |file| fs::read_to_string(folder.as_ref().unwrap().path().join(file));
                if !read("mod.json").is_ok_and(|text| text.contains("\"view\"")) {
                    continue;
                }
                views += 1;
                let code = read("main.js").unwrap();
                for text in code
                    .lines()
                    .flat_map(|line| line.split('"').skip(1).step_by(2))
                {
                    let is_color = text.starts_with('#');
                    let is_sign = matches!(text, "+" | "<" | ">")
                        || !text.is_ascii() && !text.contains(char::is_alphanumeric);
                    assert!(!is_color && !is_sign, "{text:?} in {:?}", folder.unwrap());
                }
            }
        }
        assert!(views >= 6, "{views}");
    }
}
