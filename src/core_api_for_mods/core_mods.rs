//! `core/mods`: which mods are on, for a view that lists them. Turning one on or off is only
//! for the user's files, so no mod can do it to another.

use super::{Caller, read_types_inside_module, with_app};
use crate::{
    mod_finder::{InstalledMod, ModKind},
    reactivity::{Key, read},
};
use gpui_shell::{HostError, HostModule, HostObject, HostValue};

const TYPES_FOR_CORE_MODS: &str = include_str!("../../types/core-mods.d.ts");

pub(super) fn make_core_mods(caller: Caller) -> HostModule {
    HostModule::new("core/mods")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_MODS))
        .function("getInstalledMods", move |_| {
            with_app(|cx| {
                read(Key::InstalledMods);
                let installed = caller.installed_mods.upgrade();
                let installed =
                    installed.ok_or_else(|| HostError::new("the browser is closing"))?;
                let mods = installed.read(cx).list().iter();
                let mods = mods.filter(|it| it.is_enabled).map(describe_mod);
                Ok(mods.collect::<Vec<_>>().into())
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
        .into()
}
