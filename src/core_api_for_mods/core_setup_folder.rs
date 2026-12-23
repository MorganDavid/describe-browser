//! `core/setup-folder`: where the files are that decide how this browser looks and works, for a
//! view that tells you where to go. Mods still can't read or write there.

use super::{Caller, read_types_inside_module};
use gpui_shell::HostModule;

const TYPES_FOR_CORE_SETUP_FOLDER: &str = include_str!("../../types/core-setup-folder.d.ts");

pub(super) fn make_core_setup_folder(caller: Caller) -> HostModule {
    HostModule::new("core/setup-folder")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_SETUP_FOLDER))
        .function("getSetupFolderPath", move |_| {
            Ok(caller.setup_folder.display().to_string().into())
        })
}
