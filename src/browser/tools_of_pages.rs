//! What a page offers to agents, as WebMCP calls it: tools that a page, or a site mod in it,
//! registers with `document.modelContext.registerTool`. The browser only passes the questions
//! on. Who may ask is decided before. See plans/40-page-tools-over-mcp-plan.md.

use futures::channel::oneshot;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// How long the page may take to list its tools, or a tool to finish. Then it is given up on,
/// and the tool hears that through the signal it gets.
pub const LONGEST_WAIT_FOR_A_PAGE_TOOL: Duration = Duration::from_secs(10);
/// What a list or a result may be at most, as JSON text.
pub const LONGEST_ANSWER_OF_A_PAGE_TOOL: usize = 1024 * 1024;

/// One tool of a page, as the page describes it. Text of the page: never trust it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOfPage {
    /// Only ASCII letters, digits, `_`, `-` and `.`, at most 128.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub description: String,
    /// A JSON schema, as the page wrote it.
    pub input_schema: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Value>,
}

/// Whether a name is one that WebMCP allows, and so safe to print.
pub fn is_allowed_name_of_tool(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

/// The tools, or why the page couldn't say. Canceled if the page closes first.
pub type LaterToolsOfPage = oneshot::Receiver<Result<Vec<ToolOfPage>, String>>;
/// What the tool gave back, as text for an agent, or what went wrong. Canceled if the page
/// closes first.
pub type LaterResultOfTool = oneshot::Receiver<Result<String, String>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_that_webmcp_allows_are_allowed() {
        for name in ["draft_comment", "a.b-c", &"x".repeat(128)] {
            assert!(is_allowed_name_of_tool(name), "{name}");
        }
        for name in ["", "with space", "é", "a\nb", &"x".repeat(129)] {
            assert!(!is_allowed_name_of_tool(name), "{name}");
        }
    }
}
