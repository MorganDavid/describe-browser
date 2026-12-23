//! What a downloaded file may be called.

use std::path::{Path, PathBuf};

/// Longer names don't fit in macOS, which allows 255 bytes. This leaves room for a number.
const MOST_BYTES_IN_A_NAME: usize = 200;

/// `report.pdf`, `report 2.pdf` and so on without end, as Finder does.
pub(super) fn number_names(file: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let name = name.into_owned();
    let (start, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (&*name, ""),
    };
    let (start, ending) = (start.to_string(), ending.to_string());
    let first = file.to_path_buf();
    let others = first.clone();
    let others =
        (2_u64..).map(move |number| others.with_file_name(format!("{start} {number}{ending}")));
    std::iter::once(first).chain(others)
}

/// A website chooses the name. It must stay in the folder, and be seen there.
pub(super) fn make_safe_name(suggested: &str) -> String {
    let readable = suggested.chars().map(|character| match character {
        '/' | ':' | '\\' => '-',
        other => other,
    });
    let readable: String = readable
        .filter(|character| !character.is_control())
        .collect();
    let name = readable.trim().trim_start_matches('.').trim_start();
    if name.is_empty() {
        return "download".into();
    }
    if name.len() <= MOST_BYTES_IN_A_NAME {
        return name.into();
    }
    // The ending says what opens it.
    let ending = name.rfind('.').map(|dot| &name[dot..]);
    let ending = ending
        .filter(|ending| ending.len() <= 20)
        .unwrap_or_default();
    let mut start = MOST_BYTES_IN_A_NAME - ending.len();
    while !name.is_char_boundary(start) {
        start -= 1;
    }
    format!("{}{ending}", &name[..start])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_in_the_folder_and_can_be_seen() {
        for (suggested, expected) in [
            ("report.pdf", "report.pdf"),
            ("../../.zshrc", "-..-.zshrc"),
            (".zshrc", "zshrc"),
            ("a/b:c\\d\n.txt", "a-b-c-d.txt"),
            ("...", "download"),
            ("", "download"),
        ] {
            assert_eq!(make_safe_name(suggested), expected);
        }
        let long = make_safe_name(&format!("{}.pdf", "ö".repeat(500)));
        assert!(long.len() <= MOST_BYTES_IN_A_NAME && long.ends_with("ö.pdf"));
    }

    #[test]
    fn the_number_comes_before_the_ending() {
        for (file, third) in [
            ("/d/a.pdf", "/d/a 3.pdf"),
            ("/d/b", "/d/b 3"),
            ("/d/c.tar.gz", "/d/c.tar 3.gz"),
        ] {
            let names: Vec<_> = number_names(Path::new(file)).take(3).collect();
            assert_eq!(names[0], Path::new(file));
            assert_eq!(names[2], Path::new(third));
        }
    }
}
