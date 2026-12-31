//! Secrets of a build that isn't a release: a file that only the user can read, not encrypted.

use super::{NameOfSecret, PlaceForSecrets};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write as _},
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
};

/// In the browser's data folder.
pub(super) const NAME_OF_THE_FILE: &str = "secrets-of-mods.json";

/// By mod, then by the secret's name.
type Secrets = BTreeMap<String, BTreeMap<String, String>>;

pub(super) struct FileWithSecrets {
    file: PathBuf,
}

impl FileWithSecrets {
    pub(super) fn in_folder(folder: &Path) -> Self {
        Self {
            file: folder.join(NAME_OF_THE_FILE),
        }
    }

    fn read(&self) -> Result<Secrets, String> {
        let text = match fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Secrets::new()),
            Err(error) => return Err(format!("{} can't be read: {error}", self.file.display())),
        };
        // Without the reason, because serde_json quotes what it found, which may be a secret.
        serde_json::from_str(&text)
            .map_err(|_| format!("{} is damaged. Repair or delete it", self.file.display()))
    }

    /// Written beside it first, so that it is never half there.
    fn write(&self, secrets: &Secrets) -> Result<(), String> {
        let write = || -> io::Result<()> {
            let unfinished = self.file.with_extension("json.unfinished");
            fs::remove_file(&unfinished).ok();
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&unfinished)?;
            file.write_all(&serde_json::to_vec_pretty(secrets)?)?;
            file.sync_all()?;
            fs::rename(&unfinished, &self.file)
        };
        write().map_err(|error| format!("{} can't be written: {error}", self.file.display()))
    }
}

impl PlaceForSecrets for FileWithSecrets {
    fn save(&mut self, name: &NameOfSecret, secret: &str) -> Result<(), String> {
        let mut secrets = self.read()?;
        let of_mod = secrets.entry(name.mod_id.clone()).or_default();
        of_mod.insert(name.name.clone(), secret.into());
        self.write(&secrets)
    }

    fn get(&mut self, name: &NameOfSecret) -> Result<Option<String>, String> {
        let mut secrets = self.read()?;
        let of_mod = secrets.get_mut(&name.mod_id);
        Ok(of_mod.and_then(|of_mod| of_mod.remove(&name.name)))
    }

    fn delete(&mut self, name: &NameOfSecret) -> Result<(), String> {
        let mut secrets = self.read()?;
        let of_mod = secrets.get_mut(&name.mod_id);
        match of_mod.and_then(|of_mod| of_mod.remove(&name.name)) {
            Some(_) => self.write(&secrets),
            None => Ok(()),
        }
    }
}
