//! `core/secrets`: keeps the secrets of a mod, such as a token, by the mod's name. An error never
//! has a secret in it, nor what was given as a name, in case the two were swapped.

use super::{BUSY, Caller, read_types_inside_module};
use crate::{
    mod_finder::{ModKind, PermissionOfMod},
    secrets_of_mods::{LaterSecret, NameOfSecret},
};
use futures::channel::oneshot;
use gpui_shell::{HostArguments, HostError, HostModule, HostValue, with_current_app};

const MOST_BYTES_OF_A_SECRET: usize = 16 * 1024;
const MOST_CHARACTERS_OF_A_NAME: usize = 200;

const TYPES_FOR_CORE_SECRETS: &str = include_str!("../../types/core-secrets.d.ts");

pub(super) fn make_core_secrets(caller: Caller) -> HostModule {
    HostModule::new("core/secrets")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_SECRETS))
        .async_function("saveSecret", {
            let caller = caller.clone();
            move |arguments| {
                const NAME: &str = "saveSecret";
                caller.refuse_changing_secrets(NAME)?;
                let name = caller.read_name_of_secret(NAME, arguments)?;
                let secret = read_secret(NAME, arguments)?;
                let saved = caller.secrets.save(name, secret);
                let saved = caller.wait_for_secrets(NAME, saved)?;
                Ok(async move { saved.await.map(|()| HostValue::Null) })
            }
        })
        .async_function("getSecret", {
            let caller = caller.clone();
            move |arguments| {
                const NAME: &str = "getSecret";
                caller.refuse_secrets(NAME)?;
                let name = caller.read_name_of_secret(NAME, arguments)?;
                let found = caller.secrets.get(name);
                let found = caller.wait_for_secrets(NAME, found)?;
                Ok(async move { Ok(found.await?.map_or(HostValue::Null, HostValue::from)) })
            }
        })
        .async_function("deleteSecret", move |arguments| {
            const NAME: &str = "deleteSecret";
            caller.refuse_changing_secrets(NAME)?;
            let name = caller.read_name_of_secret(NAME, arguments)?;
            let deleted = caller.secrets.delete(name);
            let deleted = caller.wait_for_secrets(NAME, deleted)?;
            Ok(async move { deleted.await.map(|()| HostValue::Null) })
        })
}

impl Caller {
    fn refuse_secrets(&self, function: &str) -> Result<(), HostError> {
        self.refuse_while_only_reading(function)?;
        self.refuse_without(PermissionOfMod::KeepSecrets, function)?;
        with_current_app(|_| ()).ok_or_else(|| HostError::new(BUSY))
    }

    fn refuse_changing_secrets(&self, function: &str) -> Result<(), HostError> {
        self.refuse_secrets(function)?;
        match self.calling_mod.kind {
            ModKind::Data => self.refuse_outside_actions(function),
            _ => Ok(()),
        }
    }

    /// The first argument, for a secret of this mod.
    fn read_name_of_secret(
        &self,
        function: &str,
        arguments: &HostArguments,
    ) -> Result<NameOfSecret, HostError> {
        let name = arguments.get(0).and_then(HostValue::as_str);
        let fits = |name: &&str| {
            (1..=MOST_CHARACTERS_OF_A_NAME).contains(&name.chars().count())
                && !name.chars().any(char::is_control)
        };
        let name = name.filter(fits).ok_or_else(|| {
            HostError::new(format!(
                "{function}() needs the secret's name first, such as \"spotifyRefreshToken\", in \
                 one line of at most {MOST_CHARACTERS_OF_A_NAME} characters"
            ))
        })?;
        Ok(NameOfSecret {
            mod_id: self.calling_mod.id.to_string(),
            name: name.into(),
        })
    }

    /// Also tells the user what failed for a view, because nothing else would if it doesn't catch
    /// it. With a data mod, the event or action fails that waits for this.
    fn wait_for_secrets<Output: Send + 'static>(
        &self,
        function: &'static str,
        later: LaterSecret<Output>,
    ) -> Result<impl Future<Output = Result<Output, HostError>> + Send + use<Output>, HostError>
    {
        let (sender, answer) = oneshot::channel();
        let calling_mod = self.calling_mod.clone();
        let waits = with_current_app(|cx| {
            cx.spawn(async move |_| {
                let Ok(answer) = later.await else {
                    return; // The browser is closing.
                };
                let answer = answer.map_err(|problem| format!("{function}() failed: {problem}"));
                if let Err(problem) = &answer
                    && calling_mod.kind == ModKind::View
                {
                    calling_mod.report_failure(problem.clone());
                }
                // Fails if the mod has gone, and then nobody is waiting.
                sender.send(answer).ok();
            })
            .detach();
        });
        waits.ok_or_else(|| HostError::new(BUSY))?;
        Ok(async move {
            let answer = answer.await;
            let answer = answer.map_err(|_| HostError::new("the browser is closing"))?;
            answer.map_err(HostError::new)
        })
    }
}

/// The second argument.
fn read_secret(function: &str, arguments: &HostArguments) -> Result<String, HostError> {
    let secret = match arguments.get(1) {
        Some(HostValue::Str(secret)) => secret,
        other => {
            let got = other.map_or("nothing", HostValue::describe);
            return Err(HostError::new(format!(
                "{function}() needs the secret as text after its name, but got {got}"
            )));
        }
    };
    if secret.is_empty() {
        return Err(HostError::new(format!(
            "{function}() got a secret without any text. To remove one, use deleteSecret()"
        )));
    }
    if secret.len() > MOST_BYTES_OF_A_SECRET {
        return Err(HostError::new(format!(
            "{function}() takes a secret of at most {} KB, but got {} bytes",
            MOST_BYTES_OF_A_SECRET / 1024,
            secret.len()
        )));
    }
    Ok(secret.clone())
}
