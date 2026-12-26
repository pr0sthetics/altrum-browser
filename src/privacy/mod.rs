//! URL policy at the boundary between trusted chrome and untrusted content.
//!
//! Keeping these checks in one small, testable module makes the rules easy to
//! audit and reuse from navigation handlers, the new-window handler and the
//! session loader.

/// Origin served to the privileged chrome WebView.
pub const CHROME_URL: &str = "browser://newtab/";
pub const CHROME_SCHEME: &str = "browser";
pub const CHROME_HOST: &str = "newtab";

/// Only assets under `browser://newtab/` belong to the trusted UI origin.
pub fn is_trusted_ui_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    url.scheme() == CHROME_SCHEME
        && url.host_str() == Some(CHROME_HOST)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

/// Navigation policy for site WebViews. Anything that is not a normal web
/// page (or the harmless `about:blank`) is refused, including Bowser's own
/// custom scheme and local files.
pub fn is_allowed_site_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    match url.scheme() {
        "http" | "https" => url.host_str().is_some(),
        "about" => url.path() == "blank",
        _ => false,
    }
}

/// Recognise the URL of a native internal page (`browser://history/`, ...).
/// Internal pages belong to the privileged chrome only; this is the single
/// gate used by the omnibox/new-tab input path and by tab navigation.
pub fn internal_page(raw: &str) -> Option<crate::internal::InternalPage> {
    crate::internal::InternalPage::from_url(raw)
}

/// Normalise a web URL for persistence: only `http(s)` pages with a host are
/// accepted, and any embedded credentials (`user:pass@`) are removed so they
/// are never written to disk. Returns `None` for anything else.
pub fn session_url(raw: &str) -> Option<String> {
    let mut url = url::Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        url.set_username("").ok()?;
        url.set_password(None).ok()?;
    }
    Some(url.to_string())
}

/// URLs worth writing into the Phase 1 session file.
pub fn is_persistable_url(raw: &str) -> bool {
    session_url(raw).is_some()
}

/// Resolve a relative or absolute request seen by the custom protocol handler
/// into a trusted asset path. Returns the path without a leading slash, or
/// `None` when the request tries to escape the embedded asset namespace.
pub fn trusted_asset_path(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if !is_trusted_ui_url(raw) || url.query().is_some() {
        return None;
    }
    // The URL parser collapses `.`, `..` and percent-encoded equivalents
    // before we see `url.path()`. Inspect the raw request instead so that
    // traversal attempts are refused outright rather than silently resolved.
    let after_scheme = &raw[raw.find("://")? + 3..];
    let authority_len = after_scheme.find('/').unwrap_or(after_scheme.len());
    let raw_path = after_scheme[authority_len..]
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    if raw_path.contains('%') || raw_path.split('/').any(|part| part == "." || part == "..") {
        return None;
    }
    let path = url.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if !path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/'))
    {
        return None;
    }
    if path
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return None;
    }
    Some(path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_ui_origin_is_narrow() {
        assert!(is_trusted_ui_url("browser://newtab/"));
        assert!(is_trusted_ui_url("browser://newtab/index.html"));
        assert!(!is_trusted_ui_url("browser://newtab.evil/"));
        assert!(!is_trusted_ui_url("browser://settings/"));
        assert!(!is_trusted_ui_url("browser://user@newtab/"));
        assert!(!is_trusted_ui_url("browser://newtab:99/"));
        assert!(!is_trusted_ui_url("https://newtab/"));
        assert!(!is_trusted_ui_url("not a url"));
    }

    #[test]
    fn site_navigation_only_allows_web_pages() {
        assert!(is_allowed_site_url("https://example.com/"));
        assert!(is_allowed_site_url("http://localhost:8080/x"));
        assert!(is_allowed_site_url("about:blank"));
        for blocked in [
            "browser://newtab/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<h1>x</h1>",
            "ftp://example.com/",
            "about:config",
            "blob:https://example.com/abc",
            "mailto:a@example.com",
            "https://",
            "http://:80/",
        ] {
            assert!(!is_allowed_site_url(blocked), "{blocked} should be blocked");
        }
    }

    #[test]
    fn asset_paths_cannot_escape_the_embedded_namespace() {
        assert_eq!(
            trusted_asset_path("browser://newtab/").as_deref(),
            Some("index.html")
        );
        assert_eq!(
            trusted_asset_path("browser://newtab/app.css").as_deref(),
            Some("app.css")
        );
        // Literal and percent-encoded traversal are both refused, even though
        // the lookup table is fixed anyway.
        for traversal in [
            "browser://newtab/../session.json",
            "browser://newtab/../app.css",
            "browser://newtab/./app.css",
            "browser://newtab/%2e%2e/x",
            "browser://newtab/%2e%2e%2fapp.css",
            "browser://newtab/app%2ecss",
        ] {
            assert_eq!(trusted_asset_path(traversal), None, "{traversal}");
        }
        assert!(crate::ui::asset("session.json").is_none());
        // Legitimate subpaths are accepted for lookup (and still 404 unless
        // embedded).
        assert_eq!(
            trusted_asset_path("browser://newtab/art/x.css").as_deref(),
            Some("art/x.css")
        );
        assert!(crate::ui::asset("art/x.css").is_none());
        assert_eq!(trusted_asset_path("browser://evil/newtab/"), None);
        assert_eq!(trusted_asset_path("browser://newtab/app.css?x=1"), None);
        assert_eq!(
            trusted_asset_path("browser://newtab/app.css#frag"),
            Some("app.css".into())
        );
        assert_eq!(trusted_asset_path("https://example.com/"), None);
    }

    #[test]
    fn only_web_urls_persist() {
        assert!(is_persistable_url("https://example.com/"));
        assert!(!is_persistable_url("browser://newtab/"));
        assert!(!is_persistable_url("about:blank"));
        assert!(!is_persistable_url("file:///tmp/x"));
    }

    #[test]
    fn persisted_urls_never_carry_credentials() {
        assert_eq!(
            session_url("https://user:secret@example.com/a?b=1#c"),
            Some("https://example.com/a?b=1#c".into())
        );
        assert_eq!(
            session_url("http://token@example.com/"),
            Some("http://example.com/".into())
        );
        assert_eq!(
            session_url("https://example.com/x"),
            Some("https://example.com/x".into())
        );
        for rejected in [
            "browser://u:p@newtab/",
            "javascript:alert(1)",
            "https://",
            "not a url",
        ] {
            assert_eq!(session_url(rejected), None, "{rejected}");
            assert!(!is_persistable_url(rejected), "{rejected}");
        }
    }
}
