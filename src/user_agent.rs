//! What the browser calls itself to websites: its user agent. Pages and icon downloads
//! both send this, so that websites see one browser.

/// Safari's user agent, so that websites send what they send Safari, with our name at
/// the end. Without `Version/… Safari/…`, some websites, such as Google, think that the
/// browser is old and send a plain page. macOS stays at 10_15_7, as in Safari, which has
/// frozen it.
pub const USER_AGENT_THAT_WEBSITES_SEE: &str = concat!(
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 ",
    "(KHTML, like Gecko) Version/18.0 Safari/605.1.15 DescribeBrowser/",
    env!("CARGO_PKG_VERSION"),
);

#[cfg(test)]
mod tests {
    use super::USER_AGENT_THAT_WEBSITES_SEE;

    #[test]
    fn websites_see_safari_and_then_describe_browser_with_its_version() {
        let safari_then_us = format!(
            "Version/18.0 Safari/605.1.15 DescribeBrowser/{}",
            env!("CARGO_PKG_VERSION")
        );
        assert!(USER_AGENT_THAT_WEBSITES_SEE.starts_with("Mozilla/5.0 (Macintosh;"));
        assert!(USER_AGENT_THAT_WEBSITES_SEE.ends_with(&safari_then_us));
    }
}
