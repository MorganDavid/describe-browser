//! For tests: a folder of its own, deleted afterwards. Tests must never touch
//! the real setup folder.

use gpui::TestAppContext;
use std::{
    cell::RefCell,
    fs, mem,
    path::{Path, PathBuf},
    thread,
};
use uuid::Uuid;

pub struct TemporaryFolder {
    path: PathBuf,
    apps: RefCell<Vec<TestAppContext>>,
}

impl TemporaryFolder {
    pub fn new() -> Self {
        // Resolved, so paths in error messages match.
        let parent = std::env::temp_dir().canonicalize().unwrap();
        // Not the ID of the process: macOS uses those again, and a run that was killed
        // leaves its folders. Only the random end of this one, because paths of sockets
        // must be short.
        let (_, random) = Uuid::now_v7().as_u64_pair();
        let path = parent.join(format!("describe-browser-test-{random:016x}"));
        fs::create_dir(&path).unwrap();
        Self {
            path,
            apps: RefCell::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Quits this app before the folder is deleted. A browser would otherwise write its files
    /// again, and leave its copies of mods, because the platform of tests never quits.
    pub fn quit_before_deleting(&self, app: &TestAppContext) {
        self.apps.borrow_mut().push(app.clone());
    }

    pub fn write(&self, relative_path: &str, contents: &str) {
        let path = self.path.join(relative_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    pub fn read(&self, relative_path: &str) -> String {
        fs::read_to_string(self.path.join(relative_path)).unwrap()
    }
}

impl Drop for TemporaryFolder {
    fn drop(&mut self) {
        // After a failure, another panic in here would hide what failed.
        if !thread::panicking() {
            for app in self.apps.take() {
                app.quit();
                // GPUI panics if an app has gone before all of its work in the background.
                mem::forget(app);
            }
        }
        fs::remove_dir_all(&self.path).ok();
    }
}
