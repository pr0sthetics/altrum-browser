//! Consent, local diagnostic reports and the outbound-network transparency log.
//!
//! Consent is decided in one place for the whole browser. Every optional
//! category defaults to **off**, lives in [consent] in config.toml, and
//! is checked through [authorize] before anything could be transmitted.
//! Altrum has no collection endpoint of any kind: enabling a category records
//! your preference locally, and [authorize] still answers that transmission
//! is unavailable. Nothing is invented, buffered or sent silently.
//!
//! The network log covers requests Altrum itself initiates (top-level
//! navigations, submitted searches, diagnostic attempts). WebKitGTK does not
//! expose subresources or its internal requests, so those are documented as
//! outside Altrum's visibility rather than claimed as monitored.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::ConsentConfig;
use crate::history::now_unix;
use crate::storage;

/// Maximum rows kept in the in-memory network transparency log.
pub const NETWORK_LOG_LIMIT: usize = 200;
/// Maximum local diagnostic reports listed at once.
pub const DIAGNOSTIC_LIMIT: usize = 50;
/// Name prefix of diagnostic report files.
pub const DIAGNOSTIC_PREFIX: &str = "diagnostic-";

/// One optional data-sharing category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    UsageStats,
    PerformanceDiagnostics,
    CrashReports,
    ErrorReports,
    FeatureUsage,
    RemoteSuggestions,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::UsageStats,
        Category::PerformanceDiagnostics,
        Category::CrashReports,
        Category::ErrorReports,
        Category::FeatureUsage,
        Category::RemoteSuggestions,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Category::UsageStats => "usage_stats",
            Category::PerformanceDiagnostics => "performance_diagnostics",
            Category::CrashReports => "crash_reports",
            Category::ErrorReports => "error_reports",
            Category::FeatureUsage => "feature_usage",
            Category::RemoteSuggestions => "remote_suggestions",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::UsageStats => "Anonymous usage statistics",
            Category::PerformanceDiagnostics => "Performance diagnostics",
            Category::CrashReports => "Crash reports",
            Category::ErrorReports => "Error reports",
            Category::FeatureUsage => "Feature usage statistics",
            Category::RemoteSuggestions => "Remote search suggestions",
        }
    }

    /// What would be involved, stated plainly. None of these are implemented
    /// as transmissions because no endpoint exists.
    pub fn description(self) -> &'static str {
        match self {
            Category::UsageStats => {
                "Aggregate counts of browser features (for example tabs opened or pages loaded). No history, URLs, searches, bookmarks, site content, form data, passwords, cookies, downloads or files."
            }
            Category::PerformanceDiagnostics => {
                "Timing and resource figures (frame rate, startup time, memory use). No page content, URLs or queries."
            }
            Category::CrashReports => {
                "A scrubbed report when a web process ends unexpectedly: Altrum version, engine version and reason category. No page content, URLs, form data or files."
            }
            Category::ErrorReports => {
                "Technical error details for browser faults: Altrum version, engine version and error category. No URLs, queries, page content or credentials."
            }
            Category::FeatureUsage => {
                "Which features are switched on (for example content blocking or private windows), never what you do with them."
            }
            Category::RemoteSuggestions => {
                "The text you type in the address bar, sent to the configured suggestion service to return completions. This is separate from every other category and is the only category that would include a query you typed."
            }
        }
    }

    pub fn recipient(self) -> &'static str {
        "No recipient: Altrum ships no collection service and names no third party for this category."
    }

    pub fn retention(self) -> &'static str {
        "Nothing is transmitted or retained remotely. Reports you generate stay in your local data folder until you delete them."
    }

    pub fn is_remote_suggestion(self) -> bool {
        self == Category::RemoteSuggestions
    }
}

/// Why a transmission was or was not authorised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Authorization {
    /// Allowed to transmit to a real endpoint (never returned today: no
    /// category has an endpoint in Altrum).
    Allowed,
    /// The category is switched off in [consent]; nothing may be sent.
    Disabled,
    /// The category is on, but Altrum has no service to transmit to. The
    /// preference is recorded; nothing leaves the device.
    TransmissionUnavailable,
}

impl Authorization {
    pub fn status_text(&self) -> &'static str {
        match self {
            Authorization::Allowed => "enabled by user",
            Authorization::Disabled => "disabled",
            Authorization::TransmissionUnavailable => "transmission unavailable",
        }
    }

    pub fn is_allowed(&self) -> bool {
        matches!(self, Authorization::Allowed)
    }
}

/// Whether a category is enabled in the consent config. Missing config is
/// never treated as consent: the defaults are all false.
pub fn is_enabled(config: &ConsentConfig, category: Category) -> bool {
    match category {
        Category::UsageStats => config.usage_stats,
        Category::PerformanceDiagnostics => config.performance_diagnostics,
        Category::CrashReports => config.crash_reports,
        Category::ErrorReports => config.error_reports,
        Category::FeatureUsage => config.feature_usage,
        Category::RemoteSuggestions => config.remote_suggestions,
    }
}

/// The single authorisation gate. Any future transmission must call this
/// immediately before sending; there are no scattered consent checks.
///
/// Altrum currently has no collection endpoint for any category, so this
/// always refuses transmission. Disabled categories are reported as
/// Disabled; enabled ones as TransmissionUnavailable.
pub fn authorize(config: &ConsentConfig, category: Category) -> Authorization {
    if !is_enabled(config, category) {
        return Authorization::Disabled;
    }
    Authorization::TransmissionUnavailable
}

/// True when every optional category is off.
pub fn all_disabled(config: &ConsentConfig) -> bool {
    Category::ALL
        .iter()
        .all(|category| !is_enabled(config, *category))
}

/// Category state row for snapshots and the dashboard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryState {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub recipient: &'static str,
    pub retention: &'static str,
    pub enabled: bool,
    pub authorized: &'static str,
    pub remote_suggestion: bool,
}

pub fn category_states(config: &ConsentConfig) -> Vec<CategoryState> {
    Category::ALL
        .iter()
        .map(|category| {
            let authorization = authorize(config, *category);
            CategoryState {
                id: category.id(),
                label: category.label(),
                description: category.description(),
                recipient: category.recipient(),
                retention: category.retention(),
                enabled: is_enabled(config, *category),
                authorized: authorization.status_text(),
                remote_suggestion: category.is_remote_suggestion(),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Local diagnostic reports
// ---------------------------------------------------------------------------

/// A scrubbed, locally stored diagnostic report. It is deliberately tiny and
/// contains no browsing data: no URLs, titles, queries, paths, cookies or
/// identifiers. Generating one never transmits anything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticReport {
    pub format: u32,
    pub generated_at: i64,
    #[serde(alias = "bowserVersion")]
    pub altrum_version: String,
    pub engine: String,
    pub os: String,
    pub theme: String,
    pub artwork_mode: String,
    pub font_size: u16,
    pub density: String,
    pub tabs_open: u32,
    pub config_warnings: u32,
    pub store_status: String,
    pub blocking_enabled: bool,
    pub permission_grants: u32,
    pub history_enabled: bool,
    pub clear_on_exit: bool,
    pub private_window: bool,
    pub note: String,
}

pub const DIAGNOSTIC_FORMAT: u32 = 1;

fn clean_text(raw: &str, max: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
}

impl DiagnosticReport {
    /// Clamp and scrub every field so a report can never smuggle free text
    /// or an unbounded value onto disk.
    pub fn sanitized(mut self) -> Self {
        self.format = DIAGNOSTIC_FORMAT;
        self.altrum_version = clean_text(&self.altrum_version, 32);
        self.engine = clean_text(&self.engine, 64);
        self.os = clean_text(&self.os, 64);
        self.theme = clean_text(&self.theme, 32);
        self.artwork_mode = clean_text(&self.artwork_mode, 32);
        self.density = clean_text(&self.density, 16);
        self.store_status = clean_text(&self.store_status, 40);
        self.tabs_open = self.tabs_open.min(1024);
        self.config_warnings = self.config_warnings.min(1024);
        self.permission_grants = self.permission_grants.min(4096);
        self.note = clean_text(&self.note, 200);
        self
    }
}

pub fn diagnostics_dir() -> PathBuf {
    storage::app_data_dir().join("diagnostics")
}

/// A listed diagnostic file (parsed when readable).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticFile {
    pub name: String,
    pub size: u64,
    pub modified_at: i64,
    pub readable: bool,
    pub summary: Option<String>,
}

/// True for a plain report file name created by Altrum (no path parts).
pub fn valid_diagnostic_name(name: &str) -> bool {
    name.starts_with(DIAGNOSTIC_PREFIX)
        && name.ends_with(".json")
        && name.len() <= 96
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.contains("..")
}

/// Write a scrubbed diagnostic report locally (owner-only, atomic). Reuses a
/// name never already taken; two reports in the same second get a suffix.
pub fn save_diagnostic(report: &DiagnosticReport) -> Result<(PathBuf, DiagnosticReport), String> {
    let report = report.clone().sanitized();
    let dir = diagnostics_dir();
    storage::ensure_private_dir(&dir)?;
    let mut json = serde_json::to_string_pretty(&report)
        .map_err(|error| format!("serialize diagnostic report: {error}"))?;
    json.push(char::from(10u8));
    for attempt in 0..100u32 {
        let name = if attempt == 0 {
            format!("{DIAGNOSTIC_PREFIX}{}.json", report.generated_at)
        } else {
            format!("{DIAGNOSTIC_PREFIX}{}-{attempt}.json", report.generated_at)
        };
        let path = dir.join(&name);
        if path.exists() {
            continue;
        }
        storage::write_atomic(&path, json.as_bytes())?;
        return Ok((path, report));
    }
    Err("could not choose a free diagnostic report name".into())
}

/// Local diagnostic reports, newest first.
pub fn list_diagnostics() -> Vec<DiagnosticFile> {
    let dir = diagnostics_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !valid_diagnostic_name(&name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let parsed = fs::read_to_string(entry.path())
            .ok()
            .and_then(|text| serde_json::from_str::<DiagnosticReport>(&text).ok());
        let summary = parsed.as_ref().map(|report| {
            format!(
                "Altrum {} - {} - theme {} - artwork {} - {} tab(s)",
                report.altrum_version,
                report.engine,
                report.theme,
                report.artwork_mode,
                report.tabs_open
            )
        });
        out.push(DiagnosticFile {
            name,
            size: meta.len(),
            modified_at,
            readable: parsed.is_some(),
            summary,
        });
    }
    out.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| b.name.cmp(&a.name))
    });
    out.truncate(DIAGNOSTIC_LIMIT);
    out
}

pub fn delete_diagnostic(name: &str) -> Result<bool, String> {
    if !valid_diagnostic_name(name) {
        return Err("not a diagnostic report file name".into());
    }
    let path = diagnostics_dir().join(name);
    if !path.is_file() {
        return Ok(false);
    }
    fs::remove_file(&path).map_err(|error| format!("delete {}: {error}", path.display()))?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// Outbound network transparency log
// ---------------------------------------------------------------------------

/// Who initiated a request Altrum knows about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Initiator {
    Browser,
    Website,
    WebKit,
    ExternalService,
    Diagnostic,
}

impl Initiator {
    pub fn label(self) -> &'static str {
        match self {
            Initiator::Browser => "browser",
            Initiator::Website => "website",
            Initiator::WebKit => "WebKitGTK (internal)",
            Initiator::ExternalService => "external service (user-chosen)",
            Initiator::Diagnostic => "diagnostic (local)",
        }
    }
}

/// One row of the native transparency log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkEntry {
    pub at: i64,
    pub initiator: String,
    pub destination: String,
    pub purpose: String,
    pub data: String,
    pub context: String,
    pub outcome: String,
}

/// Bounded in-memory log of requests Altrum itself initiates.
///
/// Entries are deliberately limited to the destination origin (scheme, host,
/// port) and a data category; full URLs and queries are never stored here.
#[derive(Clone, Debug)]
pub struct NetworkLog {
    entries: VecDeque<NetworkEntry>,
    limit: usize,
}

impl Default for NetworkLog {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkLog {
    pub fn new() -> Self {
        Self {
            entries: VecDeque::new(),
            limit: NETWORK_LOG_LIMIT,
        }
    }

    fn push(&mut self, entry: NetworkEntry) {
        while self.entries.len() >= self.limit {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Newest first, for snapshots.
    pub fn entries(&self) -> Vec<NetworkEntry> {
        self.entries.iter().rev().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Record a top-level navigation requested by the user (address bar,
    /// bookmark, history entry, session restore). The browser only tells
    /// WebKit to load the page; what the page then loads is website-generated.
    pub fn record_navigation(&mut self, url: &str, context: &str, internal: bool) {
        if internal {
            return;
        }
        let destination = origin_of(url);
        self.push(NetworkEntry {
            at: now_unix(),
            initiator: Initiator::Browser.label().to_string(),
            destination,
            purpose: "Top-level navigation requested by you".into(),
            data: if context == "private" {
                "Destination address (private window: not saved to history)".into()
            } else {
                "Destination address (saved to history when history is on)".into()
            },
            context: context.to_string(),
            outcome: "requested".into(),
        });
    }

    /// Record a search the user submitted. Only the search engine origin is
    /// stored in the log, never the query text.
    pub fn record_search(&mut self, engine_url: &str, context: &str) {
        self.push(NetworkEntry {
            at: now_unix(),
            initiator: Initiator::ExternalService.label().to_string(),
            destination: origin_of(engine_url),
            purpose: "Search you submitted in the address bar or new-tab prompt".into(),
            data: "Query text is sent to the search engine you chose (never used for analytics)"
                .into(),
            context: context.to_string(),
            outcome: "requested".into(),
        });
    }

    /// Record that a diagnostic category was evaluated and found to have no
    /// endpoint. Nothing was sent.
    pub fn record_diagnostic_unavailable(&mut self, category: Category, context: &str) {
        self.push(NetworkEntry {
            at: now_unix(),
            initiator: Initiator::Diagnostic.label().to_string(),
            destination: "none (no endpoint exists)".into(),
            purpose: format!("Optional category: {}", category.label()),
            data: "Nothing sent".into(),
            context: context.to_string(),
            outcome: "unavailable".into(),
        });
    }

    /// Static rows describing request classes Altrum cannot observe. Shown
    /// separately in the dashboard so the log never implies complete
    /// monitoring.
    pub fn visibility_notes() -> &'static [&'static str] {
        &[
            "WebKitGTK fetches every subresource a website requests (scripts, images, frames, fonts, XHR/fetch, WebSocket, media). Altrum has no hook that lists those requests, so they are not in this log.",
            "WebKitGTK's own background traffic (safe-browsing checks if a distribution enables them, OCSP/CRL certificate checks, media and GStreamer plugins) is not visible to Altrum.",
            "Website-generated requests are not initiated by Altrum; enable content blocking and restrict cookies to limit them.",
            "Nothing in this log is transmitted anywhere. It is kept in memory only and cleared when Altrum exits.",
        ]
    }
}

/// scheme://host[:port] for a URL, or a scrubbed placeholder.
pub fn origin_of(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => {
            parsed.origin().ascii_serialization()
        }
        _ => "unknown".into(),
    }
}

/// Shared handle used by the app and by callbacks.
pub type SharedNetworkLog = RefCell<NetworkLog>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_consent_category_defaults_off_and_blocks_transmission() {
        let config = ConsentConfig::default();
        assert!(all_disabled(&config));
        for category in Category::ALL {
            assert!(!is_enabled(&config, category), "{}", category.id());
            assert_eq!(authorize(&config, category), Authorization::Disabled);
            assert!(!authorize(&config, category).is_allowed());
        }
    }

    #[test]
    fn enabled_categories_are_independent_and_still_have_no_endpoint() {
        let mut config = ConsentConfig {
            usage_stats: true,
            ..ConsentConfig::default()
        };
        assert!(!all_disabled(&config));
        assert_eq!(
            authorize(&config, Category::UsageStats),
            Authorization::TransmissionUnavailable
        );
        for other in Category::ALL {
            if other != Category::UsageStats {
                assert!(!is_enabled(&config, other), "{}", other.id());
                assert_eq!(authorize(&config, other), Authorization::Disabled);
            }
        }
        config.remote_suggestions = true;
        assert_eq!(
            authorize(&config, Category::RemoteSuggestions),
            Authorization::TransmissionUnavailable
        );
        // Revoking returns to disabled immediately.
        config.usage_stats = false;
        assert_eq!(
            authorize(&config, Category::UsageStats),
            Authorization::Disabled
        );
        // Authorisation never returns Allowed while no endpoint exists.
        for category in Category::ALL {
            config.set_all(true);
            assert!(!authorize(&config, category).is_allowed());
        }
    }

    #[test]
    fn category_states_expose_meaningful_status_text() {
        let mut config = ConsentConfig::default();
        let states = category_states(&config);
        assert_eq!(states.len(), Category::ALL.len());
        for state in &states {
            assert!(!state.enabled);
            assert_eq!(state.authorized, "disabled");
            assert!(!state.description.is_empty());
            assert!(!state.recipient.is_empty());
            assert!(!state.retention.is_empty());
        }
        config.remote_suggestions = true;
        let states = category_states(&config);
        let remote = states
            .iter()
            .find(|state| state.id == "remote_suggestions")
            .unwrap();
        assert!(remote.enabled);
        assert!(remote.remote_suggestion);
        assert_eq!(remote.authorized, "transmission unavailable");
    }

    #[test]
    fn diagnostic_reports_are_scrubbed_and_round_trip_locally() {
        let report = DiagnosticReport {
            format: 99,
            generated_at: 1_700_000_000,
            altrum_version: "0.3.0".into(),
            engine: "WebKitGTK 2.54.5".into(),
            os: "Linux".into(),
            theme: "carbon".into(),
            artwork_mode: "horizon".into(),
            font_size: 13,
            density: "comfortable".into(),
            tabs_open: 99_999,
            config_warnings: 0,
            store_status: "opened".into(),
            blocking_enabled: true,
            permission_grants: 1,
            history_enabled: true,
            clear_on_exit: false,
            private_window: false,
            note: "x".repeat(500),
        }
        .sanitized();
        assert_eq!(report.format, DIAGNOSTIC_FORMAT);
        assert_eq!(report.tabs_open, 1024);
        assert_eq!(report.note.chars().count(), 200);
        let json = serde_json::to_string(&report).unwrap();
        assert!(json.contains("altrumVersion"));
        let legacy = json.replace("altrumVersion", "bowserVersion");
        assert_eq!(
            serde_json::from_str::<DiagnosticReport>(&legacy).unwrap(),
            report
        );
        for forbidden in [
            "http://", "https://", "url", "query", "title", "cookie", "path",
        ] {
            assert!(
                !json.to_lowercase().contains(forbidden),
                "{forbidden}: {json}"
            );
        }
        let again: DiagnosticReport = serde_json::from_str(&json).unwrap();
        assert_eq!(again, report);
    }

    #[test]
    fn diagnostic_file_names_reject_traversal() {
        assert!(valid_diagnostic_name("diagnostic-1700000000.json"));
        assert!(valid_diagnostic_name("diagnostic-1700000000-2.json"));
        for bad in [
            "../diagnostic-1.json",
            "diagnostic-1.json/../../x",
            "/etc/passwd",
            "diagnostic-1.txt",
            "other-1.json",
            "diagnostic-..json",
            "",
        ] {
            assert!(!valid_diagnostic_name(bad), "{bad}");
        }
        assert!(delete_diagnostic("../x").is_err());
    }

    #[test]
    fn network_log_is_bounded_and_never_stores_queries_or_full_urls() {
        let mut log = NetworkLog::new();
        log.record_navigation(
            "https://example.com/secret-path?token=abc#frag",
            "normal",
            false,
        );
        log.record_navigation("browser://settings/", "normal", true);
        log.record_search("https://duckduckgo.com/?q=very-private-query", "private");
        log.record_diagnostic_unavailable(Category::CrashReports, "normal");
        let entries = log.entries();
        assert_eq!(entries.len(), 3);
        let dump = serde_json::to_string(&entries).unwrap();
        for secret in [
            "secret-path",
            "token=abc",
            "very-private-query",
            "browser://",
        ] {
            assert!(!dump.contains(secret), "{secret} leaked: {dump}");
        }
        assert!(dump.contains("https://example.com"));
        assert!(dump.contains("https://duckduckgo.com"));
        assert!(entries.iter().any(|entry| entry.outcome == "unavailable"));
        assert!(entries
            .iter()
            .any(|entry| entry.initiator.contains("external service")));
        for _ in 0..(NETWORK_LOG_LIMIT + 25) {
            log.record_navigation("https://example.org/", "normal", false);
        }
        assert_eq!(log.entries().len(), NETWORK_LOG_LIMIT);
        log.clear();
        assert!(log.entries().is_empty());
    }
}
