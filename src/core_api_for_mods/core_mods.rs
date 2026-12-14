//! `core/mods`: which mods there are, for a view that lists them.

use super::{Caller, with_app};
use crate::{
    mod_finder::{InstalledMod, ModKind},
    reactivity::{Key, read},
};
use gpui_shell::{HostError, HostModule, HostObject, HostValue};

const TYPES_FOR_CORE_MODS: &str = r#"
  // For view mods only.

  /** A mod that is in your setup folder or ships with the browser. It may not work. */
  export interface InstalledMod {
    /** The name of its folder. */
    readonly id: string;
    /** The folder's name if its `mod.json` has none. */
    readonly title: string;
    /** Empty if its `mod.json` has none. */
    readonly description: string;
    /** `null` if its `mod.json` can't be read. */
    readonly type: "view" | "data" | "site" | null;
  }
  /** Every installed mod, by title. Your view draws again by itself when this changes. */
  export function getInstalledMods(): readonly InstalledMod[];
"#;

pub(super) fn make_core_mods(caller: Caller) -> HostModule {
    HostModule::new("core/mods")
        .declarations(TYPES_FOR_CORE_MODS)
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
