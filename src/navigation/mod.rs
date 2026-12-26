//! Turns omnibox and new-tab input into a navigable URL.
//!
//! The rules are intentionally boring and predictable:
//! - explicit `http(s)://` URLs load directly;
//! - `browser://newtab` is internal; `about:blank` is allowed;
//! - other schemes (`file:`, `javascript:`, `data:`, …) are refused;
//! - host-like input (`example.com`, `localhost:3000`, `127.0.0.1`) becomes a URL;
//! - everything else becomes a search on the configured default engine.

use crate::config::{SearchConfig, NEWTAB_URL};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavError {
    Empty,
    BlockedScheme(String),
    InvalidUrl(String),
    InvalidSearchTemplate,
}

impl std::fmt::Display for NavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NavError::Empty => write!(f, "nothing to open"),
            NavError::BlockedScheme(scheme) => {
                write!(f, "the `{scheme}:` scheme is not allowed in Bowser")
            }
            NavError::InvalidUrl(reason) => write!(f, "invalid address: {reason}"),
            NavError::InvalidSearchTemplate => {
                write!(f, "the default search engine is misconfigured")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    NewTab,
    Url(String),
    Search { engine: String, url: String },
}

/// True when the string begins with an RFC 3986 scheme (`foo:`).
pub fn leading_scheme(input: &str) -> Option<&str> {
    let (candidate, _) = input.split_once(':')?;
    let mut chars = candidate.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        Some(candidate)
    } else {
        None
    }
}

fn looks_like_host_port(input: &str) -> bool {
    // host:port or [ipv6]:port
    if let Some(rest) = input.strip_prefix('[') {
        let Some((host, tail)) = rest.split_once("]:") else {
            return false;
        };
        let port = tail.split(['/', '?', '#']).next().unwrap_or("");
        return host.contains(':') && !port.is_empty() && port.chars().all(|c| c.is_ascii_digit());
    }
    let Some((host, tail)) = input.split_once(':') else {
        return false;
    };
    let host_is_plausible = host.eq_ignore_ascii_case("localhost")
        || host.starts_with("127.")
        || host.starts_with("0.0.0.0")
        || (host.contains('.')
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')));
    host_is_plausible
        && tail
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn is_local_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    host.parse::<std::net::IpAddr>().is_ok()
}

fn host_with_dot(input: &str) -> bool {
    let authority = input
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    let host = authority.split(':').next().unwrap_or_default();
    host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
}

/// Build the URL for a search query on a specific engine.
pub fn search_url(template: &str, query: &str) -> Result<String, NavError> {
    if !template.contains("{query}") {
        return Err(NavError::InvalidSearchTemplate);
    }
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let candidate = template.replace("{query}", &encoded);
    let url = url::Url::parse(&candidate).map_err(|_| NavError::InvalidSearchTemplate)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(NavError::InvalidSearchTemplate);
    }
    Ok(url.to_string())
}

/// Resolve raw user input with a full explanation of what will happen.
pub fn resolve(input: &str, search: &SearchConfig) -> Result<Resolved, NavError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(NavError::Empty);
    }

    let lower = input.to_ascii_lowercase();
    if lower == "browser://newtab" || lower == "browser://newtab/" || lower == "browser://" {
        return Ok(Resolved::NewTab);
    }
    if lower == "about:blank" {
        return Ok(Resolved::Url("about:blank".into()));
    }

    // Windows-style paths and Unix paths are search terms rather than file URLs.
    // (A leading "/" is handled by the dotted-host rule below.)

    if let Some(scheme) = leading_scheme(input) {
        let scheme = scheme.to_ascii_lowercase();
        if !looks_like_host_port(input) {
            return match scheme.as_str() {
                "http" | "https" => {
                    let url = url::Url::parse(input)
                        .map_err(|error| NavError::InvalidUrl(error.to_string()))?;
                    if url.host_str().is_none() {
                        return Err(NavError::InvalidUrl("missing host".into()));
                    }
                    Ok(Resolved::Url(url.to_string()))
                }
                "browser" => Err(NavError::BlockedScheme(scheme)),
                _ => Err(NavError::BlockedScheme(scheme)),
            };
        }
    }

    if input.chars().any(char::is_whitespace) {
        return resolve_search(input, search);
    }

    let candidate = if let Some(rest) = input.strip_prefix("//") {
        format!("https://{rest}")
    } else if input.eq_ignore_ascii_case("localhost")
        || input.to_ascii_lowercase().starts_with("localhost:")
        || input.to_ascii_lowercase().starts_with("localhost/")
        || input.to_ascii_lowercase().starts_with("localhost?")
        || input.starts_with("127.")
        || input.starts_with("0.0.0.0")
        || input.starts_with("[::1]")
    {
        format!("http://{input}")
    } else if looks_like_host_port(input) || host_with_dot(input) {
        format!("https://{input}")
    } else {
        return resolve_search(input, search);
    };

    let url =
        url::Url::parse(&candidate).map_err(|error| NavError::InvalidUrl(error.to_string()))?;
    if url.host_str().is_none() {
        return Err(NavError::InvalidUrl("missing host".into()));
    }
    // `http://localhost` and IP literals keep http; dotted names use https.
    if is_local_host(url.host_str().unwrap_or_default()) && candidate.starts_with("https://") {
        let mut local = url;
        let _ = local.set_scheme("http");
        return Ok(Resolved::Url(local.to_string()));
    }
    Ok(Resolved::Url(url.to_string()))
}

fn resolve_search(query: &str, search: &SearchConfig) -> Result<Resolved, NavError> {
    let engine = search
        .engine(&search.default_engine)
        .or_else(|| search.engines.first())
        .ok_or(NavError::InvalidSearchTemplate)?;
    let url = search_url(&engine.template, query)?;
    Ok(Resolved::Search {
        engine: engine.name.clone(),
        url,
    })
}

/// Convenience wrapper for callers that only need the destination URL.
pub fn resolve_url(input: &str, search: &SearchConfig) -> Result<String, NavError> {
    match resolve(input, search)? {
        Resolved::NewTab => Ok(NEWTAB_URL.to_string()),
        Resolved::Url(url) | Resolved::Search { url, .. } => Ok(url),
    }
}

/// Address shown in the omnibox when it is not being edited.
///
/// The scheme, real host, non-default port, path, query and fragment are all
/// kept so the origin is unambiguous; only userinfo is hidden (it stays in the
/// editable/copyable full URL). IDNs stay in their ASCII (punycode) form, which
/// is what the engine actually connects to. A bare root path is shortened.
pub fn pretty_url(url: &str) -> String {
    if url == NEWTAB_URL || url == "browser://newtab" {
        return "browser://newtab".into();
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return url.to_string();
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return url.to_string();
    }
    let host = parsed.host_str().unwrap_or_default();
    let mut out = format!("{}://{host}", parsed.scheme());
    if let Some(port) = parsed.port() {
        out.push(':');
        out.push_str(&port.to_string());
    }
    if parsed.path() != "/" {
        out.push_str(parsed.path());
    }
    if let Some(query) = parsed.query() {
        out.push('?');
        out.push_str(query);
    }
    if let Some(fragment) = parsed.fragment() {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

/// Origin label for the status line: the real host (or bracketed IPv6
/// literal) plus a non-default port. `www.` is never stripped, so two origins
/// that differ only by that prefix stay visibly different.
pub fn domain_of(url: &str) -> String {
    if url == NEWTAB_URL || url.starts_with("browser://") {
        return "newtab".into();
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return String::new();
    };
    let Some(host) = parsed.host_str() else {
        return String::new();
    };
    match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    }
}

/// Whether HTTPS-first should upgrade an `http://` address.
///
/// Loopback, private, link-local, carrier-grade-NAT, unique-local and other
/// local-network hosts are deliberately left on `http:`: they almost never
/// serve a certificate Bowser can verify, so an https attempt would only add
/// a round trip and a misleading failure before falling back. Single-label
/// host names (intranet names, router names) are treated the same way.
/// Everything else -- public host names with a dot and public IP literals --
/// is upgraded.
pub fn https_first_applies(url: &str) -> bool {
    fn private_v4(ip: std::net::Ipv4Addr) -> bool {
        let o = ip.octets();
        ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_multicast()
            || o[0] == 0
            || (o[0] == 100 && (o[1] & 0xc0) == 64)
            || o[0] >= 240
    }
    fn private_v6(ip: std::net::Ipv6Addr) -> bool {
        let s = ip.segments();
        ip.is_loopback()
            || ip.is_unspecified()
            || ip.is_multicast()
            || (s[0] & 0xfe00) == 0xfc00
            || (s[0] & 0xffc0) == 0xfe80
            || ip.to_ipv4_mapped().is_some_and(private_v4)
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "http" {
        return false;
    }
    match parsed.host() {
        Some(url::Host::Ipv4(ip)) => !private_v4(ip),
        Some(url::Host::Ipv6(ip)) => !private_v6(ip),
        Some(url::Host::Domain(domain)) => {
            let host = domain.trim_end_matches('.').to_ascii_lowercase();
            if host.is_empty() || !host.contains('.') {
                return false;
            }
            const LOCAL_DOMAINS: [&str; 7] = [
                "localhost",
                "local",
                "localdomain",
                "internal",
                "home.arpa",
                "lan",
                "home",
            ];
            !LOCAL_DOMAINS
                .iter()
                .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
        }
        None => false,
    }
}

/// Transport-security state of a tab.
///
/// It is deliberately not derived from the URL alone: `https:` only becomes
/// [`Security::Verified`] after WebKit's TLS machinery reports a certificate
/// that passed validation for the committed document. Until then the label is
/// `https?`; a failed handshake or certificate check shows `tls!`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Security {
    #[default]
    Unknown,
    /// Bowser's own embedded UI origin (`browser://newtab`).
    Local,
    /// `about:blank`.
    Blank,
    /// Unencrypted HTTP.
    Plain,
    /// An `https:` URL whose certificate has not been verified (yet).
    HttpsPending,
    /// The engine validated the certificate chain and hostname.
    Verified,
    /// The engine reported a TLS/certificate error; the load was refused.
    CertError,
}

impl Security {
    /// The most a URL can tell us on its own. For `https:` this is always
    /// "pending verification", never "secure".
    pub fn from_url(url: &str) -> Self {
        if url == NEWTAB_URL || url == "browser://newtab" || url.starts_with("browser://") {
            return Security::Local;
        }
        let Ok(parsed) = url::Url::parse(url) else {
            return Security::Unknown;
        };
        match parsed.scheme() {
            "https" => Security::HttpsPending,
            "http" => Security::Plain,
            "about" if parsed.path() == "blank" => Security::Blank,
            _ => Security::Unknown,
        }
    }

    /// Short terminal-style label shown in the status line. `tls` appears only
    /// for [`Security::Verified`].
    pub fn label(self) -> &'static str {
        match self {
            Security::Unknown => "unknown",
            Security::Local => "local",
            Security::Blank => "blank",
            Security::Plain => "plain",
            Security::HttpsPending => "https?",
            Security::Verified => "tls",
            Security::CertError => "tls!",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    fn search() -> SearchConfig {
        AppConfig::default().search
    }

    #[test]
    fn https_first_skips_local_and_private_hosts_only() {
        // Public addresses are upgraded.
        for url in [
            "http://example.com/",
            "http://example.com:8080/path?q=1",
            "http://sub.example.co.uk/",
            "http://8.8.8.8/",
            "http://1.1.1.1/",
            "http://[2606:4700:4700::1111]/",
            "http://example.com./x",
        ] {
            assert!(https_first_applies(url), "{url}");
        }
        // Loopback, private, link-local, CGNAT, ULA and local names are not.
        for url in [
            "http://127.0.0.1/",
            "http://127.0.0.1:8080/x",
            "http://127.1.2.3/",
            "http://localhost/",
            "http://localhost:3000/",
            "http://app.localhost/",
            "http://[::1]/",
            "http://[::1]:8080/",
            "http://10.0.0.5/",
            "http://172.16.0.1/",
            "http://172.31.255.254/",
            "http://192.168.1.1/",
            "http://169.254.1.1/",
            "http://100.64.0.1/",
            "http://100.127.255.254/",
            "http://0.0.0.0/",
            "http://[fe80::1]/",
            "http://[fd00::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:192.168.1.1]/",
            "http://printer/",
            "http://nas.local/",
            "http://router.localdomain/",
            "http://box.internal/",
            "http://thing.home.arpa/",
        ] {
            assert!(!https_first_applies(url), "{url}");
        }
        // Neighbours just outside the private ranges are still upgraded.
        for url in [
            "http://172.15.255.255/",
            "http://172.32.0.1/",
            "http://100.63.255.255/",
            "http://100.128.0.1/",
            "http://[::ffff:8.8.8.8]/",
        ] {
            assert!(https_first_applies(url), "{url}");
        }
        // Not an http address at all.
        assert!(!https_first_applies("https://example.com/"));
        assert!(!https_first_applies("not a url"));
    }

    #[test]
    fn direct_urls_keep_their_scheme() {
        assert_eq!(
            resolve("https://example.com", &search()).unwrap(),
            Resolved::Url("https://example.com/".into())
        );
        assert_eq!(
            resolve("http://example.com/a?b=1#c", &search()).unwrap(),
            Resolved::Url("http://example.com/a?b=1#c".into())
        );
    }

    #[test]
    fn host_like_input_gets_a_scheme() {
        assert_eq!(
            resolve("example.com/path", &search()).unwrap(),
            Resolved::Url("https://example.com/path".into())
        );
        assert_eq!(
            resolve("localhost:3000/x", &search()).unwrap(),
            Resolved::Url("http://localhost:3000/x".into())
        );
        assert_eq!(
            resolve("127.0.0.1:8080", &search()).unwrap(),
            Resolved::Url("http://127.0.0.1:8080/".into())
        );
        assert_eq!(
            resolve("//example.org/x", &search()).unwrap(),
            Resolved::Url("https://example.org/x".into())
        );
        assert_eq!(
            resolve("localhost", &search()).unwrap(),
            Resolved::Url("http://localhost/".into())
        );
    }

    #[test]
    fn ipv4_with_port_and_path_stays_a_real_host() {
        assert_eq!(
            resolve("127.0.0.1:8765/schemes.html", &search()).unwrap(),
            Resolved::Url("http://127.0.0.1:8765/schemes.html".into())
        );
    }

    #[test]
    fn words_become_searches_on_the_default_engine() {
        let resolved = resolve("rust async book", &search()).unwrap();
        match resolved {
            Resolved::Search { engine, url } => {
                assert_eq!(engine, "DuckDuckGo");
                assert_eq!(url, "https://duckduckgo.com/?q=rust+async+book");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn single_word_and_question_are_searches() {
        assert!(matches!(
            resolve("bowser", &search()).unwrap(),
            Resolved::Search { .. }
        ));
        assert!(matches!(
            resolve("what is 2+2?", &search()).unwrap(),
            Resolved::Search { .. }
        ));
        assert_eq!(
            resolve_url("c++ templates", &search()).unwrap(),
            "https://duckduckgo.com/?q=c%2B%2B+templates"
        );
    }

    #[test]
    fn special_targets_and_blocked_schemes() {
        assert_eq!(
            resolve("browser://newtab", &search()).unwrap(),
            Resolved::NewTab
        );
        assert_eq!(
            resolve("BROWSER://NEWTAB/", &search()).unwrap(),
            Resolved::NewTab
        );
        assert_eq!(
            resolve("about:blank", &search()).unwrap(),
            Resolved::Url("about:blank".into())
        );
        for blocked in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "browser://settings",
            "chrome://gpu",
            "view-source:https://example.com",
        ] {
            let err = resolve(blocked, &search()).unwrap_err();
            assert!(
                matches!(err, NavError::BlockedScheme(_) | NavError::InvalidUrl(_)),
                "{blocked}: {err:?}"
            );
        }
    }

    #[test]
    fn empty_input_is_an_error() {
        assert_eq!(resolve("   ", &search()).unwrap_err(), NavError::Empty);
    }

    #[test]
    fn bad_search_template_is_reported() {
        assert_eq!(
            search_url("https://example.com/?q=", "x").unwrap_err(),
            NavError::InvalidSearchTemplate
        );
        assert_eq!(
            search_url("file:///?q={query}", "x").unwrap_err(),
            NavError::InvalidSearchTemplate
        );
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(
            pretty_url("https://www.example.com/"),
            "https://www.example.com"
        );
        assert_eq!(
            pretty_url("https://example.com/a/b?x=1"),
            "https://example.com/a/b?x=1"
        );
        assert_eq!(
            pretty_url("http://example.com/a?b=1#frag"),
            "http://example.com/a?b=1#frag"
        );
        assert_eq!(pretty_url("browser://newtab/"), "browser://newtab");
        assert_eq!(domain_of("https://www.example.com/x"), "www.example.com");
        assert_eq!(domain_of("browser://newtab/"), "newtab");
        assert_eq!(domain_of("about:blank"), "");
    }

    #[test]
    fn formatting_keeps_origin_port_and_meaningful_parts() {
        // Non-default ports survive in both the omnibox and the status line.
        assert_eq!(
            pretty_url("https://example.com:8443/x?y=1"),
            "https://example.com:8443/x?y=1"
        );
        assert_eq!(
            domain_of("https://example.com:8443/x?y=1"),
            "example.com:8443"
        );
        assert_eq!(
            pretty_url("http://localhost:3000/"),
            "http://localhost:3000"
        );
        assert_eq!(domain_of("http://localhost:3000/"), "localhost:3000");
        // Default ports are normalised away by the URL parser and therefore
        // not shown (they are the same origin either way).
        assert_eq!(
            pretty_url("https://example.com:443/"),
            "https://example.com"
        );
        assert_eq!(domain_of("https://example.com:443/"), "example.com");
        // `www.` is never hidden, so look-alike origins stay distinguishable.
        assert_ne!(
            domain_of("https://www.example.com/"),
            domain_of("https://example.com/")
        );
        // Userinfo is hidden in the displayed address, never in the full URL.
        assert_eq!(
            pretty_url("https://user:secret@example.com/private?x=1#h"),
            "https://example.com/private?x=1#h"
        );
        assert_eq!(
            domain_of("https://user:secret@example.com/private"),
            "example.com"
        );
        // IDNs are shown in the ASCII form the engine actually resolves.
        assert_eq!(
            pretty_url("https://bücher.example/"),
            "https://xn--bcher-kva.example"
        );
        assert_eq!(
            domain_of("https://bücher.example/"),
            "xn--bcher-kva.example"
        );
        assert_eq!(
            pretty_url("https://xn--bcher-kva.example/"),
            "https://xn--bcher-kva.example"
        );
        // Per-cent-encoded host characters stay encoded rather than being
        // decoded into confusable Unicode.
        assert_eq!(
            domain_of("https://xn--e1afmkfd.xn--p1ai/"),
            "xn--e1afmkfd.xn--p1ai"
        );
        // IPv6 literals keep their brackets and port.
        assert_eq!(pretty_url("http://[::1]:8080/a"), "http://[::1]:8080/a");
        assert_eq!(domain_of("http://[::1]:8080/a"), "[::1]:8080");
        // Non-web schemes are shown verbatim so nothing is invented for them.
        assert_eq!(pretty_url("about:blank"), "about:blank");
    }

    #[test]
    fn security_is_never_inferred_as_verified_from_the_url_alone() {
        assert_eq!(Security::from_url("browser://newtab/"), Security::Local);
        assert_eq!(Security::from_url("about:blank"), Security::Blank);
        assert_eq!(Security::from_url("about:srcdoc"), Security::Unknown);
        assert_eq!(Security::from_url("http://example.com/"), Security::Plain);
        assert_eq!(
            Security::from_url("https://example.com/"),
            Security::HttpsPending
        );
        assert_ne!(
            Security::from_url("https://example.com/"),
            Security::Verified
        );
        assert_eq!(Security::HttpsPending.label(), "https?");
        assert_eq!(Security::Verified.label(), "tls");
        assert_eq!(Security::CertError.label(), "tls!");
        assert_eq!(Security::Plain.label(), "plain");
        for input in ["", "not a url", "file:///etc/passwd"] {
            assert_eq!(Security::from_url(input), Security::Unknown, "{input}");
        }
        // Only the engine-verified state may use the `tls` label.
        for state in [
            Security::Unknown,
            Security::Local,
            Security::Blank,
            Security::Plain,
            Security::HttpsPending,
            Security::CertError,
        ] {
            assert_ne!(state.label(), "tls", "{state:?}");
        }
    }

    #[test]
    fn userinfo_urls_resolve_but_keep_credentials_out_of_display_helpers() {
        let resolved = resolve("https://user:pass@example.com/x", &search()).unwrap();
        assert_eq!(
            resolved,
            Resolved::Url("https://user:pass@example.com/x".into())
        );
        assert_eq!(domain_of("https://user:pass@example.com/x"), "example.com");
        assert_eq!(
            pretty_url("https://user:pass@example.com/x"),
            "https://example.com/x"
        );
    }
}
