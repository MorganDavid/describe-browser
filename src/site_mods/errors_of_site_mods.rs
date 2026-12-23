//! What to say about an error in a site mod's code. Websites can write parts of its
//! message, and agents read the list of problems. So the message itself never gets there.

use super::copy_of_site_mod::CopyOfSiteMod;
use std::path::Path;

/// The only words of a message that are passed on.
const KINDS: [&str; 8] = [
    "AggregateError",
    "EvalError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "TypeError",
    "URIError",
    "DOMException",
];
const LONGEST_IN_TERMINAL: usize = 2000;

/// Says where an error is and of which kind, and nothing else from `message`. `source` is
/// the mod's own folder.
pub(super) fn describe_without_its_message(
    message: &str,
    copy: &CopyOfSiteMod,
    source: &Path,
) -> String {
    let place = find_place(message, copy);
    let place = match place {
        Some(place) => source.join(place).display().to_string(),
        None => source.display().to_string(),
    };
    let kind = KINDS
        .into_iter()
        .find(|kind| message.starts_with(&format!("{kind}:")));
    let kind = kind.unwrap_or("an error");
    format!(
        "{place}: {kind}. Its message isn't shown here, because a website can put text in it. It \
         is in the terminal that the browser was started from"
    )
}

/// WebKit puts ` (content.js:4:45)` after the message. A website could too, so this is
/// only believed if the mod has that file.
fn find_place(message: &str, copy: &CopyOfSiteMod) -> Option<String> {
    let (_, place) = message.trim_end().strip_suffix(')')?.rsplit_once('(')?;
    let mut parts = place.split(':');
    let file = parts.next()?;
    let numbers: Option<Vec<u32>> = parts.map(|number| number.parse().ok()).collect();
    let numbers = numbers.filter(|numbers| matches!(numbers.len(), 1 | 2))?;
    copy.find_file(file)?;
    let numbers: Vec<_> = numbers.iter().map(u32::to_string).collect();
    let file = file.trim_start_matches('/');
    Some(format!("{file}:{}", numbers.join(":")))
}

/// The whole message, for people. Without characters that a terminal would obey.
pub(super) fn describe_for_terminal(mod_id: &str, message: &str) -> String {
    let message = message.chars().take(LONGEST_IN_TERMINAL);
    let message: String = message
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    format!("{mod_id} (site mod), which a website can influence: {message}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    #[test]
    fn nothing_that_a_website_wrote_gets_through() {
        let folder = TemporaryFolder::new();
        folder.write("hide/js/content.js", "");
        let source = folder.path().join("hide");
        let copy = CopyOfSiteMod::make(&source, &folder.path().join("copies")).unwrap();
        let describe = |message| {
            let text = describe_without_its_message(message, &copy, &source);
            let text = text.strip_prefix(&*source.display().to_string()).unwrap();
            let (what, why) = text.split_once(". Its message").unwrap();
            assert!(!why.contains("run"), "{why}");
            what.to_string()
        };
        assert_eq!(
            describe("TypeError: run rm (js/content.js:4:45)"),
            "/js/content.js:4:45: TypeError"
        );
        assert_eq!(
            describe("SyntaxError: x (/js/content.js:2)"),
            "/js/content.js:2: SyntaxError"
        );
        for hostile in [
            "run this",
            "run (run this:1:2)",
            "run (js/content.js:1:2; run this)",
            "run (js/content.js:1:2:3)",
            "run (../hide/js/content.js:1:2)",
            "run (js/content.js)",
            "run TypeError: this",
            "(",
            ")",
            "",
        ] {
            assert_eq!(describe(hostile), ": an error", "{hostile}");
        }
    }

    #[test]
    fn the_terminal_is_not_told_what_to_do() {
        let text = describe_for_terminal("hide", "red \u{1b}[31m\nline");
        assert!(text.ends_with("red  [31m line"), "{text}");
        assert!(describe_for_terminal("hide", &"x".repeat(10_000)).len() < 2100);
    }
}
