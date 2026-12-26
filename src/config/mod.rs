//! User-editable TOML configuration.
//!
//! Phase 1 exposes the settings that directly drive implemented behavior:
//! palette, typography, density, search engines, new-tab artwork and a small
//! set of navigation behaviors. Missing keys fall back to defaults and old or
//! unknown keys are ignored so a config written for a later milestone does not
//! prevent the browser from starting.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::downloads;
use crate::history::MAX_RETENTION_DAYS;

pub const NEWTAB_URL: &str = "browser://newtab/";
pub const MAX_ENGINES: usize = 16;
pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<u16> = 10..=22;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    pub name: String,
    pub bg: String,
    pub panel: String,
    pub line: String,
    pub text: String,
    pub muted: String,
    pub dim: String,
    pub accent: String,
    pub accent_soft: String,
    pub selection_bg: String,
    pub selection_fg: String,
}

impl Palette {
    fn carbon() -> Self {
        Self {
            name: "carbon".into(),
            bg: "#090909".into(),
            panel: "#101010".into(),
            line: "#252525".into(),
            text: "#e9e7e1".into(),
            muted: "#8f8d86".into(),
            dim: "#5f5e59".into(),
            accent: "#e3b05a".into(),
            accent_soft: "#3a2c14".into(),
            selection_bg: "#e3b05a".into(),
            selection_fg: "#0b0b0b".into(),
        }
    }

    fn mono() -> Self {
        Self {
            name: "mono".into(),
            bg: "#070707".into(),
            panel: "#0e0e0e".into(),
            line: "#282828".into(),
            text: "#e8e8e8".into(),
            muted: "#8a8a8a".into(),
            dim: "#5a5a5a".into(),
            accent: "#f0f0f0".into(),
            accent_soft: "#2c2c2c".into(),
            selection_bg: "#ededed".into(),
            selection_fg: "#080808".into(),
        }
    }

    fn amber() -> Self {
        Self {
            name: "amber".into(),
            bg: "#0b0905".into(),
            panel: "#141006".into(),
            line: "#3a2c12".into(),
            text: "#ffcc7a".into(),
            muted: "#b08a4a".into(),
            dim: "#705a31".into(),
            accent: "#ffb000".into(),
            accent_soft: "#3d2a08".into(),
            selection_bg: "#ffb000".into(),
            selection_fg: "#120c03".into(),
        }
    }

    fn phosphor() -> Self {
        Self {
            name: "phosphor".into(),
            bg: "#050806".into(),
            panel: "#0a110c".into(),
            line: "#1d3326".into(),
            text: "#d6f5df".into(),
            muted: "#7da48c".into(),
            dim: "#4b6b57".into(),
            accent: "#54e08a".into(),
            accent_soft: "#163926".into(),
            selection_bg: "#54e08a".into(),
            selection_fg: "#05100a".into(),
        }
    }

    fn ansi() -> Self {
        Self {
            name: "ansi".into(),
            bg: "#0c0c0c".into(),
            panel: "#161616".into(),
            line: "#2e2e2e".into(),
            text: "#e6e6e6".into(),
            muted: "#9a9a9a".into(),
            dim: "#666666".into(),
            accent: "#5fd7ff".into(),
            accent_soft: "#15323d".into(),
            selection_bg: "#5fd7ff".into(),
            selection_fg: "#05090c".into(),
        }
    }

    fn paper() -> Self {
        Self {
            name: "paper".into(),
            bg: "#e9e6dc".into(),
            panel: "#dfdbcf".into(),
            line: "#b9b3a3".into(),
            text: "#1c1b18".into(),
            muted: "#5c584e".into(),
            dim: "#8a8476".into(),
            accent: "#8a4b12".into(),
            accent_soft: "#d2c4aa".into(),
            selection_bg: "#1c1b18".into(),
            selection_fg: "#f1eee5".into(),
        }
    }

    /// Names of the built-in palettes, in the order the settings page lists
    /// them.
    pub const THEMES: [&'static str; 6] = ["carbon", "mono", "amber", "phosphor", "ansi", "paper"];

    /// Look up a built-in palette by name (case-insensitive).
    pub fn named(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "carbon" => Some(Self::carbon()),
            "mono" => Some(Self::mono()),
            "amber" => Some(Self::amber()),
            "phosphor" => Some(Self::phosphor()),
            "ansi" => Some(Self::ansi()),
            "paper" => Some(Self::paper()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Engine {
    pub name: String,
    pub template: String,
}

impl Engine {
    fn new(name: &str, template: &str) -> Self {
        Self {
            name: name.into(),
            template: template.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkConfig {
    pub enabled: bool,
    pub mode: String,
    pub speed: f64,
    pub density: f64,
    pub glyphs: String,
    /// Glyph-brightness / colour-intensity multiplier (0.4–1.6).
    pub intensity: f64,
    pub accent: bool,
    /// Optional #rrggbb override for the brightest tier; empty uses the theme accent.
    pub accent_color: String,
    pub fps: u32,
    /// Performance preset: quality, balanced, low_power or custom.
    pub performance: String,
    /// Render resolution factor for the custom preset (0.5–1.0); the other
    /// presets choose their own (1.0 for quality/balanced, 0.5 for low_power).
    pub render_scale: f64,
    /// What to do when the system asks for reduced motion: pause, slow or ignore.
    pub reduced_motion: String,
    pub amplitude_pct: u32,
    pub horizon_pct: u32,
    pub shuffle_on_launch: bool,
    /// Mode-specific parameters keyed \<mode>.<param>.
    pub params: BTreeMap<String, f64>,
}

impl Default for ArtworkConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "horizon".into(),
            speed: 1.0,
            density: 1.0,
            glyphs: " .:-=+*#%@".into(),
            intensity: 1.0,
            accent: true,
            accent_color: String::new(),
            fps: 12,
            performance: "balanced".into(),
            render_scale: 1.0,
            reduced_motion: "pause".into(),
            amplitude_pct: 34,
            horizon_pct: 63,
            shuffle_on_launch: false,
            params: BTreeMap::new(),
        }
    }
}

/// Accepted range for the artwork glyph-brightness / colour-intensity control.
pub const ARTWORK_INTENSITY: std::ops::RangeInclusive<f64> = 0.4..=1.6;
/// Accepted values for artwork.reduced_motion.
pub const REDUCED_MOTION_POLICIES: &[&str] = &["pause", "slow", "ignore"];
/// Accepted values for artwork.performance.
pub const ARTWORK_PERFORMANCE_PRESETS: &[&str] = &["quality", "balanced", "low_power", "custom"];
/// Accepted range for artwork.render_scale (fraction of device pixels).
pub const ARTWORK_RENDER_SCALE: std::ops::RangeInclusive<f64> = 0.5..=1.0;

/// Normalise an accent-colour override: empty means "use the theme accent",
/// otherwise #rrggbb (lower-cased). Anything else is rejected.
pub fn normalise_accent_color(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit()) {
        Ok(trimmed.to_ascii_lowercase())
    } else {
        Err("artwork accent colour must be empty or #rrggbb".into())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorConfig {
    pub restore_session: bool,
    pub ctrl_tab_mru: bool,
    pub new_tab_focus: bool,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            restore_session: true,
            ctrl_tab_mru: true,
            new_tab_focus: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchConfig {
    pub default_engine: String,
    pub engines: Vec<Engine>,
    /// Remote suggest endpoints are a Phase 2 feature. Phase 1 suggestions
    /// are always local, so this field only accepts `"local"`.
    pub suggestions: String,
}

impl SearchConfig {
    pub fn engine(&self, name: &str) -> Option<&Engine> {
        self.engines
            .iter()
            .find(|engine| engine.name.eq_ignore_ascii_case(name))
    }
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            default_engine: "DuckDuckGo".into(),
            suggestions: "local".into(),
            engines: vec![
                Engine::new("DuckDuckGo", "https://duckduckgo.com/?q={query}"),
                Engine::new("Google", "https://www.google.com/search?q={query}"),
                Engine::new(
                    "Wikipedia",
                    "https://en.wikipedia.org/w/index.php?search={query}",
                ),
                Engine::new(
                    "MDN",
                    "https://developer.mozilla.org/en-US/search?q={query}",
                ),
            ],
        }
    }
}

/// History recording and retention.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryConfig {
    pub enabled: bool,
    /// Days a visit is kept. `0` means "keep forever".
    pub retention_days: u32,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 90,
        }
    }
}

/// Download destination and prompting behavior.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadsConfig {
    /// Configured directory. Empty means the platform default
    /// (`$HOME/Downloads`). `~/` is expanded when a destination is resolved.
    pub dir: String,
    /// Ask where to save each download. When false downloads go straight to
    /// [`DownloadsConfig::effective_dir`] under a collision-free name.
    pub ask: bool,
}

impl Default for DownloadsConfig {
    fn default() -> Self {
        Self {
            dir: String::new(),
            ask: true,
        }
    }
}

impl DownloadsConfig {
    /// Absolute directory new downloads are written to.
    pub fn effective_dir(&self) -> PathBuf {
        if self.dir.trim().is_empty() {
            downloads::fallback_dir()
        } else {
            downloads::expand_dir(&self.dir).unwrap_or_else(downloads::fallback_dir)
        }
    }
}

/// Optional data-sharing consent. Every category defaults to off; ask for
/// consent explicitly before any future service could use it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConsentConfig {
    pub usage_stats: bool,
    pub performance_diagnostics: bool,
    pub crash_reports: bool,
    pub error_reports: bool,
    pub feature_usage: bool,
    pub remote_suggestions: bool,
}

impl ConsentConfig {
    /// Category ids in display order.
    pub const IDS: [&'static str; 6] = [
        "usage_stats",
        "performance_diagnostics",
        "crash_reports",
        "error_reports",
        "feature_usage",
        "remote_suggestions",
    ];

    pub fn get(&self, id: &str) -> Option<bool> {
        Some(match id {
            "usage_stats" => self.usage_stats,
            "performance_diagnostics" => self.performance_diagnostics,
            "crash_reports" => self.crash_reports,
            "error_reports" => self.error_reports,
            "feature_usage" => self.feature_usage,
            "remote_suggestions" => self.remote_suggestions,
            _ => return None,
        })
    }

    pub fn set(&mut self, id: &str, value: bool) -> bool {
        match id {
            "usage_stats" => self.usage_stats = value,
            "performance_diagnostics" => self.performance_diagnostics = value,
            "crash_reports" => self.crash_reports = value,
            "error_reports" => self.error_reports = value,
            "feature_usage" => self.feature_usage = value,
            "remote_suggestions" => self.remote_suggestions = value,
            _ => return false,
        }
        true
    }

    pub fn set_all(&mut self, enabled: bool) {
        for id in Self::IDS {
            self.set(id, enabled);
        }
    }
}

/// Cookie, storage and signalling privacy controls.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyConfig {
    /// "standard" | "strict" | "maximum" | "custom". The preset is a named
    /// starting point: the individual fields below are always what Altrum
    /// enforces. Changing any field on its own switches the label to
    /// "custom" (see `apply_patch`), and a preset only ever changes the
    /// privacy fields, never tracking protection or website permissions.
    pub preset: String,
    /// "allow" | "block_third_party" | "block_all"
    pub cookie_policy: String,
    pub itp: bool,
    pub clear_on_exit: bool,
    /// Global Privacy Control: a JavaScript-level signal only.
    pub gpc: bool,
    /// Do Not Track: a JavaScript-level signal only.
    pub dnt: bool,
    /// WebRTC enabled. Turning it off disables WebRTC entirely.
    pub webrtc: bool,
    /// Try https:// for typed http:// addresses; never downgrades on a TLS error.
    pub https_first: bool,
}

/// Named privacy presets, from lightest to strictest, plus "custom".
pub const PRIVACY_PRESETS: [&str; 4] = ["standard", "strict", "maximum", "custom"];

/// The complete effective values of one named privacy preset. Keeping the
/// table in one place lets `apply_preset` and the load-time consistency check
/// (a named preset only survives while every value still matches it) agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PrivacyPresetValues {
    cookie_policy: &'static str,
    itp: bool,
    clear_on_exit: bool,
    gpc: bool,
    dnt: bool,
    webrtc: bool,
    https_first: bool,
}

fn privacy_preset_values(preset: &str) -> Option<PrivacyPresetValues> {
    let values = match preset {
        // Standard: block third-party cookies and tracking data, ask sites not
        // to sell or share data (GPC), try HTTPS first. WebRTC stays available
        // so ordinary video calls keep working.
        "standard" => PrivacyPresetValues {
            cookie_policy: "block_third_party",
            itp: true,
            clear_on_exit: false,
            gpc: true,
            dnt: false,
            webrtc: true,
            https_first: true,
        },
        // Strict: like Standard, and also send Do Not Track, clear
        // cookies/cache/site storage on exit, and turn WebRTC off.
        "strict" => PrivacyPresetValues {
            cookie_policy: "block_third_party",
            itp: true,
            clear_on_exit: true,
            gpc: true,
            dnt: true,
            webrtc: false,
            https_first: true,
        },
        // Maximum: like Strict, and reject all cookies from websites.
        "maximum" => PrivacyPresetValues {
            cookie_policy: "block_all",
            itp: true,
            clear_on_exit: true,
            gpc: true,
            dnt: true,
            webrtc: false,
            https_first: true,
        },
        _ => return None,
    };
    Some(values)
}

impl Default for PrivacyConfig {
    /// Secure defaults for a new profile (the Standard preset). Existing
    /// configuration files keep every value they spell out; a value that is
    /// absent from an old file is filled with these defaults.
    fn default() -> Self {
        Self {
            preset: "standard".into(),
            cookie_policy: "block_third_party".into(),
            itp: true,
            clear_on_exit: false,
            gpc: true,
            dnt: false,
            webrtc: true,
            https_first: true,
        }
    }
}

impl PrivacyConfig {
    /// Apply a named preset to the privacy fields. "custom" changes nothing.
    /// Returns false for an unknown name. Each preset is a complete,
    /// documented starting point; the user can override any single field
    /// afterwards (which relabels the configuration "custom").
    pub fn apply_preset(&mut self, preset: &str) -> bool {
        if !PRIVACY_PRESETS.contains(&preset) {
            return false;
        }
        self.preset = preset.to_string();
        // "custom" is only a label: the current values stay as they are.
        let Some(values) = privacy_preset_values(preset) else {
            return true;
        };
        self.cookie_policy = values.cookie_policy.to_string();
        self.itp = values.itp;
        self.clear_on_exit = values.clear_on_exit;
        self.gpc = values.gpc;
        self.dnt = values.dnt;
        self.webrtc = values.webrtc;
        self.https_first = values.https_first;
        true
    }

    fn matches_preset_values(&self, values: PrivacyPresetValues) -> bool {
        self.cookie_policy == values.cookie_policy
            && self.itp == values.itp
            && self.clear_on_exit == values.clear_on_exit
            && self.gpc == values.gpc
            && self.dnt == values.dnt
            && self.webrtc == values.webrtc
            && self.https_first == values.https_first
    }

    /// The named preset whose documented values exactly match the effective
    /// settings, or `None` when the values are a combination that no named
    /// preset describes. "custom" is a label, not a value set, so it is never
    /// returned here.
    pub fn matching_named_preset(&self) -> Option<&'static str> {
        ["standard", "strict", "maximum"].into_iter().find(|name| {
            privacy_preset_values(name).is_some_and(|values| self.matches_preset_values(values))
        })
    }

    /// A named preset may only stay on the configuration while every value it
    /// promises still matches. If individual values contradict the label, the
    /// label becomes "custom"; the effective values are never changed and the
    /// config file is never rewritten here. Returns the previously stored
    /// label when it had to be relabelled. "custom" always stays "custom"
    /// (even if its values happen to equal a named preset), because a user
    /// who explicitly chose custom is not silently relabelled.
    pub fn reconcile_preset_label(&mut self) -> Option<String> {
        if self.preset == "custom" {
            return None;
        }
        let consistent = privacy_preset_values(&self.preset)
            .is_some_and(|values| self.matches_preset_values(values));
        if consistent {
            None
        } else {
            let previous = std::mem::replace(&mut self.preset, "custom".into());
            Some(previous)
        }
    }
}

/// Global per-category permission blocks. Even without a block, every request
/// asks first and is denied when the prompt is dismissed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsConfig {
    pub block_camera: bool,
    pub block_microphone: bool,
    pub block_geolocation: bool,
    pub block_notifications: bool,
    pub block_pointer_lock: bool,
    pub block_device_info: bool,
    pub block_media_keys: bool,
    pub block_other: bool,
}

impl PermissionsConfig {
    pub fn blocked(&self, kind_id: &str) -> bool {
        match kind_id {
            "camera" => self.block_camera,
            "microphone" => self.block_microphone,
            "geolocation" => self.block_geolocation,
            "notifications" => self.block_notifications,
            "pointer_lock" => self.block_pointer_lock,
            "device_info" => self.block_device_info,
            "media_keys" => self.block_media_keys,
            _ => self.block_other,
        }
    }

    pub fn set_blocked(&mut self, kind_id: &str, value: bool) -> bool {
        match kind_id {
            "camera" => self.block_camera = value,
            "microphone" => self.block_microphone = value,
            "geolocation" => self.block_geolocation = value,
            "notifications" => self.block_notifications = value,
            "pointer_lock" => self.block_pointer_lock = value,
            "device_info" => self.block_device_info = value,
            "media_keys" => self.block_media_keys = value,
            "other" | "clipboard" => self.block_other = value,
            _ => return false,
        }
        true
    }
}

/// Locally configured content blocking. Rules ship with Altrum; nothing is
/// downloaded at runtime.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockingConfig {
    pub enabled: bool,
    /// "standard" | "strict" | "custom"
    pub preset: String,
    pub block_trackers: bool,
    pub block_ads: bool,
    pub block_telemetry: bool,
    pub block_social: bool,
    /// Page hosts the filter is not applied to.
    pub exceptions: Vec<String>,
}

impl Default for BlockingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            preset: "standard".into(),
            block_trackers: true,
            block_ads: true,
            block_telemetry: true,
            block_social: false,
            exceptions: Vec::new(),
        }
    }
}

impl BlockingConfig {
    /// Apply a named blocking preset to the four category flags. "custom"
    /// changes nothing; returns false for an unknown name.
    pub fn apply_preset(&mut self, preset: &str) -> bool {
        if !crate::blocking::valid_preset(preset) {
            return false;
        }
        self.preset = preset.to_string();
        if let Some(flags) = crate::blocking::preset_flags(preset) {
            self.block_trackers = flags[0];
            self.block_ads = flags[1];
            self.block_telemetry = flags[2];
            self.block_social = flags[3];
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub theme: Palette,
    pub font_family: String,
    pub font_size: u16,
    pub density: String,
    pub artwork: ArtworkConfig,
    pub search: SearchConfig,
    pub behavior: BehaviorConfig,
    pub history: HistoryConfig,
    pub downloads: DownloadsConfig,
    pub consent: ConsentConfig,
    pub privacy: PrivacyConfig,
    pub permissions: PermissionsConfig,
    pub blocking: BlockingConfig,
    /// `[keybindings]` overrides: action id → binding strings. Empty lists
    /// disable an action. Actions absent here use their built-in bindings.
    pub keybindings: BTreeMap<String, Vec<String>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: Palette::carbon(),
            font_family: "DejaVu Sans Mono".into(),
            font_size: 13,
            density: "comfortable".into(),
            artwork: ArtworkConfig::default(),
            search: SearchConfig::default(),
            behavior: BehaviorConfig::default(),
            history: HistoryConfig::default(),
            downloads: DownloadsConfig::default(),
            consent: ConsentConfig::default(),
            privacy: PrivacyConfig::default(),
            permissions: PermissionsConfig::default(),
            blocking: BlockingConfig::default(),
            keybindings: BTreeMap::new(),
        }
    }
}

/// Partial artwork update sent by the settings page. Absent fields keep
/// their current value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ArtworkPatch {
    pub enabled: Option<bool>,
    pub mode: Option<String>,
    pub speed: Option<f64>,
    pub density: Option<f64>,
    pub glyphs: Option<String>,
    pub intensity: Option<f64>,
    pub accent: Option<bool>,
    pub accent_color: Option<String>,
    pub fps: Option<u32>,
    pub performance: Option<String>,
    pub render_scale: Option<f64>,
    pub reduced_motion: Option<String>,
    pub amplitude_pct: Option<u32>,
    pub horizon_pct: Option<u32>,
    pub shuffle_on_launch: Option<bool>,
    /// Mode-specific parameters to merge; each key is "\<mode>.<param>".
    pub params: Option<BTreeMap<String, f64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ConsentPatch {
    pub usage_stats: Option<bool>,
    pub performance_diagnostics: Option<bool>,
    pub crash_reports: Option<bool>,
    pub error_reports: Option<bool>,
    pub feature_usage: Option<bool>,
    pub remote_suggestions: Option<bool>,
}

impl ConsentPatch {
    pub fn is_empty(&self) -> bool {
        self.usage_stats.is_none()
            && self.performance_diagnostics.is_none()
            && self.crash_reports.is_none()
            && self.error_reports.is_none()
            && self.feature_usage.is_none()
            && self.remote_suggestions.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PrivacyPatch {
    pub preset: Option<String>,
    pub cookie_policy: Option<String>,
    pub itp: Option<bool>,
    pub clear_on_exit: Option<bool>,
    pub gpc: Option<bool>,
    pub dnt: Option<bool>,
    pub webrtc: Option<bool>,
    pub https_first: Option<bool>,
}

impl PrivacyPatch {
    pub fn is_empty(&self) -> bool {
        self.preset.is_none()
            && self.cookie_policy.is_none()
            && self.itp.is_none()
            && self.clear_on_exit.is_none()
            && self.gpc.is_none()
            && self.dnt.is_none()
            && self.webrtc.is_none()
            && self.https_first.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PermissionsPatch {
    pub block_camera: Option<bool>,
    pub block_microphone: Option<bool>,
    pub block_geolocation: Option<bool>,
    pub block_notifications: Option<bool>,
    pub block_pointer_lock: Option<bool>,
    pub block_device_info: Option<bool>,
    pub block_media_keys: Option<bool>,
    pub block_other: Option<bool>,
}

impl PermissionsPatch {
    pub fn is_empty(&self) -> bool {
        self.block_camera.is_none()
            && self.block_microphone.is_none()
            && self.block_geolocation.is_none()
            && self.block_notifications.is_none()
            && self.block_pointer_lock.is_none()
            && self.block_device_info.is_none()
            && self.block_media_keys.is_none()
            && self.block_other.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct BlockingPatch {
    pub enabled: Option<bool>,
    pub preset: Option<String>,
    pub block_trackers: Option<bool>,
    pub block_ads: Option<bool>,
    pub block_telemetry: Option<bool>,
    pub block_social: Option<bool>,
    /// Replaces the whole exception list.
    pub exceptions: Option<Vec<String>>,
}

impl BlockingPatch {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.preset.is_none()
            && self.block_trackers.is_none()
            && self.block_ads.is_none()
            && self.block_telemetry.is_none()
            && self.block_social.is_none()
            && self.exceptions.is_none()
    }
}

/// Partial settings update sent by the settings page. Every field is
/// optional; absent fields keep their current value. Validation happens
/// natively in [`AppConfig::apply_patch`] and is all-or-nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SettingsPatch {
    pub theme: Option<String>,
    pub font_family: Option<String>,
    pub font_size: Option<u16>,
    pub density: Option<String>,
    pub artwork: Option<ArtworkPatch>,
    pub default_engine: Option<String>,
    pub restore_session: Option<bool>,
    pub ctrl_tab_mru: Option<bool>,
    pub new_tab_focus: Option<bool>,
    pub history_enabled: Option<bool>,
    pub history_retention_days: Option<u32>,
    pub downloads_dir: Option<String>,
    pub downloads_ask: Option<bool>,
    pub artwork_preset: Option<String>,
    pub consent: Option<ConsentPatch>,
    pub privacy: Option<PrivacyPatch>,
    pub permissions: Option<PermissionsPatch>,
    pub blocking: Option<BlockingPatch>,
}

impl SettingsPatch {
    pub fn is_empty(&self) -> bool {
        let art_empty = match &self.artwork {
            None => true,
            Some(a) => {
                a.enabled.is_none()
                    && a.mode.is_none()
                    && a.speed.is_none()
                    && a.density.is_none()
                    && a.glyphs.is_none()
                    && a.intensity.is_none()
                    && a.accent.is_none()
                    && a.accent_color.is_none()
                    && a.fps.is_none()
                    && a.reduced_motion.is_none()
                    && a.amplitude_pct.is_none()
                    && a.horizon_pct.is_none()
                    && a.shuffle_on_launch.is_none()
                    && a.params.as_ref().is_none_or(|p| p.is_empty())
            }
        };
        let consent_empty = self.consent.as_ref().is_none_or(ConsentPatch::is_empty);
        let privacy_empty = self.privacy.as_ref().is_none_or(PrivacyPatch::is_empty);
        let permissions_empty = self
            .permissions
            .as_ref()
            .is_none_or(PermissionsPatch::is_empty);
        let blocking_empty = self.blocking.as_ref().is_none_or(BlockingPatch::is_empty);
        self.theme.is_none()
            && self.font_family.is_none()
            && self.font_size.is_none()
            && self.density.is_none()
            && art_empty
            && self.default_engine.is_none()
            && self.restore_session.is_none()
            && self.ctrl_tab_mru.is_none()
            && self.new_tab_focus.is_none()
            && self.history_enabled.is_none()
            && self.history_retention_days.is_none()
            && self.downloads_dir.is_none()
            && self.downloads_ask.is_none()
            && self.artwork_preset.is_none()
            && consent_empty
            && privacy_empty
            && permissions_empty
            && blocking_empty
    }
}

/// Strip characters that have no place in a CSS font stack family name.
fn clean_font_family(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, ';' | '{' | '}' | '<' | '>' | '\n' | '\r' | '\0'))
        .collect::<String>()
        .trim()
        .to_string()
}

impl AppConfig {
    /// Apply a validated settings patch. On any invalid field nothing is
    /// changed and the error explains which value was rejected.
    pub fn apply_patch(&mut self, patch: &SettingsPatch) -> Result<(), String> {
        let mut next = self.clone();
        if let Some(theme) = &patch.theme {
            let palette =
                Palette::named(theme.trim()).ok_or_else(|| format!("unknown theme `{theme}`"))?;
            next.theme = palette;
        }
        if let Some(family) = &patch.font_family {
            let cleaned = clean_font_family(family);
            if cleaned.is_empty() {
                return Err("font family cannot be empty".into());
            }
            if cleaned.chars().count() > 128 {
                return Err("font family name is too long (max 128 characters)".into());
            }
            next.font_family = cleaned;
        }
        if let Some(size) = patch.font_size {
            if !FONT_SIZE_RANGE.contains(&size) {
                return Err(format!(
                    "font size must be between {} and {}",
                    FONT_SIZE_RANGE.start(),
                    FONT_SIZE_RANGE.end()
                ));
            }
            next.font_size = size;
        }
        if let Some(density) = &patch.density {
            match density.trim().to_ascii_lowercase().as_str() {
                "compact" | "comfortable" | "roomy" => {
                    next.density = density.trim().to_ascii_lowercase()
                }
                other => {
                    return Err(format!(
                        "unknown density `{other}`; expected compact, comfortable or roomy"
                    ))
                }
            }
        }
        if let Some(preset_id) = &patch.artwork_preset {
            let preset = crate::artwork::preset(preset_id.trim())
                .ok_or_else(|| format!("unknown artwork preset `{preset_id}`"))?;
            next.artwork.mode = preset.mode.to_string();
            next.artwork.speed = preset.speed;
            next.artwork.density = preset.density;
            next.artwork.glyphs = preset.glyphs.to_string();
            next.artwork.accent = preset.accent;
            next.artwork.fps = preset.fps;
        }
        if let Some(art) = &patch.artwork {
            if let Some(enabled) = art.enabled {
                next.artwork.enabled = enabled;
            }
            if let Some(mode) = &art.mode {
                let normalised = mode.trim().to_ascii_lowercase();
                if crate::artwork::valid_mode(&normalised) {
                    next.artwork.mode = normalised;
                } else {
                    return Err(format!(
                        "unknown artwork mode `{mode}`; see the artwork picker for supported modes"
                    ));
                }
            }
            if let Some(speed) = art.speed {
                if !(0.0..=4.0).contains(&speed) {
                    return Err("artwork speed must be between 0.0 and 4.0".into());
                }
                next.artwork.speed = speed;
            }
            if let Some(density) = art.density {
                if !(0.3..=2.5).contains(&density) {
                    return Err("artwork density must be between 0.3 and 2.5".into());
                }
                next.artwork.density = density;
            }
            if let Some(glyphs) = &art.glyphs {
                let count = glyphs.chars().count();
                if !(2..=32).contains(&count) {
                    return Err("artwork glyphs need 2–32 characters".into());
                }
                if glyphs.chars().any(|c| c.is_control()) {
                    return Err("artwork glyphs cannot contain control characters".into());
                }
                next.artwork.glyphs = glyphs.clone();
            }
            if let Some(intensity) = art.intensity {
                if !ARTWORK_INTENSITY.contains(&intensity) {
                    return Err("artwork intensity must be between 0.4 and 1.6".into());
                }
                next.artwork.intensity = intensity;
            }
            if let Some(accent) = art.accent {
                next.artwork.accent = accent;
            }
            if let Some(colour) = &art.accent_color {
                next.artwork.accent_color = normalise_accent_color(colour)?;
            }
            if let Some(fps) = art.fps {
                if !(1..=30).contains(&fps) {
                    return Err("artwork fps must be between 1 and 30".into());
                }
                next.artwork.fps = fps;
            }
            if let Some(preset) = &art.performance {
                let normalised = preset.trim().to_ascii_lowercase();
                if !ARTWORK_PERFORMANCE_PRESETS.contains(&normalised.as_str()) {
                    return Err(
                        "artwork performance must be quality, balanced, low_power or custom".into(),
                    );
                }
                next.artwork.performance = normalised;
            }
            if let Some(scale) = art.render_scale {
                if !scale.is_finite() || !ARTWORK_RENDER_SCALE.contains(&scale) {
                    return Err("artwork render scale must be between 0.5 and 1.0".into());
                }
                next.artwork.render_scale = (scale * 100.0).round() / 100.0;
            }
            if let Some(policy) = &art.reduced_motion {
                let normalised = policy.trim().to_ascii_lowercase();
                if !REDUCED_MOTION_POLICIES.contains(&normalised.as_str()) {
                    return Err("artwork reduced motion must be pause, slow or ignore".into());
                }
                next.artwork.reduced_motion = normalised;
            }
            if let Some(value) = art.amplitude_pct {
                if !(10..=60).contains(&value) {
                    return Err("artwork amplitude must be between 10 and 60 percent".into());
                }
                next.artwork.amplitude_pct = value;
            }
            if let Some(value) = art.horizon_pct {
                if !(20..=80).contains(&value) {
                    return Err("artwork horizon must be between 20 and 80 percent".into());
                }
                next.artwork.horizon_pct = value;
            }
            if let Some(shuffle) = art.shuffle_on_launch {
                next.artwork.shuffle_on_launch = shuffle;
            }
            if let Some(params) = &art.params {
                if params.len() > crate::artwork::MAX_PARAM_KEYS {
                    return Err("too many artwork parameters".into());
                }
                for (key, value) in params {
                    crate::artwork::validate_param(key, *value)?;
                    next.artwork.params.insert(key.clone(), *value);
                }
            }
        }
        if let Some(engine) = &patch.default_engine {
            let found = next
                .search
                .engines
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(engine.trim()))
                .ok_or_else(|| format!("search engine `{engine}` is not configured"))?;
            next.search.default_engine = found.name.clone();
        }
        if let Some(value) = patch.restore_session {
            next.behavior.restore_session = value;
        }
        if let Some(value) = patch.ctrl_tab_mru {
            next.behavior.ctrl_tab_mru = value;
        }
        if let Some(value) = patch.new_tab_focus {
            next.behavior.new_tab_focus = value;
        }
        if let Some(value) = patch.history_enabled {
            next.history.enabled = value;
        }
        if let Some(days) = patch.history_retention_days {
            if days > MAX_RETENTION_DAYS {
                return Err(format!(
                    "history retention must be between 0 and {MAX_RETENTION_DAYS} days"
                ));
            }
            next.history.retention_days = days;
        }
        if let Some(dir) = &patch.downloads_dir {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                next.downloads.dir.clear();
            } else if trimmed.chars().count() > 1024 {
                return Err("download directory path is too long".into());
            } else if downloads::expand_dir(trimmed).is_some() {
                next.downloads.dir = trimmed.to_string();
            } else {
                return Err(
                    "download directory must be an absolute path or start with `~/`".into(),
                );
            }
        }
        if let Some(value) = patch.downloads_ask {
            next.downloads.ask = value;
        }
        if let Some(consent) = &patch.consent {
            for (id, value) in [
                ("usage_stats", consent.usage_stats),
                ("performance_diagnostics", consent.performance_diagnostics),
                ("crash_reports", consent.crash_reports),
                ("error_reports", consent.error_reports),
                ("feature_usage", consent.feature_usage),
                ("remote_suggestions", consent.remote_suggestions),
            ] {
                if let Some(value) = value {
                    next.consent.set(id, value);
                }
            }
        }
        if let Some(privacy) = &patch.privacy {
            // A preset sets the complete starting point first; individual
            // fields in the same (or a later) patch then override it and the
            // configuration is labelled "custom".
            if let Some(preset) = &privacy.preset {
                let normalised = preset.trim().to_ascii_lowercase();
                if !next.privacy.apply_preset(&normalised) {
                    return Err(format!(
                        "unknown privacy preset `{preset}`; expected standard, strict, maximum or custom"
                    ));
                }
            }
            let overrides = privacy.cookie_policy.is_some()
                || privacy.itp.is_some()
                || privacy.clear_on_exit.is_some()
                || privacy.gpc.is_some()
                || privacy.dnt.is_some()
                || privacy.webrtc.is_some()
                || privacy.https_first.is_some();
            if overrides {
                next.privacy.preset = "custom".into();
            }
            if let Some(policy) = &privacy.cookie_policy {
                let normalised = policy.trim().to_ascii_lowercase();
                if matches!(
                    normalised.as_str(),
                    "allow" | "block_third_party" | "block_all"
                ) {
                    next.privacy.cookie_policy = normalised;
                } else {
                    return Err(format!(
                        "unknown cookie policy `{policy}`; expected allow, block_third_party or block_all"
                    ));
                }
            }
            if let Some(value) = privacy.itp {
                next.privacy.itp = value;
            }
            if let Some(value) = privacy.clear_on_exit {
                next.privacy.clear_on_exit = value;
            }
            if let Some(value) = privacy.gpc {
                next.privacy.gpc = value;
            }
            if let Some(value) = privacy.dnt {
                next.privacy.dnt = value;
            }
            if let Some(value) = privacy.webrtc {
                next.privacy.webrtc = value;
            }
            if let Some(value) = privacy.https_first {
                next.privacy.https_first = value;
            }
            // Named preset + individual fields in the same patch is custom;
            // a named preset on its own must still match its documented table.
            next.privacy.reconcile_preset_label();
        }
        if let Some(permissions) = &patch.permissions {
            for (id, value) in [
                ("camera", permissions.block_camera),
                ("microphone", permissions.block_microphone),
                ("geolocation", permissions.block_geolocation),
                ("notifications", permissions.block_notifications),
                ("pointer_lock", permissions.block_pointer_lock),
                ("device_info", permissions.block_device_info),
                ("media_keys", permissions.block_media_keys),
                ("other", permissions.block_other),
            ] {
                if let Some(value) = value {
                    next.permissions.set_blocked(id, value);
                }
            }
        }
        if let Some(blocking) = &patch.blocking {
            if let Some(enabled) = blocking.enabled {
                next.blocking.enabled = enabled;
            }
            let overrides = blocking.block_trackers.is_some()
                || blocking.block_ads.is_some()
                || blocking.block_telemetry.is_some()
                || blocking.block_social.is_some();
            if let Some(preset) = &blocking.preset {
                let normalised = preset.trim().to_ascii_lowercase();
                if !next.blocking.apply_preset(&normalised) {
                    return Err(format!(
                        "unknown content blocking preset `{preset}`; expected standard, strict or custom"
                    ));
                }
            }
            // Individual category flags always mean "custom", whether or not a
            // preset was named in the same patch, so the label matches what
            // the four fields say. Exceptions and the enabled switch do not
            // change the preset.
            if overrides {
                next.blocking.preset = "custom".into();
            }
            if let Some(value) = blocking.block_trackers {
                next.blocking.block_trackers = value;
            }
            if let Some(value) = blocking.block_ads {
                next.blocking.block_ads = value;
            }
            if let Some(value) = blocking.block_telemetry {
                next.blocking.block_telemetry = value;
            }
            if let Some(value) = blocking.block_social {
                next.blocking.block_social = value;
            }
            if let Some(list) = &blocking.exceptions {
                if list.len() > crate::blocking::MAX_EXCEPTIONS {
                    return Err(format!(
                        "at most {} content blocking exceptions are allowed",
                        crate::blocking::MAX_EXCEPTIONS
                    ));
                }
                for entry in list {
                    if crate::blocking::normalize_exception(entry).is_none() {
                        return Err(format!(
                            "content blocking exception `{entry}` is not a host name or http(s) address"
                        ));
                    }
                }
                next.blocking.exceptions = crate::blocking::normalize_exceptions(list);
            }
        }
        *self = next;
        Ok(())
    }

    /// Serialise the effective configuration as a complete TOML document.
    ///
    /// The output is always accepted by [`AppConfig::from_toml`] without
    /// warnings and round-trips to an equal config. Built-in palettes are
    /// written by name; customised palettes are written as a base name plus
    /// explicit `#rrggbb` overrides.
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        out.push_str("# Altrum configuration\n");
        out.push_str("# Written by the Altrum settings page. Edits made in the settings page\n");
        out.push_str("# are saved atomically to this file. Unknown keys are ignored; invalid\n");
        out.push_str("# values are reported and replaced by defaults.\n\n");

        let suffix = "+custom";
        let is_builtin = Palette::named(&self.theme.name).is_some_and(|p| p == self.theme);
        let base_name = self
            .theme
            .name
            .strip_suffix(suffix)
            .unwrap_or(&self.theme.name);
        let base_key = if Palette::named(base_name).is_some() {
            base_name.to_string()
        } else {
            "carbon".to_string()
        };
        out.push_str("[theme]\n");
        if is_builtin {
            out.push_str(&format!("name = {}\n", toml_string(&self.theme.name)));
        } else {
            // A customised palette is written as a built-in base name plus
            // explicit colour overrides; reading it back yields
            // `<base>+custom`, so saving twice produces the same file.
            out.push_str(&format!("name = {}\n", toml_string(&base_key)));
            for (key, value) in [
                ("accent", &self.theme.accent),
                ("background", &self.theme.bg),
                ("panel", &self.theme.panel),
                ("border", &self.theme.line),
                ("text", &self.theme.text),
                ("muted", &self.theme.muted),
                ("dim", &self.theme.dim),
                ("accent_soft", &self.theme.accent_soft),
                ("selection_bg", &self.theme.selection_bg),
                ("selection_fg", &self.theme.selection_fg),
            ] {
                out.push_str(&format!("{key} = {}\n", toml_string(value)));
            }
        }

        out.push_str("\n[typography]\n");
        out.push_str(&format!("family = {}\n", toml_string(&self.font_family)));
        out.push_str(&format!("size = {}\n", self.font_size));
        out.push_str(&format!("density = {}\n", toml_string(&self.density)));

        let art = &self.artwork;
        out.push_str("\n[artwork]\n");
        out.push_str(&format!("enabled = {}\n", art.enabled));
        out.push_str(&format!("mode = {}\n", toml_string(&art.mode)));
        out.push_str(&format!("speed = {}\n", toml_float(art.speed)));
        out.push_str(&format!("density = {}\n", toml_float(art.density)));
        out.push_str(&format!("glyphs = {}\n", toml_string(&art.glyphs)));
        out.push_str(&format!("intensity = {}\n", toml_float(art.intensity)));
        out.push_str(&format!("accent = {}\n", art.accent));
        out.push_str(&format!(
            "accent_color = {}\n",
            toml_string(&art.accent_color)
        ));
        out.push_str(&format!("fps = {}\n", art.fps));
        out.push_str(&format!(
            "performance = {}\n",
            toml_string(&art.performance)
        ));
        out.push_str(&format!(
            "render_scale = {}\n",
            toml_float(art.render_scale)
        ));
        out.push_str(&format!(
            "reduced_motion = {}\n",
            toml_string(&art.reduced_motion)
        ));
        out.push_str(&format!("amplitude_pct = {}\n", art.amplitude_pct));
        out.push_str(&format!("horizon_pct = {}\n", art.horizon_pct));
        out.push_str(&format!("shuffle_on_launch = {}\n", art.shuffle_on_launch));
        if !art.params.is_empty() {
            out.push_str("\n[artwork.params]\n");
            for (key, value) in &art.params {
                out.push_str(&format!("{} = {}\n", toml_string(key), toml_float(*value)));
            }
        }

        out.push_str("\n[search]\n");
        out.push_str(&format!(
            "default_engine = {}\n",
            toml_string(&self.search.default_engine)
        ));
        out.push_str("suggestions = \"local\"\n");
        for engine in &self.search.engines {
            out.push_str("\n[[search.engines]]\n");
            out.push_str(&format!("name = {}\n", toml_string(&engine.name)));
            out.push_str(&format!("template = {}\n", toml_string(&engine.template)));
        }

        out.push_str("\n[behavior]\n");
        out.push_str(&format!(
            "restore_session = {}\n",
            self.behavior.restore_session
        ));
        out.push_str(&format!("ctrl_tab_mru = {}\n", self.behavior.ctrl_tab_mru));
        out.push_str(&format!(
            "new_tab_focus = {}\n",
            self.behavior.new_tab_focus
        ));

        out.push_str("\n[history]\n");
        out.push_str(&format!("enabled = {}\n", self.history.enabled));
        out.push_str(&format!(
            "retention_days = {}\n",
            self.history.retention_days
        ));

        out.push_str("\n[downloads]\n");
        out.push_str(&format!("dir = {}\n", toml_string(&self.downloads.dir)));
        out.push_str(&format!("ask = {}\n", self.downloads.ask));

        out.push_str("\n[consent]\n");
        out.push_str("# Optional data sharing. Everything is off by default and Altrum\n");
        out.push_str("# has no collection endpoint: enabling a category records your\n");
        out.push_str("# choice locally and still transmits nothing.\n");
        for id in ConsentConfig::IDS {
            out.push_str(&format!(
                "{id} = {}\n",
                self.consent.get(id).unwrap_or(false)
            ));
        }

        out.push_str("\n[privacy]\n");
        out.push_str(&format!("preset = {}\n", toml_string(&self.privacy.preset)));
        out.push_str(&format!(
            "cookie_policy = {}\n",
            toml_string(&self.privacy.cookie_policy)
        ));
        out.push_str(&format!("itp = {}\n", self.privacy.itp));
        out.push_str(&format!("clear_on_exit = {}\n", self.privacy.clear_on_exit));
        out.push_str(&format!("gpc = {}\n", self.privacy.gpc));
        out.push_str(&format!("dnt = {}\n", self.privacy.dnt));
        out.push_str(&format!("webrtc = {}\n", self.privacy.webrtc));
        out.push_str(&format!("https_first = {}\n", self.privacy.https_first));

        out.push_str("\n[permissions]\n");
        out.push_str(&format!(
            "block_camera = {}\n",
            self.permissions.block_camera
        ));
        out.push_str(&format!(
            "block_microphone = {}\n",
            self.permissions.block_microphone
        ));
        out.push_str(&format!(
            "block_geolocation = {}\n",
            self.permissions.block_geolocation
        ));
        out.push_str(&format!(
            "block_notifications = {}\n",
            self.permissions.block_notifications
        ));
        out.push_str(&format!(
            "block_pointer_lock = {}\n",
            self.permissions.block_pointer_lock
        ));
        out.push_str(&format!(
            "block_device_info = {}\n",
            self.permissions.block_device_info
        ));
        out.push_str(&format!(
            "block_media_keys = {}\n",
            self.permissions.block_media_keys
        ));
        out.push_str(&format!("block_other = {}\n", self.permissions.block_other));

        out.push_str("\n[content_blocking]\n");
        out.push_str(&format!("enabled = {}\n", self.blocking.enabled));
        out.push_str(&format!(
            "preset = {}\n",
            toml_string(&self.blocking.preset)
        ));
        out.push_str(&format!(
            "block_trackers = {}\n",
            self.blocking.block_trackers
        ));
        out.push_str(&format!("block_ads = {}\n", self.blocking.block_ads));
        out.push_str(&format!(
            "block_telemetry = {}\n",
            self.blocking.block_telemetry
        ));
        out.push_str(&format!("block_social = {}\n", self.blocking.block_social));
        let rendered: Vec<String> = self
            .blocking
            .exceptions
            .iter()
            .map(|exception| toml_string(exception))
            .collect();
        out.push_str(&format!("exceptions = [{}]\n", rendered.join(", ")));

        if !self.keybindings.is_empty() {
            out.push_str(
                "\n[keybindings]\n# Action id = chord string or list of chords. [] disables the action.\n",
            );
            for (action, bindings) in &self.keybindings {
                let rendered: Vec<String> = bindings.iter().map(|b| toml_string(b)).collect();
                out.push_str(&format!("{action} = [{}]\n", rendered.join(", ")));
            }
        }
        out
    }

    /// Persist the effective configuration to `path` atomically with
    /// owner-only permissions.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        crate::storage::write_atomic(path, self.to_toml().as_bytes())
    }
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

fn toml_float(value: f64) -> String {
    // TOML floats need a decimal point or exponent; format 1.0 as 1.0.
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else if value.is_finite() {
        format!("{value}")
    } else {
        "0.0".into()
    }
}

// ---------------------------------------------------------------------------
// Raw TOML shapes
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawConfig {
    theme: RawTheme,
    typography: RawTypography,
    artwork: RawArtwork,
    search: RawSearch,
    behavior: RawBehavior,
    history: RawHistory,
    downloads: RawDownloads,
    consent: RawConsent,
    privacy: RawPrivacy,
    permissions: RawPermissions,
    content_blocking: RawBlocking,
    keybindings: toml::Table,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawConsent {
    usage_stats: Option<bool>,
    performance_diagnostics: Option<bool>,
    crash_reports: Option<bool>,
    error_reports: Option<bool>,
    feature_usage: Option<bool>,
    remote_suggestions: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawPrivacy {
    preset: Option<String>,
    cookie_policy: Option<String>,
    itp: Option<bool>,
    clear_on_exit: Option<bool>,
    gpc: Option<bool>,
    dnt: Option<bool>,
    webrtc: Option<bool>,
    dns_prefetch: Option<bool>,
    hyperlink_auditing: Option<bool>,
    https_first: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawPermissions {
    block_camera: Option<bool>,
    block_microphone: Option<bool>,
    block_geolocation: Option<bool>,
    block_notifications: Option<bool>,
    block_pointer_lock: Option<bool>,
    block_device_info: Option<bool>,
    block_media_keys: Option<bool>,
    block_other: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawBlocking {
    enabled: Option<bool>,
    preset: Option<String>,
    block_trackers: Option<bool>,
    block_ads: Option<bool>,
    block_telemetry: Option<bool>,
    block_social: Option<bool>,
    exceptions: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawHistory {
    enabled: Option<bool>,
    retention_days: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawDownloads {
    dir: Option<String>,
    ask: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawTheme {
    name: Option<String>,
    accent: Option<String>,
    background: Option<String>,
    panel: Option<String>,
    border: Option<String>,
    text: Option<String>,
    muted: Option<String>,
    dim: Option<String>,
    accent_soft: Option<String>,
    selection_bg: Option<String>,
    selection_fg: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawTypography {
    family: Option<String>,
    size: Option<u32>,
    density: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawArtwork {
    enabled: Option<bool>,
    mode: Option<String>,
    speed: Option<f64>,
    density: Option<f64>,
    glyphs: Option<String>,
    intensity: Option<f64>,
    accent: Option<bool>,
    accent_color: Option<String>,
    fps: Option<u32>,
    performance: Option<String>,
    render_scale: Option<f64>,
    reduced_motion: Option<String>,
    amplitude_pct: Option<u32>,
    horizon_pct: Option<u32>,
    shuffle_on_launch: Option<bool>,
    params: Option<toml::Table>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawSearch {
    default_engine: Option<String>,
    suggestions: Option<String>,
    engines: Option<Vec<RawEngine>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawEngine {
    name: Option<String>,
    template: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawBehavior {
    restore_session: Option<bool>,
    ctrl_tab_mru: Option<bool>,
    new_tab_focus: Option<bool>,
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

fn valid_template(template: &str) -> bool {
    if !template.contains("{query}") {
        return false;
    }
    let sample = template.replace("{query}", "altrum");
    url::Url::parse(&sample)
        .map(|url| matches!(url.scheme(), "http" | "https"))
        .unwrap_or(false)
}

impl AppConfig {
    /// Parse a TOML document, returning the effective config and human-readable
    /// notes for values that were rejected and replaced by defaults.
    pub fn from_toml(source: &str) -> (Self, Vec<String>) {
        let mut config = Self::default();
        let mut warnings = Vec::new();
        let raw: RawConfig = match toml::from_str(source) {
            Ok(raw) => raw,
            Err(error) => {
                warnings.push(format!(
                    "config.toml is invalid ({error}); built-in defaults are in use"
                ));
                return (config, warnings);
            }
        };

        // Theme: start from a built-in palette, then apply any custom colors.
        let theme_name = raw.theme.name.as_deref().unwrap_or("carbon");
        let mut palette = match Palette::named(theme_name) {
            Some(palette) => palette,
            None => {
                warnings.push(format!(
                    "unknown theme `{theme_name}`; using `carbon` as the base"
                ));
                Palette::carbon()
            }
        };
        let overrides: [(&Option<String>, &mut String, &str); 10] = [
            (&raw.theme.accent, &mut palette.accent, "theme.accent"),
            (&raw.theme.background, &mut palette.bg, "theme.background"),
            (&raw.theme.panel, &mut palette.panel, "theme.panel"),
            (&raw.theme.border, &mut palette.line, "theme.border"),
            (&raw.theme.text, &mut palette.text, "theme.text"),
            (&raw.theme.muted, &mut palette.muted, "theme.muted"),
            (&raw.theme.dim, &mut palette.dim, "theme.dim"),
            (
                &raw.theme.accent_soft,
                &mut palette.accent_soft,
                "theme.accent_soft",
            ),
            (
                &raw.theme.selection_bg,
                &mut palette.selection_bg,
                "theme.selection_bg",
            ),
            (
                &raw.theme.selection_fg,
                &mut palette.selection_fg,
                "theme.selection_fg",
            ),
        ];
        let mut customised = false;
        for (value, slot, key) in overrides {
            if let Some(value) = value {
                if is_hex_color(value) {
                    *slot = value.to_ascii_lowercase();
                    customised = true;
                } else {
                    warnings.push(format!(
                        "{key} must look like #rrggbb (got `{value}`); keeping {}",
                        *slot
                    ));
                }
            }
        }
        if customised && raw.theme.name.is_none() {
            palette.name = "carbon+custom".into();
        } else if customised {
            palette.name = format!("{theme_name}+custom");
        }
        config.theme = palette;

        if let Some(family) = raw.typography.family {
            let cleaned: String = family
                .chars()
                .filter(|c| !matches!(c, ';' | '{' | '}' | '<' | '>' | '\n' | '\r'))
                .collect();
            if cleaned.trim().is_empty() {
                warnings.push("typography.family is empty; keeping the default font".into());
            } else {
                config.font_family = cleaned.trim().to_string();
            }
        }
        if let Some(size) = raw.typography.size {
            let size = size.min(u16::MAX as u32) as u16;
            if FONT_SIZE_RANGE.contains(&size) {
                config.font_size = size;
            } else {
                warnings.push(format!(
                    "typography.size must be between {} and {}; using {}",
                    FONT_SIZE_RANGE.start(),
                    FONT_SIZE_RANGE.end(),
                    config.font_size
                ));
            }
        }
        if let Some(density) = raw.typography.density {
            match density.to_ascii_lowercase().as_str() {
                "compact" | "comfortable" | "roomy" => {
                    config.density = density.to_ascii_lowercase()
                }
                other => warnings.push(format!(
                    "unknown density `{other}`; expected compact, comfortable or roomy"
                )),
            }
        }

        let art = &mut config.artwork;
        if let Some(enabled) = raw.artwork.enabled {
            art.enabled = enabled;
        }
        if let Some(mode) = raw.artwork.mode {
            let normalised = mode.to_ascii_lowercase();
            if crate::artwork::valid_mode(&normalised) {
                art.mode = normalised;
            } else {
                warnings.push(format!(
                    "unknown artwork.mode `{mode}`; keeping `{}`",
                    art.mode
                ));
            }
        }
        if let Some(speed) = raw.artwork.speed {
            if (0.0..=4.0).contains(&speed) {
                art.speed = speed;
            } else {
                warnings.push("artwork.speed must be between 0.0 and 4.0; keeping default".into());
            }
        }
        if let Some(density) = raw.artwork.density {
            if (0.3..=2.5).contains(&density) {
                art.density = density;
            } else {
                warnings
                    .push("artwork.density must be between 0.3 and 2.5; keeping default".into());
            }
        }
        if let Some(glyphs) = raw.artwork.glyphs {
            if glyphs.chars().count() >= 2 && glyphs.chars().count() <= 32 {
                art.glyphs = glyphs;
            } else {
                warnings.push("artwork.glyphs needs 2–32 characters; keeping default".into());
            }
        }
        if let Some(intensity) = raw.artwork.intensity {
            if ARTWORK_INTENSITY.contains(&intensity) {
                art.intensity = intensity;
            } else {
                warnings
                    .push("artwork.intensity must be between 0.4 and 1.6; keeping default".into());
            }
        }
        if let Some(accent) = raw.artwork.accent {
            art.accent = accent;
        }
        if let Some(colour) = raw.artwork.accent_color {
            match normalise_accent_color(&colour) {
                Ok(clean) => art.accent_color = clean,
                Err(message) => {
                    warnings.push(format!("artwork.accent_color: {message}; keeping default"))
                }
            }
        }
        if let Some(fps) = raw.artwork.fps {
            if (1..=30).contains(&fps) {
                art.fps = fps;
            } else {
                warnings.push("artwork.fps must be between 1 and 30; keeping default".into());
            }
        }
        if let Some(preset) = raw.artwork.performance {
            let normalised = preset.trim().to_ascii_lowercase();
            if ARTWORK_PERFORMANCE_PRESETS.contains(&normalised.as_str()) {
                art.performance = normalised;
            } else {
                warnings.push(
                    "artwork.performance must be quality, balanced, low_power or custom; keeping default"
                        .into(),
                );
            }
        }
        if let Some(scale) = raw.artwork.render_scale {
            if scale.is_finite() && ARTWORK_RENDER_SCALE.contains(&scale) {
                art.render_scale = (scale * 100.0).round() / 100.0;
            } else {
                warnings.push(
                    "artwork.render_scale must be between 0.5 and 1.0; keeping default".into(),
                );
            }
        }
        if let Some(policy) = raw.artwork.reduced_motion {
            let normalised = policy.trim().to_ascii_lowercase();
            if REDUCED_MOTION_POLICIES.contains(&normalised.as_str()) {
                art.reduced_motion = normalised;
            } else {
                warnings.push(
                    "artwork.reduced_motion must be pause, slow or ignore; keeping default".into(),
                );
            }
        }
        if let Some(value) = raw.artwork.amplitude_pct {
            if (10..=60).contains(&value) {
                art.amplitude_pct = value;
            } else {
                warnings.push(
                    "artwork.amplitude_pct must be between 10 and 60; keeping default".into(),
                );
            }
        }
        if let Some(value) = raw.artwork.horizon_pct {
            if (20..=80).contains(&value) {
                art.horizon_pct = value;
            } else {
                warnings
                    .push("artwork.horizon_pct must be between 20 and 80; keeping default".into());
            }
        }
        if let Some(shuffle) = raw.artwork.shuffle_on_launch {
            art.shuffle_on_launch = shuffle;
        }
        if let Some(params) = raw.artwork.params {
            for (key, value) in params {
                let numeric = value
                    .as_float()
                    .or_else(|| value.as_integer().map(|v| v as f64));
                match numeric {
                    Some(number) => match crate::artwork::validate_param(&key, number) {
                        Ok(()) => {
                            art.params.insert(key, number);
                        }
                        Err(message) => {
                            warnings.push(format!("artwork.params: {message}; ignored"))
                        }
                    },
                    None => {
                        warnings.push(format!("artwork.params.{key} must be a number; ignored"))
                    }
                }
            }
        }

        if let Some(engines) = raw.search.engines {
            let mut cleaned = Vec::new();
            for (index, engine) in engines.into_iter().enumerate() {
                let name = engine.name.unwrap_or_default().trim().to_string();
                let template = engine.template.unwrap_or_default().trim().to_string();
                if name.is_empty() || name.chars().count() > 32 {
                    warnings.push(format!(
                        "search.engines[{index}] needs a name of 1–32 characters; skipped"
                    ));
                    continue;
                }
                if !valid_template(&template) {
                    warnings.push(format!(
                        "search.engines[{index}] (`{name}`) needs an http(s) template containing {{query}}; skipped"
                    ));
                    continue;
                }
                if cleaned.len() == MAX_ENGINES {
                    warnings.push(format!(
                        "only the first {MAX_ENGINES} search engines are used; later entries skipped"
                    ));
                    break;
                }
                if cleaned
                    .iter()
                    .any(|e: &Engine| e.name.eq_ignore_ascii_case(&name))
                {
                    warnings.push(format!("duplicate search engine `{name}` skipped"));
                    continue;
                }
                cleaned.push(Engine { name, template });
            }
            if cleaned.is_empty() {
                warnings
                    .push("no valid search engines configured; keeping built-in engines".into());
            } else {
                config.search.engines = cleaned;
            }
        }
        if let Some(default_engine) = raw.search.default_engine {
            if let Some(found) = config
                .search
                .engines
                .iter()
                .find(|engine| engine.name.eq_ignore_ascii_case(default_engine.trim()))
            {
                config.search.default_engine = found.name.clone();
            } else {
                warnings.push(format!(
                    "default search engine `{default_engine}` is not configured; using `{}`",
                    config.search.default_engine
                ));
            }
        }

        if let Some(suggestions) = raw.search.suggestions {
            if !suggestions.trim().eq_ignore_ascii_case("local") {
                warnings.push(format!(
                    "search suggestions are always generated locally; ignoring `suggestions = \"{suggestions}\"`"
                ));
            }
        }

        if let Some(value) = raw.behavior.restore_session {
            config.behavior.restore_session = value;
        }
        if let Some(value) = raw.behavior.ctrl_tab_mru {
            config.behavior.ctrl_tab_mru = value;
        }
        if let Some(value) = raw.behavior.new_tab_focus {
            config.behavior.new_tab_focus = value;
        }

        if let Some(value) = raw.history.enabled {
            config.history.enabled = value;
        }
        if let Some(days) = raw.history.retention_days {
            if (0..=MAX_RETENTION_DAYS as i64).contains(&days) {
                config.history.retention_days = days as u32;
            } else {
                warnings.push(format!(
                    "history.retention_days must be between 0 (keep forever) and {MAX_RETENTION_DAYS}; using {}",
                    config.history.retention_days
                ));
            }
        }

        if let Some(dir) = raw.downloads.dir {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                config.downloads.dir.clear();
            } else if downloads::expand_dir(trimmed).is_some() {
                config.downloads.dir = trimmed.to_string();
            } else {
                warnings.push(format!(
                    "downloads.dir must be an absolute path or start with `~/` (got `{trimmed}`); using the default Downloads folder"
                ));
            }
        }
        if let Some(ask) = raw.downloads.ask {
            config.downloads.ask = ask;
        }

        for (id, value) in [
            ("usage_stats", raw.consent.usage_stats),
            (
                "performance_diagnostics",
                raw.consent.performance_diagnostics,
            ),
            ("crash_reports", raw.consent.crash_reports),
            ("error_reports", raw.consent.error_reports),
            ("feature_usage", raw.consent.feature_usage),
            ("remote_suggestions", raw.consent.remote_suggestions),
        ] {
            if let Some(value) = value {
                config.consent.set(id, value);
            }
        }

        // A file written before presets existed has values but no preset
        // name. Those values are kept exactly as written and the label is
        // "custom": an old profile is never silently relabelled as a preset
        // it was not configured with. (When the file has no [privacy] values
        // at all, the secure defaults and their "standard" label stand.)
        if let Some(preset) = raw.privacy.preset {
            let normalised = preset.trim().to_ascii_lowercase();
            if PRIVACY_PRESETS.contains(&normalised.as_str()) {
                config.privacy.preset = normalised;
            } else {
                warnings.push(format!(
                    "unknown privacy.preset `{preset}`; expected standard, strict, maximum or custom; keeping `{}`",
                    config.privacy.preset
                ));
            }
        } else {
            let has_explicit_value = raw.privacy.cookie_policy.is_some()
                || raw.privacy.itp.is_some()
                || raw.privacy.clear_on_exit.is_some()
                || raw.privacy.gpc.is_some()
                || raw.privacy.dnt.is_some()
                || raw.privacy.webrtc.is_some()
                || raw.privacy.https_first.is_some();
            if has_explicit_value {
                config.privacy.preset = "custom".into();
            }
        }
        if let Some(policy) = raw.privacy.cookie_policy {
            let normalised = policy.to_ascii_lowercase();
            if matches!(
                normalised.as_str(),
                "allow" | "block_third_party" | "block_all"
            ) {
                config.privacy.cookie_policy = normalised;
            } else {
                warnings.push(format!(
                    "unknown privacy.cookie_policy `{policy}`; expected allow, block_third_party or block_all; keeping `{}`",
                    config.privacy.cookie_policy
                ));
            }
        }
        if let Some(value) = raw.privacy.itp {
            config.privacy.itp = value;
        }
        if let Some(value) = raw.privacy.clear_on_exit {
            config.privacy.clear_on_exit = value;
        }
        if let Some(value) = raw.privacy.gpc {
            config.privacy.gpc = value;
        }
        if let Some(value) = raw.privacy.dnt {
            config.privacy.dnt = value;
        }
        if let Some(value) = raw.privacy.webrtc {
            config.privacy.webrtc = value;
        }
        if let Some(value) = raw.privacy.https_first {
            config.privacy.https_first = value;
        }
        // Old configuration files may still spell out these two keys. They are
        // accepted (so an existing profile keeps loading) but have no effect:
        // the WebKitGTK settings behind them are deprecated no-ops (DNS
        // prefetching since 2.48, hyperlink auditing since 2.50), so Altrum no
        // longer offers switches that could not keep their promise.
        if raw.privacy.dns_prefetch.is_some() {
            warnings.push(
                "privacy.dns_prefetch is ignored: WebKitGTK 2.48 and newer deprecates the setting and does nothing; the old key is accepted for compatibility and the file is not rewritten"
                    .into(),
            );
        }
        if raw.privacy.hyperlink_auditing.is_some() {
            warnings.push(
                "privacy.hyperlink_auditing is ignored: WebKitGTK 2.50 and newer always enables hyperlink auditing and the old setting is deprecated and does nothing; the old key is accepted for compatibility and the file is not rewritten"
                    .into(),
            );
        }
        // A named preset stays only while every effective value matches its
        // documented table. Contradicting values are preserved exactly as
        // written; only the label becomes "custom".
        if let Some(previous) = config.privacy.reconcile_preset_label() {
            warnings.push(format!(
                "privacy.preset `{previous}` does not match the configured privacy values; labelled `custom` (values and file left unchanged)"
            ));
        }

        for (id, value) in [
            ("camera", raw.permissions.block_camera),
            ("microphone", raw.permissions.block_microphone),
            ("geolocation", raw.permissions.block_geolocation),
            ("notifications", raw.permissions.block_notifications),
            ("pointer_lock", raw.permissions.block_pointer_lock),
            ("device_info", raw.permissions.block_device_info),
            ("media_keys", raw.permissions.block_media_keys),
            ("other", raw.permissions.block_other),
        ] {
            if let Some(value) = value {
                config.permissions.set_blocked(id, value);
            }
        }

        if let Some(value) = raw.content_blocking.enabled {
            config.blocking.enabled = value;
        }
        if let Some(preset) = raw.content_blocking.preset {
            let normalised = preset.to_ascii_lowercase();
            if crate::blocking::valid_preset(&normalised) {
                config.blocking.preset = normalised;
            } else {
                warnings.push(format!(
                    "unknown content_blocking.preset `{preset}`; expected standard, strict or custom; keeping `{}`",
                    config.blocking.preset
                ));
            }
        }
        if let Some(value) = raw.content_blocking.block_trackers {
            config.blocking.block_trackers = value;
        }
        if let Some(value) = raw.content_blocking.block_ads {
            config.blocking.block_ads = value;
        }
        if let Some(value) = raw.content_blocking.block_telemetry {
            config.blocking.block_telemetry = value;
        }
        if let Some(value) = raw.content_blocking.block_social {
            config.blocking.block_social = value;
        }
        // A named blocking preset decides the categories (see active_flags).
        // Files written by older versions could carry a preset name next to
        // stale category flags; keep the effective preset behaviour and say
        // that the individual flags are ignored, without rewriting the file.
        if config.blocking.preset != "custom" {
            if let Some(flags) = crate::blocking::preset_flags(&config.blocking.preset) {
                // Only warn when the file itself listed category flags that
                // contradict the preset. A partial config that merely names
                // the preset is filled in silently from the preset table.
                let individual_listed = raw.content_blocking.block_trackers.is_some()
                    || raw.content_blocking.block_ads.is_some()
                    || raw.content_blocking.block_telemetry.is_some()
                    || raw.content_blocking.block_social.is_some();
                let stored = [
                    config.blocking.block_trackers,
                    config.blocking.block_ads,
                    config.blocking.block_telemetry,
                    config.blocking.block_social,
                ];
                if individual_listed && stored != flags {
                    warnings.push(format!(
                        "content_blocking.preset `{}` decides the blocked categories; individual category flags that differ are ignored (saved file left unchanged)",
                        config.blocking.preset
                    ));
                }
                config.blocking.block_trackers = flags[0];
                config.blocking.block_ads = flags[1];
                config.blocking.block_telemetry = flags[2];
                config.blocking.block_social = flags[3];
            }
        }
        if let Some(list) = raw.content_blocking.exceptions {
            let mut cleaned = Vec::new();
            for entry in list {
                match crate::blocking::normalize_exception(&entry) {
                    Some(host) => {
                        if crate::blocking::MAX_EXCEPTIONS <= cleaned.len() {
                            warnings.push(format!(
                                "only the first {} content_blocking.exceptions are used",
                                crate::blocking::MAX_EXCEPTIONS
                            ));
                            break;
                        }
                        if !cleaned.contains(&host) {
                            cleaned.push(host);
                        }
                    }
                    None => warnings.push(format!(
                        "content_blocking.exceptions entry `{entry}` is not a host name; skipped"
                    )),
                }
            }
            config.blocking.exceptions = cleaned;
        }

        // `[keybindings]` maps an action id to a chord string or an array of
        // chord strings. Binding syntax and conflicts are validated by the
        // shortcut registry, which reports them together with config warnings.
        for (action, value) in raw.keybindings {
            if crate::app::keys::Action::from_id(&action).is_none() {
                warnings.push(format!("keybindings: unknown action `{action}`; ignored"));
                continue;
            }
            let list = match value {
                toml::Value::String(single) => vec![single],
                toml::Value::Array(items) => {
                    let mut list = Vec::new();
                    let mut ok = true;
                    for item in items {
                        match item {
                            toml::Value::String(text) => list.push(text),
                            _ => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if !ok {
                        warnings.push(format!(
                            "keybindings.{action}: bindings must be strings; ignored"
                        ));
                        continue;
                    }
                    list
                }
                _ => {
                    warnings.push(format!(
                        "keybindings.{action}: expected a string or a list of strings; ignored"
                    ));
                    continue;
                }
            };
            config.keybindings.insert(action, list);
        }

        (config, warnings)
    }

    /// The config file as written on first launch. Comments are preserved
    /// because this string is written verbatim and never re-serialized.
    pub fn default_toml() -> &'static str {
        include_str!("default.toml")
    }

    /// Load config from `path`, creating the annotated default when absent.
    pub fn load_or_create(path: &Path) -> (Self, Vec<String>) {
        match fs::read_to_string(path) {
            Ok(source) => Self::from_toml(&source),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // Created atomically with owner-only permissions; the
                // directory is created at mode 0700.
                match crate::storage::write_private_file(path, Self::default_toml()) {
                    Ok(()) => (Self::default(), Vec::new()),
                    Err(write_error) => (
                        Self::default(),
                        vec![format!(
                            "could not create {} ({write_error}); built-in defaults are in use",
                            path.display()
                        )],
                    ),
                }
            }
            Err(error) => (
                Self::default(),
                vec![format!(
                    "could not read {} ({error}); built-in defaults are in use",
                    path.display()
                )],
            ),
        }
    }

    pub fn engine(&self, name: &str) -> Option<&Engine> {
        self.search
            .engines
            .iter()
            .find(|engine| engine.name.eq_ignore_ascii_case(name))
    }
}

/// Default config location, following XDG on Linux and `dirs`-style defaults on
/// other platforms through `storage::data_root`.
/// `$XDG_CONFIG_HOME/altrum/config.toml` — app-scoped like the session file,
/// so Altrum never drops a stray `config.toml` at the top of the user's
/// config directory.
pub fn config_path() -> PathBuf {
    crate::storage::app_config_dir().join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_lives_in_the_app_scoped_directory() {
        let path = config_path();
        assert!(["altrum", "bowser"]
            .iter()
            .any(|name| path.ends_with(std::path::Path::new(name).join("config.toml"))));
    }

    #[test]
    fn default_toml_round_trips_without_warnings() {
        let (config, warnings) = AppConfig::from_toml(AppConfig::default_toml());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(config, AppConfig::default());
    }

    #[test]
    fn invalid_toml_falls_back_to_defaults() {
        let (config, warnings) = AppConfig::from_toml("this is = [not toml");
        assert_eq!(config, AppConfig::default());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn rejects_bad_values_and_keeps_defaults() {
        let (config, warnings) = AppConfig::from_toml(
            r##"
            [theme]
            name = "neon"
            accent = "red"
            [typography]
            size = 200
            density = "cosy"
            [artwork]
            speed = 99.0
            glyphs = "@"
            [search]
            default_engine = "Missing"
            [[search.engines]]
            name = "Bad"
            template = "file:///{query}"
            "##,
        );
        assert_eq!(config.theme.name, "carbon");
        assert_eq!(config.theme.accent, Palette::carbon().accent);
        assert_eq!(config.font_size, 13);
        assert_eq!(config.density, "comfortable");
        assert_eq!(config.artwork.speed, 1.0);
        assert_eq!(config.artwork.glyphs, " .:-=+*#%@");
        assert_eq!(config.search.engines.len(), 4);
        assert_eq!(config.search.default_engine, "DuckDuckGo");
        assert!(warnings.len() >= 7, "warnings: {warnings:?}");
    }

    #[test]
    fn non_local_search_suggestions_are_rejected_with_a_warning() {
        let (config, warnings) = AppConfig::from_toml(
            r#"
            [search]
            suggestions = "remote"
            "#,
        );
        assert_eq!(config.search.suggestions, "local");
        assert!(
            warnings.iter().any(|w| w.contains("suggestions")),
            "warnings: {warnings:?}"
        );

        let (_, quiet) = AppConfig::from_toml("[search]\nsuggestions = \"local\"\n");
        assert!(quiet.is_empty(), "warnings: {quiet:?}");
    }

    #[test]
    fn merges_valid_overrides() {
        let (config, warnings) = AppConfig::from_toml(
            r##"
            [theme]
            name = "phosphor"
            accent = "#FF00AA"
            [typography]
            family = "Noto Sans Mono"
            size = 15
            density = "compact"
            [artwork]
            mode = "radar"
            speed = 0.0
            density = 1.4
            glyphs = " .+*"
            accent = false
            fps = 2
            [search]
            default_engine = "Local"
            [[search.engines]]
            name = "Local"
            template = "https://search.example/?q={query}"
            [behavior]
            restore_session = false
            ctrl_tab_mru = false
            new_tab_focus = false
            "##,
        );
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(config.theme.accent, "#ff00aa");
        assert!(config.theme.name.starts_with("phosphor"));
        assert_eq!(config.font_size, 15);
        assert_eq!(config.density, "compact");
        assert_eq!(config.artwork.mode, "radar");
        assert_eq!(config.artwork.fps, 2);
        assert!(!config.artwork.accent);
        assert_eq!(config.search.engines.len(), 1);
        assert_eq!(config.search.default_engine, "Local");
        assert!(!config.behavior.restore_session);
    }

    #[test]
    fn history_and_downloads_sections_are_validated() {
        let (config, warnings) = AppConfig::from_toml(
            r#"
            [history]
            enabled = false
            retention_days = 0
            [downloads]
            dir = "~/Incoming"
            ask = false
            "#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!config.history.enabled);
        assert_eq!(config.history.retention_days, 0);
        assert_eq!(config.downloads.dir, "~/Incoming");
        assert!(!config.downloads.ask);
        assert!(config.downloads.effective_dir().is_absolute());

        let (config, warnings) = AppConfig::from_toml(
            r#"
            [history]
            retention_days = 99999
            [downloads]
            dir = "relative/path"
            "#,
        );
        assert_eq!(config.history.retention_days, 90);
        assert_eq!(config.downloads.dir, "");
        assert!(config.downloads.effective_dir().is_absolute());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn keybindings_accept_strings_arrays_and_report_unknown_actions() {
        let (config, warnings) = AppConfig::from_toml(
            r#"
            [keybindings]
            find = "Ctrl+Shift+F"
            zoom_in = ["Ctrl+Shift+=", "Ctrl+Alt++"]
            downloads = []
            not_an_action = "Ctrl+Q"
            history = 42
            "#,
        );
        assert_eq!(config.keybindings["find"], vec!["Ctrl+Shift+F"]);
        assert_eq!(
            config.keybindings["zoom_in"],
            vec!["Ctrl+Shift+=", "Ctrl+Alt++"]
        );
        assert!(config.keybindings["downloads"].is_empty());
        assert!(!config.keybindings.contains_key("not_an_action"));
        assert!(!config.keybindings.contains_key("history"));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("not_an_action")));
    }

    #[test]
    fn settings_patch_is_all_or_nothing() {
        let mut config = AppConfig::default();
        let patch = SettingsPatch {
            theme: Some("amber".into()),
            font_size: Some(16),
            artwork: Some(ArtworkPatch {
                fps: Some(20),
                ..Default::default()
            }),
            history_retention_days: Some(30),
            ..Default::default()
        };
        config.apply_patch(&patch).unwrap();
        assert_eq!(config.theme.name, "amber");
        assert_eq!(config.font_size, 16);
        assert_eq!(config.artwork.fps, 20);
        assert_eq!(config.history.retention_days, 30);

        let before = config.clone();
        for bad in [
            SettingsPatch {
                theme: Some("neon".into()),
                ..Default::default()
            },
            SettingsPatch {
                font_size: Some(99),
                ..Default::default()
            },
            SettingsPatch {
                density: Some("cosy".into()),
                ..Default::default()
            },
            SettingsPatch {
                default_engine: Some("Nope".into()),
                ..Default::default()
            },
            SettingsPatch {
                history_retention_days: Some(99_999),
                ..Default::default()
            },
            SettingsPatch {
                downloads_dir: Some("relative".into()),
                ..Default::default()
            },
            SettingsPatch {
                artwork: Some(ArtworkPatch {
                    glyphs: Some("@".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            SettingsPatch {
                theme: Some("phosphor".into()),
                font_size: Some(200),
                ..Default::default()
            },
        ] {
            assert!(config.apply_patch(&bad).is_err(), "{bad:?}");
            assert_eq!(config, before, "a rejected patch must change nothing");
        }
        assert!(!patch.is_empty());
        assert!(SettingsPatch::default().is_empty());
        assert!(SettingsPatch {
            artwork: Some(ArtworkPatch::default()),
            ..Default::default()
        }
        .is_empty());
    }

    #[test]
    fn to_toml_round_trips_defaults_builtin_and_custom_configs() {
        // Defaults and every built-in palette.
        for name in Palette::THEMES {
            let config = AppConfig {
                theme: Palette::named(name).unwrap(),
                ..AppConfig::default()
            };
            let text = config.to_toml();
            let (parsed, warnings) = AppConfig::from_toml(&text);
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
            assert_eq!(parsed, config, "{name}");
            assert_eq!(parsed.to_toml(), text, "stable for {name}");
        }
        // Fully customised config, including a customised palette.
        let mut config = AppConfig::default();
        config
            .apply_patch(&SettingsPatch {
                theme: Some("phosphor".into()),
                font_family: Some("Noto Sans Mono".into()),
                font_size: Some(17),
                density: Some("compact".into()),
                artwork: Some(ArtworkPatch {
                    enabled: Some(true),
                    mode: Some("radar".into()),
                    speed: Some(0.5),
                    density: Some(1.4),
                    glyphs: Some(" .+*#".into()),
                    intensity: Some(1.3),
                    accent: Some(false),
                    accent_color: Some("#33CC99".into()),
                    fps: Some(24),
                    performance: Some("custom".into()),
                    render_scale: Some(0.8),
                    reduced_motion: Some("slow".into()),
                    amplitude_pct: Some(40),
                    horizon_pct: Some(50),
                    shuffle_on_launch: Some(true),
                    params: Some(BTreeMap::from([("matrix.fall".to_string(), 1.5)])),
                }),
                default_engine: Some("MDN".into()),
                restore_session: Some(false),
                ctrl_tab_mru: Some(false),
                new_tab_focus: Some(false),
                history_enabled: Some(false),
                history_retention_days: Some(0),
                downloads_dir: Some("~/Incoming".into()),
                downloads_ask: Some(false),
                artwork_preset: None,
                consent: Some(ConsentPatch {
                    usage_stats: Some(true),
                    crash_reports: Some(true),
                    ..Default::default()
                }),
                privacy: Some(PrivacyPatch {
                    preset: None,
                    cookie_policy: Some("block_third_party".into()),
                    itp: Some(false),
                    clear_on_exit: Some(true),
                    gpc: Some(true),
                    dnt: Some(true),
                    webrtc: Some(false),
                    https_first: Some(true),
                }),
                permissions: Some(PermissionsPatch {
                    block_camera: Some(true),
                    block_geolocation: Some(true),
                    ..Default::default()
                }),
                blocking: Some(BlockingPatch {
                    enabled: Some(true),
                    preset: Some("custom".into()),
                    block_trackers: Some(true),
                    block_ads: Some(false),
                    block_telemetry: Some(true),
                    block_social: Some(true),
                    exceptions: Some(vec![
                        "https://Example.com/path".into(),
                        "sub.example.org".into(),
                        "example.com".into(),
                    ]),
                }),
            })
            .unwrap();
        assert_eq!(
            config.blocking.exceptions,
            vec!["example.com", "sub.example.org"]
        );
        assert_eq!(config.artwork.params.get("matrix.fall"), Some(&1.5));
        config.theme.accent = "#ff00aa".into();
        config.theme.name = "phosphor+custom".into();
        config
            .keybindings
            .insert("find".into(), vec!["Ctrl+Shift+F".into()]);
        config.keybindings.insert("downloads".into(), vec![]);
        let text = config.to_toml();
        let (parsed, warnings) = AppConfig::from_toml(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed, config);
        assert_eq!(parsed.to_toml(), text);
        assert!(text.contains("[keybindings]"));
        assert!(text.contains("downloads = []"));
    }

    #[test]
    fn save_to_writes_the_effective_config_with_private_permissions() {
        let dir = std::env::temp_dir().join(format!(
            "altrum-config-save-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("config.toml");
        let mut config = AppConfig::default();
        config
            .apply_patch(&SettingsPatch {
                theme: Some("ansi".into()),
                ..Default::default()
            })
            .unwrap();
        config.save_to(&path).unwrap();
        let (loaded, warnings) = AppConfig::from_toml(&fs::read_to_string(&path).unwrap());
        assert!(warnings.is_empty());
        assert_eq!(loaded, config);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "config must be owner-only");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_engine_names_are_skipped_case_insensitively() {
        let (config, warnings) = AppConfig::from_toml(
            r#"
            [[search.engines]]
            name = "Example"
            template = "https://example.com/?q={query}"
            [[search.engines]]
            name = "example"
            template = "https://example.org/?q={query}"
            "#,
        );
        assert_eq!(config.search.engines.len(), 1);
        assert!(warnings.iter().any(|w| w.contains("duplicate")));
    }

    #[test]
    fn artwork_31_controls_default_validate_and_round_trip() {
        let defaults = AppConfig::default().artwork;
        assert_eq!(defaults.intensity, 1.0);
        assert_eq!(defaults.accent_color, "");
        assert_eq!(defaults.reduced_motion, "pause");

        // Patch validation: every new control is checked before anything is saved.
        let mut config = AppConfig::default();
        let before = config.clone();
        for (patch, needle) in [
            (
                ArtworkPatch {
                    intensity: Some(2.5),
                    ..Default::default()
                },
                "intensity",
            ),
            (
                ArtworkPatch {
                    intensity: Some(f64::NAN),
                    ..Default::default()
                },
                "intensity",
            ),
            (
                ArtworkPatch {
                    accent_color: Some("red".into()),
                    ..Default::default()
                },
                "accent colour",
            ),
            (
                ArtworkPatch {
                    accent_color: Some("#12345".into()),
                    ..Default::default()
                },
                "accent colour",
            ),
            (
                ArtworkPatch {
                    accent_color: Some("#gggggg".into()),
                    ..Default::default()
                },
                "accent colour",
            ),
            (
                ArtworkPatch {
                    accent_color: Some("#1234567".into()),
                    ..Default::default()
                },
                "accent colour",
            ),
            (
                ArtworkPatch {
                    reduced_motion: Some("fast".into()),
                    ..Default::default()
                },
                "reduced motion",
            ),
        ] {
            let error = config
                .apply_patch(&SettingsPatch {
                    artwork: Some(patch),
                    ..Default::default()
                })
                .unwrap_err();
            assert!(error.contains(needle), "{error}");
            assert_eq!(config, before, "a rejected patch must change nothing");
        }

        // Valid values are trimmed / lower-cased and survive a TOML round-trip.
        config
            .apply_patch(&SettingsPatch {
                artwork: Some(ArtworkPatch {
                    intensity: Some(0.4),
                    accent_color: Some("  #AbCdEf ".into()),
                    reduced_motion: Some(" SLOW ".into()),
                    fps: Some(30),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.artwork.intensity, 0.4);
        assert_eq!(config.artwork.accent_color, "#abcdef");
        assert_eq!(config.artwork.reduced_motion, "slow");
        assert_eq!(config.artwork.fps, 30);

        let text = config.to_toml();
        assert!(text.contains("intensity = 0.4\n"), "{text}");
        assert!(text.contains("accent_color = \"#abcdef\"\n"));
        assert!(text.contains("reduced_motion = \"slow\"\n"));
        let (parsed, warnings) = AppConfig::from_toml(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed.artwork, config.artwork);
        assert_eq!(parsed.to_toml(), text);

        // Upper bound and an empty colour (theme accent) are accepted too.
        config
            .apply_patch(&SettingsPatch {
                artwork: Some(ArtworkPatch {
                    intensity: Some(1.6),
                    accent_color: Some(String::new()),
                    reduced_motion: Some("ignore".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.artwork.intensity, 1.6);
        assert_eq!(config.artwork.accent_color, "");
        assert_eq!(config.artwork.reduced_motion, "ignore");

        // A patch with only a new control is not considered empty.
        assert!(!SettingsPatch {
            artwork: Some(ArtworkPatch {
                intensity: Some(1.2),
                ..Default::default()
            }),
            ..Default::default()
        }
        .is_empty());
    }

    #[test]
    fn artwork_31_controls_from_toml_are_validated_with_warnings() {
        let (config, warnings) = AppConfig::from_toml(
            r##"
            [artwork]
            intensity = 9.0
            accent_color = "blue"
            reduced_motion = "never"
            "##,
        );
        assert_eq!(config.artwork.intensity, 1.0);
        assert_eq!(config.artwork.accent_color, "");
        assert_eq!(config.artwork.reduced_motion, "pause");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("artwork.intensity")));
        assert!(warnings.iter().any(|w| w.contains("accent_color")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("artwork.reduced_motion")));

        let (config, warnings) = AppConfig::from_toml(
            r##"
            [artwork]
            intensity = 1.35
            accent_color = "#00FF7F"
            reduced_motion = "Slow"
            "##,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.artwork.intensity, 1.35);
        assert_eq!(config.artwork.accent_color, "#00ff7f");
        assert_eq!(config.artwork.reduced_motion, "slow");

        // An old config from before Phase 3.1 still loads on its defaults.
        let (old, warnings) = AppConfig::from_toml(
            r##"
            [artwork]
            mode = "torus"
            speed = 1.5
            params = { "torus.twist" = 1.4 }
            "##,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(old.artwork.mode, "torus");
        assert_eq!(old.artwork.intensity, 1.0);
        assert_eq!(old.artwork.accent_color, "");
        assert_eq!(old.artwork.reduced_motion, "pause");
        assert_eq!(old.artwork.params.get("torus.twist"), Some(&1.4));
    }

    #[test]
    fn privacy_defaults_are_secure_and_match_the_shipped_default_toml() {
        let defaults = PrivacyConfig::default();
        assert_eq!(defaults.preset, "standard");
        assert_eq!(defaults.cookie_policy, "block_third_party");
        assert!(defaults.itp);
        assert!(!defaults.clear_on_exit);
        assert!(defaults.gpc);
        assert!(!defaults.dnt, "DNT stays a separate, independent choice");
        assert!(defaults.webrtc);
        assert!(defaults.https_first);
        assert_eq!(defaults.matching_named_preset(), Some("standard"));

        let (from_default, warnings) = AppConfig::from_toml(AppConfig::default_toml());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(from_default.privacy, defaults);
        // The two deprecated engine switches are no longer written by Altrum.
        let written = from_default.to_toml();
        assert!(!written.contains("dns_prefetch"), "{written}");
        assert!(!written.contains("hyperlink_auditing"), "{written}");
        // Saving the defaults and reading them back changes nothing.
        let round = AppConfig::from_toml(&written);
        assert!(round.1.is_empty(), "{:?}", round.1);
        assert_eq!(round.0.privacy, defaults);
    }

    #[test]
    fn privacy_presets_apply_documented_values_and_individual_overrides_make_custom() {
        let mut config = AppConfig::default();

        // Each named preset through the same validated patch path the
        // settings page uses, starting from dirty values to prove every
        // field is set rather than only tightened.
        for (preset, cookie, clear, gpc, dnt, webrtc, https) in [
            (
                "standard",
                "block_third_party",
                false,
                true,
                false,
                true,
                true,
            ),
            ("strict", "block_third_party", true, true, true, false, true),
            ("maximum", "block_all", true, true, true, false, true),
        ] {
            let mut dirty = AppConfig::default();
            dirty.privacy.cookie_policy = "allow".into();
            dirty.privacy.itp = false;
            dirty.privacy.clear_on_exit = !clear;
            dirty.privacy.gpc = !gpc;
            dirty.privacy.dnt = !dnt;
            dirty.privacy.webrtc = !webrtc;
            dirty.privacy.https_first = !https;
            dirty
                .apply_patch(&SettingsPatch {
                    privacy: Some(PrivacyPatch {
                        preset: Some(preset.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(dirty.privacy.preset, preset);
            assert_eq!(dirty.privacy.matching_named_preset(), Some(preset));
            assert_eq!(dirty.privacy.cookie_policy, cookie, "{preset}");
            assert_eq!(dirty.privacy.clear_on_exit, clear, "{preset}");
            assert_eq!(dirty.privacy.gpc, gpc, "{preset}");
            assert_eq!(dirty.privacy.dnt, dnt, "{preset}");
            assert_eq!(dirty.privacy.webrtc, webrtc, "{preset}");
            assert_eq!(dirty.privacy.https_first, https, "{preset}");
            assert!(dirty.privacy.itp, "{preset}");
            // A preset never touches tracking protection or permissions.
            assert_eq!(dirty.blocking, config.blocking, "{preset}");
            assert_eq!(dirty.permissions, config.permissions, "{preset}");
        }

        // "custom" keeps the current values.
        config.privacy.cookie_policy = "allow".into();
        config.privacy.dnt = true;
        config
            .apply_patch(&SettingsPatch {
                privacy: Some(PrivacyPatch {
                    preset: Some("custom".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.privacy.preset, "custom");
        assert_eq!(config.privacy.cookie_policy, "allow");
        assert!(config.privacy.dnt);

        // Changing one field on its own keeps every other value and marks
        // the configuration custom, even if the new value happens to equal
        // the default.
        config
            .apply_patch(&SettingsPatch {
                privacy: Some(PrivacyPatch {
                    dnt: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.privacy.preset, "custom");
        assert!(!config.privacy.dnt);
        assert_eq!(config.privacy.cookie_policy, "allow");

        // A preset plus an explicit field in the same patch: the field wins
        // and the label is custom.
        config
            .apply_patch(&SettingsPatch {
                privacy: Some(PrivacyPatch {
                    preset: Some("strict".into()),
                    webrtc: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.privacy.preset, "custom");
        assert!(config.privacy.webrtc);
        assert!(config.privacy.clear_on_exit);

        // Choosing a preset with no overrides yields that exact preset, and
        // selecting "custom" afterwards keeps the values while the label stays
        // custom.
        config
            .apply_patch(&SettingsPatch {
                privacy: Some(PrivacyPatch {
                    preset: Some("maximum".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.privacy.preset, "maximum");
        config
            .apply_patch(&SettingsPatch {
                privacy: Some(PrivacyPatch {
                    preset: Some("custom".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.privacy.preset, "custom");
        assert_eq!(config.privacy.matching_named_preset(), Some("maximum"));

        // Unknown preset names are rejected and change nothing.
        let before = config.privacy.clone();
        let error = config
            .apply_patch(&SettingsPatch {
                privacy: Some(PrivacyPatch {
                    preset: Some("paranoid".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap_err();
        assert!(error.contains("unknown privacy preset"), "{error}");
        assert_eq!(config.privacy, before);
    }

    fn privacy_preset_toml(preset: &str) -> String {
        let values = privacy_preset_values(preset).expect("named preset");
        format!(
            "[privacy]\npreset = \"{preset}\"\ncookie_policy = \"{}\"\nitp = {}\nclear_on_exit = {}\ngpc = {}\ndnt = {}\nwebrtc = {}\nhttps_first = {}\n",
            values.cookie_policy,
            values.itp,
            values.clear_on_exit,
            values.gpc,
            values.dnt,
            values.webrtc,
            values.https_first
        )
    }

    #[test]
    fn every_named_preset_round_trips_only_while_all_effective_values_match() {
        // Exact values keep the named preset and produce no warning.
        for preset in ["standard", "strict", "maximum"] {
            let (config, warnings) = AppConfig::from_toml(&privacy_preset_toml(preset));
            assert!(warnings.is_empty(), "{preset}: {warnings:?}");
            assert_eq!(config.privacy.preset, preset);
            assert_eq!(config.privacy.matching_named_preset(), Some(preset));
            let (again, warnings) = AppConfig::from_toml(&config.to_toml());
            assert!(warnings.is_empty(), "{preset}: {warnings:?}");
            assert_eq!(again.privacy, config.privacy, "{preset}");
        }

        // Flipping any single individual value contradicts the preset: the
        // value is preserved exactly, only the label changes to "custom", and
        // one explanatory warning is reported.
        for preset in ["standard", "strict", "maximum"] {
            let values = privacy_preset_values(preset).unwrap();
            let other_policy = if values.cookie_policy == "allow" {
                "block_third_party"
            } else {
                "allow"
            };
            let overrides: [(&str, String); 7] = [
                (
                    "cookie_policy",
                    format!("cookie_policy = \"{other_policy}\""),
                ),
                ("itp", format!("itp = {}", !values.itp)),
                (
                    "clear_on_exit",
                    format!("clear_on_exit = {}", !values.clear_on_exit),
                ),
                ("gpc", format!("gpc = {}", !values.gpc)),
                ("dnt", format!("dnt = {}", !values.dnt)),
                ("webrtc", format!("webrtc = {}", !values.webrtc)),
                (
                    "https_first",
                    format!("https_first = {}", !values.https_first),
                ),
            ];
            let base = privacy_preset_toml(preset);
            for (field, replacement) in overrides {
                let mut toml = String::new();
                for line in base.lines() {
                    if line.starts_with(&format!("{field} = ")) {
                        toml.push_str(&replacement);
                    } else {
                        toml.push_str(line);
                    }
                    toml.push('\n');
                }
                let (mut config, warnings) = AppConfig::from_toml(&toml);
                assert_eq!(warnings.len(), 1, "{preset}/{field}: {warnings:?}");
                assert!(
                    warnings[0].contains("does not match the configured privacy values")
                        && warnings[0].contains("custom"),
                    "{preset}/{field}: {warnings:?}"
                );
                assert_eq!(config.privacy.preset, "custom", "{preset}/{field}");
                // The contradicting value itself is preserved, not reset.
                match field {
                    "cookie_policy" => assert_eq!(config.privacy.cookie_policy, other_policy),
                    "itp" => assert_eq!(config.privacy.itp, !values.itp),
                    "clear_on_exit" => {
                        assert_eq!(config.privacy.clear_on_exit, !values.clear_on_exit)
                    }
                    "gpc" => assert_eq!(config.privacy.gpc, !values.gpc),
                    "dnt" => assert_eq!(config.privacy.dnt, !values.dnt),
                    "webrtc" => assert_eq!(config.privacy.webrtc, !values.webrtc),
                    "https_first" => assert_eq!(config.privacy.https_first, !values.https_first),
                    _ => unreachable!(),
                }
                // Saving writes the honest label and round-trips cleanly.
                let (saved, warnings) = AppConfig::from_toml(&config.to_toml());
                assert!(warnings.is_empty(), "{preset}/{field}: {warnings:?}");
                assert_eq!(saved.privacy, config.privacy, "{preset}/{field}");
                // Reconciliation is idempotent.
                assert_eq!(config.privacy.reconcile_preset_label(), None);
            }
        }

        // A user who explicitly chose "custom" keeps that label even when
        // the values happen to equal a named preset.
        let (explicit_custom, warnings) = AppConfig::from_toml(
            &privacy_preset_toml("standard")
                .replace("preset = \"standard\"", "preset = \"custom\""),
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(explicit_custom.privacy.preset, "custom");
        assert_eq!(
            explicit_custom.privacy.matching_named_preset(),
            Some("standard")
        );
        let (saved, warnings) = AppConfig::from_toml(&explicit_custom.to_toml());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(saved.privacy.preset, "custom");
    }

    #[test]
    fn partial_invalid_and_older_privacy_configs_behave_predictably_and_are_never_rewritten() {
        // A file written before presets existed has explicit old values and
        // no preset key: values stay as written, label is custom.
        let old = r#"
[privacy]
cookie_policy = "allow"
itp = false
clear_on_exit = false
gpc = false
dnt = true
webrtc = true
https_first = false
"#;
        let (config, warnings) = AppConfig::from_toml(old);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.privacy.preset, "custom");
        assert_eq!(config.privacy.cookie_policy, "allow");
        assert!(!config.privacy.itp);
        assert!(!config.privacy.gpc);
        assert!(config.privacy.dnt);
        assert!(!config.privacy.https_first);

        // A partial file with an explicit value and no preset is custom.
        let (partial, warnings) = AppConfig::from_toml("[privacy]\ncookie_policy = \"allow\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(partial.privacy.preset, "custom");
        assert_eq!(partial.privacy.cookie_policy, "allow");
        assert!(partial.privacy.itp);
        assert!(partial.privacy.gpc);
        assert!(partial.privacy.https_first);

        // Even a partial key that equals the default is an explicit choice
        // and is not labelled as a preset.
        let (same_as_default, warnings) = AppConfig::from_toml("[privacy]\nitp = true\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(same_as_default.privacy.preset, "custom");
        assert!(same_as_default.privacy.itp);

        // A named preset with no individual values starts from the built-in
        // defaults, so only a preset whose values equal those defaults is
        // consistent. Missing values are never guessed to imply "strict".
        let (bare_standard, warnings) = AppConfig::from_toml("[privacy]\npreset = \"standard\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(bare_standard.privacy.preset, "standard");
        assert_eq!(bare_standard.privacy, PrivacyConfig::default());
        let (bare_strict, warnings) = AppConfig::from_toml("[privacy]\npreset = \"strict\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("does not match"), "{warnings:?}");
        assert_eq!(bare_strict.privacy.preset, "custom");
        let expected = PrivacyConfig {
            preset: "custom".into(),
            ..PrivacyConfig::default()
        };
        assert_eq!(bare_strict.privacy, expected);
        let (bare_maximum, warnings) = AppConfig::from_toml("[privacy]\npreset = \"maximum\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(bare_maximum.privacy, expected);

        // A strict file that spells out only one of its strict values is a
        // partial custom combination, not strict.
        let (partial_strict, warnings) =
            AppConfig::from_toml("[privacy]\npreset = \"strict\"\ndnt = true\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(partial_strict.privacy.preset, "custom");
        assert!(partial_strict.privacy.dnt);
        assert!(!partial_strict.privacy.clear_on_exit);

        // Invalid values are reported, fall back to the secure default, and
        // cannot masquerade as a preset afterwards.
        let (invalid, warnings) = AppConfig::from_toml(
            "[privacy]\npreset = \"strict\"\ncookie_policy = \"everything\"\n",
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings
            .iter()
            .any(|w| w.contains("unknown privacy.cookie_policy")));
        assert!(warnings.iter().any(|w| w.contains("does not match")));
        assert_eq!(invalid.privacy.preset, "custom");
        assert_eq!(invalid.privacy.cookie_policy, "block_third_party");

        // An unknown preset name warns and the effective values decide the
        // final label: defaults keep "standard", a non-default value is custom.
        let (bad_default, warnings) = AppConfig::from_toml("[privacy]\npreset = \"paranoid\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("unknown privacy.preset"),
            "{warnings:?}"
        );
        assert_eq!(bad_default.privacy.preset, "standard");
        let (bad, warnings) =
            AppConfig::from_toml("[privacy]\npreset = \"paranoid\"\ndnt = true\n");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings
            .iter()
            .any(|w| w.contains("unknown privacy.preset")));
        assert!(warnings.iter().any(|w| w.contains("does not match")));
        assert_eq!(bad.privacy.preset, "custom");
        assert!(bad.privacy.dnt);

        // A file with no [privacy] section at all gets the defaults.
        let (empty, warnings) = AppConfig::from_toml("# no privacy section\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(empty.privacy, PrivacyConfig::default());

        // Loading never rewrites the config file, even when the preset label
        // had to be reconciled. Saving later writes the honest label.
        let dir =
            std::env::temp_dir().join(format!("altrum-config-no-rewrite-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let original = "[privacy]\npreset = \"strict\"\ndnt = false\nwebrtc = true\n";
        fs::write(&path, original).unwrap();
        let (loaded, warnings) = AppConfig::load_or_create(&path);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(loaded.privacy.preset, "custom");
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn deprecated_engine_privacy_keys_load_but_are_ignored_and_never_rewritten() {
        // Older files (including the Phase 5 default) spell out these two
        // keys. They still load, warn that the engine ignores them, keep the
        // effective settings intact, and are not written back by to_toml.
        let old_default = r#"
[privacy]
preset = "standard"
cookie_policy = "block_third_party"
itp = true
clear_on_exit = false
gpc = true
dnt = false
webrtc = true
dns_prefetch = false
hyperlink_auditing = false
https_first = true
"#;
        let (config, warnings) = AppConfig::from_toml(old_default);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings
            .iter()
            .any(|w| w.contains("privacy.dns_prefetch is ignored")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("privacy.hyperlink_auditing is ignored")));
        assert_eq!(config.privacy, PrivacyConfig::default());
        let written = config.to_toml();
        assert!(!written.contains("dns_prefetch"), "{written}");
        assert!(!written.contains("hyperlink_auditing"), "{written}");
        let (round, warnings) = AppConfig::from_toml(&written);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(round.privacy, config.privacy);

        // Old non-default values are ignored too: they cannot silently
        // disable a feature the engine no longer lets Altrum control, and
        // they do not by themselves force the label custom.
        let old_values = r#"
[privacy]
dns_prefetch = true
hyperlink_auditing = true
"#;
        let (old, warnings) = AppConfig::from_toml(old_values);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(old.privacy, PrivacyConfig::default());
    }

    #[test]
    fn artwork_performance_presets_validate_warn_and_round_trip() {
        let defaults = AppConfig::default().artwork;
        assert_eq!(defaults.performance, "balanced");
        assert_eq!(defaults.render_scale, 1.0);
        // The shipped default.toml agrees with the struct defaults.
        let (from_default, warnings) = AppConfig::from_toml(AppConfig::default_toml());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(from_default.artwork.performance, "balanced");
        assert_eq!(from_default.artwork.render_scale, 1.0);
        assert_eq!(from_default.artwork.fps, 12);

        // Invalid values are refused by a patch and change nothing.
        let mut config = AppConfig::default();
        let before = config.clone();
        for (patch, needle) in [
            (
                ArtworkPatch {
                    performance: Some("turbo".into()),
                    ..Default::default()
                },
                "artwork performance",
            ),
            (
                ArtworkPatch {
                    render_scale: Some(0.2),
                    ..Default::default()
                },
                "render scale",
            ),
            (
                ArtworkPatch {
                    render_scale: Some(1.5),
                    ..Default::default()
                },
                "render scale",
            ),
            (
                ArtworkPatch {
                    render_scale: Some(f64::NAN),
                    ..Default::default()
                },
                "render scale",
            ),
        ] {
            let error = config
                .apply_patch(&SettingsPatch {
                    artwork: Some(patch),
                    ..Default::default()
                })
                .unwrap_err();
            assert!(error.contains(needle), "{error}");
            assert_eq!(config, before, "a rejected patch must change nothing");
        }

        // Valid values are normalised and survive a TOML round-trip.
        for (preset, scale) in [
            ("quality", 1.0),
            ("balanced", 1.0),
            ("low_power", 0.5),
            ("custom", 0.75),
        ] {
            config
                .apply_patch(&SettingsPatch {
                    artwork: Some(ArtworkPatch {
                        performance: Some(format!(" {} ", preset.to_ascii_uppercase())),
                        render_scale: Some(scale),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(config.artwork.performance, preset);
            assert_eq!(config.artwork.render_scale, scale);
            let text = config.to_toml();
            assert!(
                text.contains(&format!("performance = \"{preset}\"\n")),
                "{text}"
            );
            let (parsed, warnings) = AppConfig::from_toml(&text);
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(parsed.artwork, config.artwork);
        }
        // Render scale is rounded to two decimals and the range is inclusive.
        config
            .apply_patch(&SettingsPatch {
                artwork: Some(ArtworkPatch {
                    render_scale: Some(0.5),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.artwork.render_scale, 0.5);
        let (low, warnings) = AppConfig::from_toml("[artwork]\nrender_scale = 0.499\n");
        assert_eq!(low.artwork.render_scale, 1.0);
        assert!(warnings.iter().any(|w| w.contains("render_scale")));

        // Raw config files from before Phase 4 get the balanced default and
        // an unknown preset or out-of-range scale warns and keeps the default.
        let (old, warnings) = AppConfig::from_toml("[artwork]\nmode = \"torus\"\nfps = 20\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(old.artwork.performance, "balanced");
        assert_eq!(old.artwork.render_scale, 1.0);
        assert_eq!(old.artwork.fps, 20);
        let (bad, warnings) =
            AppConfig::from_toml("[artwork]\nperformance = \"turbo\"\nrender_scale = 3.0\n");
        assert_eq!(bad.artwork.performance, "balanced");
        assert_eq!(bad.artwork.render_scale, 1.0);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("artwork.performance")));
        assert!(warnings.iter().any(|w| w.contains("artwork.render_scale")));
    }

    fn blocking_flags(config: &BlockingConfig) -> [bool; 4] {
        [
            config.block_trackers,
            config.block_ads,
            config.block_telemetry,
            config.block_social,
        ]
    }

    #[test]
    fn blocking_presets_are_authoritative_and_normalised_on_load() {
        use crate::blocking::active_flags;
        // Shipped defaults: standard = trackers, ads, telemetry; not social.
        let default = AppConfig::default();
        assert_eq!(default.blocking.preset, "standard");
        assert_eq!(blocking_flags(&default.blocking), [true, true, true, false]);
        assert_eq!(active_flags(&default.blocking), [true, true, true, false]);

        // A named preset decides the categories. A stale flag next to the
        // preset is ignored with a warning, normalised in memory without
        // rewriting the file, and what the engine applies matches the preset.
        for (preset, stale, expected) in [
            (
                "standard",
                "[content_blocking]\npreset = \"standard\"\nblock_social = true\n",
                [true, true, true, false],
            ),
            (
                "strict",
                "[content_blocking]\npreset = \"strict\"\nblock_trackers = false\nblock_social = false\n",
                [true, true, true, true],
            ),
        ] {
            let (config, warnings) = AppConfig::from_toml(stale);
            assert_eq!(config.blocking.preset, preset);
            assert_eq!(blocking_flags(&config.blocking), expected, "{preset}");
            assert_eq!(active_flags(&config.blocking), expected, "{preset}");
            assert!(
                warnings
                    .iter()
                    .any(|w| w.contains("content_blocking.preset") && w.contains(preset)),
                "{preset}: {warnings:?}"
            );
            // The normalised in-memory config serialises without warnings.
            let (again, warnings) = AppConfig::from_toml(&config.to_toml());
            assert!(warnings.is_empty(), "{preset}: {warnings:?}");
            assert_eq!(again.blocking, config.blocking);
        }

        // A partial named config fills the preset's flags.
        let (strict, warnings) = AppConfig::from_toml("[content_blocking]\npreset = \"strict\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(blocking_flags(&strict.blocking), [true, true, true, true]);
        let (standard, warnings) =
            AppConfig::from_toml("[content_blocking]\npreset = \"STANDARD\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(standard.blocking.preset, "standard");
        assert_eq!(
            blocking_flags(&standard.blocking),
            [true, true, true, false]
        );

        // Custom honours the individual flags, whatever they are.
        let (custom, warnings) = AppConfig::from_toml(
            "[content_blocking]\npreset = \"custom\"\nblock_trackers = false\nblock_social = true\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(blocking_flags(&custom.blocking), [false, true, true, true]);
        assert_eq!(active_flags(&custom.blocking), [false, true, true, true]);

        // A preset with no flags at all (missing section) keeps the standard
        // defaults and never produces a warning.
        let (old, warnings) = AppConfig::from_toml("[theme]\nname = \"phosphor\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(old.blocking.preset, "standard");
        assert_eq!(blocking_flags(&old.blocking), [true, true, true, false]);

        // Old config with a named preset and stale flags produces the same
        // effective plan whichever stale flags were stored.
        let (plan_a, _) = AppConfig::from_toml("[content_blocking]\npreset = \"standard\"\n");
        let (plan_b, warnings) = AppConfig::from_toml(
            "[content_blocking]\npreset = \"standard\"\nblock_social = true\nblock_ads = false\n",
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(
            crate::blocking::build_plan(&plan_a.blocking).json,
            crate::blocking::build_plan(&plan_b.blocking).json
        );
    }

    #[test]
    fn blocking_patch_preset_applies_flags_and_overrides_become_custom() {
        use crate::blocking::active_flags;
        let mut config = AppConfig::default();

        // Choosing a named preset applies all of its documented flags.
        config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    preset: Some(" STRICT ".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.blocking.preset, "strict");
        assert_eq!(blocking_flags(&config.blocking), [true, true, true, true]);
        assert_eq!(active_flags(&config.blocking), [true, true, true, true]);

        // The enabled switch and exceptions do not change the preset.
        config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    enabled: Some(false),
                    exceptions: Some(vec!["https://Example.com/path".into()]),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.blocking.preset, "strict");
        assert!(!config.blocking.enabled);
        assert_eq!(config.blocking.exceptions, vec!["example.com".to_string()]);

        // Back to standard: flags reset to what standard means, replacing the
        // strict values left in the fields.
        config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    enabled: Some(true),
                    preset: Some("standard".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.blocking.preset, "standard");
        assert_eq!(blocking_flags(&config.blocking), [true, true, true, false]);

        // A named preset plus any individual category flag in one patch: the
        // patch wins for that flag and the label becomes custom.
        config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    preset: Some("standard".into()),
                    block_social: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.blocking.preset, "custom");
        assert_eq!(blocking_flags(&config.blocking), [true, true, true, true]);

        // A single individual flag without a preset also forces custom, and
        // the other flags keep their values.
        config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    block_ads: Some(false),
                    block_social: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.blocking.preset, "custom");
        assert_eq!(blocking_flags(&config.blocking), [true, false, true, false]);

        // Choosing custom alone changes only the label.
        config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    preset: Some("custom".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(config.blocking.preset, "custom");
        assert_eq!(blocking_flags(&config.blocking), [true, false, true, false]);

        // Unknown presets are rejected and leave the config untouched.
        let before = config.clone();
        let error = config
            .apply_patch(&SettingsPatch {
                blocking: Some(BlockingPatch {
                    preset: Some("paranoid".into()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap_err();
        assert!(error.contains("paranoid"), "{error}");
        assert_eq!(config.blocking, before.blocking);

        // What was patched round-trips through TOML without warnings.
        let (parsed, warnings) = AppConfig::from_toml(&config.to_toml());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed.blocking, config.blocking);
    }
}
