//! Browsing-history value types and pure helpers.
//!
//! Persistence lives in [`crate::store`]; this module only owns the rules
//! that decide *what* is recorded and *how* it is normalised, so they can be
//! unit tested without a database.
//!
//! History is recorded only for successfully committed main-frame http(s)
//! navigations. Every recorded record carries a [`Scope`]; the Phase 2 UI only
//! records and reads [`Scope::Normal`], and every query filters on that scope
//! so a future private window can use a different scope (or none) without
//! rewriting the storage layer.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::privacy;

/// Maximum characters kept for a page title.
pub const MAX_TITLE_CHARS: usize = 200;
/// Maximum characters stored for a URL.
pub const MAX_URL_CHARS: usize = 4096;
/// Upper bound for `history.retention_days` in the config (10 years).
pub const MAX_RETENTION_DAYS: u32 = 3650;
/// Maximum length of a search query issued by the UI.
pub const MAX_QUERY_CHARS: usize = 256;
/// How many search terms are honoured in one query.
pub const MAX_QUERY_TERMS: usize = 8;
const MAX_TERM_CHARS: usize = 64;

/// Which browsing context a history record belongs to. Normal browsing is the
/// only scope written and read in Phase 2; `Private` exists so private
/// contexts can be excluded by scope in Phase 3 without a schema change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Normal,
    Private,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Normal => "normal",
            Scope::Private => "private",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "normal" => Some(Scope::Normal),
            "private" => Some(Scope::Private),
            _ => None,
        }
    }
}

/// One aggregated history entry: a unique URL with its visit statistics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub first_visit: i64,
    pub last_visit: i64,
}

/// Current wall-clock time as seconds since the Unix epoch.
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Normalise a URL for history: only http(s) pages with a host, with any
/// embedded credentials removed. Returns `None` for anything else (internal
/// pages, `about:blank`, files, malformed input).
pub fn normalize_url(raw: &str) -> Option<String> {
    let cleaned = privacy::session_url(raw)?;
    if cleaned.chars().count() > MAX_URL_CHARS {
        return None;
    }
    Some(cleaned)
}

/// Collapse whitespace, drop control characters and cap the length of a title.
pub fn normalize_title(raw: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for c in raw.chars() {
        if c.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else if c.is_control() {
            // Other control characters are dropped without leaving a gap.
            continue;
        } else {
            out.push(c);
            last_space = false;
        }
        if out.chars().count() >= MAX_TITLE_CHARS {
            break;
        }
    }
    out.trim_end().to_string()
}

/// Split a search query into bounded, lowercased terms. Empty when the query
/// has no visible characters.
pub fn query_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for word in query.split_whitespace() {
        let term: String = word
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_TERM_CHARS)
            .collect::<String>()
            .to_lowercase();
        if term.is_empty() || terms.contains(&term) {
            continue;
        }
        if terms.len() >= MAX_QUERY_TERMS {
            break;
        }
        terms.push(term);
    }
    terms
}

/// A sensible title when the page had none: derive one from the URL.
pub fn fallback_title(url: &str) -> String {
    let domain = crate::navigation::domain_of(url);
    if domain.is_empty() {
        "untitled".to_string()
    } else {
        domain
    }
}

/// Oldest `last_visit` (unix seconds) still inside the retention window, or
/// `None` when history is kept forever (`retention_days == 0`).
pub fn retention_cutoff(now: i64, retention_days: u32) -> Option<i64> {
    let days = retention_days.min(MAX_RETENTION_DAYS);
    if days == 0 {
        None
    } else {
        Some(now.saturating_sub(i64::from(days) * 86_400))
    }
}

/// True when every term of `query` appears in the entry's title or URL.
/// Mirrors the SQL filter used by [`crate::store::Store::search_history`].
pub fn matches_query(entry: &HistoryEntry, query: &str) -> bool {
    let terms = query_terms(query);
    let title = entry.title.to_lowercase();
    let url = entry.url.to_lowercase();
    terms
        .iter()
        .all(|term| title.contains(term.as_str()) || url.contains(term.as_str()))
}

/// Escape `%`, `_` and `\` so user text is matched literally by `LIKE ... ESCAPE '\'`.
pub fn like_pattern(term: &str) -> String {
    let mut out = String::with_capacity(term.len() + 2);
    out.push('%');
    for c in term.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(url: &str, title: &str) -> HistoryEntry {
        HistoryEntry {
            id: 1,
            url: url.into(),
            title: title.into(),
            visit_count: 1,
            first_visit: 10,
            last_visit: 10,
        }
    }

    #[test]
    fn url_normalisation_strips_credentials_and_rejects_internal_pages() {
        assert_eq!(
            normalize_url("https://user:pw@example.com/a?b=1#c"),
            Some("https://example.com/a?b=1#c".into())
        );
        for rejected in [
            "browser://newtab/",
            "browser://history/",
            "about:blank",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "not a url",
            "",
        ] {
            assert_eq!(normalize_url(rejected), None, "{rejected}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        assert_eq!(normalize_url(&long), None);
    }

    #[test]
    fn titles_are_cleaned_and_capped() {
        assert_eq!(normalize_title("  hello\n\t world  "), "hello world");
        assert_eq!(normalize_title("a\u{0}b\u{7}c"), "abc");
        assert_eq!(normalize_title("   "), "");
        let long = "x".repeat(MAX_TITLE_CHARS + 50);
        assert_eq!(normalize_title(&long).chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn query_terms_are_bounded_deduplicated_and_lowercased() {
        assert_eq!(query_terms("  Rust  rust\tLANG "), vec!["rust", "lang"]);
        assert!(query_terms("   ").is_empty());
        let many = (0..20)
            .map(|i| format!("t{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(query_terms(&many).len(), MAX_QUERY_TERMS);
        let long = "a".repeat(500);
        assert_eq!(query_terms(&long)[0].chars().count(), MAX_TERM_CHARS);
    }

    #[test]
    fn matching_requires_every_term_in_title_or_url() {
        let e = entry("https://doc.rust-lang.org/std/", "Rust Standard Library");
        assert!(matches_query(&e, ""));
        assert!(matches_query(&e, "rust"));
        assert!(matches_query(&e, "RUST std"));
        assert!(matches_query(&e, "doc.rust-lang library"));
        assert!(!matches_query(&e, "rust python"));
        assert!(!matches_query(&e, "examples"));
    }

    #[test]
    fn like_patterns_escape_wildcards() {
        assert_eq!(like_pattern("100%_a\\b"), "%100\\%\\_a\\\\b%");
        assert_eq!(like_pattern("plain"), "%plain%");
    }

    #[test]
    fn retention_cutoff_zero_means_forever() {
        assert_eq!(retention_cutoff(1_700_000_000, 0), None);
        assert_eq!(
            retention_cutoff(1_700_000_000, 30),
            Some(1_700_000_000 - 30 * 86_400)
        );
        // Values above the bound are clamped, never overflowed.
        assert_eq!(
            retention_cutoff(1_700_000_000, u32::MAX),
            Some(1_700_000_000 - i64::from(MAX_RETENTION_DAYS) * 86_400)
        );
    }

    #[test]
    fn scope_round_trips() {
        assert_eq!(Scope::from_db(Scope::Normal.as_str()), Some(Scope::Normal));
        assert_eq!(Scope::from_db("private"), Some(Scope::Private));
        assert_eq!(Scope::from_db("other"), None);
    }
}
