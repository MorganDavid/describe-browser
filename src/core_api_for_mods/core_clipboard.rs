//! `core/clipboard`: puts text on the clipboard, for mods that have no `cx`, such as data mods.
//! Every view mod and data mod may. Later, the permissions in `mod.json` will say which.

use super::{Caller, read_types_inside_module, with_app};
use gpui::ClipboardItem;
use gpui_shell::{HostModule, HostValue};

const TYPES_FOR_CORE_CLIPBOARD: &str = include_str!("../../types/core-clipboard.d.ts");

pub(super) fn make_core_clipboard(caller: Caller) -> HostModule {
    HostModule::new("core/clipboard")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_CLIPBOARD))
        .function("copyTextToClipboard", move |arguments| {
            caller.refuse_while_only_reading("copyTextToClipboard")?;
            let text = arguments.string(0)?.to_owned();
            with_app(|cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                Ok(HostValue::Null)
            })
        })
}
