//! `core/clipboard` and `core/notifications`: what you copied, and messages from macOS.
//! A mod can use these only if its `mod.json` lists them under `permissions`.

use super::{Caller, with_app};
use crate::{
    mod_finder::Permission,
    notifications::{Notification, NotificationCenter},
};
use gpui::ClipboardItem;
use gpui_shell::{HostError, HostModule, HostValue};
use std::rc::Rc;

const LONGEST_NOTIFICATION: usize = 1_000;

const TYPES_FOR_CORE_CLIPBOARD: &str = r#"
  /** The text you copied last, or `null`. Needs the permission `"clipboard:read"` in `mod.json`. Not while drawing. */
  export function readClipboard(): string | null;
  /** Like Cmd+C. Needs the permission `"clipboard:write"` in `mod.json`. In clicks, actions and events. */
  export function writeClipboard(text: string): void;
"#;

const TYPES_FOR_CORE_NOTIFICATIONS: &str = r#"
  /**
   * Shows a message outside the window. Needs the permission `"notifications"` in `mod.json`.
   * In clicks, actions and events. The promise fails if macOS doesn't allow it.
   */
  export function showNotification(notification: { title: string, text?: string }): Promise<void>;
"#;

pub(super) fn make_core_clipboard(caller: &Caller) -> HostModule {
    HostModule::new("core/clipboard")
        .declarations(TYPES_FOR_CORE_CLIPBOARD)
        .function("readClipboard", {
            let caller = caller.clone();
            move |_| {
                caller.refuse_without("readClipboard", &Permission::ReadClipboard)?;
                // Nothing tells when it changes, so what is drawn would be old.
                caller.refuse_while_only_reading("readClipboard")?;
                with_app(|cx| Ok(cx.read_from_clipboard().and_then(|it| it.text()).into()))
            }
        })
        .function("writeClipboard", {
            let caller = caller.clone();
            move |arguments| {
                caller.refuse_without("writeClipboard", &Permission::WriteClipboard)?;
                caller.refuse_while_only_reading("writeClipboard")?;
                caller.find_cause("writeClipboard")?;
                let text = arguments.string(0)?.to_string();
                with_app(|cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    Ok(HostValue::Null)
                })
            }
        })
}

pub(super) fn make_core_notifications(
    caller: &Caller,
    notification_center: &Rc<dyn NotificationCenter>,
) -> HostModule {
    HostModule::new("core/notifications")
        .declarations(TYPES_FOR_CORE_NOTIFICATIONS)
        .async_function("showNotification", {
            let (caller, notification_center) = (caller.clone(), notification_center.clone());
            move |arguments| {
                const NAME: &str = "showNotification";
                caller.refuse_without(NAME, &Permission::ShowNotifications)?;
                caller.refuse_while_only_reading(NAME)?;
                caller.find_cause(NAME)?;
                let [title, text] = super::read_options(NAME, arguments, 0, ["title", "text"])?;
                let read = |name: &str, text: Option<&HostValue>| match text {
                    None | Some(HostValue::Null) => Ok(String::new()),
                    Some(HostValue::Str(text)) => {
                        Ok(text.chars().take(LONGEST_NOTIFICATION).collect())
                    }
                    Some(other) => Err(HostError::new(format!(
                        "`{name}` of showNotification() is text, but got {}",
                        other.describe()
                    ))),
                };
                let notification = Notification {
                    title: read("title", title)?,
                    text: read("text", text)?,
                };
                if notification.title.is_empty() {
                    return Err(HostError::new("showNotification() needs a `title`"));
                }
                let was_shown = notification_center.show(notification);
                Ok(async move {
                    match was_shown.await {
                        Ok(Err(problem)) => Err(HostError::new(problem)),
                        Ok(Ok(())) | Err(_) => Ok(HostValue::Null),
                    }
                })
            }
        })
}
