//! `core/mods`: which mods there are, for a view that lists them and turns them on and off.

use super::{Caller, read_types_inside_module, with_app};
use crate::{
    mod_finder::{InstalledMod, ModKind},
    reactivity::{Key, read},
};
use gpui_shell::{HostError, HostModule, HostObject, HostValue};

const TYPES_FOR_CORE_MODS: &str = include_str!("../../types/core-mods.d.ts");

pub(super) fn make_core_mods(caller: Caller) -> HostModule {
    let for_switching = caller.clone();
    HostModule::new("core/mods")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_MODS))
        .function("getInstalledMods", move |_| {
            with_app(|cx| {
                read(Key::InstalledMods);
                let installed = caller.installed_mods.upgrade();
                let installed =
                    installed.ok_or_else(|| HostError::new("the browser is closing"))?;
                let mods = installed.read(cx).list().iter().map(describe_mod);
                Ok(mods.collect::<Vec<_>>().into())
            })
        })
        .function("setModEnabled", move |arguments| {
            let (mod_id, is_enabled) = (arguments.value(0)?, arguments.value(1)?);
            let (Some(mod_id), Some(is_enabled)) = (mod_id.as_str(), is_enabled.as_bool()) else {
                return Err(HostError::new(
                    "setModEnabled() needs the ID of a mod, and true or false",
                ));
            };
            for_switching.refuse_while_only_reading("setModEnabled")?;
            with_app(|cx| {
                let installed = for_switching.installed_mods.upgrade();
                let installed =
                    installed.ok_or_else(|| HostError::new("the browser is closing"))?;
                installed
                    .update(cx, |installed, cx| {
                        installed.set_mod_enabled(mod_id, is_enabled, cx)
                    })
                    .map_err(|error| HostError::new(format!("{error:#}")))?;
                Ok(HostValue::Null)
            })
        })
}

fn describe_mod(installed: &InstalledMod) -> HostValue {
    let kind: HostValue = match installed.kind {
        Some(ModKind::View) => "view".into(),
        Some(ModKind::Data) => "data".into(),
        Some(ModKind::Site) => "site".into(),
        None => HostValue::Null,
    };
    HostObject::new()
        .field("id", installed.id.clone())
        .field("title", installed.title.clone())
        .field("description", installed.description.clone())
        .field("type", kind)
        .field("isEnabled", installed.is_enabled)
        .into()
}
