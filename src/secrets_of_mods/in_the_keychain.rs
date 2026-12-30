//! Secrets of a release: an entry in the login keychain for each, which needs no entitlement.
//! Nothing here asks for Touch ID. macOS lets the app that made an entry read it without asking,
//! and asks the user before another app may.
//!
//! No test may touch the Keychain, so no test runs this file. After a change, run
//! `./try-secrets-in-the-keychain.sh`, which uses these same lines.

use super::{NameOfSecret, PlaceForSecrets};
use security_framework::{
    base::Error,
    passwords::{
        PasswordOptions, delete_generic_password, generic_password, set_generic_password,
        set_generic_password_options,
    },
};

/// What the entries of the browser have as "Where" in the Keychain Access app.
const SERVICE: &str = "Describe mod secrets";
/// `errSecItemNotFound`.
const THERE_IS_NONE: i32 = -25300;

pub(super) struct KeychainWithSecrets;

impl PlaceForSecrets for KeychainWithSecrets {
    fn save(&mut self, name: &NameOfSecret, secret: &str) -> Result<(), String> {
        save_in(SERVICE, name, secret)
    }

    fn get(&mut self, name: &NameOfSecret) -> Result<Option<String>, String> {
        get_from(SERVICE, name)
    }

    fn delete(&mut self, name: &NameOfSecret) -> Result<(), String> {
        delete_from(SERVICE, name)
    }
}

pub(super) fn save_in(service: &str, name: &NameOfSecret, secret: &str) -> Result<(), String> {
    let mut entry = PasswordOptions::new_generic_password(service, &describe_account(name));
    // What the Keychain Access app lists.
    entry.set_label(&format!(
        "Describe: {} of the mod {}",
        name.name, name.mod_id
    ));
    let saved = match set_generic_password_options(secret.as_bytes(), entry) {
        // There is one, but the user has given it another label. That stays.
        Err(error) if error.code() == THERE_IS_NONE => {
            set_generic_password(service, &describe_account(name), secret.as_bytes())
        }
        saved => saved,
    };
    saved.map_err(explain)
}

pub(super) fn get_from(service: &str, name: &NameOfSecret) -> Result<Option<String>, String> {
    let entry = PasswordOptions::new_generic_password(service, &describe_account(name));
    match generic_password(entry) {
        Ok(secret) => String::from_utf8(secret)
            .map(Some)
            // Without the reason, which would have the secret in it.
            .map_err(|_| "the entry in the Keychain isn't text".into()),
        Err(error) if error.code() == THERE_IS_NONE => Ok(None),
        Err(error) => Err(explain(error)),
    }
}

pub(super) fn delete_from(service: &str, name: &NameOfSecret) -> Result<(), String> {
    match delete_generic_password(service, &describe_account(name)) {
        Err(error) if error.code() != THERE_IS_NONE => Err(explain(error)),
        _ => Ok(()),
    }
}

/// A mod's name has no `/`, so two secrets never have the same one.
fn describe_account(name: &NameOfSecret) -> String {
    format!("{}/{}", name.mod_id, name.name)
}

/// What macOS says, which is only ever about its error code.
fn explain(error: Error) -> String {
    format!("the Keychain said: {error} ({})", error.code())
}
