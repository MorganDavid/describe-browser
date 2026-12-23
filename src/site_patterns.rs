//! Sites written as patterns, such as `https://*.example.com/*`. Web extensions call these
//! match patterns. Site mods name their sites with them, and the user allows sites for
//! terminals with them. A value with no state: it understands a pattern, writes it, and says
//! whether an address matches.

use url::{Host, Url};

/// Who lives under these isn't one organisation, such as in `*.co.uk`. Together with a
/// country of two letters.
const SHARED_BY_A_COUNTRY: [&str; 12] = [
    "ac", "co", "com", "edu", "go", "gob", "gov", "ne", "net", "or", "org", "gouv",
];

#[derive(Clone, Debug, PartialEq)]
pub struct SitePattern {
    scheme: Scheme,
    host: HostPattern,
    /// Starts with `/`.
    path: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scheme {
    Either,
    Http,
    Https,
}

#[derive(Clone, Debug, PartialEq)]
enum HostPattern {
    Every,
    /// This one too.
    SubdomainsOf(String),
    Only(String),
}

impl SitePattern {
    /// The error is for people, and doesn't repeat the pattern.
    pub fn understand(text: &str) -> Result<Self, String> {
        if text == "<all_urls>" {
            return Ok(Self {
                scheme: Scheme::Either,
                host: HostPattern::Every,
                path: "/*".into(),
            });
        }
        let example = "It should look like \"https://example.com/*\"";
        let (scheme, rest) = text.split_once("://").ok_or(example)?;
        let scheme = match scheme {
            "*" => Scheme::Either,
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            "file" => return Err("files on this Mac are never allowed".into()),
            _ => return Err("only http and https are allowed".into()),
        };
        let (host, path) = rest
            .find('/')
            .map(|slash| rest.split_at(slash))
            .ok_or_else(|| format!("it has no path. {example}"))?;
        let host = match host.strip_prefix("*.") {
            _ if host == "*" => HostPattern::Every,
            Some(host) => match understand_host(host)? {
                Host::Domain(host) => HostPattern::SubdomainsOf(host),
                _ => return Err("an IP address has no subdomains".into()),
            },
            None => HostPattern::Only(understand_host(host)?.to_string()),
        };
        Ok(Self {
            scheme,
            host,
            path: path.into(),
        })
    }

    /// Whether it has sites of people who have nothing to do with each other, such as
    /// `*://*.com/*`.
    pub fn is_wide(&self) -> bool {
        match &self.host {
            HostPattern::Every => true,
            HostPattern::Only(_) => false,
            HostPattern::SubdomainsOf(host) => {
                let parts: Vec<_> = host.split('.').filter(|part| !part.is_empty()).collect();
                match parts.as_slice() {
                    [] | [_] => true,
                    [shared, country] => country.len() == 2 && SHARED_BY_A_COUNTRY.contains(shared),
                    _ => false,
                }
            }
        }
    }

    /// The pattern of exactly this address, with its query, without its fragment and port.
    /// Only for `http` and `https`. A `*` in the address stands for any run of characters.
    pub fn for_exact_address(address: &str) -> Result<Self, String> {
        let url = Url::parse(address).map_err(|_| "it isn't a whole address".to_string())?;
        let scheme = match url.scheme() {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            _ => return Err("only http and https are allowed".into()),
        };
        let host = url.host().ok_or("it doesn't name a site")?.to_string();
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_string(),
        };
        Ok(Self {
            scheme,
            host: HostPattern::Only(host),
            path,
        })
    }

    /// Whether an address is one of these sites. Only `http` and `https` addresses can be.
    /// The path includes the query, not the fragment, and `*` stands for any run of
    /// characters in it. `*.example.com` also matches `example.com`, as in web extensions.
    /// Ports are left out, so `http://localhost/*` matches every port.
    pub fn matches_address(&self, address: &str) -> bool {
        let Ok(url) = Url::parse(address) else {
            return false;
        };
        let scheme_matches = match (self.scheme, url.scheme()) {
            (Scheme::Either, "http" | "https") => true,
            (Scheme::Http, "http") | (Scheme::Https, "https") => true,
            _ => false,
        };
        let Some(host) = url.host().map(|host| host.to_string()) else {
            return false;
        };
        let host_matches = match &self.host {
            HostPattern::Every => true,
            HostPattern::Only(only) => host == *only,
            HostPattern::SubdomainsOf(parent) => {
                host == *parent || host.ends_with(&format!(".{parent}"))
            }
        };
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_string(),
        };
        scheme_matches && host_matches && matches_with_stars(&self.path, &path)
    }

    /// `None` for `*`, which is either.
    pub fn names_scheme(&self) -> Option<&'static str> {
        match self.scheme {
            Scheme::Either => None,
            Scheme::Http => Some("http"),
            Scheme::Https => Some("https"),
        }
    }

    /// The host as written, without `*.`. `None` for every host.
    pub fn names_host(&self) -> Option<&str> {
        match &self.host {
            HostPattern::Every => None,
            HostPattern::SubdomainsOf(host) | HostPattern::Only(host) => Some(host),
        }
    }

    pub fn includes_subdomains(&self) -> bool {
        matches!(self.host, HostPattern::SubdomainsOf(_))
    }

    /// As it was understood, such as with the host in lower case. Understanding this again
    /// gives the same pattern.
    pub fn write(&self) -> String {
        let scheme = self.names_scheme().unwrap_or("*");
        let host = match &self.host {
            HostPattern::Every => "*".into(),
            HostPattern::SubdomainsOf(host) => format!("*.{host}"),
            HostPattern::Only(host) => host.clone(),
        };
        format!("{scheme}://{host}{}", self.path)
    }

    /// Whether `http:` is left out, because the manifest didn't name it.
    pub fn leaves_out_http(&self) -> bool {
        self.scheme == Scheme::Either && !self.is_wide()
    }

    /// What WebKit is told. A named site gets `http:` only if the manifest names that too,
    /// because anyone on the same network can change those pages.
    pub fn describe_for_web_engine(&self) -> String {
        let scheme = match self.scheme {
            Scheme::Http => "http",
            Scheme::Either if self.is_wide() => "*",
            Scheme::Either | Scheme::Https => "https",
        };
        let host = match &self.host {
            HostPattern::Every => "*".into(),
            HostPattern::SubdomainsOf(host) => format!("*.{host}"),
            HostPattern::Only(host) => host.clone(),
        };
        format!("{scheme}://{host}{}", self.path)
    }
}

/// Whether `text` is `pattern`, with each `*` in it standing for any run of characters.
fn matches_with_stars(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<_> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        // No star at all.
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

fn understand_host(host: &str) -> Result<Host, String> {
    if host.contains('*') {
        return Err(
            "a * can only be the whole name, or the start of it, as in *.example.com".into(),
        );
    }
    if !host.starts_with('[') && host.contains(':') {
        return Err("leave out the port. Every port of the site is allowed".into());
    }
    Host::parse(host).map_err(|_| "it doesn't name a site".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn understand(text: &str) -> SitePattern {
        SitePattern::understand(text).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    #[test]
    fn broad_patterns_count_as_every_site() {
        for wide in [
            "<all_urls>",
            "*://*/*",
            "https://*/*",
            "http://*/shop/*",
            "*://*.com/*",
            "*://*.com./*",
            "https://*.uk/*",
            "https://*.co.uk/*",
            "https://*.CO.JP/*",
        ] {
            assert!(understand(wide).is_wide(), "{wide}");
        }
        for named in [
            "https://example.com/*",
            "*://*.example.com/*",
            "https://*.example.co.uk/*",
            "https://*.hm.de/*",
            "http://localhost/*",
            "http://127.0.0.1/*",
        ] {
            assert!(!understand(named).is_wide(), "{named}");
        }
    }

    #[test]
    fn a_named_site_gets_plain_http_only_if_it_says_so() {
        let sites = |text| understand(text).describe_for_web_engine();
        assert_eq!(sites("*://*.Example.com/a*"), "https://*.example.com/a*");
        assert!(understand("*://example.com/*").leaves_out_http());
        assert_eq!(sites("http://example.com/*"), "http://example.com/*");
        assert_eq!(sites("https://münchen.de/*"), "https://xn--mnchen-3ya.de/*");
        assert_eq!(sites("<all_urls>"), "*://*/*");
        assert!(!understand("<all_urls>").leaves_out_http());
    }

    #[test]
    fn an_address_matches_only_its_own_sites() {
        let matches = |pattern: &str, address: &str| understand(pattern).matches_address(address);
        let pull = "https://github.com/MorganDavid/*/pull/42";
        assert!(matches(pull, "https://github.com/MorganDavid/describe/pull/42"));
        assert!(!matches(pull, "https://github.com/MorganDavid/describe/pull/420"));
        assert!(matches(pull, "https://github.com/MorganDavid/a/b/pull/42"));
        assert!(!matches(pull, "https://github.com/Other/describe/pull/42"));
        let exact = "https://example.com/page?a=1";
        assert!(matches(exact, "https://example.com/page?a=1#part"));
        assert!(!matches(exact, "https://example.com/page?a=12"));
        assert!(!matches(exact, "https://example.com/page"));
        assert!(matches("https://example.com/*", "https://example.com/"));
        assert!(matches("https://example.com/*", "https://EXAMPLE.com/a?b"));
        assert!(matches("https://*.example.com/*", "https://example.com/a"));
        assert!(matches("https://*.example.com/*", "https://a.b.example.com/a"));
        assert!(!matches("https://*.example.com/*", "https://badexample.com/a"));
        assert!(!matches("https://example.com/*", "https://a.example.com/"));
        assert!(!matches("https://example.com/*", "http://example.com/"));
        assert!(!matches("http://example.com/*", "https://example.com/"));
        assert!(matches("*://example.com/*", "http://example.com/"));
        assert!(matches("http://localhost/*", "http://localhost:8080/a"));
        assert!(matches("http://127.0.0.1/*", "http://127.0.0.1:1234/"));
        assert!(!matches("http://127.0.0.1/*", "http://localhost:1234/"));
        assert!(matches("https://example.com/a*b*c", "https://example.com/aXbYbc"));
        assert!(!matches("https://example.com/a*b*c", "https://example.com/aXcYb"));
        for never in ["mod://tab-page/", "data:text/html,a", "file:///a", "about:blank", "x"] {
            assert!(!matches("<all_urls>", never), "{never}");
        }
    }

    #[test]
    fn the_pattern_of_an_address_matches_only_that_address() {
        let pattern = SitePattern::for_exact_address("http://localhost:3000/pull/42?a=1#b").unwrap();
        assert_eq!(pattern.write(), "http://localhost/pull/42?a=1");
        assert!(pattern.matches_address("http://localhost:3000/pull/42?a=1#c"));
        assert!(!pattern.matches_address("http://localhost:3000/pull/420?a=1"));
        assert!(!pattern.matches_address("http://localhost:3000/pull/42"));
        assert_eq!(understand(&pattern.write()), pattern);
        assert!(SitePattern::for_exact_address("mod://tab-page").is_err());
        assert!(SitePattern::for_exact_address("nothing").is_err());
    }

    #[test]
    fn a_pattern_is_written_as_it_was_understood() {
        for (text, written) in [
            ("https://Example.com/*", "https://example.com/*"),
            ("*://*.example.com/a", "*://*.example.com/a"),
            ("<all_urls>", "*://*/*"),
            ("http://localhost/*", "http://localhost/*"),
        ] {
            let pattern = understand(text);
            assert_eq!(pattern.write(), written);
            assert_eq!(understand(&pattern.write()), pattern);
        }
        let pattern = understand("https://*.example.com/*");
        assert_eq!(pattern.names_scheme(), Some("https"));
        assert_eq!(pattern.names_host(), Some("example.com"));
        assert!(pattern.includes_subdomains());
        assert_eq!(understand("*://*/*").names_host(), None);
    }

    #[test]
    fn anything_else_is_refused_with_a_reason() {
        for (text, expected) in [
            ("file:///*", "files on this Mac"),
            ("ftp://example.com/*", "only http and https"),
            ("webkit-extension://*/*", "only http and https"),
            ("example.com", "should look like"),
            ("https://example.com", "no path"),
            ("https://exa*mple.com/*", "start of it"),
            ("http://localhost:8080/*", "port"),
            ("https://*.127.0.0.1/*", "no subdomains"),
            ("https:///*", "doesn't name a site"),
            ("https://a b/*", "doesn't name a site"),
        ] {
            let error = SitePattern::understand(text).unwrap_err();
            assert!(error.contains(expected), "{text}: {error}");
        }
    }
}
