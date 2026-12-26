//! Embedded browser chrome UI and the native-to-UI snapshot protocol.
//!
//! Assets are compiled into the binary and served only from the trusted
//! `browser://newtab/` origin. The UI never talks to the network.

use serde::Serialize;
use wry::WebView;

use crate::app::keys::UiBinding;
use crate::commands::OverlayKind;
use crate::config::AppConfig;
use crate::internal::InternalPage;

pub const INDEX_HTML: &str = include_str!("assets/index.html");
pub const APP_CSS: &str = include_str!("assets/app.css");
pub const APP_JS: &str = include_str!("assets/app.js");

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'";

/// Resolve an embedded asset by its protocol-relative path.
pub fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    match path {
        "index.html" => Some(("text/html; charset=utf-8", INDEX_HTML.as_bytes())),
        "app.css" => Some(("text/css; charset=utf-8", APP_CSS.as_bytes())),
        "app.js" => Some(("text/javascript; charset=utf-8", APP_JS.as_bytes())),
        _ => None,
    }
}

pub fn content_security_policy() -> &'static str {
    CSP
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiTab {
    pub id: u64,
    pub key: String,
    pub order: usize,
    pub title: String,
    pub url: String,
    pub display_url: String,
    pub domain: String,
    pub loading: bool,
    pub pinned: bool,
    pub is_newtab: bool,
    /// True for every native internal page (`browser://history`, ...),
    /// including the new-tab page.
    pub is_internal: bool,
    /// Slug of the internal page when `is_internal` is true.
    pub internal: Option<String>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub zoom_pct: u32,
    pub security: String,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiWindow {
    pub width: u32,
    pub height: u32,
    pub header_height: u32,
    pub status_height: u32,
    pub content_top: u32,
    pub content_height: u32,
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UiFind {
    pub query: String,
    pub matches: usize,
    /// True while the engine is still counting matches for `query`. WebKit
    /// answers searches asynchronously, so showing the previous count (or
    /// "no matches") would be misleading until this settles.
    pub pending: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiEngine {
    pub name: String,
    pub backend: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiHistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub display_url: String,
    pub domain: String,
    pub last_visit: i64,
    pub visit_count: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiBookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub folder: String,
    pub tags: Vec<String>,
    pub created: i64,
    pub updated: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiDownload {
    pub id: i64,
    pub filename: String,
    pub url: String,
    pub origin: String,
    pub display_url: String,
    /// Absolute path chosen for the file; empty until a destination is set.
    pub path: String,
    pub state: String,
    pub reason: String,
    pub received: u64,
    pub total: u64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    /// Smoothed transfer rate in bytes per second while active, else 0.
    pub speed_bps: u64,
    pub active: bool,
    /// True for a download whose record exists only in memory (private
    /// window or a session without a usable database); it is never written
    /// to the persistent download history.
    pub ephemeral: bool,
}

/// Local draft shown in the bookmark editor overlay. `existing` is true when
/// the editor was opened for an already saved bookmark.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiBookmarkEditor {
    pub id: Option<i64>,
    pub url: String,
    pub title: String,
    pub folder: String,
    /// Tags as one editable, space-separated string.
    pub tags: String,
    pub existing: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPaletteItem {
    pub id: String,
    pub title: String,
    pub category: String,
    pub shortcut: String,
    pub enabled: bool,
}

/// One local omnibox suggestion. `kind` is `url`, `search`, `tab`, `bookmark`
/// or `history`; the UI only displays these and sends the chosen `input` (or
/// `SetUrl` for the raw typed text) back to native code.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiOmniItem {
    pub kind: String,
    pub tag: String,
    pub text: String,
    pub sub: String,
    pub input: Option<String>,
    pub tab_id: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiStorage {
    /// `created`, `opened`, `recovered`, `incompatible` or `unavailable`.
    pub status: String,
    pub message: String,
    pub db_path: String,
    pub export_path: String,
}

// --- Phase 3: privacy, permissions, blocking, artwork ------------------------

/// Frontmost website permission prompt awaiting a decision.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPermissionPrompt {
    pub id: u64,
    /// Generation of the document that asked; a prompt whose generation no
    /// longer matches the tab's current document is withdrawn as stale.
    pub document: u64,
    pub origin: String,
    /// Kind ids (camera, microphone, ...), primary kind first.
    pub kinds: Vec<String>,
    /// Human labels matching `kinds`.
    pub labels: Vec<String>,
    /// Title of the tab that asked (for context only).
    pub tab_title: String,
}

/// One stored "always" permission decision.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPermission {
    pub origin: String,
    pub kind: String,
    pub label: String,
    /// "allow" or "deny".
    pub decision: String,
    pub updated_at: i64,
}

/// One optional data-sharing category as shown in the privacy dashboard.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiConsentCategory {
    pub id: String,
    pub label: String,
    pub description: String,
    pub recipient: String,
    pub retention: String,
    /// The user's stored choice (false by default).
    pub enabled: bool,
    /// "enabled by user", "disabled" or "transmission unavailable".
    pub state: String,
    pub allowed: bool,
    pub remote_suggestion: bool,
}

/// One row of the outbound request transparency log.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiNetworkEntry {
    pub at: i64,
    pub initiator: String,
    pub destination: String,
    pub purpose: String,
    pub data: String,
    pub context: String,
    pub outcome: String,
}

/// Content-blocking status for the settings page.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiBlocking {
    pub enabled: bool,
    pub preset: String,
    /// True when a compiled filter is actually installed.
    pub active: bool,
    pub rule_count: usize,
    pub blocked_count_available: bool,
    pub note: String,
    pub exceptions: Vec<String>,
    pub categories: Vec<UiBlockingCategory>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiBlockingCategory {
    pub id: String,
    pub label: String,
    pub description: String,
    pub rules: usize,
    pub active: bool,
    /// Switch position for the "custom" preset editor.
    pub enabled: bool,
}

/// One site with data stored by WebKitGTK.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSiteData {
    pub name: String,
    pub size: u64,
    pub kinds: Vec<String>,
}

/// One locally stored diagnostic report.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiDiagnostic {
    pub name: String,
    pub size: u64,
    pub modified_at: i64,
    pub readable: bool,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiArtworkParam {
    pub key: String,
    pub id: String,
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub step: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiArtworkMode {
    pub id: String,
    pub label: String,
    pub category: String,
    pub description: String,
    pub params: Vec<UiArtworkParam>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiArtworkPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub mode: String,
}

/// Counts of locally stored browser-managed data for the dashboard.
#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UiDataCounts {
    pub history: usize,
    pub downloads: usize,
    pub active_downloads: usize,
    pub bookmarks: usize,
    pub permissions: usize,
    pub diagnostics: usize,
}

/// Everything the chrome needs to render one frame. Native code is the single
/// source of truth; the UI receives a fresh snapshot after each mutation.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub tabs: Vec<UiTab>,
    pub active: Option<u64>,
    pub overlay: Option<OverlayKind>,
    pub find: Option<UiFind>,
    pub window: UiWindow,
    pub config: AppConfig,
    pub config_warnings: Vec<String>,
    pub notice: Option<String>,
    pub engine: UiEngine,
    pub can_restore: bool,

    /// Internal page shown by the active tab (`None` on a site tab).
    pub internal_page: Option<InternalPage>,
    /// Current search box contents of the active internal page.
    pub internal_query: String,
    /// Rows are only filled for the internal page that is active, and bounded.
    pub history: Vec<UiHistoryEntry>,
    pub bookmarks: Vec<UiBookmark>,
    pub downloads: Vec<UiDownload>,
    pub bookmark_editor: Option<UiBookmarkEditor>,
    /// Compiled keyboard shortcut table (help, menu, palette, key handling).
    pub keymap: Vec<UiBinding>,
    pub palette: Vec<UiPaletteItem>,
    pub omnibox: Vec<UiOmniItem>,
    pub omni_query: String,
    /// Built-in defaults for every setting, so the UI can restore one value.
    pub defaults: AppConfig,
    pub config_path: String,
    pub storage: UiStorage,
    pub themes: Vec<String>,
    pub search_engines: Vec<String>,
    pub version: String,

    // --- Phase 3 -------------------------------------------------------------
    /// True when this process is a private window. Private activity is kept
    /// out of session restore, history, omnibox history suggestions and
    /// persistent download history.
    pub private: bool,
    pub consent: Vec<UiConsentCategory>,
    pub network_log: Vec<UiNetworkEntry>,
    pub network_notes: Vec<String>,
    pub permissions: Vec<UiPermission>,
    pub permission_prompt: Option<UiPermissionPrompt>,
    pub blocking: UiBlocking,
    pub website_data: Vec<UiSiteData>,
    /// True while a website-data listing requested from the UI is in flight.
    pub website_data_pending: bool,
    pub diagnostics: Vec<UiDiagnostic>,
    pub diagnostics_dir: String,
    pub exports_dir: String,
    pub artwork_modes: Vec<UiArtworkMode>,
    pub artwork_presets: Vec<UiArtworkPreset>,
    pub data_counts: UiDataCounts,
}

/// Events the native layer asks the UI to perform (focus moves, mostly).
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    FocusOmnibox,
    FocusFind,
    FocusPrompt,
    BlurChrome,
}

fn to_js(value: &impl Serialize) -> String {
    // serde_json output is valid JavaScript. Escaping the two line separators
    // keeps the script safe even on older engines.
    serde_json::to_string(value)
        .unwrap_or_else(|_| "null".into())
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Push a full state snapshot into the chrome WebView.
pub fn push_state(view: &WebView, state: &UiState) {
    let json = to_js(state);
    let _ = view.evaluate_script(&format!(
        "window.__altrumReceive && window.__altrumReceive({json});"
    ));
}

/// Ask the UI to run a named focus-related event.
pub fn send_event(view: &WebView, event: &UiEvent) {
    let json = to_js(event);
    let _ = view.evaluate_script(&format!(
        "window.__altrumEvent && window.__altrumEvent({json});"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::{is_trusted_ui_url, trusted_asset_path};

    #[test]
    fn all_assets_are_served_from_the_trusted_origin() {
        for file in ["index.html", "app.css", "app.js"] {
            let url = format!("browser://newtab/{file}");
            assert!(is_trusted_ui_url(&url));
            let path = trusted_asset_path(&url).unwrap();
            let (mime, bytes) = asset(&path).unwrap_or_else(|| panic!("missing {file}"));
            assert!(!bytes.is_empty());
            if file.ends_with(".js") {
                assert!(mime.starts_with("text/javascript"));
            }
            if file.ends_with(".css") {
                assert!(mime.starts_with("text/css"));
            }
        }
        assert!(asset("session.json").is_none());
    }

    #[test]
    fn config_serializes_in_the_shape_the_ui_reads() {
        let json = to_js(&AppConfig::default());
        for key in [
            "\"fontFamily\"",
            "\"fontSize\"",
            "\"accentSoft\"",
            "\"selectionBg\"",
            "\"selectionFg\"",
            "\"defaultEngine\"",
            "\"amplitudePct\"",
            "\"horizonPct\"",
            "\"restoreSession\"",
            "\"ctrlTabMru\"",
            "\"newTabFocus\"",
            "\"glyphs\"",
            "\"artwork\"",
            "\"consent\"",
            "\"privacy\"",
            "\"permissions\"",
            "\"blocking\"",
            "\"keybindings\"",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
        for snake in [
            "font_family",
            "font_size",
            "accent_soft",
            "selection_bg",
            "selection_fg",
            "default_engine",
            "amplitude_pct",
            "horizon_pct",
            "restore_session",
            "ctrl_tab_mru",
            "new_tab_focus",
        ] {
            assert!(!json.contains(snake), "snake_case key leaked: {snake}");
        }
    }

    #[test]
    fn js_serialization_escapes_line_separators() {
        #[derive(Serialize)]
        struct Sample {
            text: &'static str,
        }
        let js = to_js(&Sample {
            text: "a\u{2028}b\u{2029}c\"d",
        });
        assert!(js.contains("\\u2028"));
        assert!(js.contains("\\u2029"));
        assert!(js.contains("\\\"d"));
    }
}
