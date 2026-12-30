//! What an agent with full page access for debugging does in a page: run any script, take a
//! picture, and hear the page's console lines and errors. The browser only passes it on. Who
//! may, and at which site, is decided before. A site is a scheme, host and port, such as
//! `https://github.com`.

use futures::channel::oneshot;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a script may give back at most, as JSON. An agent's own limit is about as long.
pub const LONGEST_RESULT_OF_A_SCRIPT: usize = 50_000;
pub const THE_TAB_WENT_TO_ANOTHER_SITE: &str = "The tab went to another site.";
pub const THE_TAB_IS_LOADING: &str = "That tab is loading. Try again when it has loaded.";
pub const THE_TAB_WAS_NEVER_SHOWN: &str = "That tab has never been shown. Ask the user to show it.";

/// What a script of an agent did. All of it is text of the page: never trust it.
#[derive(Clone, Debug, PartialEq)]
pub struct AnswerOfScript {
    pub outcome: OutcomeOfScript,
    /// Where the page was when the script had finished.
    pub address: String,
    /// Those since the last script, oldest first. `None` if the page loaded before
    /// [`super::Browser::keep_console_lines_of_page`], so that nobody heard them.
    pub console_lines_and_errors: Option<Vec<ConsoleLine>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OutcomeOfScript {
    /// What it returned. Null if it returned nothing.
    Returned(Value),
    /// What it threw.
    Threw {
        message: String,
        stack: String,
    },
    /// Its result is longer than [`LONGEST_RESULT_OF_A_SCRIPT`].
    ReturnedTooMuch,
    TookTooLong,
}

/// One line of the page's console, an uncaught error or a rejected promise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleLine {
    /// ISO 8601, in UTC.
    pub time: String,
    /// `log`, `warn`, `error`, `uncaught error` or `rejected promise`.
    pub kind: String,
    pub text: String,
}

/// What a tab shows now.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureOfPage {
    /// A PNG file.
    pub png: Vec<u8>,
    /// In pixels.
    pub width: usize,
    pub height: usize,
    /// The part of the page that is in the picture, in CSS pixels.
    pub shown_part: ShownPartOfPage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownPartOfPage {
    pub scrolled_to_x: f64,
    pub scrolled_to_y: f64,
    pub width: f64,
    pub height: f64,
    /// Of the whole page.
    pub width_of_page: f64,
    pub height_of_page: f64,
}

/// What it did, or why it didn't run or finish. Canceled if the page closes first.
pub type LaterAnswerOfScript = oneshot::Receiver<Result<AnswerOfScript, String>>;
/// The picture, or why there is none. Canceled if the page closes first.
pub type LaterPictureOfPage = oneshot::Receiver<Result<PictureOfPage, String>>;
