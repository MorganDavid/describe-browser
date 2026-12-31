//! Keeps the secrets of mods, such as a token, where other programs, backups and agents can't
//! read them: in the Keychain of macOS. It hides where secrets are kept and how.
//! See plans/47-secrets-for-mods-in-the-keychain-plan.md.
//!
//! Goes in: a mod's name, a secret's name and perhaps the secret. Comes out: the secret or
//! nothing. A secret is never in an error, a log or a `Debug` text.
//!
//! macOS knows an app by its signature, and each build that isn't a release has a new one. So it
//! would ask for the user's password for every secret after every build. Such a build keeps
//! secrets in a file instead, which only the user can read, and which isn't encrypted.
//!
//! Everything runs in the order it was asked for, on a thread of its own, because macOS may ask
//! the user something first, such as while the Keychain is locked.

mod in_a_file;
mod in_the_keychain;

use futures::channel::oneshot;
use in_a_file::FileWithSecrets;
use in_the_keychain::KeychainWithSecrets;
use std::{path::Path, sync::mpsc, thread};

/// `release.sh` sets this while it builds, and nothing else does.
const IS_A_RELEASE: bool = option_env!("DESCRIBE_IS_A_RELEASE").is_some();

/// Which secret, of which mod. No mod can name another mod's.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameOfSecret {
    /// The name of the mod's folder, which never has a `/`.
    pub mod_id: String,
    pub name: String,
}

/// Where secrets are kept. The errors are for people to read.
trait PlaceForSecrets: Send {
    /// Replaces the one that was there.
    fn save(&mut self, name: &NameOfSecret, secret: &str) -> Result<(), String>;
    /// `None` if there is none.
    fn get(&mut self, name: &NameOfSecret) -> Result<Option<String>, String>;
    /// One that has gone already is fine.
    fn delete(&mut self, name: &NameOfSecret) -> Result<(), String>;
}

/// What the list of mods says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhereSecretsAreKept {
    InTheKeychain,
    InAFileThatIsNotEncrypted,
}

/// Arrives once the work is done.
pub type LaterSecret<Output> = oneshot::Receiver<Result<Output, String>>;

type Work = Box<dyn FnOnce(&mut dyn PlaceForSecrets) + Send>;

/// Cheap to copy. All copies use the same secrets.
#[derive(Clone)]
pub struct SecretsOfMods {
    where_they_are_kept: WhereSecretsAreKept,
    worker: Worker,
}

#[derive(Clone)]
enum Worker {
    Thread(mpsc::Sender<Work>),
    /// Tests with a fake clock can't wait for a thread.
    #[cfg(test)]
    AtOnce(std::sync::Arc<std::sync::Mutex<tests::FakeSecrets>>),
}

impl SecretsOfMods {
    /// `data_folder` is the browser's own.
    pub fn open(data_folder: &Path) -> Self {
        if IS_A_RELEASE {
            let where_they_are_kept = WhereSecretsAreKept::InTheKeychain;
            Self::keep_in(KeychainWithSecrets, where_they_are_kept)
        } else {
            let where_they_are_kept = WhereSecretsAreKept::InAFileThatIsNotEncrypted;
            Self::keep_in(FileWithSecrets::in_folder(data_folder), where_they_are_kept)
        }
    }

    fn keep_in(
        mut place: impl PlaceForSecrets + 'static,
        where_they_are_kept: WhereSecretsAreKept,
    ) -> Self {
        let (sender, work) = mpsc::channel::<Work>();
        thread::spawn(move || {
            for work in work {
                work(&mut place);
            }
        });
        Self {
            where_they_are_kept,
            worker: Worker::Thread(sender),
        }
    }

    /// In memory, and each call is done before it returns.
    #[cfg(test)]
    pub fn fake() -> Self {
        Self {
            where_they_are_kept: WhereSecretsAreKept::InTheKeychain,
            worker: Worker::AtOnce(Default::default()),
        }
    }

    /// From now on, every call fails, as when the user denies it.
    #[cfg(test)]
    pub fn fail_everything_from_now_on(&self) {
        let Worker::AtOnce(fake) = &self.worker else {
            panic!("only a fake can");
        };
        fake.lock().unwrap().fails = true;
    }

    /// Every secret that a fake has.
    #[cfg(test)]
    pub fn list_secrets_of_fake(&self) -> Vec<(NameOfSecret, String)> {
        let Worker::AtOnce(fake) = &self.worker else {
            panic!("only a fake can");
        };
        fake.lock().unwrap().kept.clone().into_iter().collect()
    }

    pub fn where_they_are_kept(&self) -> WhereSecretsAreKept {
        self.where_they_are_kept
    }

    pub fn save(&self, name: NameOfSecret, secret: String) -> LaterSecret<()> {
        self.ask(move |place| place.save(&name, &secret))
    }

    pub fn get(&self, name: NameOfSecret) -> LaterSecret<Option<String>> {
        self.ask(move |place| place.get(&name))
    }

    pub fn delete(&self, name: NameOfSecret) -> LaterSecret<()> {
        self.ask(move |place| place.delete(&name))
    }

    fn ask<Output: Send + 'static>(
        &self,
        act: impl FnOnce(&mut dyn PlaceForSecrets) -> Result<Output, String> + Send + 'static,
    ) -> LaterSecret<Output> {
        let (sender, answer) = oneshot::channel();
        let work: Work = Box::new(move |place| {
            // Fails if nobody waits any more.
            sender.send(act(place)).ok();
        });
        match &self.worker {
            // Fails only if the thread has stopped, and then the answer says so.
            Worker::Thread(thread) => drop(thread.send(work)),
            #[cfg(test)]
            Worker::AtOnce(fake) => work(&mut *fake.lock().unwrap()),
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use futures::executor::block_on;
    use std::{collections::BTreeMap, os::unix::fs::PermissionsExt as _};

    /// Stands in for the Keychain, which no test may touch.
    #[derive(Default)]
    pub(super) struct FakeSecrets {
        pub(super) kept: BTreeMap<NameOfSecret, String>,
        pub(super) fails: bool,
    }

    impl FakeSecrets {
        fn fail_if_told(&self) -> Result<(), String> {
            match self.fails {
                true => Err("The user name or passphrase you entered is not correct.".into()),
                false => Ok(()),
            }
        }
    }

    impl PlaceForSecrets for FakeSecrets {
        fn save(&mut self, name: &NameOfSecret, secret: &str) -> Result<(), String> {
            self.fail_if_told()?;
            self.kept.insert(name.clone(), secret.into());
            Ok(())
        }

        fn get(&mut self, name: &NameOfSecret) -> Result<Option<String>, String> {
            self.fail_if_told()?;
            Ok(self.kept.get(name).cloned())
        }

        fn delete(&mut self, name: &NameOfSecret) -> Result<(), String> {
            self.fail_if_told()?;
            self.kept.remove(name);
            Ok(())
        }
    }

    fn name(mod_id: &str, name: &str) -> NameOfSecret {
        NameOfSecret {
            mod_id: mod_id.into(),
            name: name.into(),
        }
    }

    fn wait<Output>(later: LaterSecret<Output>) -> Result<Output, String> {
        block_on(later).unwrap()
    }

    /// Tests are never a release, so this is what `run.sh` gives.
    #[test]
    fn a_build_that_is_no_release_keeps_secrets_in_a_file_only_you_can_read() {
        let folder = TemporaryFolder::new();
        let secrets = SecretsOfMods::open(folder.path());
        let place = secrets.where_they_are_kept();
        assert_eq!(place, WhereSecretsAreKept::InAFileThatIsNotEncrypted);
        assert_eq!(wait(secrets.get(name("a", "token"))), Ok(None));
        assert_eq!(wait(secrets.delete(name("a", "token"))), Ok(()));
        for secret in ["first", "sécond \"quoted\"\n"] {
            // Not waited for: what comes later sees what came before.
            drop(secrets.save(name("a", "token"), secret.into()));
            let found = wait(secrets.get(name("a", "token")));
            assert_eq!(found, Ok(Some(secret.into())));
        }
        wait(secrets.save(name("b", "token"), "of b".into())).unwrap();
        let file = folder.path().join(in_a_file::NAME_OF_THE_FILE);
        let mode = file.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        // After a restart.
        let secrets = SecretsOfMods::open(folder.path());
        let found = wait(secrets.get(name("a", "token")));
        assert_eq!(found, Ok(Some("sécond \"quoted\"\n".into())));
        wait(secrets.delete(name("a", "token"))).unwrap();
        assert_eq!(wait(secrets.get(name("a", "token"))), Ok(None));
        let found = wait(secrets.get(name("b", "token")));
        assert_eq!(found, Ok(Some("of b".into())));
    }

    #[test]
    fn a_damaged_file_is_kept_and_what_is_in_it_is_not_told() {
        let folder = TemporaryFolder::new();
        for damaged in [r#"{ "a": "hunter2" }"#, r#"{ "a": { "token": "hunter2" "#] {
            folder.write(in_a_file::NAME_OF_THE_FILE, damaged);
            let secrets = SecretsOfMods::open(folder.path());
            for error in [
                wait(secrets.get(name("a", "token"))).unwrap_err(),
                wait(secrets.save(name("a", "token"), "swordfish".into())).unwrap_err(),
                wait(secrets.delete(name("a", "token"))).unwrap_err(),
            ] {
                assert!(error.contains(in_a_file::NAME_OF_THE_FILE), "{error}");
                assert!(!error.contains("hunter2"), "{error}");
                assert!(!error.contains("swordfish"), "{error}");
            }
            assert_eq!(folder.read(in_a_file::NAME_OF_THE_FILE), damaged);
        }
    }

    /// Without it, a release would keep secrets in the file, and nothing else would notice.
    #[test]
    fn release_sh_says_that_it_builds_a_release() {
        let script = include_str!("../release.sh");
        let builds: Vec<_> = script
            .lines()
            .filter(|line| line.contains("cargo build"))
            .collect();
        assert_eq!(
            builds,
            ["DESCRIBE_IS_A_RELEASE=yes cargo build --locked --release"]
        );
        let others = [include_str!("../run.sh"), include_str!("../make-app.sh")];
        assert!(!others.concat().contains("DESCRIBE_IS_A_RELEASE"));
    }
}
