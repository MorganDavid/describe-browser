//! Tools that pages offer to agents: a script of the browser in the page's own world, which
//! defines `document.modelContext.registerTool`, and the questions that Rust asks it. It is
//! the only script of ours in the page's world, because site mods with `"world": "MAIN"` must
//! reach it. Everything that comes back is text of the page, and is checked here.

use crate::browser::{
    LONGEST_ANSWER_OF_A_PAGE_TOOL, LONGEST_WAIT_FOR_A_PAGE_TOOL, LaterResultOfTool,
    LaterToolsOfPage, ToolOfPage, is_allowed_name_of_tool,
};
use block2::RcBlock;
use futures::channel::oneshot;
use objc2::{MainThreadMarker, MainThreadOnly as _, rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::{
    WKContentWorld, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use serde::Deserialize;
use serde_json::Value;
use std::cell::Cell;

const SCRIPT: &str = include_str!("tools_of_page.js");

/// Returns JSON text, or nothing if the page has no tools, such as one that isn't secure. Only
/// at the checked address: while a tab loads another, `WKWebView.URL` is already the new one,
/// and the old page must not show its tools as the new one's.
const LIST: &str = "if (location.href !== address) return 'MOVED'; \
     return globalThis.__describePageTools?.listTools() ?? null;";
/// The address is checked in the page, at the moment of the call, because the page may have
/// moved on since Rust checked it. A page can't change what `location.href` says.
const CALL: &str = "if (location.href !== address) return 'MOVED'; \
     return await globalThis.__describePageTools?.callTool(name, args, Number(limit)) ?? null;";

/// Lets the script into the top frame of the pages of this configuration, before their own
/// scripts. Call this once for each.
pub(super) fn let_tools_script_into_pages_of(
    configuration: &WKWebViewConfiguration,
    main_thread: MainThreadMarker,
) {
    // SAFETY: We are on the main thread.
    unsafe {
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(main_thread),
            &NSString::from_str(SCRIPT),
            WKUserScriptInjectionTime::AtDocumentStart,
            true,
            &WKContentWorld::pageWorld(main_thread),
        );
        configuration.userContentController().addUserScript(&script);
    }
}

pub(super) fn ask_for_tools(page: &WKWebView, checked_address: &str) -> LaterToolsOfPage {
    let (sender, receiver) = oneshot::channel();
    call_in_page_world(page, LIST, &[("address", checked_address)], move |answer| {
        sender.send(understand_list(answer)).ok();
    });
    receiver
}

/// `checked_address` is where Rust checked that the agent may go. If the page is elsewhere
/// now, the tool isn't called.
pub(super) fn call_tool(
    page: &WKWebView,
    checked_address: &str,
    name: &str,
    arguments_as_json: &str,
) -> LaterResultOfTool {
    let (sender, receiver) = oneshot::channel();
    let limit = LONGEST_WAIT_FOR_A_PAGE_TOOL.as_millis().to_string();
    let arguments = [
        ("address", checked_address),
        ("name", name),
        ("args", arguments_as_json),
        ("limit", &limit),
    ];
    call_in_page_world(page, CALL, &arguments, move |answer| {
        sender.send(understand_result(answer)).ok();
    });
    receiver
}

/// What the page answered: its text, nothing, or an error, such as when the page went away.
#[derive(Debug, PartialEq)]
pub(super) enum AnswerOfPage {
    Text(String),
    Nothing,
    Failed,
}

fn understand_list(answer: AnswerOfPage) -> Result<Vec<ToolOfPage>, String> {
    let text = match answer {
        AnswerOfPage::Text(text) if text == "MOVED" => {
            return Err("the tab is going to another address".into());
        }
        AnswerOfPage::Text(text) => text,
        AnswerOfPage::Nothing => return Ok(Vec::new()),
        AnswerOfPage::Failed => return Err("the page couldn't be asked for its tools".into()),
    };
    if text.len() > LONGEST_ANSWER_OF_A_PAGE_TOOL {
        return Err("the page's list of tools is longer than 1 MB".into());
    }
    let Ok(Value::Array(listed)) = serde_json::from_str(&text) else {
        return Err("the page's list of tools makes no sense".into());
    };
    // One that makes no sense is left out, and the rest are still offered.
    let tools = listed.into_iter().filter_map(|tool| {
        let tool: ToolOfPage = serde_json::from_value(tool).ok()?;
        let makes_sense = is_allowed_name_of_tool(&tool.name)
            && !tool.description.trim().is_empty()
            && tool.input_schema.is_object();
        makes_sense.then_some(tool)
    });
    Ok(tools.collect())
}

/// What the script answers for a call.
#[derive(Deserialize)]
#[serde(untagged)]
enum AnswerOfCall {
    Worked { result: String },
    Failed { problem: String },
}

fn understand_result(answer: AnswerOfPage) -> Result<String, String> {
    let text = match answer {
        AnswerOfPage::Text(text) if text == "MOVED" => {
            return Err("the tab went to another address before the tool was called".into());
        }
        AnswerOfPage::Text(text) => text,
        AnswerOfPage::Nothing => return Err("the page offers no tools".into()),
        AnswerOfPage::Failed => {
            return Err("the page went away or changed before the tool finished".into());
        }
    };
    if text.len() > LONGEST_ANSWER_OF_A_PAGE_TOOL {
        return Err("the tool's result is longer than 1 MB".into());
    }
    match serde_json::from_str(&text) {
        Ok(AnswerOfCall::Worked { result }) => Ok(describe_result_for_agents(&result)),
        Ok(AnswerOfCall::Failed { problem }) => Err(problem),
        Err(_) => Err("the page's answer makes no sense".into()),
    }
}

/// Text as it is. MCP's `{ content: [{ type: "text", text }] }`, which WebMCP tools often
/// return, as its text. Anything else as JSON.
fn describe_result_for_agents(result_as_json: &str) -> String {
    let Ok(result) = serde_json::from_str::<Value>(result_as_json) else {
        return result_as_json.into();
    };
    if let Value::String(text) = result {
        return text;
    }
    let texts = result["content"].as_array().map(|content| {
        let texts = content.iter().map(|part| match part["type"].as_str() {
            Some("text") => part["text"].as_str(),
            _ => None,
        });
        texts.collect::<Option<Vec<_>>>()
    });
    match texts {
        Some(Some(texts)) if !texts.is_empty() => texts.join("\n"),
        _ => result_as_json.into(),
    }
}

/// In the top frame. The arguments are text.
pub(super) fn call_in_page_world(
    page: &WKWebView,
    body: &str,
    arguments: &[(&str, &str)],
    when_done: impl FnOnce(AnswerOfPage) + 'static,
) {
    let when_done = Cell::new(Some(when_done));
    let block = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit gives objects that live until this returns, or null.
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        let answer = match (result, error) {
            (_, Some(_)) => AnswerOfPage::Failed,
            (Some(result), None) => match result.downcast_ref::<NSString>() {
                Some(text) => AnswerOfPage::Text(text.to_string()),
                None => AnswerOfPage::Failed,
            },
            (None, None) => AnswerOfPage::Nothing,
        };
        if let Some(when_done) = when_done.take() {
            when_done(answer);
        }
    });
    let keys: Vec<Retained<NSString>> = arguments
        .iter()
        .map(|(key, _)| NSString::from_str(key))
        .collect();
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<Retained<AnyObject>> = arguments
        .iter()
        .map(|(_, value)| Retained::into_super(Retained::into_super(NSString::from_str(value))))
        .collect();
    let arguments = NSDictionary::from_retained_objects(&keys, &values);
    // SAFETY: We are on the main thread, and every argument is a string.
    unsafe {
        page.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(body),
            Some(&arguments),
            None,
            &WKContentWorld::pageWorld(page.mtm()),
            Some(&block),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> AnswerOfPage {
        AnswerOfPage::Text(text.into())
    }

    #[test]
    fn tools_that_make_no_sense_are_left_out() {
        let listed = serde_json::json!([
            { "name": "ok", "description": "Does it.", "inputSchema": { "type": "object" } },
            { "name": "has space", "description": "d", "inputSchema": {} },
            { "name": "no_description", "description": " ", "inputSchema": {} },
            { "name": "no_schema", "description": "d", "inputSchema": "none" },
            { "name": 4 },
        ]);
        let tools = understand_list(text(&listed.to_string())).unwrap();
        let names: Vec<_> = tools.iter().map(|tool| &*tool.name).collect();
        assert_eq!(names, ["ok"]);
        assert_eq!(understand_list(AnswerOfPage::Nothing), Ok(Vec::new()));
        assert!(understand_list(text("MOVED")).unwrap_err().contains("another address"));
        assert!(understand_list(AnswerOfPage::Failed).is_err());
        assert!(understand_list(text("{}")).is_err());
        let long = format!("[\"{}\"]", "x".repeat(LONGEST_ANSWER_OF_A_PAGE_TOOL));
        assert!(understand_list(text(&long)).unwrap_err().contains("1 MB"));
    }

    #[test]
    fn a_result_is_text_for_the_agent_or_what_went_wrong() {
        let worked = |result: &str| {
            let answer = serde_json::json!({ "result": result }).to_string();
            understand_result(text(&answer))
        };
        assert_eq!(worked("\"plain\""), Ok("plain".into()));
        assert_eq!(worked("{\"a\":1}"), Ok("{\"a\":1}".into()));
        assert_eq!(worked("null"), Ok("null".into()));
        let content = r#"{"content":[{"type":"text","text":"one"},{"type":"text","text":"two"}]}"#;
        assert_eq!(worked(content), Ok("one\ntwo".into()));
        let picture = r#"{"content":[{"type":"image","data":"…"}]}"#;
        assert_eq!(worked(picture), Ok(picture.into()));
        let failed = understand_result(text(r#"{"problem":"The tool x failed: no"}"#));
        assert_eq!(failed, Err("The tool x failed: no".into()));
        assert!(understand_result(text("MOVED")).unwrap_err().contains("another address"));
        assert!(understand_result(AnswerOfPage::Nothing).is_err());
        assert!(understand_result(AnswerOfPage::Failed).unwrap_err().contains("went away"));
        let long = serde_json::json!({ "result": "x".repeat(LONGEST_ANSWER_OF_A_PAGE_TOOL) });
        assert!(understand_result(text(&long.to_string())).unwrap_err().contains("1 MB"));
    }
}
