//! Events delivered to the Tao event loop from chrome IPC and engine hooks.
//!
//! WebView callbacks are `'static` closures that cannot borrow app state, so
//! they post a small owned `AppEvent` through an [`EventSink`] and the app
//! handles it on the main thread.

use tao::event_loop::EventLoopProxy;

use crate::app::keys::Action;
use crate::commands::UiCommand;

#[derive(Clone, Debug, PartialEq)]
pub enum AppEvent {
    /// A validated command from the privileged chrome UI.
    UiCommand(UiCommand),
    /// The chrome sent something that is not a valid command.
    UiError(String),
    /// A browser shortcut pressed while a site page had keyboard focus.
    Shortcut(Action),

    /// The engine URL of a tab's main frame changed: document commit, fragment
    /// change or History-API navigation (never a subframe).
    EngineUrlChanged {
        tab_id: u64,
        url: String,
    },
    /// A new main-frame document was committed for a tab.
    EngineLoadStarted {
        tab_id: u64,
        url: String,
    },
    /// The main-frame load of a tab finished.
    EngineLoadFinished {
        tab_id: u64,
        url: String,
    },
    EngineTitleChanged {
        tab_id: u64,
        title: String,
    },
    /// TLS certificate validation failed; the load was refused, never bypassed.
    EngineTlsError {
        tab_id: u64,
        url: String,
        reasons: String,
    },
    /// A main-frame load failed for a non-TLS, non-cancelled reason.
    EngineLoadFailed {
        tab_id: u64,
        url: String,
        error: String,
    },
    /// The web process rendering a tab's page ended (crash, memory limit or
    /// API termination). The tab and its URL are kept; the user decides
    /// whether to reload, nothing is reloaded automatically.
    EngineProcessTerminated {
        tab_id: u64,
        reason: String,
    },
    BlockedNavigation {
        tab_id: u64,
        url: String,
    },
    BlockedChromeNavigation(String),
    /// A site asked to open a new window/tab. `source` is the requesting tab,
    /// used for rate limiting.
    OpenInNewTab {
        source: u64,
        url: String,
    },
    /// Answer to one find call, tagged with the sequence number that call was
    /// issued with (see `crate::find`). A stale `seq` must be ignored.
    FindMatches {
        tab_id: u64,
        seq: u64,
        count: usize,
    },

    // --- downloads (from the WebKitGTK download bridge) ----------------------
    /// A download was accepted and recorded; its destination is not chosen
    /// yet (a save dialog may still be waiting).
    DownloadStarted {
        id: i64,
        filename: String,
    },
    /// A download made progress. Throttled at the bridge.
    DownloadProgress {
        id: i64,
        received: u64,
        total: u64,
    },
    /// A download reached a terminal successful state and its file is on disk.
    DownloadFinished {
        id: i64,
        filename: String,
    },
    /// A download ended in failure or was cancelled. `cancelled` is true when
    /// the user cancelled it, either from the downloads page or in the
    /// destination dialog.
    DownloadFailed {
        id: i64,
        reason: String,
        cancelled: bool,
    },
    /// A download was refused before any file was written (blocked scheme,
    /// unusable destination directory, ...).
    DownloadRejected {
        reason: String,
    },

    // --- privacy (Phase 3) ---------------------------------------------------
    /// A site page asked WebKitGTK for a sensitive permission (camera,
    /// microphone, geolocation, notifications, ...). The request stays pending
    /// inside WebKitGTK until the app answers with `PermissionDecision`.
    PermissionRequested {
        tab_id: u64,
        id: u64,
        /// Generation of the requesting document within the tab; the request
        /// is stale as soon as the tab commits another document.
        document: u64,
        kinds: Vec<String>,
        origin: String,
    },
    /// A permission request was refused automatically because Bowser could
    /// not verify that it came from the top-level page itself (for example
    /// because the page contains embedded frames). The reason is shown to
    /// the user when the tab is active; nothing was granted or stored.
    PermissionRejected {
        tab_id: u64,
        origin: String,
        kinds: Vec<String>,
        reason: String,
    },
    /// Answer to a website-data listing: (name, size in bytes, kinds).
    WebsiteDataListed(Vec<(String, u64, Vec<String>)>),
    /// A website-data clear/removal finished. `scope` is "all", "exit",
    /// "site:<host>", "cookies", "cache" or "storage".
    WebsiteDataCleared {
        scope: String,
        ok: bool,
        message: String,
    },

    /// Timer wake-up used to expire transient status notices and persist a
    /// debounced session snapshot.
    Tick,
}

#[derive(Clone)]
pub struct EventSink {
    proxy: EventLoopProxy<AppEvent>,
}

impl EventSink {
    pub fn new(proxy: EventLoopProxy<AppEvent>) -> Self {
        Self { proxy }
    }

    pub fn send(&self, event: AppEvent) {
        // A closed loop just means the window is already gone.
        let _ = self.proxy.send_event(event);
    }
}
