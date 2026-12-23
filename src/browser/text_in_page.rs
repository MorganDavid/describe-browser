//! What the browser and the web engine say to each other about the text of a page.

use serde::{Deserialize, Serialize};

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSearch {
    pub text: String,
    pub match_case: bool,
    pub whole_words: bool,
    pub ignore_accents: bool,
    /// Whether `text` is a regular expression.
    pub is_pattern: bool,
    /// How many matches to return. All are counted.
    pub limit: usize,
}

/// A part of the text of a page. The page may have changed since, so whoever uses it
/// checks that `text` is still there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextRange {
    /// Counted as JavaScript does, in the text that the engine made of the page.
    pub start: usize,
    pub end: usize,
    pub text: String,
    /// The frame it is in, such as "0.2": the third one in the first one of the page. Empty
    /// for the page itself.
    #[serde(default)]
    pub frame: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TextMatch {
    pub range: TextRange,
    /// Some text around it, for people to read.
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoundText {
    /// May be more than there are `matches`.
    pub count: usize,
    pub matches: Vec<TextMatch>,
}

/// Replaces the one with the same owner and name. Without ranges, it only removes that.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextHighlight {
    pub owner: String,
    pub name: String,
    pub ranges: Vec<TextRange>,
    pub color: HighlightColor,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HighlightColor {
    /// Of the colour in the theme.
    pub name: String,
    /// Both are like "#ffe066".
    pub background: String,
    pub text: String,
}
