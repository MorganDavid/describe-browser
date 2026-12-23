//! `core/actions`: lets a mod run any action that there is.

use super::{
    Caller,
    core_data::{read_optional_arguments, to_host_value},
    read_types_inside_module, with_app,
};
use crate::{actions::ActionToRun, mod_finder::ModKind};
use futures::channel::oneshot;
use gpui::App;
use gpui_shell::{HostError, HostModule, HostValue};
use serde_json::Value;

const TYPES_FOR_CORE_ACTIONS: &str = include_str!("../../types/core-actions.d.ts");

pub(super) fn make_core_actions(caller: Caller) -> HostModule {
    HostModule::new("core/actions")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_ACTIONS))
        .async_function("runAction", move |arguments| {
            caller.refuse_while_only_reading("runAction")?;
            let runs = ActionToRun {
                action: arguments.string(0)?.into(),
                arguments: read_optional_arguments("runAction", arguments, 1)?,
            };
            let is_data_mod = caller.calling_mod.kind == ModKind::Data;
            // It does one thing at a time, so it would wait for itself.
            if is_data_mod
                && let Some((owner, action)) = runs.action.rsplit_once('.')
                && *owner == *caller.calling_mod.id
            {
                return Err(HostError::new(format!(
                    "a data mod can't run its own action \"{action}\" with runAction(). Call its \
                     function"
                )));
            }
            let cause = caller.find_cause("runAction")?;
            let (sender, answer) = oneshot::channel::<Result<Value, String>>();
            let (run_action, calling_mod) = (caller.run_action.clone(), caller.calling_mod.clone());
            with_app(|cx: &mut App| {
                let outcome = run_action(runs, cause, cx);
                cx.spawn(async move |_| {
                    let answer = outcome.await.map_err(|error| error.to_string());
                    // Nothing else would say so if a view doesn't catch it. With a data mod, the
                    // event or action fails that waits for this.
                    if let Err(error) = &answer
                        && !is_data_mod
                    {
                        calling_mod.report_failure(error.clone());
                    }
                    // Fails if the view has gone, and then nobody is waiting.
                    sender.send(answer).ok();
                })
                .detach();
                Ok(HostValue::Null)
            })?;
            Ok(async move {
                // It is dropped without an answer only if the browser is closing.
                let answer = answer.await;
                let answer = answer.map_err(|_| HostError::new("the browser is closing"))?;
                answer.map(to_host_value).map_err(HostError::new)
            })
        })
}
