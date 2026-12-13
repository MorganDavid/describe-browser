//! Lucide's icons, with thinner lines.

use anyhow::Result;
use gpui::{AssetSource, SharedString};
use gpui_kit_assets::AllAssets;
use std::borrow::Cow;

/// Theirs are 2 thick, and in our design they are 1.75.
const THEIR_LINES: &str = "stroke-width=\"2\"";
const OUR_LINES: &str = "stroke-width=\"1.75\"";

/// Where `svg("icons/<name>.svg")` finds its picture.
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let Some(icon) = AllAssets.load(path)? else {
            return Ok(None);
        };
        let icon = String::from_utf8_lossy(&icon).replace(THEIR_LINES, OUR_LINES);
        Ok(Some(Cow::Owned(icon.into_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

/// Where the icon with this name is, such as `rotate-cw`. The error is for whoever
/// wrote the mod.
pub fn find_icon(name: &str) -> Result<SharedString, String> {
    let path = format!("icons/{name}.svg");
    match AllAssets::get(&path) {
        Some(_) => Ok(path.into()),
        None => Err(format!(
            "there is no icon named {name:?}. It should be a name from https://lucide.dev/icons, \
             such as \"rotate-cw\""
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_thinner_lines() {
        let icons = Icons.list("icons/").unwrap();
        assert!(icons.len() > 1800, "{}", icons.len());
        for path in icons {
            let icon = Icons.load(&path).unwrap().unwrap();
            let icon = String::from_utf8(icon.into_owned()).unwrap();
            assert!(!icon.contains(THEIR_LINES), "{path}");
        }
        let plus = Icons.load("icons/plus.svg").unwrap().unwrap();
        assert!(String::from_utf8_lossy(&plus).contains(OUR_LINES));
    }

    #[test]
    fn a_misspelled_icon_is_an_error() {
        assert_eq!(find_icon("rotate-cw").unwrap(), "icons/rotate-cw.svg");
        assert!(find_icon("rotate-cv").unwrap_err().contains("lucide.dev"));
    }
}
