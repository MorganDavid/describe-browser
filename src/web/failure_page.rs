//! The page that a tab shows when its page couldn't be loaded: what went wrong, the address,
//! the error's domain and number, and Try Again. It is shown at the failed address, so it runs
//! as that website. Everything in it is escaped, and it may run only its own one script.

/// `NSURLErrorDomain` in Apple's headers.
pub(super) const CONNECTION_ERRORS: &str = "NSURLErrorDomain";
/// `WebKitErrorDomain`.
pub(super) const WEBKIT_ERRORS: &str = "WebKitErrorDomain";
/// Not WebKit's: the process of the page ended, more than once.
pub(super) const PROCESS_ENDED: &str = "WebContentProcessDidTerminate";

/// What WebKit says about why a page failed.
pub(super) struct Failure<'a> {
    pub url: &'a str,
    pub domain: &'a str,
    pub code: isize,
    /// In words, from macOS.
    pub description: &'a str,
}

/// Not a failure: something else was loaded instead, or a link opened elsewhere.
pub(super) fn was_on_purpose(domain: &str, code: isize) -> bool {
    /// `NSURLErrorCancelled`.
    const CANCELED: isize = -999;
    /// `WebKitErrorFrameLoadInterruptedByPolicyChange` in Apple's headers: a navigation
    /// was refused, or became a download.
    const REFUSED: isize = 102;
    /// Not in Apple's headers. Something else shows the file.
    const SHOWN_BY_SOMETHING_ELSE: isize = 204;
    match domain {
        CONNECTION_ERRORS => code == CANCELED,
        WEBKIT_ERRORS => [REFUSED, SHOWN_BY_SOMETHING_ELSE].contains(&code),
        _ => false,
    }
}

/// A whole HTML page. `nonce` lets its own script run, and nothing else: make a new one
/// each time.
pub(super) fn write_failure_page(failure: &Failure, nonce: &str) -> String {
    let headline = explain(failure.domain, failure.code);
    let [headline, description, url, domain, nonce] = [
        headline,
        failure.description,
        failure.url,
        failure.domain,
        nonce,
    ]
    .map(escape);
    let code = failure.code;
    format!(
        r#"<!doctype html>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'">
<title>{headline}</title>
<style>
:root {{ color-scheme: light dark; font: 15px/1.5 -apple-system, system-ui, sans-serif }}
body {{ max-width: 560px; margin: 18vh auto 0; padding: 0 24px }}
h1 {{ font-size: 22px; margin: 0 0 8px }}
p {{ margin: 0 0 12px; color: color-mix(in srgb, CanvasText 75%, Canvas) }}
.address {{ overflow-wrap: anywhere; font-family: ui-monospace, monospace; font-size: 13px }}
.error {{ font-size: 12px; color: GrayText }}
button {{ font: inherit; margin-top: 8px; padding: 4px 16px }}
</style>
<h1>{headline}</h1>
<p>{description}</p>
<p class="address">{url}</p>
<p class="error">{domain} {code}</p>
<button id="try-again">Try Again</button>
<script nonce="{nonce}">document.getElementById("try-again").onclick = () => location.reload();</script>
"#
    )
}

/// In plain words. macOS's own description comes below it.
fn explain(domain: &str, code: isize) -> &'static str {
    match (domain, code) {
        (CONNECTION_ERRORS, -1003) => "This website's address wasn't found",
        (CONNECTION_ERRORS, -1004) => "The website didn't let the browser connect",
        (CONNECTION_ERRORS, -1009) => "You aren't connected to the internet",
        (CONNECTION_ERRORS, -1001) => "The website took too long to answer",
        (CONNECTION_ERRORS, -1005) => "The connection was lost",
        (CONNECTION_ERRORS, -1002) => "The browser can't open this kind of address",
        (CONNECTION_ERRORS, -1100) => "This file doesn't exist",
        (CONNECTION_ERRORS, -1206..=-1200) => "The connection to this website isn't safe",
        (WEBKIT_ERRORS, 103) => "Browsers don't open addresses with this port",
        (PROCESS_ENDED, _) => "This page stopped working",
        _ => "This page couldn't be opened",
    }
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            letter => escaped.push(letter),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_page_shows_everything_but_runs_nothing_of_it() {
        let failure = Failure {
            url: "https://evil.example/<script>alert(1)</script>?a=\"b\"&c='d'",
            domain: CONNECTION_ERRORS,
            code: -1003,
            description: "A server with the name <b>evil</b> could not be found.",
        };
        let page = write_failure_page(&failure, "n0nce");
        assert!(
            page.contains("<h1>This website&#39;s address wasn&#39;t found</h1>"),
            "{page}"
        );
        assert!(page.contains(
            "https://evil.example/&lt;script&gt;alert(1)&lt;/script&gt;?a=&quot;b&quot;&amp;c=&#39;d&#39;"
        ));
        assert!(
            page.contains("A server with the name &lt;b&gt;evil&lt;/b&gt; could not be found.")
        );
        assert!(page.contains("NSURLErrorDomain -1003"));
        assert!(!page.contains("<script>alert") && !page.contains("<b>evil"));
        assert_eq!(page.matches("<script").count(), 1);
        assert!(
            page.contains("script-src 'nonce-n0nce'") && page.contains(r#"<script nonce="n0nce">"#)
        );
    }

    #[test]
    fn only_real_failures_get_the_page() {
        assert!(was_on_purpose(CONNECTION_ERRORS, -999));
        assert!(was_on_purpose(WEBKIT_ERRORS, 102));
        assert!(was_on_purpose(WEBKIT_ERRORS, 204));
        for (domain, code) in [
            (CONNECTION_ERRORS, -1003),
            (CONNECTION_ERRORS, -1202),
            (WEBKIT_ERRORS, 103),
            ("SomeOtherDomain", -999),
        ] {
            assert!(!was_on_purpose(domain, code), "{domain} {code}");
        }
    }

    #[test]
    fn an_unknown_error_is_still_explained() {
        assert_eq!(
            explain(CONNECTION_ERRORS, -1202),
            "The connection to this website isn't safe"
        );
        assert_eq!(
            explain("SomeOtherDomain", 1),
            "This page couldn't be opened"
        );
    }
}
