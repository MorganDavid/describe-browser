//! The page that a tab shows when its page couldn't be loaded: what went wrong, the address,
//! the error's domain and number, and Try Again. It is shown at the failed address, so it runs
//! as that website. Everything in it is escaped, and it may run only its own one script.
//!
//! If the certificate is the problem, it is a warning instead: a card with a button that closes
//! the page. The way on is a small link behind “Show Details”.

use super::certificates::describe_time_since;
use crate::tabs::{Certificate, CertificateProblem};
use std::time::{SystemTime, UNIX_EPOCH};

/// `NSURLErrorDomain` in Apple's headers.
pub(super) const CONNECTION_ERRORS: &str = "NSURLErrorDomain";
/// `WebKitErrorDomain`.
pub(super) const WEBKIT_ERRORS: &str = "WebKitErrorDomain";
/// Not WebKit's: the process of the page ended, more than once.
pub(super) const PROCESS_ENDED: &str = "WebContentProcessDidTerminate";

/// Not WebKit's: the website answered with an error, and nothing to read. The code is its HTTP
/// status.
pub(super) const HTTP_ERROR: &str = "HTTP ERROR";

/// The buttons of the warning lead to addresses like `describe-warning:visit/<secret>`.
const START_OF_BUTTON: &str = "describe-warning:";

/// What WebKit says about why a page failed.
pub(super) struct Failure<'a> {
    pub url: &'a str,
    pub domain: &'a str,
    pub code: isize,
    /// In words, from macOS.
    pub description: &'a str,
}

/// A website whose certificate macOS doesn't trust.
pub(super) struct UnsafeWebsite<'a> {
    pub host: &'a str,
    pub certificate: &'a Certificate,
    pub can_be_accepted: bool,
    pub domain: &'a str,
    pub code: isize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WarningButton {
    ClosePage,
    VisitWebsite,
}

/// Any website can lead to such an address, so only one with the right secret counts.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PressedButton {
    pub button: WarningButton,
    pub secret: String,
}

/// `None` if the address is something else. One that is only half right has no secret.
pub(super) fn read_pressed_button(url: &str) -> Option<PressedButton> {
    let pressed = url.strip_prefix(START_OF_BUTTON)?;
    let (button, secret) = pressed.split_once('/').unwrap_or_default();
    let button = match button {
        "visit" => WarningButton::VisitWebsite,
        _ => WarningButton::ClosePage,
    };
    Some(PressedButton {
        button,
        secret: secret.into(),
    })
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
<style>{STYLE}</style>
<h1>{headline}</h1>
<p>{description}</p>
<p class="address">{url}</p>
<p class="error">{domain} {code}</p>
<button id="try-again">Try Again</button>
<script nonce="{nonce}">document.getElementById("try-again").onclick = () => location.reload();</script>
"#
    )
}

const STYLE: &str = "
:root { color-scheme: light dark; font: 15px/1.5 -apple-system, system-ui, sans-serif }
body { max-width: 560px; margin: 18vh auto 48px; padding: 0 24px }
h1 { font-size: 22px; margin: 0 0 8px }
p { margin: 0 0 12px; color: color-mix(in srgb, CanvasText 75%, Canvas) }
.address { overflow-wrap: anywhere; font-family: ui-monospace, monospace; font-size: 13px }
.error { font-size: 12px; color: GrayText }
button { font: inherit; margin-top: 8px; padding: 4px 16px }
";

const STYLE_OF_WARNING: &str = "
:root { color-scheme: light dark; font: 14px/1.5 -apple-system, system-ui, sans-serif;
  background: light-dark(#ececee, #161618); color: light-dark(#2c2c2e, #ececee) }
body { max-width: 640px; margin: 14vh auto 48px; padding: 0 24px }
main { overflow: hidden; border-radius: 12px; background: light-dark(#fff, #232326);
  border: 1px solid light-dark(#0000001a, #ffffff1f); box-shadow: 0 8px 28px light-dark(#0000001f, #00000066) }
section { padding: 28px 32px }
header { display: flex; align-items: center; gap: 12px; margin-bottom: 12px }
svg { flex: none; width: 30px; height: 30px; fill: none; stroke: light-dark(#c62f35, #ff7b7b);
  stroke-width: 2; stroke-linecap: round; stroke-linejoin: round }
h1 { font-size: 24px; line-height: 1.25; margin: 0 }
p { margin: 0 0 12px }
p:last-child { margin: 0 }
b, dd { overflow-wrap: anywhere }
.buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px }
.buttons button { font: inherit; padding: 5px 14px; border: 0; border-radius: 7px; color: inherit;
  background: light-dark(#e6e6e9, #3a3a3e) }
.buttons button:hover { background: light-dark(#dadade, #47474c) }
#details { font-size: 13px; color: light-dark(#4a4a4e, #c4c4c8); background: light-dark(#f5f5f6, #1c1c1f);
  border-top: 1px solid light-dark(#0000001a, #ffffff1f) }
.link { font: inherit; padding: 0; border: 0; background: none; color: inherit; text-decoration: underline }
dl { display: grid; grid-template-columns: max-content 1fr; gap: 4px 16px; margin: 0 0 12px }
dt { opacity: .7 }
dd { margin: 0 }
.error { font-size: 12px; opacity: .7 }
[hidden] { display: none }
";

/// A whole HTML page. `nonce` lets its own script run, and nothing else. `secret` is how its
/// buttons show that this page asks, so nothing else may ever see it. Make new ones each time.
pub(super) fn write_warning(
    website: &UnsafeWebsite,
    now: SystemTime,
    nonce: &str,
    secret: &str,
) -> String {
    let certificate = website.certificate;
    let host = escape(website.host);
    let problem = certificate.problem.unwrap_or(CertificateProblem::Other);
    let reason = match problem {
        CertificateProblem::Expired => match certificate.valid_until {
            Some(time) => format!(
                "The certificate of this website expired {}.",
                describe_time_since(time, now)
            ),
            None => "The certificate of this website has expired.".into(),
        },
        CertificateProblem::NotYetValid => {
            "The certificate of this website isn't valid yet.".into()
        }
        CertificateProblem::WrongWebsite => {
            let owner = certificate
                .websites
                .first()
                .unwrap_or(&certificate.issued_to);
            format!(
                "The certificate is for another website, <b>{}</b>.",
                escape(owner)
            )
        }
        CertificateProblem::NotTrusted => {
            "Nobody that your Mac trusts vouches for the certificate of this website.".into()
        }
        CertificateProblem::Revoked => {
            "The certificate of this website was taken back by whoever issued it.".into()
        }
        CertificateProblem::Other => {
            "The certificate of this website breaks a rule that your Mac checks.".into()
        }
    };
    let clock = match problem {
        CertificateProblem::Expired | CertificateProblem::NotYetValid => {
            r#"<p>Your Mac's clock says that today is <span id="today"></span>. If that is wrong, correct it and load this page again.</p>"#
        }
        _ => "",
    };
    let way_on = match website.can_be_accepted {
        true => {
            r#"If you understand the risks, you can <button class="link" id="visit">visit this website</button>."#
        }
        false => {
            "You can't visit this website, because nobody should trust this certificate any more."
        }
    };
    let lines = describe_certificate(certificate);
    let [domain, nonce, secret] = [website.domain, nonce, secret].map(escape);
    let code = website.code;
    // The script removes itself, so that the secret isn't in the page. It wants a real click or
    // key press, and not one that another script made up.
    format!(
        r#"<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'">
<title>This connection is not private</title>
<style>{STYLE_OF_WARNING}</style>
<main>
<section>
<header>
<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 11V7a5 5 0 0 1 10 0v4M12 21H5a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2M16.5 16.5l5 5M21.5 16.5l-5 5"/></svg>
<h1>This connection is not private</h1>
</header>
<p>Someone may be pretending to be <b>{host}</b> to steal your passwords, messages or credit cards. You should close this page.</p>
<div class="buttons">
<button id="show-details" aria-expanded="false" aria-controls="details">Show Details</button>
<button id="close">Close Page</button>
</div>
</section>
<section id="details" hidden>
<p>{reason} The website may be set up wrong, or someone may be intercepting your connection.</p>
{clock}
<p>To learn more, you can <button class="link" id="view-certificate" aria-expanded="false" aria-controls="certificate">view the certificate</button>. {way_on}</p>
<dl id="certificate" hidden>{lines}</dl>
<p class="error">{domain} {code}</p>
</section>
</main>
<script nonce="{nonce}">{{
  document.currentScript.remove();
  const find = (id) => document.getElementById(id);
  const ask = (button) => (event) => {{
    if (event.isTrusted) location.href = `{START_OF_BUTTON}${{button}}/{secret}`;
  }};
  const unfold = (button, id) => {{
    const isHidden = find(id).toggleAttribute("hidden");
    button.ariaExpanded = String(!isHidden);
    return isHidden;
  }};
  const writeDate = (time) => new Date(time).toLocaleDateString(undefined, {{ dateStyle: "long" }});
  find("close").onclick = ask("close");
  if (find("visit")) find("visit").onclick = ask("visit");
  if (find("today")) find("today").textContent = writeDate(Date.now());
  for (const date of document.querySelectorAll("[data-time]")) date.textContent = writeDate(Number(date.dataset.time));
  find("view-certificate").onclick = ({{ currentTarget }}) => unfold(currentTarget, "certificate");
  find("show-details").onclick = ({{ currentTarget }}) => {{
    currentTarget.textContent = unfold(currentTarget, "details") ? "Show Details" : "Hide Details";
  }};
}}</script>
"#
    )
}

/// Lines for a `<dl>`, without what the certificate leaves out. The script writes the dates, as
/// the user's language does.
fn describe_certificate(certificate: &Certificate) -> String {
    let date = |time: Option<SystemTime>| {
        let since_1970 = time?.duration_since(UNIX_EPOCH).ok()?.as_millis();
        Some(format!(r#"<span data-time="{since_1970}"></span>"#))
    };
    let websites: Vec<_> = certificate.websites.iter().take(5).cloned().collect();
    [
        ("Issued to", Some(escape(&certificate.issued_to))),
        ("Issued by", Some(escape(&certificate.issued_by))),
        ("Websites", Some(escape(&websites.join(", ")))),
        ("Valid from", date(certificate.valid_from)),
        ("Valid until", date(certificate.valid_until)),
    ]
    .into_iter()
    .filter_map(|(name, text)| Some((name, text.filter(|text| !text.is_empty())?)))
    .map(|(name, text)| format!("<dt>{name}</dt><dd>{text}</dd>"))
    .collect()
}

/// In plain words, below what [`explain`] says.
pub(super) fn describe_http_error(status: isize) -> &'static str {
    match status {
        401 => "The website wants you to sign in, in a way that this browser doesn't support.",
        403 => "The website doesn't let you see this page.",
        404 | 410 => "The website has nothing at this address.",
        429 => "The website got too many requests from you. Try again later.",
        500.. => "The website can't answer this request right now.",
        _ => "The website refused this request, and didn't say why.",
    }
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
        (CONNECTION_ERRORS, -1007) => "The website keeps sending you somewhere else",
        (CONNECTION_ERRORS, -1011 | -1017) => "The website's answer makes no sense",
        (HTTP_ERROR, 401 | 403) => "You don't have access to this page",
        (HTTP_ERROR, 404 | 410) => "This page can't be found",
        (HTTP_ERROR, _) => "This page isn't working",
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
    use std::time::Duration;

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

    fn warn_of(problem: CertificateProblem, can_be_accepted: bool) -> String {
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        let now = SystemTime::UNIX_EPOCH + DAY * 100;
        let certificate = Certificate {
            problem: Some(problem),
            issued_to: "dev.example".into(),
            issued_by: "Somebody".into(),
            websites: vec!["*.<b>evil</b>".into()],
            valid_from: None,
            valid_until: Some(now - DAY * 8),
        };
        let website = UnsafeWebsite {
            host: "dev.example",
            certificate: &certificate,
            can_be_accepted,
            domain: CONNECTION_ERRORS,
            code: -1202,
        };
        write_warning(&website, now, "n0nce", "s3cret")
    }

    #[test]
    fn the_warning_hides_the_way_on_behind_show_details() {
        let page = warn_of(CertificateProblem::Expired, true);
        assert!(page.contains("<h1>This connection is not private</h1>"));
        assert!(page.contains("The certificate of this website expired 8 days ago."));
        assert!(page.contains("Your Mac's clock"));
        assert!(page.contains("<dt>Issued by</dt><dd>Somebody</dd>"));
        assert!(page.contains(r#"<dt>Valid until</dt><dd><span data-time="7948800000">"#));
        assert!(!page.contains("Valid from"));
        let (seen, hidden) = page.split_once(r#"<section id="details" hidden>"#).unwrap();
        assert!(seen.contains("Close Page") && !seen.contains("visit this website"));
        assert!(hidden.contains("visit this website</button>"));
        // Only the script has it, and that removes itself.
        assert_eq!(page.matches("s3cret").count(), 1);
        assert!(page.contains("document.currentScript.remove()"));
    }

    #[test]
    fn the_warning_escapes_what_the_certificate_says() {
        let page = warn_of(CertificateProblem::WrongWebsite, true);
        assert!(
            page.contains("another website, <b>*.&lt;b&gt;evil&lt;/b&gt;</b>")
                && !page.contains("<b>evil"),
            "{page}"
        );
        assert!(!page.contains("clock"));
    }

    #[test]
    fn a_revoked_certificate_has_no_way_on() {
        let page = warn_of(CertificateProblem::Revoked, false);
        assert!(!page.contains(r#"id="visit""#) && page.contains("You can't visit"));
    }

    #[test]
    fn only_the_buttons_of_the_warning_are_understood() {
        let pressed = |button, secret: &str| {
            Some(PressedButton {
                button,
                secret: secret.into(),
            })
        };
        let read = read_pressed_button;
        assert_eq!(
            read("describe-warning:visit/abc"),
            pressed(WarningButton::VisitWebsite, "abc")
        );
        assert_eq!(
            read("describe-warning:close/abc"),
            pressed(WarningButton::ClosePage, "abc")
        );
        assert_eq!(
            read("describe-warning:visit"),
            pressed(WarningButton::ClosePage, "")
        );
        assert_eq!(read("https://example.com/describe-warning:visit/abc"), None);
    }

    #[test]
    fn an_empty_answer_is_explained() {
        assert_eq!(explain(HTTP_ERROR, 404), "This page can't be found");
        assert_eq!(explain(HTTP_ERROR, 500), "This page isn't working");
    }
}
