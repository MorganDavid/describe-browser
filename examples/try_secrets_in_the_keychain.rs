//! Saves and reads an entry in the real Keychain, with the same code as the browser, to see when
//! macOS asks for a password. The entry is a test one, with nothing secret in it.
//! `./try-secrets-in-the-keychain.sh` runs it.

// The browser's own file. It takes these two from the module around it.
#[allow(dead_code)]
#[path = "../src/secrets_of_mods/in_the_keychain.rs"]
mod in_the_keychain;

struct NameOfSecret {
    mod_id: String,
    name: String,
}

#[allow(dead_code)]
trait PlaceForSecrets {
    fn save(&mut self, name: &NameOfSecret, secret: &str) -> Result<(), String>;
    fn get(&mut self, name: &NameOfSecret) -> Result<Option<String>, String>;
    fn delete(&mut self, name: &NameOfSecret) -> Result<(), String>;
}

use in_the_keychain::{delete_from, get_from, save_in};
use security_framework::os::macos::keychain::SecKeychain;
use std::process::ExitCode;

/// Not the one of the browser, so nothing real is touched.
const SERVICE: &str = "Describe mod secrets, only a test";
const NOT_A_SECRET: &str = "nothing secret, only a test";
/// Makes two builds differ, as two versions of the browser do.
const NUMBER_OF_THE_BUILD: Option<&str> = option_env!("NUMBER_OF_THE_BUILD");

fn main() -> ExitCode {
    let mut commands: Vec<String> = std::env::args().skip(1).collect();
    // Then macOS answers with an error instead of a dialog.
    let never_asks = commands.iter().any(|command| command == "--never-ask");
    commands.retain(|command| command != "--never-ask");
    let _lock = never_asks.then(|| SecKeychain::disable_user_interaction().expect("it can be off"));
    println!(
        "build {}",
        NUMBER_OF_THE_BUILD.unwrap_or("without a number")
    );
    let name = NameOfSecret {
        mod_id: "only-a-test".into(),
        name: "test".into(),
    };
    for command in commands {
        let outcome = match command.as_str() {
            "save" => save_in(SERVICE, &name, NOT_A_SECRET).map(|()| "saved"),
            "save-another" => save_in(SERVICE, &name, "another").map(|()| "saved another"),
            "get" => get_from(SERVICE, &name).map(|found| match found.as_deref() {
                None => "there is none",
                Some(NOT_A_SECRET) => "read what was saved",
                Some(_) => "read something else",
            }),
            "delete" => delete_from(SERVICE, &name).map(|()| "deleted"),
            _ => Err("it can be save, save-another, get or delete".into()),
        };
        match outcome {
            Ok(what_happened) => println!("{command}: {what_happened}"),
            Err(problem) => {
                println!("{command}: FAILED, {problem}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
