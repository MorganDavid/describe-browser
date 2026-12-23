//! Puts a file in its place: under another name while it arrives, as other browsers do, and
//! under its own when it is complete. These wait for the disk, so never call them on the
//! thread of the window.

use super::names::number_names;
use anyhow::{Context as _, Result, anyhow};
use objc2::runtime::AnyObject;
use objc2_foundation::{NSDictionary, NSURL, NSURLQuarantinePropertiesKey, ns_string};
use std::{
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
};

/// Where a file goes when it is complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub file: PathBuf,
    /// Only if you said so. Otherwise it gets a number if the name is taken.
    pub replaces: bool,
}

/// Where the file is now, and its size.
pub(super) struct PlacedFile {
    pub file: PathBuf,
    pub bytes: u64,
}

/// What a file that isn't complete has at the end of its name, as in Safari.
const ENDING_WHILE_UNFINISHED: &str = ".download";

/// Moves a file that is still arriving to the folder that it is for, so that you see it
/// there. Returns where it is now. Whoever writes to it goes on, because macOS follows the
/// file and not its name. It fails on another disk, and if the file isn't there yet.
pub(super) fn show_unfinished(unfinished: &Path, place: &Place) -> Result<PathBuf> {
    mark_as_downloaded(unfinished)?;
    Ok(move_to_free_name(
        unfinished,
        &name_while_unfinished(place),
    )?)
}

fn name_while_unfinished(place: &Place) -> PathBuf {
    let mut name = place.file.clone().into_os_string();
    name.push(ENDING_WHILE_UNFINISHED);
    name.into()
}

/// Marks the file, and then moves it. Nothing is left of it if that fails.
pub(super) fn put_in_place(unfinished: &Path, place: &Place) -> Result<PlacedFile> {
    let placed = mark_and_move(unfinished, place);
    if placed.is_err() {
        fs::remove_file(unfinished).ok();
    }
    placed
}

fn mark_and_move(unfinished: &Path, place: &Place) -> Result<PlacedFile> {
    let folder = place.file.parent().context("it has no folder")?;
    mark_as_downloaded(unfinished)?;
    let details = fs::metadata(unfinished)?;
    let bytes = details.len();
    let is_on_this_disk = fs::metadata(folder)?.dev() == details.dev();
    if is_on_this_disk {
        let file = move_on_same_disk(unfinished, place)?;
        return Ok(PlacedFile { file, bytes });
    }
    let copy = take_free_name(&name_while_unfinished(place))?;
    let moved = fs::copy(unfinished, &copy)
        .map_err(Into::into)
        .and_then(|_| mark_as_downloaded(&copy))
        .and_then(|()| Ok(move_on_same_disk(&copy, place)?));
    if moved.is_err() {
        fs::remove_file(&copy).ok();
    }
    let file = moved?;
    fs::remove_file(unfinished).ok();
    Ok(PlacedFile { file, bytes })
}

fn move_on_same_disk(from: &Path, place: &Place) -> io::Result<PathBuf> {
    if place.replaces {
        fs::rename(from, &place.file)?;
        return Ok(place.file.clone());
    }
    move_to_free_name(from, &place.file)
}

/// Adds a number if the name is taken.
fn move_to_free_name(from: &Path, file: &Path) -> io::Result<PathBuf> {
    let file = take_free_name(file)?;
    if let Err(error) = fs::rename(from, &file) {
        fs::remove_file(&file).ok();
        return Err(error);
    }
    Ok(file)
}

/// Makes an empty file, which holds the name. That fails if the name is taken, also by a link
/// that leads nowhere, so nothing is ever replaced but this.
fn take_free_name(file: &Path) -> io::Result<PathBuf> {
    for file in number_names(file) {
        match fs::File::create_new(&file) {
            Ok(_) => return Ok(file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    unreachable!("there is always another number")
}

/// So that macOS checks a program from the internet before it opens it.
fn mark_as_downloaded(file: &Path) -> Result<()> {
    let url = NSURL::from_file_path(file).context("its path can't be used")?;
    // These are `kLSQuarantineTypeKey`, `kLSQuarantineTypeWebDownload` and
    // `kLSQuarantineAgentNameKey` in Apple's headers.
    let details = NSDictionary::from_slices(
        &[
            ns_string!("LSQuarantineType"),
            ns_string!("LSQuarantineAgentName"),
        ],
        &[
            ns_string!("LSQuarantineTypeWebDownload"),
            ns_string!("change-browse"),
        ],
    );
    let details: &AnyObject = details.as_ref();
    // SAFETY: The value has the type that this key needs.
    let marked =
        unsafe { url.setResourceValue_forKey_error(Some(details), NSURLQuarantinePropertiesKey) };
    marked.map_err(|error| anyhow!("it could not be marked as downloaded: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    #[test]
    fn only_what_you_chose_is_replaced() {
        let folder = TemporaryFolder::new();
        let path = |name: &str| folder.path().join(name);
        folder.write("a.txt", "old");
        std::os::unix::fs::symlink("/nowhere", path("a 2.txt")).unwrap();
        let put = |contents: &str, replaces| {
            folder.write("unfinished", contents);
            let file = path("a.txt");
            let placed = put_in_place(&path("unfinished"), &Place { file, replaces }).unwrap();
            assert_eq!(placed.bytes, contents.len() as u64);
            assert!(!path("unfinished").exists());
            placed.file
        };
        assert_eq!(put("new", false), path("a 3.txt"));
        assert_eq!(folder.read("a.txt"), "old");
        assert_eq!(folder.read("a 3.txt"), "new");
        assert_eq!(put("newer", true), path("a.txt"));
        assert_eq!(folder.read("a.txt"), "newer");

        let names = std::process::Command::new("xattr")
            .arg(path("a 3.txt"))
            .output();
        let names = String::from_utf8(names.unwrap().stdout).unwrap();
        assert!(names.contains("com.apple.quarantine"), "{names}");
    }

    #[test]
    fn a_folder_that_has_gone_is_a_problem_and_leaves_nothing() {
        let folder = TemporaryFolder::new();
        folder.write("unfinished", "a");
        let unfinished = folder.path().join("unfinished");
        let place = Place {
            file: folder.path().join("gone/a.txt"),
            replaces: false,
        };
        assert!(put_in_place(&unfinished, &place).is_err());
        assert!(!unfinished.exists());
    }
}
