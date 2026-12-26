//! The complete instruction set the privileged UI may send to native code.
//!
//! Messages arrive as JSON from `window.ipc.postMessage`. They are parsed into
//! this closed enum; unknown commands, unknown fields and oversized payloads
//! are rejected. There is deliberately no "run script", "open path" or raw
//! window/navigation primitive.

use serde::{Deserialize, Serialize};

use crate::config::SettingsPatch;
use crate::internal::InternalPage;

pub const MAX_IPC_BYTES: usize = 64 * 1024;
pub const MAX_INPUT_CHARS: usize = 8192;
pub const MAX_FIND_CHARS: usize = 256;
/// Longest query accepted for omnibox suggestions and internal-page search.
pub const MAX_OMNI_CHARS: usize = 512;
/// Longest identifier accepted for an action or palette command id.
pub const MAX_ID_CHARS: usize = 64;
/// Most alternative bindings accepted for one action.
pub const MAX_BINDINGS_PER_ACTION: usize = 8;
/// Longest single key chord string accepted from the UI.
pub const MAX_CHORD_CHARS: usize = 48;
/// Longest origin string accepted for a stored permission decision.
pub const MAX_ORIGIN_CHARS: usize = 512;

/// A site host (or bracketed IPv6 literal) as typed by the user: letters,
/// digits, dots, hyphens and colons, bounded in length.
fn valid_site_input(site: &str) -> bool {
    !site.is_empty()
        && site.len() <= 255
        && site
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
}

/// Identifiers are lowercase ASCII words: `new_tab`, `theme-amber`, ...
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayKind {
    Omnibox,
    Menu,
    Help,
    Find,
    Palette,
    Bookmark,
    Permission,
}

/// Answer to a website permission prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    AllowOnce,
    AllowAlways,
    Deny,
    DenyAlways,
}

/// One category of local browser data that can be cleared on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataCategory {
    History,
    DownloadHistory,
    Permissions,
    Cookies,
    Cache,
    WebsiteStorage,
    Diagnostics,
}

/// One category of local data that can be exported in a readable format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportKind {
    History,
    Bookmarks,
    Settings,
    Permissions,
    Diagnostics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeEdge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiCommand {
    /// UI finished loading, measured its chrome rows, and wants the first
    /// state snapshot. Heights are in logical CSS pixels.
    Ready {
        header_height: u32,
        status_height: u32,
    },

    /// Resolve user input from the omnibox or new-tab prompt and open it.
    SetUrl {
        input: String,
    },

    NewTab,
    RestoreTab,
    CloseTab {
        id: Option<u64>,
    },
    /// Cycle tabs (Ctrl+Tab / Ctrl+PageDown). `linear` forces left-to-right
    /// order; otherwise native honors `behavior.ctrl_tab_mru`.
    CycleTab {
        delta: i32,
        linear: bool,
    },
    ActivateTab {
        id: u64,
    },
    DuplicateTab {
        id: u64,
    },
    PinTab {
        id: u64,
        pinned: bool,
    },
    MoveTab {
        id: u64,
        delta: i32,
    },

    Back,
    Forward,
    Reload {
        hard: bool,
    },
    Stop,

    ZoomIn,
    ZoomOut,
    ZoomReset,
    Print,

    /// Move keyboard focus into the active site page.
    FocusContent,

    /// Native window actions (header buttons and window shortcuts).
    Window {
        action: WindowAction,
    },
    /// Begin a window move drag from the header; native reads the pointer.
    DragWindow,
    /// Begin a resize drag from one of the eight edge/corner grips.
    ResizeWindow {
        edge: ResizeEdge,
    },

    /// The UI opens or closes a chrome overlay. Native resizes the chrome
    /// WebView so overlays can draw above the site without transparency.
    Overlay {
        kind: OverlayKind,
        open: bool,
    },

    /// Find-in-page, forwarded to WebKit's native find controller.
    FindUpdate {
        query: String,
    },
    FindNext,
    FindPrevious,
    FindClose,
    /// Measured height of the find strip. While find is open on a site tab the
    /// chrome WebView is shrunk to header + strip so the page stays visible.
    FindHeight {
        height: u32,
    },

    // --- internal pages ------------------------------------------------------
    /// Open a native internal page, reusing the active tab when it already
    /// shows an internal page.
    OpenInternal {
        page: InternalPage,
    },
    /// Update the search box of an internal page (history/bookmarks/downloads).
    InternalSearch {
        page: InternalPage,
        query: String,
    },

    // --- history -------------------------------------------------------------
    DeleteHistory {
        id: u64,
    },
    ClearHistory,

    // --- bookmarks -----------------------------------------------------------
    /// Open the bookmark editor for the active page (Ctrl+D).
    BookmarkCurrent,
    /// Open the bookmark editor for an existing bookmark, or a new one when
    /// `id` is absent.
    EditBookmark {
        id: Option<u64>,
    },
    /// Create (`id` absent) or update (`id` present) a bookmark.
    SaveBookmark {
        id: Option<u64>,
        url: String,
        title: String,
        folder: String,
        tags: String,
    },
    DeleteBookmark {
        id: u64,
    },
    ImportBookmarks,
    ExportBookmarks,

    // --- downloads -----------------------------------------------------------
    CancelDownload {
        id: u64,
    },
    /// Open a completed download with the system's default handler.
    OpenDownload {
        id: u64,
    },
    /// Show a downloaded file in the system file manager.
    RevealDownload {
        id: u64,
    },
    /// Forget finished/cancelled/failed rows (active downloads are kept).
    ClearFinishedDownloads,

    // --- shortcuts, palette and settings -------------------------------------
    /// Run a browser action by its keybinding action id (from the chrome).
    Shortcut {
        action: String,
    },
    /// Replace one action's bindings; an empty list disables the action.
    SetShortcut {
        action: String,
        bindings: Vec<String>,
    },
    /// Drop every keybinding override and return to the built-in defaults.
    ResetKeybindings,
    /// Summary of the local omnibox suggestions; answered in the snapshot.
    OmniQuery {
        query: String,
    },
    /// Apply a validated settings patch; rejected values change nothing.
    UpdateSettings {
        patch: Box<SettingsPatch>,
    },
    /// Restore every non-keybinding setting to its built-in default.
    ResetSettings,
    /// Run a command palette entry by its stable id.
    PaletteRun {
        id: String,
    },

    // --- privacy, permissions and local data ---------------------------------
    /// Answer the frontmost website permission prompt by its snapshot id.
    PermissionDecision {
        id: u64,
        decision: PermissionDecision,
    },
    /// Forget a stored "always" permission decision for an origin and kind.
    RevokePermission {
        origin: String,
        kind: String,
    },
    /// Forget every stored permission decision.
    ClearPermissions,
    /// Clear one category of local data (files on disk are never touched).
    ClearData {
        category: DataCategory,
    },
    /// Delete all WebKit website data stored for one site host.
    DeleteSiteData {
        site: String,
    },
    /// Ask WebKitGTK for the current list of sites with stored data.
    RefreshSiteData,
    /// Export one category of local data to the exports folder. When the
    /// data comes from a private context (permission decisions remembered in
    /// a private window), the UI must first explain the persistent file it is
    /// about to create and send confirm_persistent: true; the backend refuses
    /// the export otherwise.
    ExportData {
        kind: ExportKind,
        #[serde(default)]
        confirm_persistent: bool,
    },
    /// Write a scrubbed diagnostic report to the local diagnostics folder.
    GenerateDiagnostic,
    DeleteDiagnostic {
        name: String,
    },
    /// Forget every entry of the in-memory outbound request log.
    ClearNetworkLog,
    /// Switch off every optional data-sharing category.
    DisableAllConsent,
    /// Switch to a random animated artwork mode.
    ArtworkRandom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandError(pub String);

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl UiCommand {
    pub fn parse(message: &str) -> Result<Self, CommandError> {
        if message.len() > MAX_IPC_BYTES {
            return Err(CommandError(format!(
                "IPC message exceeds {MAX_IPC_BYTES} bytes"
            )));
        }
        let command: UiCommand = serde_json::from_str(message)
            .map_err(|error| CommandError(format!("invalid UI command: {error}")))?;
        match &command {
            UiCommand::SetUrl { input } => {
                if input.chars().count() > MAX_INPUT_CHARS {
                    return Err(CommandError(format!(
                        "input exceeds {MAX_INPUT_CHARS} characters"
                    )));
                }
            }
            UiCommand::FindUpdate { query } => {
                if query.chars().count() > MAX_FIND_CHARS {
                    return Err(CommandError(format!(
                        "find query exceeds {MAX_FIND_CHARS} characters"
                    )));
                }
            }
            UiCommand::MoveTab { delta, .. } if delta.unsigned_abs() > 1 => {
                return Err(CommandError(
                    "tab moves are limited to one position at a time".into(),
                ));
            }
            UiCommand::CycleTab { delta, .. } if delta.unsigned_abs() > 1 => {
                return Err(CommandError("tab cycling moves one tab at a time".into()));
            }
            UiCommand::FindHeight { height } if *height > 600 => {
                return Err(CommandError("find strip height is out of range".into()));
            }
            UiCommand::InternalSearch { query, .. } | UiCommand::OmniQuery { query }
                if query.chars().count() > MAX_OMNI_CHARS =>
            {
                return Err(CommandError(format!(
                    "query exceeds {MAX_OMNI_CHARS} characters"
                )));
            }
            UiCommand::SaveBookmark {
                url,
                title,
                folder,
                tags,
                ..
            } => {
                if url.chars().count() > MAX_INPUT_CHARS
                    || title.chars().count() > 512
                    || folder.chars().count() > 512
                    || tags.chars().count() > 1024
                {
                    return Err(CommandError("bookmark fields are too long".into()));
                }
            }
            UiCommand::Shortcut { action } => {
                if !valid_id(action) {
                    return Err(CommandError("invalid action id".into()));
                }
            }
            UiCommand::SetShortcut { action, bindings } => {
                if !valid_id(action) {
                    return Err(CommandError("invalid action id".into()));
                }
                if bindings.len() > MAX_BINDINGS_PER_ACTION {
                    return Err(CommandError(format!(
                        "at most {MAX_BINDINGS_PER_ACTION} bindings per action"
                    )));
                }
                if bindings.iter().any(|b| b.chars().count() > MAX_CHORD_CHARS) {
                    return Err(CommandError("key binding is too long".into()));
                }
            }
            UiCommand::PaletteRun { id } if !valid_id(id) => {
                return Err(CommandError("invalid palette command id".into()));
            }
            UiCommand::RevokePermission { origin, kind } => {
                if origin.is_empty()
                    || origin.chars().count() > MAX_ORIGIN_CHARS
                    || origin.contains(char::is_control)
                {
                    return Err(CommandError("invalid permission origin".into()));
                }
                if !valid_id(kind) {
                    return Err(CommandError("invalid permission kind".into()));
                }
            }
            UiCommand::DeleteSiteData { site } => {
                if !valid_site_input(site) {
                    return Err(CommandError("invalid site name".into()));
                }
            }
            UiCommand::DeleteDiagnostic { name }
                if !crate::consent::valid_diagnostic_name(name) =>
            {
                return Err(CommandError("invalid diagnostic name".into()));
            }
            _ => {}
        }
        Ok(command)
    }

    pub fn name(&self) -> &'static str {
        match self {
            UiCommand::Ready { .. } => "ready",
            UiCommand::SetUrl { .. } => "set_url",
            UiCommand::NewTab => "new_tab",
            UiCommand::RestoreTab => "restore_tab",
            UiCommand::CloseTab { .. } => "close_tab",
            UiCommand::CycleTab { .. } => "cycle_tab",
            UiCommand::ActivateTab { .. } => "activate_tab",
            UiCommand::DuplicateTab { .. } => "duplicate_tab",
            UiCommand::PinTab { .. } => "pin_tab",
            UiCommand::MoveTab { .. } => "move_tab",
            UiCommand::Back => "back",
            UiCommand::Forward => "forward",
            UiCommand::Reload { .. } => "reload",
            UiCommand::Stop => "stop",
            UiCommand::ZoomIn => "zoom_in",
            UiCommand::ZoomOut => "zoom_out",
            UiCommand::ZoomReset => "zoom_reset",
            UiCommand::Print => "print",
            UiCommand::FocusContent => "focus_content",
            UiCommand::Window { .. } => "window",
            UiCommand::DragWindow => "drag_window",
            UiCommand::ResizeWindow { .. } => "resize_window",
            UiCommand::Overlay { .. } => "overlay",
            UiCommand::FindUpdate { .. } => "find_update",
            UiCommand::FindNext => "find_next",
            UiCommand::FindPrevious => "find_previous",
            UiCommand::FindClose => "find_close",
            UiCommand::FindHeight { .. } => "find_height",
            UiCommand::OpenInternal { .. } => "open_internal",
            UiCommand::InternalSearch { .. } => "internal_search",
            UiCommand::DeleteHistory { .. } => "delete_history",
            UiCommand::ClearHistory => "clear_history",
            UiCommand::BookmarkCurrent => "bookmark_current",
            UiCommand::EditBookmark { .. } => "edit_bookmark",
            UiCommand::SaveBookmark { .. } => "save_bookmark",
            UiCommand::DeleteBookmark { .. } => "delete_bookmark",
            UiCommand::ImportBookmarks => "import_bookmarks",
            UiCommand::ExportBookmarks => "export_bookmarks",
            UiCommand::CancelDownload { .. } => "cancel_download",
            UiCommand::OpenDownload { .. } => "open_download",
            UiCommand::RevealDownload { .. } => "reveal_download",
            UiCommand::ClearFinishedDownloads => "clear_finished_downloads",
            UiCommand::Shortcut { .. } => "shortcut",
            UiCommand::SetShortcut { .. } => "set_shortcut",
            UiCommand::ResetKeybindings => "reset_keybindings",
            UiCommand::OmniQuery { .. } => "omni_query",
            UiCommand::UpdateSettings { .. } => "update_settings",
            UiCommand::ResetSettings => "reset_settings",
            UiCommand::PaletteRun { .. } => "palette_run",
            UiCommand::PermissionDecision { .. } => "permission_decision",
            UiCommand::RevokePermission { .. } => "revoke_permission",
            UiCommand::ClearPermissions => "clear_permissions",
            UiCommand::ClearData { .. } => "clear_data",
            UiCommand::DeleteSiteData { .. } => "delete_site_data",
            UiCommand::RefreshSiteData => "refresh_site_data",
            UiCommand::ExportData { .. } => "export_data",
            UiCommand::GenerateDiagnostic => "generate_diagnostic",
            UiCommand::DeleteDiagnostic { .. } => "delete_diagnostic",
            UiCommand::ClearNetworkLog => "clear_network_log",
            UiCommand::DisableAllConsent => "disable_all_consent",
            UiCommand::ArtworkRandom => "artwork_random",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_representative_commands() {
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"ready","header_height":84,"status_height":20}"#).unwrap(),
            UiCommand::Ready {
                header_height: 84,
                status_height: 20
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"set_url","input":"example.com"}"#).unwrap(),
            UiCommand::SetUrl {
                input: "example.com".into()
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"close_tab","id":4}"#).unwrap(),
            UiCommand::CloseTab { id: Some(4) }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"cycle_tab","delta":-1,"linear":false}"#).unwrap(),
            UiCommand::CycleTab {
                delta: -1,
                linear: false
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"window","action":"toggle_maximize"}"#).unwrap(),
            UiCommand::Window {
                action: WindowAction::ToggleMaximize
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"overlay","kind":"omnibox","open":true}"#).unwrap(),
            UiCommand::Overlay {
                kind: OverlayKind::Omnibox,
                open: true
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"resize_window","edge":"north_west"}"#).unwrap(),
            UiCommand::ResizeWindow {
                edge: ResizeEdge::NorthWest
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"open_internal","page":"history"}"#).unwrap(),
            UiCommand::OpenInternal {
                page: InternalPage::History
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"shortcut","action":"new_tab"}"#).unwrap(),
            UiCommand::Shortcut {
                action: "new_tab".into()
            }
        );
        let parsed = UiCommand::parse(
            r#"{"cmd":"update_settings","patch":{"theme":"amber","fontSize":15,"downloadsAsk":false}}"#,
        )
        .unwrap();
        match parsed {
            UiCommand::UpdateSettings { patch } => {
                assert_eq!(patch.theme.as_deref(), Some("amber"));
                assert_eq!(patch.font_size, Some(15));
                assert_eq!(patch.downloads_ask, Some(false));
                assert_eq!(patch.font_family, None);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(UiCommand::parse(r#"{"cmd":"update_settings","patch":{"bogus":1}}"#).is_err());
    }

    #[test]
    fn parses_privacy_permission_and_export_commands() {
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"permission_decision","id":7,"decision":"allow_once"}"#)
                .unwrap(),
            UiCommand::PermissionDecision {
                id: 7,
                decision: PermissionDecision::AllowOnce
            }
        );
        for (text, expected) in [
            ("allow_once", PermissionDecision::AllowOnce),
            ("allow_always", PermissionDecision::AllowAlways),
            ("deny", PermissionDecision::Deny),
            ("deny_always", PermissionDecision::DenyAlways),
        ] {
            let message = format!(r#"{{"cmd":"permission_decision","id":1,"decision":"{text}"}}"#);
            assert_eq!(
                UiCommand::parse(&message).unwrap(),
                UiCommand::PermissionDecision {
                    id: 1,
                    decision: expected
                }
            );
        }
        assert_eq!(
            UiCommand::parse(
                r#"{"cmd":"revoke_permission","origin":"https://example.com","kind":"camera"}"#
            )
            .unwrap(),
            UiCommand::RevokePermission {
                origin: "https://example.com".into(),
                kind: "camera".into()
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"clear_permissions"}"#).unwrap(),
            UiCommand::ClearPermissions
        );
        for (text, expected) in [
            ("history", DataCategory::History),
            ("download_history", DataCategory::DownloadHistory),
            ("permissions", DataCategory::Permissions),
            ("cookies", DataCategory::Cookies),
            ("cache", DataCategory::Cache),
            ("website_storage", DataCategory::WebsiteStorage),
            ("diagnostics", DataCategory::Diagnostics),
        ] {
            let message = format!(r#"{{"cmd":"clear_data","category":"{text}"}}"#);
            assert_eq!(
                UiCommand::parse(&message).unwrap(),
                UiCommand::ClearData { category: expected }
            );
        }
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"delete_site_data","site":"example.com"}"#).unwrap(),
            UiCommand::DeleteSiteData {
                site: "example.com".into()
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"refresh_site_data"}"#).unwrap(),
            UiCommand::RefreshSiteData
        );
        for (text, expected) in [
            ("history", ExportKind::History),
            ("bookmarks", ExportKind::Bookmarks),
            ("settings", ExportKind::Settings),
            ("permissions", ExportKind::Permissions),
            ("diagnostics", ExportKind::Diagnostics),
        ] {
            let message = format!(r#"{{"cmd":"export_data","kind":"{text}"}}"#);
            assert_eq!(
                UiCommand::parse(&message).unwrap(),
                UiCommand::ExportData {
                    kind: expected,
                    confirm_persistent: false
                }
            );
            let confirmed =
                format!(r#"{{"cmd":"export_data","kind":"{text}","confirm_persistent":true}}"#);
            assert_eq!(
                UiCommand::parse(&confirmed).unwrap(),
                UiCommand::ExportData {
                    kind: expected,
                    confirm_persistent: true
                }
            );
        }
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"generate_diagnostic"}"#).unwrap(),
            UiCommand::GenerateDiagnostic
        );
        assert_eq!(
            UiCommand::parse(
                r#"{"cmd":"delete_diagnostic","name":"diagnostic-2026-01-01T00-00-00Z.json"}"#
            )
            .unwrap(),
            UiCommand::DeleteDiagnostic {
                name: "diagnostic-2026-01-01T00-00-00Z.json".into()
            }
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"clear_network_log"}"#).unwrap(),
            UiCommand::ClearNetworkLog
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"disable_all_consent"}"#).unwrap(),
            UiCommand::DisableAllConsent
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"artwork_random"}"#).unwrap(),
            UiCommand::ArtworkRandom
        );
        assert_eq!(
            UiCommand::parse(r#"{"cmd":"overlay","kind":"permission","open":true}"#).unwrap(),
            UiCommand::Overlay {
                kind: OverlayKind::Permission,
                open: true
            }
        );
    }

    #[test]
    fn rejects_unknown_or_malformed_commands() {
        let long = "x".repeat(MAX_OMNI_CHARS + 1);
        for bad in [
            "",
            "{}",
            r#"{"cmd":"eval","script":"1+1"}"#,
            r#"{"cmd":"ready"}"#,
            r#"{"cmd":"ready","header_height":84,"status_height":20,"extra":true}"#,
            r#"{"cmd":"set_url"}"#,
            r#"{"cmd":"close_tab","id":"1"}"#,
            r#"{"cmd":"window","action":"maximize"}"#,
            r#"{"cmd":"move_tab","id":1,"delta":3}"#,
            r#"{"cmd":"cycle_tab","delta":2,"linear":false}"#,
            r#"{"cmd":"cycle_tab","delta":1}"#,
            r#"{"cmd":"overlay","kind":"settings","open":true}"#,
            r#"{"cmd":"overlay","kind":"bogus","open":true}"#,
            r#"{"cmd":"open_internal","page":"settings "}"#,
            r#"{"cmd":"open_internal","page":"browser://history/"}"#,
            r#"{"cmd":"shortcut","action":"New Tab"}"#,
            r#"{"cmd":"shortcut","action":""}"#,
            r#"{"cmd":"palette_run","id":"../etc"}"#,
            r#"{"cmd":"set_shortcut","action":"new_tab","bindings":["a","b","c","d","e","f","g","h","i"]}"#,
            r#"{"cmd":"permission_decision","id":1,"decision":"always"}"#,
            r#"{"cmd":"permission_decision","decision":"deny"}"#,
            r#"{"cmd":"revoke_permission","origin":"https://example.com","kind":"Not A Kind"}"#,
            r#"{"cmd":"revoke_permission","origin":"","kind":"camera"}"#,
            r#"{"cmd":"clear_data","category":"passwords"}"#,
            r#"{"cmd":"delete_site_data","site":"exa mple.com"}"#,
            r#"{"cmd":"delete_site_data","site":"../cookies"}"#,
            r#"{"cmd":"export_data","kind":"cookies"}"#,
            r#"{"cmd":"export_data","kind":"history","confirm_persistent":"yes"}"#,
            r#"{"cmd":"export_data","kind":"history","confirm":true}"#,
            r#"{"cmd":"delete_diagnostic","name":"../bowser.db"}"#,
            r#"{"cmd":"delete_diagnostic","name":"report.txt"}"#,
        ] {
            assert!(UiCommand::parse(bad).is_err(), "should reject: {bad}");
        }
        let long_query = serde_json::json!({"cmd": "omni_query", "query": long}).to_string();
        assert!(UiCommand::parse(&long_query).is_err());
    }

    #[test]
    fn enforces_size_limits() {
        let long = "x".repeat(MAX_INPUT_CHARS + 1);
        let message = serde_json::json!({"cmd": "set_url", "input": long}).to_string();
        assert!(UiCommand::parse(&message).is_err());

        let huge = "x".repeat(MAX_IPC_BYTES + 1);
        let message = serde_json::json!({"cmd": "set_url", "input": huge}).to_string();
        let error = UiCommand::parse(&message).unwrap_err();
        assert!(error.0.contains("exceeds"));
    }
}
