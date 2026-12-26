//! Internal browser pages (`browser://newtab`, `browser://history`, ...).
//!
//! Internal pages are not separate WebViews and not separate origins: they
//! are rendered by the same privileged chrome document that owns the
//! `browser://newtab/` origin. An internal page is simply a tab state whose
//! [`InternalPage`] is `Some(..)`; the app routes navigation, layout, focus
//! and session decisions from it. Site WebViews can never reach these pages
//! because their context has no `browser:` protocol and
//! [`crate::privacy::is_allowed_site_url`] refuses the scheme.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InternalPage {
    NewTab,
    History,
    Bookmarks,
    Downloads,
    Settings,
    About,
}

impl InternalPage {
    pub const ALL: [InternalPage; 6] = [
        InternalPage::NewTab,
        InternalPage::History,
        InternalPage::Bookmarks,
        InternalPage::Downloads,
        InternalPage::Settings,
        InternalPage::About,
    ];

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "newtab" => Some(InternalPage::NewTab),
            "history" => Some(InternalPage::History),
            "bookmarks" => Some(InternalPage::Bookmarks),
            "downloads" => Some(InternalPage::Downloads),
            "settings" => Some(InternalPage::Settings),
            "about" => Some(InternalPage::About),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            InternalPage::NewTab => "newtab",
            InternalPage::History => "history",
            InternalPage::Bookmarks => "bookmarks",
            InternalPage::Downloads => "downloads",
            InternalPage::Settings => "settings",
            InternalPage::About => "about",
        }
    }

    /// Canonical URL used for display and the address bar.
    pub fn url(self) -> &'static str {
        match self {
            InternalPage::NewTab => "browser://newtab/",
            InternalPage::History => "browser://history/",
            InternalPage::Bookmarks => "browser://bookmarks/",
            InternalPage::Downloads => "browser://downloads/",
            InternalPage::Settings => "browser://settings/",
            InternalPage::About => "browser://about/",
        }
    }

    /// Title used for the tab strip and window title.
    pub fn title(self) -> &'static str {
        match self {
            InternalPage::NewTab => "new tab",
            InternalPage::History => "history",
            InternalPage::Bookmarks => "bookmarks",
            InternalPage::Downloads => "downloads",
            InternalPage::Settings => "settings",
            InternalPage::About => "about",
        }
    }

    /// Parse a user- or engine-supplied URL for an internal page. Only the
    /// exact `browser://<slug>` / `browser://<slug>/` forms are accepted:
    /// no credentials, port, query or fragment.
    pub fn from_url(raw: &str) -> Option<Self> {
        let url = url::Url::parse(raw.trim()).ok()?;
        if url.scheme() != "browser"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        let host = url.host_str()?;
        if !url.path().trim_matches('/').is_empty() {
            return None;
        }
        Self::from_slug(host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_and_urls_round_trip() {
        for page in InternalPage::ALL {
            assert_eq!(InternalPage::from_slug(page.slug()), Some(page));
            assert_eq!(InternalPage::from_url(page.url()), Some(page));
            assert_eq!(
                InternalPage::from_url(page.url().trim_end_matches('/')),
                Some(page)
            );
            assert!(page.url().starts_with("browser://"));
        }
    }

    #[test]
    fn only_exact_internal_urls_are_accepted() {
        for bad in [
            "browser://newtab/index.html",
            "browser://newtab/../history",
            "browser://newtab/?q=1",
            "browser://newtab/#x",
            "browser://user@history/",
            "browser://history:99/",
            "browser://newtab.evil/",
            "https://example.com/history",
            "about:blank",
            "javascript:alert(1)",
            "browser://unknown/",
            "browser:history",
            "",
        ] {
            assert_eq!(InternalPage::from_url(bad), None, "{bad}");
        }
    }
}
