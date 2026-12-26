//! Application shell: window, event loop, layout and command dispatch.
//!
//! Linux is the only implemented backend in Phase 1. Everything in this module
//! runs on the process main thread because GTK/WebKit objects are not `Send`.
//! Callbacks post owned [`AppEvent`]s through the event loop proxy.

pub mod events;
pub mod keys;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tao::dpi::{LogicalSize, PhysicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopWindowTarget};
use tao::window::{ResizeDirection, Window, WindowBuilder};
use webkit2gtk::{WebViewExt as _, WebsiteDataManager, WebsiteDataTypes};
use wry::{WebContext, WebView, WebViewExtUnix};

pub use events::{AppEvent, EventSink};
use keys::{Action, Chord, Registry};

use crate::artwork;
use crate::blocking;
use crate::bookmarks;
use crate::browser::{
    self, ContentFilter, DocumentEpoch, DownloadBridge, FindQueue, PendingPermissions,
    PermissionTicket, SitePrivacy,
};
use crate::commands::{
    DataCategory, ExportKind, OverlayKind, PermissionDecision, ResizeEdge, UiCommand, WindowAction,
    MAX_OMNI_CHARS,
};
use crate::config::{
    self, AppConfig, ArtworkPatch, ConsentConfig, ConsentPatch, Palette, PrivacyPatch,
    SettingsPatch,
};
use crate::consent::{self, Category, DiagnosticReport, NetworkLog};
use crate::downloads::{DownloadRecord, DownloadState};
use crate::engine::{ENGINE_NAME, ENGINE_VERSION};
use crate::find::{FindSession, RequestIds, FIND_QUERY_MAX};
use crate::history::{self, Scope};
use crate::internal::InternalPage;
use crate::navigation::{self, Security};
use crate::privacy;
use crate::storage::{self, SessionFile, SessionLoad, SessionTab, SESSION_VERSION};
use crate::store::{PermissionRecord, Store, StoreStatus, MAX_DOWNLOAD_ROWS};
use crate::tabs::{ClosedTab, TabSet};
use crate::ui::{
    self, UiArtworkMode, UiArtworkParam, UiArtworkPreset, UiBlocking, UiBlockingCategory,
    UiBookmark, UiBookmarkEditor, UiConsentCategory, UiDataCounts, UiDiagnostic, UiDownload,
    UiEngine, UiEvent, UiFind, UiHistoryEntry, UiNetworkEntry, UiOmniItem, UiPaletteItem,
    UiPermission, UiPermissionPrompt, UiSiteData, UiState, UiStorage, UiTab, UiWindow,
};

#[cfg(not(target_os = "linux"))]
compile_error!("Altrum Phase 1 implements the Linux (GTK + WebKitGTK) backend only");

const CLOSED_STACK_LIMIT: usize = 25;
const NOTICE_TTL: Duration = Duration::from_secs(7);
const MIN_WIDTH: u32 = 720;
const MIN_HEIGHT: u32 = 480;
/// Maximum number of live tabs (pinned tabs and new-tab pages included).
/// Restored sessions are held to the same bound so nothing is truncated on a
/// normal save; page-opened windows are additionally rate limited per source.
const MAX_TABS: usize = 256;
/// A site may open at most this many new tabs per [`POPUP_WINDOW`].
const POPUP_LIMIT: u32 = 3;
const POPUP_WINDOW: Duration = Duration::from_secs(1);
/// Idle time before a changed session is written to disk while running.
const SESSION_DEBOUNCE: Duration = Duration::from_secs(2);
/// Most rows an internal page list renders in one snapshot (the store accepts
/// this query limit; larger libraries are reachable through search).
const INTERNAL_LIST_LIMIT: usize = 300;
/// Most suggestions the local omnibox returns for one query.
const OMNI_LIMIT: usize = 24;
/// How often a running instance refreshes its heartbeat in the store, so
/// other instances can tell an active download owner from an orphaned row.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
/// Identifier used with WebKitGTK's content filter store.
const FILTER_IDENTIFIER: &str = "altrum-blocking";

fn fallback_header_height(config: &AppConfig) -> u32 {
    let base = match config.density.as_str() {
        "compact" => 74,
        "roomy" => 108,
        _ => 88,
    };
    // Scale gently with font size; the UI replaces this with a real
    // measurement as soon as it reports `ready`.
    let delta = config.font_size as i32 - 13;
    (base + delta * 3).clamp(56, 180) as u32
}

/// Per-source-tab allowance for `window.open` / `target=_blank` requests.
#[derive(Clone, Copy, Debug)]
struct PopupBudget {
    window_start: Instant,
    count: u32,
}

impl PopupBudget {
    fn new(now: Instant) -> Self {
        Self {
            window_start: now,
            count: 0,
        }
    }

    /// Returns true while `source` is under its budget, sliding the window
    /// forward once [`POPUP_WINDOW`] has elapsed.
    fn allow(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.window_start) >= POPUP_WINDOW {
            self.window_start = now;
            self.count = 0;
        }
        if self.count >= POPUP_LIMIT {
            return false;
        }
        self.count += 1;
        true
    }
}

/// Create a WebKit [`WebContext`] rooted at `dir`, restricting the directory
/// to the owner before WebKit creates its cache, cookie and storage files.
fn web_context(dir: std::path::PathBuf) -> (WebContext, Option<String>) {
    match storage::ensure_private_dir(&dir) {
        Ok(()) => (WebContext::new(Some(dir)), None),
        Err(error) => (
            WebContext::new(Some(dir)),
            Some(format!("browser data directory unavailable: {error}")),
        ),
    }
}

/// Smoothed download transfer rate, derived from bridge progress events.
#[derive(Clone, Copy, Debug)]
struct SpeedSample {
    at: Instant,
    bytes: u64,
    bps: u64,
}

pub struct App {
    window: Window,
    fixed: gtk::Fixed,
    chrome: WebView,
    /// Chrome-only WebKit context: holds the `browser:` custom protocol.
    _chrome_ctx: WebContext,
    /// Context shared by every site view; no custom protocols are registered
    /// on it, so untrusted pages cannot resolve `browser://` at all.
    site_ctx: WebContext,
    sink: EventSink,
    views: HashMap<u64, WebView>,
    find_queues: HashMap<u64, FindQueue>,
    /// Process-wide find request id allocator shared with every find session
    /// and validated by every per-WebView `FindQueue`.
    find_ids: RequestIds,
    tabs: TabSet,
    closed: Vec<ClosedTab>,
    overlay: Option<OverlayKind>,
    find: Option<FindSession>,
    config: AppConfig,
    config_warnings: Vec<String>,
    /// Warnings from the current keybinding overrides (kept apart from the
    /// config-file warnings so a keybinding change can refresh just these).
    registry_warnings: Vec<String>,
    notice: Option<String>,
    notice_deadline: Option<Instant>,
    win_w: u32,
    win_h: u32,
    header_h: u32,
    status_h: u32,
    /// Height of the find strip reported by the UI (header excluded).
    find_h: u32,
    chrome_full: bool,
    ui_ready: bool,
    should_exit: bool,
    /// False when the session file on disk is from a newer Altrum or when
    /// another instance holds the profile's session lock; in either case
    /// this instance never overwrites, renames or backs up the session file.
    session_writable: bool,
    /// Keeps the exclusive per-profile session lock alive for the process
    /// lifetime; dropping it (on exit) releases the lock.
    session_lock: Option<storage::SessionLock>,
    /// Exact bytes of the last session written (or `None` before the first
    /// write), used to skip redundant saves.
    last_session_json: Option<String>,
    /// When the session first became dirty after its last save.
    session_dirty_since: Option<Instant>,
    popup_budget: HashMap<u64, PopupBudget>,

    // --- Phase 2: persistence, internal pages, productivity ----------------
    /// SQLite store for history, bookmarks and downloads. `None` when the
    /// database is incompatible or unavailable for this run; everything else
    /// keeps working without persistence.
    store: Option<Store>,
    store_status: StoreStatus,
    /// WebKitGTK download bridge (hooked on the site context before any site
    /// view is built).
    downloads: DownloadBridge,
    /// Per-download transfer-rate samples while a download is active.
    download_speeds: HashMap<i64, SpeedSample>,
    /// Shared keyboard shortcut registry driving native views, the chrome
    /// keymap, help, menus and the palette.
    registry: Rc<RefCell<Registry>>,
    /// Search box contents of the active internal page.
    internal_query: String,
    /// Draft in the bookmark editor overlay, when it is open.
    bookmark_editor: Option<UiBookmarkEditor>,
    /// Query of the omnibox suggestions currently in the snapshot.
    omni_query: String,
    /// Last history URL recorded for each tab (used to detect same-document
    /// navigations that revisit the same address).
    last_recorded: HashMap<u64, String>,
    /// URL whose certificate failed for a tab. WebKit first emits a stale
    /// `load-finished` for the previous document and then commits its own
    /// error page for the failed URL; this marker keeps both from being
    /// treated as committed pages or written to history.
    cert_failures: HashMap<u64, String>,

    // --- Phase 3: privacy, permissions, blocking ---------------------------
    /// True when this process is a private window ('altrum --private').
    private: bool,
    /// Instance id registered in the store's 'instances' table; empty when
    /// this process is a private window (it owns no persistent downloads).
    instance_id: String,
    /// True while this instance is registered in the 'instances' table.
    instance_registered: bool,
    /// Next heartbeat time for the instance registration.
    heartbeat_at: Option<Instant>,
    /// Pending website permission requests shared with every site view.
    permissions: PendingPermissions,
    /// Queued permission prompts per tab; the front of the active tab's
    /// queue is the prompt on screen.
    permission_prompts: HashMap<u64, VecDeque<UiPermissionPrompt>>,
    /// Stored "always" decisions, or in a private window the decisions made
    /// for the lifetime of this window only.
    permissions_cache: Vec<PermissionRecord>,
    /// True while permissions_cache reflects a successful database read
    /// (or belongs to a private window, whose decisions are memory-only by
    /// design). A failed refresh clears the cache and leaves this false, so
    /// no stored grant is honoured until the database can be read again.
    permissions_verified: bool,
    /// Document generation counter for each tab's site view, shared with the
    /// permission handler installed on that view. Bumped whenever the tab
    /// commits a new main-frame document, so permission requests and prompts
    /// from the replaced document become stale even at the same origin.
    document_epochs: HashMap<u64, DocumentEpoch>,
    /// In-memory log of outbound requests Altrum itself initiates.
    network_log: RefCell<NetworkLog>,
    /// Website data manager of the site context (cookies, cache, storage).
    site_data: Option<WebsiteDataManager>,
    /// Compiled WebKitGTK content filter for the current blocking plan.
    content_filter: ContentFilter,
    /// Blocking plan currently compiled into 'content_filter'.
    blocking_plan: blocking::BlockingPlan,
    /// Why the compiled filter differs from the configured plan (empty when
    /// they agree); shown in the settings dashboard.
    blocking_note: String,
    /// Website data listing for the settings dashboard.
    website_data: Vec<UiSiteData>,
    website_data_pending: bool,
    /// Local diagnostic reports found at startup or generated this session.
    diagnostics: Vec<consent::DiagnosticFile>,
    /// Original http:// URL for a tab upgraded by HTTPS-first, kept so a
    /// connection failure can retry it. Never used to downgrade after a TLS
    /// certificate error.
    https_fallback: HashMap<u64, String>,
    /// True while the clear-on-exit website-data clear is in flight.
    clearing_on_exit: bool,
    /// Shared/exclusive lock holder deciding which normal window is the last
    /// one for clear-on-exit. None for private windows and when coordination
    /// could not be established (the reason is kept in exit_coord_error).
    exit_coord: Option<storage::ExitCoordinator>,
    /// Why exit coordination is unavailable for this run, if it is.
    exit_coord_error: Option<String>,
}

/// Height used for the find strip until the UI reports its measured height.
const FIND_H_DEFAULT: u32 = 128;
const FIND_H_RANGE: std::ops::RangeInclusive<u32> = 40..=600;

/// Entry point used by `main`. Sets up the window and runs the Tao loop.
pub fn run() -> Result<(), String> {
    // A private window is a separate process started with --private (from
    // Ctrl+Shift+N or the palette). It shares no WebKit session state with
    // normal windows and never writes history, session or download rows.
    let private = std::env::args().any(|arg| arg == "--private");
    let config_path = config::config_path();
    let (config, config_warnings) = AppConfig::load_or_create(&config_path);

    // tao panics inside GTK if there is no display; initialise first so a
    // headless or misconfigured session gets one plain error message instead.
    gtk::init().map_err(|error| {
        format!("could not open a display (check DISPLAY or WAYLAND_DISPLAY): {error}")
    })?;

    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let sink = EventSink::new(event_loop.create_proxy());

    let native_decorations = std::env::var_os("ALTRUM_NATIVE_DECORATIONS")
        .or_else(|| std::env::var_os("BOWSER_NATIVE_DECORATIONS"))
        .map(|value| value == "1")
        .unwrap_or(false);

    let window = WindowBuilder::new()
        .with_title(if private {
            "altrum — private"
        } else {
            "altrum"
        })
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(MIN_WIDTH as f64, MIN_HEIGHT as f64))
        .with_decorations(native_decorations)
        .build(&event_loop)
        .map_err(|error| format!("could not create window: {error}"))?;

    let fixed = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let fixed = browser::canvas();
        let vbox = window
            .default_vbox()
            .ok_or_else(|| "window has no GTK container".to_string())?;
        vbox.pack_start(&fixed, true, true, 0);
        fixed.show_all();
        fixed
    };

    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<u32>(scale);
    let win_w = size.width.max(1);
    let win_h = size.height.max(1);

    // WebKit storage lives under Altrum's data directory in two separate
    // contexts. Only the chrome context registers the `browser:` custom
    // protocol; site views share the other one, which has no custom schemes.
    // Cookies, cache and local storage for sites therefore persist in
    // `$XDG_DATA_HOME/altrum/webkit/sites` (see README.md).
    // Join the profile's normal-instance set before starting WebKit. Private
    // windows neither hold this lock nor count as a normal window. If the last
    // closing window is still clearing data, this blocks here until it exits.
    let (exit_coord, exit_coord_error) = if private {
        (None, None)
    } else {
        match storage::ExitCoordinator::acquire(
            &storage::exit_lock_path(),
            &storage::exit_close_gate_path(),
            &storage::exit_pending_path(),
        ) {
            Ok(coordinator) => (Some(coordinator), None),
            Err(error) => {
                eprintln!("altrum: clear-on-exit coordination unavailable: {error}");
                (None, Some(error))
            }
        }
    };

    let webkit_root = storage::app_data_dir().join("webkit");
    let (mut chrome_ctx, chrome_ctx_error) = web_context(webkit_root.join("chrome"));
    let (mut site_ctx, site_ctx_error) = web_context(webkit_root.join("sites"));
    let startup_error = chrome_ctx_error.or(site_ctx_error);

    // Website data manager of the shared site context: cookie policy, ITP,
    // listings and clearing all go through it.
    let site_data = browser::site_data_manager(&fixed, &mut site_ctx);
    if let Some(manager) = &site_data {
        browser::apply_cookie_policy(manager, &config.privacy.cookie_policy, config.privacy.itp);
    }

    // Browser-managed data (history, bookmarks, downloads) lives in one SQLite
    // database beside — and separate from — WebKit's own `webkit/` tree.
    let (store, store_status) = Store::open(&storage::db_path());

    // Register this instance before any download row can be created and
    // before startup housekeeping decides which rows are orphaned. The id is
    // unique per process (pid plus start nanoseconds); private windows own no
    // persistent rows and stay unregistered.
    let instance_id = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    );
    let mut instance_registered = false;
    if !private {
        if let Some(store) = &store {
            let token = crate::store::process_start_token(std::process::id());
            match store.register_instance(
                &instance_id,
                std::process::id(),
                &token,
                history::now_unix(),
            ) {
                Ok(()) => instance_registered = true,
                Err(error) => eprintln!("altrum: could not register instance: {error}"),
            }
        }
    }

    // The download bridge owns destinations and download rows. A private
    // window passes no store, so every download there is ephemeral.
    let downloads = DownloadBridge::new(sink.clone(), if private { None } else { store.clone() });
    downloads.set_owner(&instance_id);
    downloads.set_settings(config.downloads.ask, config.downloads.effective_dir());

    // One shortcut registry for native key handlers, the chrome keymap, help,
    // menus and the palette.
    let (registry, registry_warnings) = Registry::from_overrides(&config.keybindings);

    // The chrome starts full-window (new-tab page). It is shrunk to the header
    // strip once a site tab is active and no overlay is open.
    let chrome = browser::build_chrome(&fixed, win_w, win_h, sink.clone(), &mut chrome_ctx)?;

    let header_h = fallback_header_height(&config);
    let status_h = 20;
    let initial_plan = blocking::build_plan(&config.blocking);
    // Fail closed at startup too: a failed read leaves the cache empty and
    // unverified; it is never treated as "no restrictions" or as whatever an
    // earlier read returned.
    let (permissions_cache, permissions_verified) = if private {
        (Vec::new(), true)
    } else {
        match store.as_ref() {
            Some(store) => match store.list_permissions() {
                Ok(records) => (records, true),
                Err(error) => {
                    eprintln!(
                        "altrum: could not read stored permission decisions: {error}; stored grants are not honoured until the database can be read"
                    );
                    (Vec::new(), false)
                }
            },
            // No store this run: there are no stored decisions to honour.
            None => (Vec::new(), true),
        }
    };

    let mut app = App {
        window,
        fixed,
        chrome,
        _chrome_ctx: chrome_ctx,
        site_ctx,
        sink,
        views: HashMap::new(),
        find_queues: HashMap::new(),
        find_ids: RequestIds::new(),
        tabs: TabSet::new(),
        closed: Vec::new(),
        overlay: None,
        find: None,
        config,
        config_warnings,
        registry_warnings,
        notice: None,
        notice_deadline: None,
        win_w,
        win_h,
        header_h,
        status_h,
        find_h: FIND_H_DEFAULT,
        chrome_full: true,
        ui_ready: false,
        should_exit: false,
        session_writable: !private,
        session_lock: None,
        last_session_json: None,
        session_dirty_since: None,
        popup_budget: HashMap::new(),
        store,
        store_status,
        downloads,
        download_speeds: HashMap::new(),
        registry: Rc::new(RefCell::new(registry)),
        internal_query: String::new(),
        bookmark_editor: None,
        omni_query: String::new(),
        last_recorded: HashMap::new(),
        cert_failures: HashMap::new(),
        private,
        instance_id,
        instance_registered,
        heartbeat_at: if private {
            None
        } else {
            Some(Instant::now() + HEARTBEAT_INTERVAL)
        },
        permissions: PendingPermissions::new(),
        permission_prompts: HashMap::new(),
        permissions_cache,
        permissions_verified,
        document_epochs: HashMap::new(),
        network_log: RefCell::new(NetworkLog::new()),
        site_data,
        content_filter: ContentFilter::new(),
        blocking_plan: initial_plan,
        blocking_note: String::new(),
        website_data: Vec::new(),
        website_data_pending: false,
        diagnostics: consent::list_diagnostics(),
        https_fallback: HashMap::new(),
        clearing_on_exit: false,
        exit_coord,
        exit_coord_error,
    };
    app.apply_initial_privacy();
    app.startup_persistence();
    if let Some(message) = startup_error {
        app.set_notice(message);
    }
    app.restore_or_new();

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                // Woken by the ControlFlow::WaitUntil deadline set below: a
                // notice may have expired and/or a debounced session save is
                // due.
                app.on_deadline();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => app.request_close(),
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => app.handle_resize(size),
            Event::UserEvent(user_event) => app.handle_event(user_event),
            Event::LoopDestroyed => {
                // Normally already saved on CloseRequested; this covers a
                // window destroyed by the display server.
                if !app.should_exit {
                    app.save_session(true);
                }
                app.shutdown_instance();
            }
            _ => {}
        }

        if app.should_exit {
            *control_flow = ControlFlow::Exit;
        } else if let Some(deadline) = app.next_deadline() {
            *control_flow = ControlFlow::WaitUntil(deadline);
        }
    });
}

impl App {
    // --- persistence ---------------------------------------------------------

    /// Database housekeeping done once at startup: interrupted downloads are
    /// marked, bounded history tables are pruned and the store's status is
    /// surfaced as a notice when it needs the user's attention.
    fn startup_persistence(&mut self) {
        // A private window only reads bookmarks; it never runs housekeeping
        // on shared rows and never writes to the database.
        if !self.private {
            if let Some(store) = self.store.clone() {
                let now = history::now_unix();
                if let Err(error) = store.mark_interrupted_downloads(now) {
                    eprintln!("altrum: could not mark interrupted downloads: {error}");
                }
                if let Err(error) = store.prune_downloads(MAX_DOWNLOAD_ROWS) {
                    eprintln!("altrum: could not prune download history: {error}");
                }
            }
            self.prune_history();
        }
        if let Some(message) = self.store_status.notice() {
            self.set_notice(message);
        }
    }

    // --- privacy, consent and instance lifecycle -----------------------------

    /// Compile the configured content-blocking rules once at startup and
    /// apply the cookie policy. Nothing is fetched: the rules ship with
    /// Altrum and only WebKitGTK's compiled form is cached.
    fn apply_initial_privacy(&mut self) {
        if let Some(manager) = &self.site_data {
            browser::apply_cookie_policy(
                manager,
                &self.config.privacy.cookie_policy,
                self.config.privacy.itp,
            );
        }
        if self.blocking_plan.active {
            if let Some(json) = self.blocking_plan.json.clone() {
                let fingerprint = self.blocking_plan.fingerprint.clone();
                if let Err(error) =
                    self.content_filter
                        .install(FILTER_IDENTIFIER, &json, &fingerprint)
                {
                    self.blocking_note = format!("Content filter could not be compiled: {error}");
                    eprintln!("altrum: {}", self.blocking_note);
                }
            }
        } else {
            self.content_filter.uninstall();
        }
    }

    /// Forget this instance's registration and settle any download rows it
    /// still owns. Safe to call more than once (loop teardown calls it after
    /// a normal close).
    fn shutdown_instance(&mut self) {
        self.permissions.deny_all();
        if self.private || !self.instance_registered {
            return;
        }
        self.instance_registered = false;
        if let Some(store) = self.store.clone() {
            let now = history::now_unix();
            if let Err(error) = store.interrupt_owned_downloads(&self.instance_id, now) {
                eprintln!("altrum: could not settle owned downloads: {error}");
            }
            if let Err(error) = store.unregister_instance(&self.instance_id) {
                eprintln!("altrum: could not unregister instance: {error}");
            }
        }
    }

    /// Keep this window open after a close step failed, and re-join the
    /// normal-instance set so other windows still see a live normal window.
    fn rejoin_after_failed_close(
        &mut self,
        mut coordinator: storage::ExitCoordinator,
        notice: String,
    ) {
        match coordinator.reacquire_shared() {
            Ok(()) => {
                self.exit_coord = Some(coordinator);
                self.set_notice(notice);
            }
            Err(error) => {
                self.exit_coord = None;
                self.exit_coord_error = Some(error.clone());
                self.set_notice(format!(
                    "{notice} Clear-on-exit coordination is now unavailable ({error}); the window remains open."
                ));
            }
        }
    }

    /// Window close requested.
    ///
    /// A private window just exits. A normal window closes immediately unless
    /// a clear-on-exit is owed: either this window has clear_on_exit on, or an
    /// earlier closing normal window recorded a pending clear. Only the LAST
    /// normal window clears (see storage::ExitCoordinator); an earlier one
    /// leaves a pending marker and exits, so data still used by another window
    /// is not cleared under it. If the clear fails, the window stays open with
    /// the engine's error instead of exiting as though deletion succeeded.
    fn request_close(&mut self) {
        if self.private {
            self.finish_exit();
            return;
        }
        if self.clearing_on_exit {
            return;
        }
        let Some(mut coordinator) = self.exit_coord.take() else {
            let pending_marker = std::fs::metadata(storage::exit_pending_path()).is_ok();
            if self.config.privacy.clear_on_exit || pending_marker {
                let reason = self
                    .exit_coord_error
                    .clone()
                    .unwrap_or_else(|| "exit coordination is unavailable".into());
                self.set_notice(format!(
                    "could not verify whether another Altrum window is using this profile ({reason}); the window stays open so data is not cleared while another window may still use it. Turn off clear-on-exit to close this window without clearing."
                ));
                return;
            }
            self.finish_exit();
            return;
        };

        // Serialise the close decision. A second window closing at the same
        // moment waits here until the first has either exited or begun clear.
        let gate = match coordinator.lock_gate() {
            Ok(gate) => gate,
            Err(error) => {
                let notice = format!(
                    "could not coordinate clear-on-exit ({error}); the window stays open so data is not cleared while another window may still use it."
                );
                self.rejoin_after_failed_close(coordinator, notice);
                return;
            }
        };

        let is_last = match coordinator.try_become_last() {
            Ok(value) => value,
            Err(error) => {
                let notice = format!(
                    "could not check whether another Altrum window is open ({error}); the window stays open so data is not cleared while another window may still use it."
                );
                self.rejoin_after_failed_close(coordinator, notice);
                return;
            }
        };

        if !is_last {
            // Another normal window is still open. Record this window's clear
            // request (if any) for the last window, then exit without clearing.
            if self.config.privacy.clear_on_exit {
                if let Err(error) = coordinator.mark_pending() {
                    let notice = format!(
                        "could not record the clear-on-exit request ({error}); the window stays open so the request is not lost."
                    );
                    self.rejoin_after_failed_close(coordinator, notice);
                    return;
                }
            }
            drop(gate);
            self.exit_coord = None;
            self.finish_exit();
            return;
        }

        // This is the last normal window: no other normal window holds the
        // lock, and new instances wait on it until this one exits or re-joins.
        let pending = match coordinator.has_pending() {
            Ok(value) => value,
            Err(error) => {
                let notice = format!(
                    "could not check for a pending clear-on-exit request ({error}); the window stays open."
                );
                self.rejoin_after_failed_close(coordinator, notice);
                return;
            }
        };
        if !pending && !self.config.privacy.clear_on_exit {
            drop(gate);
            self.exit_coord = None;
            self.finish_exit();
            return;
        }

        // Write the marker before clearing: if the process dies mid-clear, the
        // next last-window close still knows a clear is owed.
        if let Err(error) = coordinator.mark_pending() {
            let notice = format!(
                "could not record the pending clear-on-exit request ({error}); the window stays open."
            );
            self.rejoin_after_failed_close(coordinator, notice);
            return;
        }
        let Some(manager) = self.site_data.clone() else {
            let notice = "website data manager is unavailable, so cookies, cache and site storage were not cleared; the window stays open.".to_string();
            self.rejoin_after_failed_close(coordinator, notice);
            return;
        };

        // Drop the gate now; the exclusive lock in the coordinator keeps new
        // instances waiting until the clear finishes and this window exits.
        drop(gate);
        self.exit_coord = Some(coordinator);
        self.clearing_on_exit = true;
        self.set_notice("clearing cookies, cache and site storage before exit…");
        browser::clear_website_data(&manager, WebsiteDataTypes::ALL, "exit", self.sink.clone());
    }

    fn finish_exit(&mut self) {
        self.save_session(true);
        self.shutdown_instance();
        self.should_exit = true;
    }

    /// Delete history older than the configured retention period (a
    /// retention of 0 days keeps history until it is cleared manually).
    fn prune_history(&mut self) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let Some(cutoff) =
            history::retention_cutoff(history::now_unix(), self.config.history.retention_days)
        else {
            return;
        };
        if let Err(error) = store.prune_history(cutoff, Scope::Normal) {
            eprintln!("altrum: could not prune history: {error}");
        }
    }

    /// Record a committed main-frame web navigation in history. Only plain
    /// http(s) URLs without the new-tab page and without credentials are
    /// stored; private-scope recording can be added by passing `Scope::Private`
    /// (all readers filter by scope).
    fn record_history(&mut self, tab_id: u64, url: &str) {
        if self.private || !self.config.history.enabled {
            return;
        }
        let Some(store) = self.store.clone() else {
            return;
        };
        let Some(tab) = self.tabs.get(tab_id) else {
            return;
        };
        if !tab.is_site() {
            return;
        }
        // CertError pages and TLS failures are never history entries.
        if tab.security == Security::CertError {
            return;
        }
        let Some(clean_url) = history::normalize_url(url) else {
            return;
        };
        let title = history::normalize_title(&tab.title);
        let title = if title.is_empty() {
            history::fallback_title(&clean_url)
        } else {
            title
        };
        let now = history::now_unix();
        match store.record_visit(&clean_url, &title, Scope::Normal, now) {
            Ok(_) => {
                self.last_recorded.insert(tab_id, clean_url);
                self.prune_history();
            }
            Err(error) => eprintln!("altrum: could not record history: {error}"),
        }
    }

    /// WebKit can finish a load before it reports the document title, so a
    /// fast page is first stored under its domain fallback. When the real
    /// title arrives for the page this tab just recorded, update that row.
    fn refresh_history_title(&mut self, tab_id: u64) {
        if self.private || !self.config.history.enabled {
            return;
        }
        let Some(store) = self.store.clone() else {
            return;
        };
        let Some(tab) = self.tabs.get(tab_id) else {
            return;
        };
        if !tab.is_site() || tab.security == Security::CertError {
            return;
        }
        let Some(clean_url) = history::normalize_url(&tab.url) else {
            return;
        };
        // Only the visit recorded for this tab's current document is touched;
        // a title for some other URL must never rewrite older history.
        if self.last_recorded.get(&tab_id) != Some(&clean_url) {
            return;
        }
        let title = history::normalize_title(&tab.title);
        if title.is_empty() {
            return;
        }
        if let Err(error) = store.update_history_title(&clean_url, &title, Scope::Normal) {
            eprintln!("altrum: could not update history title: {error}");
        }
    }

    // --- startup and session -------------------------------------------------

    fn restore_or_new(&mut self) {
        // A private window never restores, locks or writes the session file.
        if self.private || !self.config.behavior.restore_session {
            self.tabs.add_newtab();
            return;
        }
        // One writer per profile: take the advisory lock before touching the
        // session file. A second instance on the same profile may still read
        // the session (writes are atomic replacements, so a reader always sees
        // a complete file) but must not save, rename or move anything aside.
        let owns_session = match storage::SessionLock::try_acquire(&storage::session_lock_path()) {
            Ok(Some(lock)) => {
                self.session_lock = Some(lock);
                true
            }
            Ok(None) => {
                self.session_writable = false;
                self.set_notice(
                    "another Altrum is using this profile's session; tabs in this window will not be saved",
                );
                false
            }
            Err(error) => {
                self.session_writable = false;
                self.set_notice(format!(
                    "could not lock the session file ({error}); tabs in this window will not be saved"
                ));
                false
            }
        };
        let path = storage::session_path();
        match SessionFile::load(&path) {
            SessionLoad::Missing => {}
            SessionLoad::Loaded { session, notes } => {
                let ids: Vec<u64> = session
                    .tabs
                    .iter()
                    .map(|tab| {
                        self.tabs.add_page(
                            &tab.url,
                            tab.title.as_deref().unwrap_or(""),
                            tab.pinned,
                            tab.zoom.unwrap_or(1.0),
                        )
                    })
                    .collect();
                if !ids.is_empty() {
                    let active = ids
                        .get(session.active.min(ids.len() - 1))
                        .copied()
                        .unwrap_or(ids[0]);
                    self.tabs.activate(active);
                    // Background tabs have no engine view until first
                    // activation, so they must not show a loading spinner.
                    self.tabs.settle_background_loads(active);
                }
                if !notes.is_empty() {
                    self.set_notice(format!(
                        "session restored with changes: {}",
                        notes.join("; ")
                    ));
                }
                if !ids.is_empty() {
                    return;
                }
            }
            SessionLoad::Failed {
                message,
                incompatible: true,
            } => {
                // A session from a newer Altrum may contain state this version
                // does not understand. Keep it untouched: saving over it would
                // silently destroy that state.
                self.session_writable = false;
                self.set_notice(format!(
                    "session file was created by a newer Altrum ({message}); it was left untouched and will not be overwritten"
                ));
            }
            SessionLoad::Failed { message, .. } => {
                if !owns_session {
                    // Another instance owns this profile's files; leave the
                    // session path exactly as it is.
                    self.set_notice(format!(
                        "session file was not usable ({message}); starting fresh, the file was left untouched because another Altrum is using this profile"
                    ));
                } else {
                    // Unreadable or malformed: keep the bytes for inspection
                    // rather than silently overwriting them. An existing
                    // backup is never overwritten; the next free name is used.
                    match storage::move_aside(&path) {
                        Ok(backup) => self.set_notice(format!(
                            "session file was not usable ({message}); starting fresh, old file kept as {}",
                            backup.display()
                        )),
                        Err(error) => {
                            // Could not back it up: do not overwrite it either.
                            self.session_writable = false;
                            self.set_notice(format!(
                                "session file was not usable ({message}); starting fresh, old file could not be moved aside ({error}) and will not be overwritten"
                            ));
                        }
                    }
                }
            }
        }
        self.tabs.add_newtab();
    }

    /// Build the session snapshot without touching the filesystem.
    fn build_session(&self) -> SessionFile {
        let active_id = self.tabs.active_id();
        let mut tabs = Vec::new();
        let mut active = 0usize;
        for tab in self.tabs.tabs() {
            // Only plain http(s) pages are persisted; credentials embedded in
            // the URL are stripped before anything is written.
            let Some(url) = privacy::session_url(&tab.url) else {
                continue;
            };
            if Some(tab.id) == active_id {
                active = tabs.len();
            }
            let title = tab.title.trim();
            tabs.push(SessionTab {
                url,
                title: (!title.is_empty()).then(|| title.to_string()),
                pinned: tab.pinned,
                zoom: Some(tab.zoom),
            });
        }
        SessionFile {
            version: SESSION_VERSION,
            active,
            tabs,
        }
        .sanitized()
    }

    /// Write the session if `force` or if it changed since the last write.
    /// Never overwrites a session file from a newer Altrum, and writes nothing
    /// when `restore_session` is off.
    fn save_session(&mut self, force: bool) {
        self.session_dirty_since = None;
        if !self.config.behavior.restore_session || !self.session_writable {
            return;
        }
        let session = self.build_session();
        let json = match session.to_json() {
            Ok(json) => json,
            Err(error) => {
                eprintln!("altrum: could not save session: {error}");
                return;
            }
        };
        if !force && self.last_session_json.as_deref() == Some(json.as_str()) {
            return;
        }
        match storage::write_atomic(&storage::session_path(), json.as_bytes()) {
            Ok(()) => self.last_session_json = Some(json),
            Err(error) => {
                eprintln!("altrum: could not save session: {error}");
                self.set_notice(format!("could not save session: {error}"));
            }
        }
    }

    /// Mark the session as changed; it will be written after a short idle
    /// period and again (unconditionally) when the window closes.
    fn touch_session(&mut self) {
        if self.private || !self.session_writable {
            return;
        }
        if self.session_dirty_since.is_none() {
            self.session_dirty_since = Some(Instant::now());
        }
    }

    fn session_deadline(&self) -> Option<Instant> {
        self.session_dirty_since
            .map(|since| since + SESSION_DEBOUNCE)
    }

    /// Earliest instant the event loop needs to wake up for.
    fn next_deadline(&self) -> Option<Instant> {
        [
            self.notice_deadline,
            self.session_deadline(),
            self.heartbeat_at,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn on_deadline(&mut self) {
        self.clear_expired_notice();
        if let Some(deadline) = self.session_deadline() {
            if Instant::now() >= deadline {
                self.save_session(false);
            }
        }
        if let Some(at) = self.heartbeat_at {
            if Instant::now() >= at {
                self.heartbeat_at = Some(Instant::now() + HEARTBEAT_INTERVAL);
                if self.instance_registered {
                    if let Some(store) = &self.store {
                        if let Err(error) =
                            store.heartbeat_instance(&self.instance_id, history::now_unix())
                        {
                            eprintln!("altrum: could not refresh instance heartbeat: {error}");
                        }
                    }
                }
            }
        }
    }

    // --- geometry and UI snapshots ------------------------------------------

    fn handle_resize(&mut self, size: PhysicalSize<u32>) {
        let logical = size.to_logical::<u32>(self.window.scale_factor());
        if logical.width == 0 || logical.height == 0 {
            return; // minimized or mid-transition
        }
        if logical.width == self.win_w && logical.height == self.win_h {
            return;
        }
        self.win_w = logical.width;
        self.win_h = logical.height;
        self.apply_layout();
        self.push_state();
    }

    /// Size the chrome WebView and every site WebView for the current state.
    fn apply_layout(&mut self) {
        let active_id = self.tabs.active_id();
        let active_is_site = self.tabs.active().map(|tab| tab.is_site()).unwrap_or(false);
        // Find is the one overlay that does not cover the page: on a site tab
        // the chrome view shrinks to header + find strip and the site view is
        // pushed down below it, so highlights stay visible while typing.
        let find_strip = active_is_site && self.overlay == Some(OverlayKind::Find);
        let full = !active_is_site || (self.overlay.is_some() && !find_strip);
        let win_w = self.win_w.max(1);
        let win_h = self.win_h.max(1);
        let top = if find_strip {
            self.header_h.saturating_add(self.find_h).min(win_h)
        } else {
            self.header_h.min(win_h)
        };

        if full {
            if !self.chrome_full {
                browser::raise_chrome(&self.fixed, &self.chrome);
            }
            browser::set_bounds(&self.chrome, 0, 0, win_w, win_h);
        } else {
            browser::set_bounds(&self.chrome, 0, 0, win_w, top);
        }
        self.chrome_full = full;

        let content_h = win_h.saturating_sub(top).max(1);
        for (id, view) in &self.views {
            let visible = self.ui_ready && !full && Some(*id) == active_id;
            browser::set_bounds(view, 0, top as i32, win_w, content_h);
            browser::set_visible(view, visible);
        }
    }

    /// The UI measured its find strip. Only layout depends on it, and only
    /// while find is open on a site tab.
    fn set_find_height(&mut self, height: u32) {
        let height = height.clamp(*FIND_H_RANGE.start(), *FIND_H_RANGE.end());
        if self.find_h == height {
            return;
        }
        self.find_h = height;
        if self.overlay == Some(OverlayKind::Find) {
            self.apply_layout();
        }
    }

    fn push_state(&self) {
        if !self.ui_ready {
            return;
        }
        let state = self.build_state();
        ui::push_state(&self.chrome, &state);
    }

    fn build_state(&self) -> UiState {
        let active_id = self.tabs.active_id();
        let tabs = self
            .tabs
            .tabs()
            .iter()
            .enumerate()
            .map(|(index, tab)| UiTab {
                id: tab.id,
                key: (index + 1).to_string(),
                order: index,
                title: tab.display_title(),
                url: tab.url.clone(),
                display_url: navigation::pretty_url(&tab.url),
                domain: navigation::domain_of(&tab.url),
                loading: tab.loading,
                pinned: tab.pinned,
                is_newtab: tab.is_newtab(),
                is_internal: tab.is_internal(),
                internal: tab.internal.map(|page| page.slug().to_string()),
                can_go_back: tab.can_go_back,
                can_go_forward: tab.can_go_forward,
                zoom_pct: (tab.zoom * 100.0).round() as u32,
                security: tab.security.label().to_string(),
                active: Some(tab.id) == active_id,
            })
            .collect();
        let internal_page = self.tabs.active().and_then(|tab| tab.internal);
        let (history, bookmarks, downloads) = self.internal_rows(internal_page);
        let bookmark_editor = if self.overlay == Some(OverlayKind::Bookmark) {
            self.bookmark_editor.clone()
        } else {
            None
        };
        let palette = if self.overlay == Some(OverlayKind::Palette) {
            self.palette_items()
        } else {
            Vec::new()
        };
        let omnibox = if self.overlay == Some(OverlayKind::Omnibox) {
            self.omni_items(&self.omni_query)
        } else {
            Vec::new()
        };
        // `try_borrow`: a native key handler never runs while a snapshot is
        // built, but borrowing defensively keeps this infallible.
        let keymap = self
            .registry
            .try_borrow()
            .map(|registry| registry.ui_bindings())
            .unwrap_or_default();
        let content_h = self.win_h.saturating_sub(self.header_h);
        // Dashboard lists are only filled while the settings page is on
        // screen, so a snapshot never carries them during normal browsing.
        let settings_active = internal_page == Some(InternalPage::Settings);
        let consent: Vec<UiConsentCategory> = consent::category_states(&self.config.consent)
            .into_iter()
            .map(|state| UiConsentCategory {
                allowed: state.authorized == "enabled by user",
                id: state.id.to_string(),
                label: state.label.to_string(),
                description: state.description.to_string(),
                recipient: state.recipient.to_string(),
                retention: state.retention.to_string(),
                enabled: state.enabled,
                state: state.authorized.to_string(),
                remote_suggestion: state.remote_suggestion,
            })
            .collect();
        let network_log: Vec<UiNetworkEntry> = if settings_active {
            self.network_log
                .borrow()
                .entries()
                .into_iter()
                .map(|entry| UiNetworkEntry {
                    at: entry.at,
                    initiator: entry.initiator,
                    destination: entry.destination,
                    purpose: entry.purpose,
                    data: entry.data,
                    context: entry.context,
                    outcome: entry.outcome,
                })
                .collect()
        } else {
            Vec::new()
        };
        let network_notes: Vec<String> = NetworkLog::visibility_notes()
            .iter()
            .map(|note| note.to_string())
            .collect();
        let permissions: Vec<UiPermission> = if settings_active {
            self.permissions_cache
                .iter()
                .map(|record| UiPermission {
                    origin: record.origin.clone(),
                    kind: record.kind.clone(),
                    label: browser::permission_label(&record.kind).to_string(),
                    decision: record.decision.clone(),
                    updated_at: record.updated_at,
                })
                .collect()
        } else {
            Vec::new()
        };
        let permission_prompt = self
            .active_permission_prompt()
            .map(|prompt| UiPermissionPrompt {
                id: prompt.id,
                document: prompt.document,
                origin: prompt.origin.clone(),
                kinds: prompt.kinds.clone(),
                labels: prompt
                    .kinds
                    .iter()
                    .map(|kind| browser::permission_label(kind).to_string())
                    .collect(),
                tab_title: self
                    .tabs
                    .active()
                    .map(|tab| tab.display_title())
                    .unwrap_or_default(),
            });
        let blocking_status = blocking::status(&self.config.blocking);
        let blocking_flags = blocking::active_flags(&self.config.blocking);
        let filter_active = self.content_filter.is_active();
        // `blocking_plan` describes the rules that are actually compiled: it
        // is only replaced after a successful compile. When a requested
        // change failed to compile, the settings page must say so instead of
        // presenting the rejected rules as active.
        let applied = &self.blocking_plan;
        let using_previous =
            filter_active && applied.active && applied.fingerprint != blocking_status.fingerprint;
        let compiled_active = filter_active && applied.active;
        let blocking_note = if !self.blocking_note.is_empty() {
            if using_previous {
                format!(
                    "{} The previous rules are still in effect ({} local rules, preset “{}”); the requested preset “{}” is not applied.",
                    self.blocking_note, applied.rule_count, applied.preset, blocking_status.preset
                )
            } else if !filter_active && blocking_status.active {
                format!("{} No rules are in effect.", self.blocking_note)
            } else {
                self.blocking_note.clone()
            }
        } else if blocking_status.active && !filter_active {
            "Blocking is selected but no compiled filter is active; rules were not applied."
                .to_string()
        } else if !blocking_status.enabled || !blocking_status.active {
            "Content blocking is off: no filter is applied.".to_string()
        } else {
            blocking_status.note.to_string()
        };
        let (shown_preset, shown_rules) = if compiled_active {
            (applied.preset.clone(), applied.rule_count)
        } else {
            (blocking_status.preset.clone(), 0)
        };
        let applied_categories: &[&'static str] = if compiled_active {
            &applied.categories
        } else {
            &[]
        };
        let blocking = UiBlocking {
            enabled: blocking_status.enabled,
            preset: shown_preset,
            active: compiled_active,
            rule_count: shown_rules,
            blocked_count_available: blocking_status.blocked_count_available,
            note: blocking_note,
            exceptions: blocking_status.exceptions.clone(),
            categories: blocking_status
                .all_categories
                .iter()
                .enumerate()
                .map(|(index, category)| UiBlockingCategory {
                    id: category.id.to_string(),
                    label: category.label.to_string(),
                    description: category.description.to_string(),
                    rules: category.rules,
                    active: applied_categories.contains(&category.label),
                    enabled: blocking_flags.get(index).copied().unwrap_or(false),
                })
                .collect(),
        };
        let website_data: Vec<UiSiteData> = if settings_active {
            self.website_data
                .iter()
                .map(|site| UiSiteData {
                    name: site.name.clone(),
                    size: site.size,
                    kinds: site.kinds.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let diagnostics: Vec<UiDiagnostic> = if settings_active {
            self.diagnostics
                .iter()
                .map(|file| UiDiagnostic {
                    name: file.name.clone(),
                    size: file.size,
                    modified_at: file.modified_at,
                    readable: file.readable,
                    summary: file.summary.clone().unwrap_or_default(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let artwork_modes: Vec<UiArtworkMode> = if settings_active {
            artwork::MODES
                .iter()
                .map(|mode| UiArtworkMode {
                    id: mode.id.to_string(),
                    label: mode.label.to_string(),
                    category: mode.category.to_string(),
                    description: mode.description.to_string(),
                    params: mode
                        .params
                        .iter()
                        .map(|param| UiArtworkParam {
                            key: artwork::param_key(mode.id, param.id),
                            id: param.id.to_string(),
                            label: param.label.to_string(),
                            min: param.min,
                            max: param.max,
                            default: param.default,
                            step: param.step,
                        })
                        .collect(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let artwork_presets: Vec<UiArtworkPreset> = if settings_active {
            artwork::PRESETS
                .iter()
                .map(|preset| UiArtworkPreset {
                    id: preset.id.to_string(),
                    label: preset.label.to_string(),
                    description: preset.description.to_string(),
                    mode: preset.mode.to_string(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let data_counts = if settings_active {
            let mut counts = UiDataCounts {
                permissions: self.permissions_cache.len(),
                diagnostics: self.diagnostics.len(),
                active_downloads: self.downloads.active_count(),
                ..UiDataCounts::default()
            };
            if let Some(store) = &self.store {
                counts.bookmarks = store.bookmark_count().unwrap_or(0);
                if !self.private {
                    counts.history = store.history_count(Scope::Normal).unwrap_or(0);
                    counts.downloads = store
                        .list_downloads(INTERNAL_LIST_LIMIT)
                        .map(|rows| rows.len())
                        .unwrap_or(0);
                }
            }
            if self.private {
                counts.downloads = self.downloads.ephemeral_records().len();
            }
            counts
        } else {
            UiDataCounts::default()
        };
        UiState {
            tabs,
            active: active_id,
            overlay: self.overlay,
            find: self.find.as_ref().map(|find| UiFind {
                query: find.query().to_string(),
                matches: find.matches(),
                pending: find.pending(),
            }),
            window: UiWindow {
                width: self.win_w,
                height: self.win_h,
                header_height: self.header_h,
                status_height: self.status_h,
                content_top: self.header_h,
                content_height: content_h,
            },
            config: self.config.clone(),
            config_warnings: self
                .config_warnings
                .iter()
                .chain(self.registry_warnings.iter())
                .cloned()
                .collect(),
            notice: self.notice.clone(),
            engine: UiEngine {
                name: ENGINE_NAME.to_string(),
                backend: "gtk + webkit2gtk".to_string(),
            },
            can_restore: !self.closed.is_empty(),
            internal_page,
            internal_query: self.internal_query.clone(),
            history,
            bookmarks,
            downloads,
            bookmark_editor,
            keymap,
            palette,
            omnibox,
            omni_query: self.omni_query.clone(),
            defaults: AppConfig::default(),
            config_path: config::config_path().to_string_lossy().into_owned(),
            storage: UiStorage {
                status: self.store_status.label().to_string(),
                message: self.store_status.notice().unwrap_or_default(),
                db_path: storage::db_path().to_string_lossy().into_owned(),
                export_path: storage::bookmarks_export_path()
                    .to_string_lossy()
                    .into_owned(),
            },
            themes: Palette::THEMES
                .iter()
                .map(|name| name.to_string())
                .collect(),
            search_engines: self
                .config
                .search
                .engines
                .iter()
                .map(|engine| engine.name.clone())
                .collect(),
            version: ENGINE_VERSION.to_string(),
            private: self.private,
            consent,
            network_log,
            network_notes,
            permissions,
            permission_prompt,
            blocking,
            website_data,
            website_data_pending: self.website_data_pending && settings_active,
            diagnostics,
            diagnostics_dir: consent::diagnostics_dir().to_string_lossy().into_owned(),
            exports_dir: storage::app_data_dir()
                .join("exports")
                .to_string_lossy()
                .into_owned(),
            artwork_modes,
            artwork_presets,
            data_counts,
        }
    }

    /// Rows for the active internal page only; every other list is empty so a
    /// snapshot never carries more data than the screen can show. Lists are
    /// bounded by `INTERNAL_LIST_LIMIT` and searchable when larger.
    fn internal_rows(
        &self,
        page: Option<InternalPage>,
    ) -> (Vec<UiHistoryEntry>, Vec<UiBookmark>, Vec<UiDownload>) {
        let mut history = Vec::new();
        let mut bookmarks = Vec::new();
        let mut downloads = Vec::new();
        let Some(page) = page else {
            return (history, bookmarks, downloads);
        };
        if page == InternalPage::Downloads {
            // Download rows come from the store (normal sessions) and from
            // the bridge's in-memory list (private windows, no database, or
            // a failed insert), merged newest first.
            downloads = self.download_rows();
            return (history, bookmarks, downloads);
        }
        let Some(store) = &self.store else {
            return (history, bookmarks, downloads);
        };
        match page {
            InternalPage::History => {
                match store.search_history(&self.internal_query, INTERNAL_LIST_LIMIT, Scope::Normal)
                {
                    Ok(rows) => {
                        history = rows
                            .into_iter()
                            .map(|entry| UiHistoryEntry {
                                display_url: navigation::pretty_url(&entry.url),
                                domain: navigation::domain_of(&entry.url),
                                id: entry.id,
                                url: entry.url,
                                title: entry.title,
                                last_visit: entry.last_visit,
                                visit_count: entry.visit_count,
                            })
                            .collect();
                    }
                    Err(error) => eprintln!("altrum: could not read history: {error}"),
                }
            }
            InternalPage::Bookmarks => {
                let query = self.internal_query.trim();
                let result = if query.is_empty() {
                    store.all_bookmarks().map(|rows| {
                        rows.into_iter()
                            .take(INTERNAL_LIST_LIMIT)
                            .collect::<Vec<_>>()
                    })
                } else {
                    store.search_bookmarks(query, INTERNAL_LIST_LIMIT)
                };
                match result {
                    Ok(rows) => {
                        bookmarks = rows.into_iter().map(ui_bookmark).collect();
                    }
                    Err(error) => eprintln!("altrum: could not read bookmarks: {error}"),
                }
            }
            _ => {}
        }
        (history, bookmarks, downloads)
    }

    /// One snapshot row from a stored or ephemeral download record.
    fn download_ui_row(&self, row: &DownloadRecord, ephemeral: bool) -> UiDownload {
        let active = row.state.is_active();
        let speed_bps = if active {
            self.download_speeds
                .get(&row.id)
                .map(|sample| sample.bps)
                .unwrap_or(0)
        } else {
            0
        };
        UiDownload {
            display_url: navigation::pretty_url(&row.url),
            id: row.id,
            filename: row.filename.clone(),
            url: row.url.clone(),
            origin: row.origin.clone(),
            path: row.path.clone(),
            state: row.state.as_str().to_string(),
            reason: row.reason.clone(),
            received: row.bytes_received,
            total: row.bytes_total,
            started_at: row.started_at,
            finished_at: row.finished_at,
            speed_bps,
            active,
            ephemeral,
        }
    }

    /// Downloads shown on the downloads page: persisted rows (normal windows
    /// only) plus the bridge's non-persistent records, newest first.
    fn download_rows(&self) -> Vec<UiDownload> {
        let mut rows: Vec<UiDownload> = Vec::new();
        if !self.private {
            if let Some(store) = &self.store {
                match store.list_downloads(INTERNAL_LIST_LIMIT) {
                    Ok(stored) => {
                        rows.extend(stored.iter().map(|row| self.download_ui_row(row, false)))
                    }
                    Err(error) => eprintln!("altrum: could not read downloads: {error}"),
                }
            }
        }
        rows.extend(
            self.downloads
                .ephemeral_records()
                .iter()
                .map(|row| self.download_ui_row(row, true)),
        );
        rows.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.id.cmp(&a.id)));
        rows.truncate(INTERNAL_LIST_LIMIT);
        rows
    }

    fn active_permission_prompt(&self) -> Option<&UiPermissionPrompt> {
        let id = self.tabs.active_id()?;
        self.permission_prompts
            .get(&id)
            .and_then(|queue| queue.front())
    }

    fn update_title(&self) {
        let base = if self.private {
            "altrum — private"
        } else {
            "altrum"
        };
        let title = match self.tabs.active() {
            Some(tab) if !tab.is_newtab() => format!("{} — {base}", tab.display_title()),
            _ => base.to_string(),
        };
        self.window.set_title(&title);
    }

    // --- notices -------------------------------------------------------------

    fn set_notice(&mut self, message: impl Into<String>) {
        self.notice = Some(message.into());
        self.notice_deadline = Some(Instant::now() + NOTICE_TTL);
        self.push_state();
    }

    fn clear_expired_notice(&mut self) {
        if let Some(deadline) = self.notice_deadline {
            if Instant::now() >= deadline {
                self.notice = None;
                self.notice_deadline = None;
                self.push_state();
            }
        }
    }

    fn drop_notice(&mut self) {
        if self.notice.is_some() {
            self.notice = None;
            self.notice_deadline = None;
        }
    }

    // --- engine views per tab ------------------------------------------------

    /// Create the site WebView for `tab_id` if it does not exist yet. The view
    /// is created hidden; `apply_layout` decides visibility.
    fn ensure_view(&mut self, tab_id: u64) -> bool {
        if self.views.contains_key(&tab_id) {
            return true;
        }
        let Some(tab) = self.tabs.get(tab_id).cloned() else {
            return false;
        };
        if !tab.is_site() {
            return false;
        }
        if !privacy::is_allowed_site_url(&tab.url) {
            self.set_notice("blocked: that address is not a web page");
            return false;
        }
        let content_h = self.win_h.saturating_sub(self.header_h).max(1);
        // One generation counter per tab, shared with the permission handler
        // of this view (and kept across view recreation for the same tab).
        let epoch = self.document_epochs.entry(tab_id).or_default().clone();
        match browser::build_content(
            &self.fixed,
            tab_id,
            0,
            self.header_h as i32,
            self.win_w.max(1),
            content_h,
            &tab.url,
            false,
            tab.zoom,
            self.private,
            self.sink.clone(),
            &mut self.site_ctx,
            Rc::clone(&self.registry),
            self.permissions.clone(),
            epoch,
        ) {
            Ok((view, queue)) => {
                // The bridge installs its own context-level download handler
                // once per WebKit context (normal views share the site
                // context; every private view has an ephemeral one).
                self.downloads.hook(&view.webview());
                self.apply_view_privacy(&view, &tab.url);
                self.views.insert(tab_id, view);
                self.find_queues.insert(tab_id, queue);
                // A freshly created child sits above earlier children in the
                // GTK stacking order; restore the chrome if it is full-window.
                if self.chrome_full {
                    browser::raise_chrome(&self.fixed, &self.chrome);
                }
                true
            }
            Err(error) => {
                self.set_notice(format!("could not open page view: {error}"));
                false
            }
        }
    }

    /// Privacy settings applied to every site view: WebRTC on the WebKit
    /// settings; GPC/DNT as injected signals; the compiled content filter
    /// unless the page's host is exempt.
    fn site_privacy(&self) -> SitePrivacy {
        SitePrivacy {
            webrtc: self.config.privacy.webrtc,
        }
    }

    fn apply_view_privacy(&self, view: &WebView, url: &str) {
        browser::apply_site_privacy(view, &self.site_privacy());
        browser::apply_gpc_dnt(view, self.config.privacy.gpc, self.config.privacy.dnt);
        if self.content_filter.is_active() && !blocking::is_exempt(url, &self.config.blocking) {
            self.content_filter.apply(view);
        } else {
            ContentFilter::remove_from(view);
        }
    }

    fn ensure_active_view(&mut self) {
        if !self.ui_ready {
            return;
        }
        if let Some(tab) = self.tabs.active() {
            if tab.is_site() {
                let id = tab.id;
                self.ensure_view(id);
            }
        }
    }

    // --- overlays and focus --------------------------------------------------

    /// Drop find highlights and the find model if present. The per-view find
    /// queue is kept: the clear call's own answer still arrives and is simply
    /// ignored because the session is gone.
    fn drop_find_state(&mut self) {
        let Some(mut find) = self.find.take() else {
            return;
        };
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        let seq = find.update("");
        if let (Some(view), Some(queue)) = (self.views.get(&id), self.find_queues.get(&id)) {
            // A saturated queue refuses the clear silently; the session is
            // being dropped anyway.
            let _ = browser::find_clear(view, queue, seq);
        }
    }

    /// Close whichever overlay is open, clearing state (no relayout/push).
    fn end_overlay(&mut self) {
        if self.overlay == Some(OverlayKind::Find) {
            self.drop_find_state();
        }
        if self.overlay == Some(OverlayKind::Bookmark) {
            self.bookmark_editor = None;
        }
        self.overlay = None;
    }

    /// Switch overlays (or close with `None`), relayout, push state and move
    /// focus appropriately.
    fn switch_overlay(&mut self, next: Option<OverlayKind>) {
        // Closing an overlay never hides a permission prompt that is still
        // waiting for the active tab: the prompt takes the slot instead.
        let next = if next.is_none() && self.active_permission_prompt().is_some() {
            Some(OverlayKind::Permission)
        } else {
            next
        };
        if self.overlay == next {
            return;
        }
        if self.overlay == Some(OverlayKind::Find) && next != Some(OverlayKind::Find) {
            self.drop_find_state();
        }
        if next == Some(OverlayKind::Find) && self.find.is_none() {
            self.find = Some(FindSession::new(self.find_ids.clone()));
        }
        if self.overlay == Some(OverlayKind::Bookmark) && next != Some(OverlayKind::Bookmark) {
            self.bookmark_editor = None;
        }
        self.overlay = next;
        self.apply_layout();
        self.push_state();
        match next {
            Some(_) => {
                browser::focus(&self.chrome);
            }
            None => self.focus_after_overlay_close(),
        }
    }

    fn open_find(&mut self) {
        let is_site = self.tabs.active().map(|tab| tab.is_site()).unwrap_or(false);
        if !is_site {
            return;
        }
        if self.overlay == Some(OverlayKind::Find) {
            ui::send_event(&self.chrome, &UiEvent::FocusFind);
            return;
        }
        self.switch_overlay(Some(OverlayKind::Find));
        ui::send_event(&self.chrome, &UiEvent::FocusFind);
    }

    fn focus_after_overlay_close(&mut self) {
        if !self.ui_ready {
            return;
        }
        let active_is_site = self.tabs.active().map(|tab| tab.is_site()).unwrap_or(false);
        if active_is_site {
            if let Some(id) = self.tabs.active_id() {
                if let Some(view) = self.views.get(&id) {
                    browser::focus(view);
                }
            }
        } else {
            browser::focus(&self.chrome);
            let is_newtab = self.tabs.active().is_some_and(|tab| tab.is_newtab());
            if is_newtab && self.config.behavior.new_tab_focus {
                ui::send_event(&self.chrome, &UiEvent::FocusPrompt);
            }
        }
    }

    /// Move keyboard focus according to the newly active tab. `fresh_newtab`
    /// distinguishes Ctrl+T (honors `new_tab_focus`) from returning to an
    /// existing new-tab tab (always put the caret in the prompt).
    fn focus_active(&mut self, fresh_newtab: bool) {
        if !self.ui_ready || self.overlay.is_some() {
            return;
        }
        let active_is_site = self.tabs.active().map(|tab| tab.is_site()).unwrap_or(false);
        if active_is_site {
            if let Some(id) = self.tabs.active_id() {
                if let Some(view) = self.views.get(&id) {
                    browser::focus(view);
                }
            }
        } else {
            browser::focus(&self.chrome);
            // Only the new-tab page has a prompt to focus; other internal
            // pages manage their own focus inside the chrome document.
            let is_newtab = self.tabs.active().is_some_and(|tab| tab.is_newtab());
            if is_newtab && (!fresh_newtab || self.config.behavior.new_tab_focus) {
                ui::send_event(&self.chrome, &UiEvent::FocusPrompt);
            }
        }
    }

    /// Common tail for anything that changes the active tab, the tab list's
    /// active URL, or overlay state.
    fn sync_after_tab_change(&mut self, refocus: bool, fresh_newtab: bool) {
        self.touch_session();
        self.ensure_active_view();
        // A permission prompt waiting for this tab takes the overlay slot
        // when nothing else is open.
        if self.overlay.is_none() && self.active_permission_prompt().is_some() {
            self.overlay = Some(OverlayKind::Permission);
        }
        self.apply_layout();
        self.update_title();
        self.push_state();
        if refocus {
            self.focus_active(fresh_newtab);
        }
    }

    // --- events --------------------------------------------------------------

    fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::UiCommand(command) => self.handle_command(command),
            AppEvent::UiError(error) => self.set_notice(format!("UI command rejected: {error}")),
            AppEvent::Shortcut(shortcut) => self.handle_shortcut(shortcut),
            AppEvent::EngineUrlChanged { tab_id, url } => self.on_url_changed(tab_id, &url),
            AppEvent::EngineLoadStarted { tab_id, url } => self.on_load_started(tab_id, &url),
            AppEvent::EngineLoadFinished { tab_id, url } => self.on_load_finished(tab_id, &url),
            AppEvent::EngineTitleChanged { tab_id, title } => {
                if self.tabs.set_title(tab_id, &title) {
                    self.refresh_history_title(tab_id);
                    self.touch_session();
                    if self.tabs.active_id() == Some(tab_id) {
                        self.update_title();
                    }
                    self.push_state();
                }
            }
            AppEvent::EngineTlsError {
                tab_id,
                url,
                reasons,
            } => self.on_tls_error(tab_id, &url, &reasons),
            AppEvent::EngineLoadFailed { tab_id, url, error } => {
                self.on_load_failed(tab_id, &url, &error)
            }
            AppEvent::EngineProcessTerminated { tab_id, reason } => {
                self.on_process_terminated(tab_id, &reason)
            }
            AppEvent::BlockedNavigation { tab_id, url } => {
                if self.tabs.get(tab_id).is_some() {
                    let scheme = url.split(':').next().unwrap_or("unknown");
                    self.set_notice(format!(
                        "blocked navigation to `{scheme}:` — Altrum only loads http(s) pages"
                    ));
                }
            }
            AppEvent::BlockedChromeNavigation(_url) => {
                self.set_notice("blocked navigation away from the Altrum UI");
            }
            AppEvent::OpenInNewTab { source, url } => self.open_in_new_tab(source, &url),
            AppEvent::FindMatches { tab_id, seq, count } => {
                if self.tabs.active_id() == Some(tab_id) {
                    let accepted = self
                        .find
                        .as_mut()
                        .is_some_and(|find| find.apply(seq, count));
                    if accepted {
                        self.push_state();
                    }
                }
            }
            AppEvent::DownloadStarted { id, filename } => {
                self.download_speeds.remove(&id);
                self.set_notice(format!("downloading {filename}"));
            }
            AppEvent::DownloadProgress { id, received, .. } => {
                self.on_download_progress(id, received)
            }
            AppEvent::DownloadFinished { id, filename } => {
                self.download_speeds.remove(&id);
                self.set_notice(format!("download finished: {filename}"));
            }
            AppEvent::DownloadFailed {
                id,
                reason,
                cancelled,
            } => {
                self.download_speeds.remove(&id);
                let message = if cancelled {
                    "download cancelled".to_string()
                } else if reason.trim().is_empty() {
                    "download failed".to_string()
                } else {
                    format!("download failed: {}", reason.trim())
                };
                self.set_notice(message);
            }
            AppEvent::DownloadRejected { reason } => {
                self.set_notice(format!("download blocked: {reason}"));
            }

            // --- privacy (Phase 3) -------------------------------------------
            AppEvent::PermissionRequested {
                tab_id,
                id,
                document,
                kinds,
                origin,
            } => self.on_permission_requested(tab_id, id, document, kinds, origin),
            AppEvent::PermissionRejected {
                tab_id,
                origin,
                kinds: _,
                reason,
            } => {
                // Nothing was granted or stored. Tell the user only when the
                // request came from the tab they are looking at.
                if self.tabs.active_id() == Some(tab_id) {
                    self.set_notice(format!(
                        "permission request from {origin} denied automatically: {reason}"
                    ));
                }
            }
            AppEvent::WebsiteDataListed(rows) => {
                self.website_data_pending = false;
                self.website_data = rows
                    .into_iter()
                    .map(|(name, size, kinds)| UiSiteData { name, size, kinds })
                    .collect();
                if self.internal_page_active(InternalPage::Settings) {
                    self.push_state();
                }
            }
            AppEvent::WebsiteDataCleared { scope, ok, message } => {
                self.on_website_data_cleared(scope, ok, message)
            }
            AppEvent::Tick => self.on_deadline(),
        }
    }

    // --- permissions ---------------------------------------------------------

    /// Reload stored permission decisions from the database. Called before
    /// every permission request and UI command so a decision revoked (or
    /// granted) in another Altrum window takes effect here immediately.
    /// Private windows never read the store: their decisions live in memory
    /// for this window only.
    fn refresh_permissions_cache(&mut self) {
        if self.private {
            // Private windows keep their "always" answers in memory for this
            // window only and never consult the store.
            return;
        }
        let Some(store) = &self.store else {
            // No store is attached this run: no stored decision exists, so
            // nothing may be honoured from an earlier cache.
            apply_permission_refresh(
                &mut self.permissions_cache,
                &mut self.permissions_verified,
                Ok(Vec::new()),
            );
            return;
        };
        let result = store.list_permissions();
        let failure = result.as_ref().err().cloned();
        let was_verified = self.permissions_verified;
        let dropped = apply_permission_refresh(
            &mut self.permissions_cache,
            &mut self.permissions_verified,
            result,
        );
        if dropped && was_verified {
            if let Some(error) = failure {
                eprintln!(
                    "altrum: could not verify stored permission decisions: {error}; stored grants are not honoured until the database can be read again"
                );
            }
        }
    }

    /// Drop every permission prompt queued for a tab and deny the pending
    /// requests behind them. Used when the document that asked navigates
    /// away, reloads, closes or crashes, so an answer can never be applied
    /// to a later document. Returns true when a prompt was dropped.
    fn invalidate_permission_prompts(&mut self, tab_id: u64) -> bool {
        let Some(queue) = self.permission_prompts.remove(&tab_id) else {
            return false;
        };
        for prompt in &queue {
            self.permissions.resolve(prompt.id, false);
        }
        true
    }

    /// Close the permission overlay when the active tab no longer has a
    /// prompt to show; otherwise just publish the updated state.
    fn settle_permission_overlay(&mut self) {
        if self.overlay == Some(OverlayKind::Permission)
            && self.active_permission_prompt().is_none()
        {
            self.switch_overlay(None);
        } else {
            self.push_state();
        }
    }

    /// Drop prompts for a tab whose recorded origin no longer matches the
    /// document's current URL (for example after a same-view redirect that
    /// did not report a load start). Returns true when anything was dropped.
    fn invalidate_prompts_for_other_origin(&mut self, tab_id: u64, url: &str) -> bool {
        let current = url::Url::parse(url)
            .ok()
            .map(|parsed| parsed.origin().ascii_serialization());
        let stale = self.permission_prompts.get(&tab_id).is_some_and(|queue| {
            queue
                .iter()
                .any(|prompt| current.as_deref() != Some(prompt.origin.as_str()))
        });
        if stale {
            self.invalidate_permission_prompts(tab_id);
        }
        stale
    }

    /// Stored "always" decision for an origin and kind ("allow"/"deny"),
    /// only when this window's cache was verified by a successful read.
    fn stored_permission(&self, origin: &str, kind: &str) -> Option<&'static str> {
        stored_decision(
            &self.permissions_cache,
            self.permissions_verified,
            origin,
            kind,
        )
    }

    /// Insert or update an in-memory always decision (persisted separately
    /// by the caller in normal windows only).
    fn remember_permission(&mut self, origin: &str, kind: &str, decision: &str, now: i64) {
        if let Some(record) = self
            .permissions_cache
            .iter_mut()
            .find(|record| record.origin == origin && record.kind == kind)
        {
            record.decision = decision.to_string();
            record.updated_at = now;
        } else {
            self.permissions_cache.push(PermissionRecord {
                origin: origin.to_string(),
                kind: kind.to_string(),
                decision: decision.to_string(),
                updated_at: now,
            });
        }
    }

    /// A site view asked for a sensitive permission. A globally blocked kind
    /// or a stored "deny" answers immediately; a stored "allow" for every
    /// requested kind answers immediately too; everything else becomes a
    /// prompt queued for the tab that asked.
    fn on_permission_requested(
        &mut self,
        tab_id: u64,
        id: u64,
        document: u64,
        kinds: Vec<String>,
        origin: String,
    ) {
        // Decisions revoked in another window must stop applying here at
        // once, so always answer from fresh stored state.
        self.refresh_permissions_cache();
        // Bind the request to the document that asked. The probe already
        // checked the generation, but a commit can land between the probe
        // finishing and this event being handled, so it is checked again
        // here, before a prompt can exist or a stored grant can apply.
        let ticket = PermissionTicket {
            id,
            tab_id,
            document,
            origin: origin.clone(),
        };
        let current_document = self
            .document_epochs
            .get(&tab_id)
            .map(DocumentEpoch::current);
        let current_origin = self
            .views
            .get(&tab_id)
            .and_then(|view| browser::request_origin(&view.webview()));
        if !browser::ticket_is_current(
            &ticket,
            self.tabs.get(tab_id).is_some(),
            current_document,
            current_origin.as_deref(),
        ) {
            self.permissions.resolve(id, false);
            return;
        }
        // Unsupported request classes are never prompted about or stored.
        // The permission handler already refuses them; this second check
        // keeps the guarantee even if a kind list ever arrived another way.
        if kinds
            .iter()
            .any(|kind| !browser::known_permission_kind(kind))
        {
            self.permissions.resolve(id, false);
            return;
        }
        // A stored decision may only be applied when it was just verified by
        // a successful database read. If the profile database cannot be read
        // (locked, damaged, removed mid-run), the request is denied with an
        // explanation instead of falling back to a stale or missing record.
        if !self.permissions_verified {
            self.permissions.resolve(id, false);
            if self.tabs.active_id() == Some(tab_id) {
                self.set_notice(format!(
                    "permission request from {origin} denied: your stored permission decisions could not be verified (the profile database is locked or unavailable), so nothing was granted"
                ));
            }
            return;
        }
        let mut allow_all = true;
        let mut deny_any = false;
        for kind in &kinds {
            if self.config.permissions.blocked(kind) {
                deny_any = true;
                break;
            }
            match self.stored_permission(&origin, kind) {
                Some("allow") => {}
                Some(_) => {
                    deny_any = true;
                    break;
                }
                None => allow_all = false,
            }
        }
        if deny_any {
            self.permissions.resolve(id, false);
            return;
        }
        if allow_all {
            self.permissions.resolve(id, true);
            return;
        }
        let tab_title = self
            .tabs
            .get(tab_id)
            .map(|tab| tab.display_title())
            .unwrap_or_default();
        // A page cannot stack prompts without limit: at most
        // MAX_PROMPTS_PER_TAB prompts wait for one tab, the rest are denied
        // at once so the prompt overlay stays answerable.
        let queued = self
            .permission_prompts
            .get(&tab_id)
            .map_or(0, |queue| queue.len());
        if !browser::within_prompt_queue_limit(queued) {
            self.permissions.resolve(id, false);
            if self.tabs.active_id() == Some(tab_id) {
                self.set_notice("too many permission requests are waiting for an answer");
            }
            return;
        }
        let labels = kinds
            .iter()
            .map(|kind| browser::permission_label(kind).to_string())
            .collect();
        self.permission_prompts
            .entry(tab_id)
            .or_default()
            .push_back(UiPermissionPrompt {
                id,
                document,
                origin,
                kinds,
                labels,
                tab_title,
            });
        if self.tabs.active_id() == Some(tab_id) {
            if self.overlay.is_none() {
                self.switch_overlay(Some(OverlayKind::Permission));
            } else {
                self.push_state();
            }
        }
    }

    fn on_permission_decision(&mut self, id: u64, decision: PermissionDecision) {
        let Some(tab_id) = self.tabs.active_id() else {
            return;
        };
        let is_front = self
            .permission_prompts
            .get(&tab_id)
            .and_then(|queue| queue.front())
            .is_some_and(|prompt| prompt.id == id);
        if !is_front {
            self.set_notice("that permission request is no longer pending");
            return;
        }
        let prompt = self
            .permission_prompts
            .get_mut(&tab_id)
            .and_then(|queue| queue.pop_front());
        if self
            .permission_prompts
            .get(&tab_id)
            .is_some_and(|queue| queue.is_empty())
        {
            self.permission_prompts.remove(&tab_id);
        }
        let Some(prompt) = prompt else {
            return;
        };
        // The prompt is only valid for the document, origin and tab that
        // asked. A same-origin reload or redirect result moves the tab's
        // document generation just like a cross-origin navigation, so this
        // check (made in the same main-loop turn that will call allow(),
        // immediately before answering) catches both. A stale prompt is
        // denied and never stores or applies the answer.
        let ticket = PermissionTicket {
            id: prompt.id,
            tab_id,
            document: prompt.document,
            origin: prompt.origin.clone(),
        };
        let current_document = self
            .document_epochs
            .get(&tab_id)
            .map(DocumentEpoch::current);
        let current_origin = self
            .views
            .get(&tab_id)
            .and_then(|view| browser::request_origin(&view.webview()));
        if !browser::ticket_is_current(
            &ticket,
            self.tabs.get(tab_id).is_some(),
            current_document,
            current_origin.as_deref(),
        ) {
            self.permissions.resolve(id, false);
            self.set_notice(
                "that permission request went stale because the page changed — it was denied and nothing was stored",
            );
            if self.tabs.active_id() != Some(tab_id)
                || (self.overlay == Some(OverlayKind::Permission)
                    && self.active_permission_prompt().is_none())
            {
                self.settle_permission_overlay();
            }
            return;
        }
        let allow = matches!(
            decision,
            PermissionDecision::AllowOnce | PermissionDecision::AllowAlways
        );
        let resolved = self.permissions.resolve(id, allow);
        let remember = match decision {
            PermissionDecision::AllowAlways => Some("allow"),
            PermissionDecision::DenyAlways => Some("deny"),
            _ => None,
        };
        let mut not_saved: Option<String> = None;
        if resolved {
            if let Some(value) = remember {
                let now = history::now_unix();
                let mut unsupported = false;
                for kind in &prompt.kinds {
                    if !browser::known_permission_kind(kind) {
                        unsupported = true;
                        continue;
                    }
                    // Private windows only keep "always" decisions in memory
                    // for this window; they never reach the store.
                    if !self.private {
                        if let Some(store) = &self.store {
                            if let Err(error) =
                                store.set_permission(&prompt.origin, kind, value, now)
                            {
                                // The answer still applies to this request,
                                // but the lasting decision is not kept in
                                // memory either: it would be a grant that
                                // the store does not contain and that other
                                // windows (or a restart) would not see.
                                eprintln!("altrum: could not store permission decision: {error}");
                                not_saved = Some(error);
                                continue;
                            }
                        }
                    }
                    self.remember_permission(&prompt.origin, kind, value, now);
                }
                if unsupported {
                    // Unsupported kinds are refused before a prompt exists;
                    // never persist one even if a prompt were tampered with.
                    self.set_notice(
                        "that permission request could not be stored (unsupported kind)",
                    );
                }
            }
        }
        if self.active_permission_prompt().is_some() {
            self.push_state();
        } else if self.overlay == Some(OverlayKind::Permission) {
            self.switch_overlay(None);
        } else {
            self.push_state();
        }
        if let Some(error) = not_saved {
            let answered = if allow { "allowed" } else { "denied" };
            self.set_notice(format!(
                "{answered} for this request only: the lasting decision could not be saved ({error})"
            ));
        }
    }

    fn revoke_permission(&mut self, origin: &str, kind: &str) {
        let mut removed = false;
        if !self.private {
            if let Some(store) = &self.store {
                match store.delete_permission(origin, kind) {
                    Ok(count) => removed = count,
                    Err(error) => {
                        self.set_notice(format!("could not revoke permission: {error}"));
                        return;
                    }
                }
            }
        }
        let before = self.permissions_cache.len();
        self.permissions_cache
            .retain(|record| !(record.origin == origin && record.kind == kind));
        removed = removed || self.permissions_cache.len() != before;
        if removed {
            self.set_notice(
                "permission decision revoked: future requests from this site will ask again (a page already using the permission keeps it until it reloads)",
            );
        } else {
            self.set_notice("that permission decision no longer exists");
        }
    }

    fn clear_permissions(&mut self) {
        let mut removed = 0usize;
        if !self.private {
            if let Some(store) = &self.store {
                match store.clear_permissions() {
                    Ok(count) => removed = count,
                    Err(error) => {
                        self.set_notice(format!("could not clear permission decisions: {error}"));
                        return;
                    }
                }
            }
        }
        removed = removed.max(self.permissions_cache.len());
        self.permissions_cache.clear();
        self.set_notice(format!(
            "cleared {removed} stored permission {} (future requests will ask again)",
            if removed == 1 {
                "decision"
            } else {
                "decisions"
            }
        ));
    }

    fn on_website_data_cleared(&mut self, scope: String, ok: bool, message: String) {
        if scope == "exit" {
            self.clearing_on_exit = false;
            if ok {
                // Deletion succeeded. Removing the marker is bookkeeping only:
                // if it fails the next last-window close clears again (harmless).
                let marker_error = self
                    .exit_coord
                    .as_ref()
                    .and_then(|coordinator| coordinator.clear_pending().err());
                if let Some(error) = marker_error {
                    eprintln!(
                        "altrum: website data was cleared on exit, but the pending marker could not be removed: {error}"
                    );
                }
                self.exit_coord = None;
                self.finish_exit();
                return;
            }
            // The engine reported a failure. Never exit as if the data had been
            // deleted: keep the window open, re-join the normal-instance set,
            // and leave the pending marker in place so a later close retries.
            eprintln!("altrum: clearing website data on exit failed: {message}");
            let notice = format!(
                "could not clear cookies, cache and site storage ({message}); the window remains open and some or all website data may still be present. Close the window again to retry."
            );
            match self.exit_coord.take() {
                Some(coordinator) => self.rejoin_after_failed_close(coordinator, notice),
                None => {
                    self.exit_coord_error =
                        Some("the exit coordinator was missing when the clear failed".into());
                    self.set_notice(notice);
                }
            }
            return;
        }
        self.website_data_pending = false;
        let label = if let Some(site) = scope.strip_prefix("site:") {
            format!("website data for {site}")
        } else {
            match scope.as_str() {
                "cookies" => "cookies".to_string(),
                "cache" => "cache".to_string(),
                "storage" => "website storage".to_string(),
                "all" => "all website data".to_string(),
                other => other.to_string(),
            }
        };
        if ok && self.internal_page_active(InternalPage::Settings) {
            if let Some(manager) = self.site_data.clone() {
                self.website_data_pending = true;
                browser::fetch_website_data(&manager, self.sink.clone());
            }
        }
        if ok {
            self.set_notice(format!("cleared {label}"));
        } else {
            self.set_notice(format!("could not clear {label}: {message}"));
        }
    }

    /// True when the active tab shows internal page `page`.
    fn internal_page_active(&self, page: InternalPage) -> bool {
        self.tabs.active().and_then(|tab| tab.internal) == Some(page)
    }

    /// Update the smoothed transfer rate for an active download and refresh
    /// the downloads page when it is on screen. The bridge already throttles
    /// progress events to one every ~200 ms, so each one may push a snapshot.
    fn on_download_progress(&mut self, id: i64, received: u64) {
        let now = Instant::now();
        match self.download_speeds.get(&id).copied() {
            Some(prev) => {
                let elapsed = now.saturating_duration_since(prev.at);
                if elapsed >= Duration::from_millis(100) && received >= prev.bytes {
                    let rate = ((received - prev.bytes) as f64 / elapsed.as_secs_f64()) as u64;
                    self.download_speeds.insert(
                        id,
                        SpeedSample {
                            at: now,
                            bytes: received,
                            bps: rate,
                        },
                    );
                }
            }
            None => {
                self.download_speeds.insert(
                    id,
                    SpeedSample {
                        at: now,
                        bytes: received,
                        bps: 0,
                    },
                );
            }
        }
        if self.internal_page_active(InternalPage::Downloads) {
            self.push_state();
        }
    }

    /// The main frame's URL changed: document commit, fragment change or
    /// History-API navigation. Never fired for subframes.
    fn on_url_changed(&mut self, tab_id: u64, url: &str) {
        if !privacy::is_allowed_site_url(url) {
            return;
        }
        // A same-document navigation keeps a pending prompt valid; a URL in
        // a different origin makes it stale, so withdraw the prompt.
        if self.invalidate_prompts_for_other_origin(tab_id, url)
            && self.tabs.active_id() == Some(tab_id)
        {
            self.settle_permission_overlay();
        }
        if self.tabs.set_url_from_engine(tab_id, url) {
            self.touch_session();
            self.after_engine_update(tab_id);
        }
        // Same-document navigations (fragment changes, History API) do not
        // commit a new document, so they never reach `on_load_finished`. The
        // engine only reports one while the view is not loading; record it as
        // its own visit unless it is the address already recorded for the tab.
        let loading = self
            .views
            .get(&tab_id)
            .map(|view| view.webview().is_loading())
            .unwrap_or(true);
        if !loading && !self.cert_failures.contains_key(&tab_id) {
            let already_recorded = match history::normalize_url(url) {
                Some(clean) => self.last_recorded.get(&tab_id) == Some(&clean),
                None => true,
            };
            if !already_recorded {
                self.record_history(tab_id, url);
                if self.tabs.active_id() == Some(tab_id) {
                    self.after_engine_update(tab_id);
                }
            }
        }
    }

    /// A new main-frame document was committed for the tab.
    fn on_load_started(&mut self, tab_id: u64, url: &str) {
        if self.tabs.get(tab_id).is_none() {
            return;
        }
        // Every committed main-frame document gets a fresh generation --
        // including a reload or redirect result at the same origin. Requests
        // and prompts bound to the previous generation are stale from here
        // on, whether they are still behind the frame probe or on screen.
        if let Some(epoch) = self.document_epochs.get(&tab_id) {
            epoch.bump();
        }
        // A new document replaces the page that asked: its queued prompts
        // are stale, so deny the requests and withdraw the prompt.
        let dropped =
            self.invalidate_permission_prompts(tab_id) && self.tabs.active_id() == Some(tab_id);
        if dropped {
            if self.overlay == Some(OverlayKind::Permission)
                && self.active_permission_prompt().is_none()
            {
                self.switch_overlay(None);
            }
            self.set_notice("permission request withdrawn: the page navigated before you answered");
        }
        if let Some(failed) = self.cert_failures.get(&tab_id).cloned() {
            let tab_loading = self.tabs.get(tab_id).is_some_and(|tab| tab.loading);
            if url != failed || tab_loading {
                // A fresh navigation (reload, link, typed address, the tab
                // was marked loading): the old failure no longer applies.
                // Otherwise this is WebKit committing its own error page for
                // the failed URL; keep the marker so it is never recorded.
                self.cert_failures.remove(&tab_id);
            }
        }
        // A commit always means a new document (even for a reload of the same
        // URL), so title and navigation state reset, and https starts out
        // unverified until the engine reports the certificate.
        if privacy::is_allowed_site_url(url) {
            // After a certificate failure WebKit commits its own error page
            // for the failing URL. That commit is not a fresh, unverified
            // document: keep the failure so the tab stays `tls!` until a load
            // of this URL actually succeeds (which sets `tls`).
            let cert_failed = self
                .tabs
                .get(tab_id)
                .is_some_and(|tab| tab.security == Security::CertError && tab.url == url);
            self.tabs.begin_navigation(tab_id, url);
            if cert_failed {
                self.tabs.set_security(tab_id, Security::CertError);
            }
        }
        self.tabs.set_loading(tab_id, true);
        if self.overlay == Some(OverlayKind::Find) && self.tabs.active_id() == Some(tab_id) {
            if let Some(find) = self.find.as_mut() {
                find.navigation_started();
            }
        }
        self.touch_session();
        self.after_engine_update(tab_id);
    }

    fn on_load_finished(&mut self, tab_id: u64, url: &str) {
        if self.tabs.get(tab_id).is_none() {
            return;
        }
        if let Some(failed) = self.cert_failures.get(&tab_id).cloned() {
            if url != failed {
                // Stale notification for the document that was showing before
                // the certificate failure: ignore it completely (no navigation
                // state change, no history visit).
                return;
            }
            // WebKit's error page for the failed URL finished. Stop the
            // spinner and show the domain title, but never record history or
            // upgrade the tab out of `CertError`.
            let engine_title = self
                .views
                .get(&tab_id)
                .map(browser::document_title)
                .unwrap_or_default();
            self.tabs
                .finish_load(tab_id, Some(url), Some(&engine_title));
            if let Some(view) = self.views.get(&tab_id) {
                let back = view.can_go_back().unwrap_or(false);
                let forward = view.can_go_forward().unwrap_or(false);
                self.tabs.set_nav_state(tab_id, back, forward);
                if let Some(tab) = self.tabs.get(tab_id) {
                    browser::set_zoom(view, tab.zoom);
                }
            }
            self.tabs.set_security(tab_id, Security::CertError);
            if self.tabs.active_id() == Some(tab_id) {
                self.update_title();
            }
            self.push_state();
            return;
        }
        // A committed document clears any pending HTTPS-first fallback: only
        // the load that replaced an http address may fall back to it.
        self.https_fallback.remove(&tab_id);
        let final_url = privacy::is_allowed_site_url(url).then_some(url);
        // Ask WebKit for the committed document's title. Title notifications
        // alone are not reliable across redirects: one can arrive for an
        // intermediate step and then be cleared by the next navigation start.
        let engine_title = self
            .views
            .get(&tab_id)
            .map(browser::document_title)
            .unwrap_or_default();
        self.tabs
            .finish_load(tab_id, final_url, Some(&engine_title));
        if let Some(view) = self.views.get(&tab_id) {
            let back = view.can_go_back().unwrap_or(false);
            let forward = view.can_go_forward().unwrap_or(false);
            self.tabs.set_nav_state(tab_id, back, forward);
            if let Some(tab) = self.tabs.get(tab_id) {
                browser::set_zoom(view, tab.zoom);
                // Security comes from the engine's TLS state for the committed
                // document. A certificate failure already recorded for this
                // load is never upgraded by an empty `tls_info`.
                let mut security = browser::site_security(view, &tab.url);
                if tab.security == Security::CertError && security == Security::HttpsPending {
                    security = Security::CertError;
                }
                self.tabs.set_security(tab_id, security);
            }
        }
        // Only a committed, allowed main-frame document becomes history. The
        // final URL is what counts: redirect chains collapse to the page the
        // user actually landed on, and a reload records another visit.
        if let Some(final_url) = final_url {
            self.record_history(tab_id, final_url);
        }
        // If find is open on this (active) tab, the new document needs the
        // query searched again; answers from the old document are stale.
        if self.overlay == Some(OverlayKind::Find) && self.tabs.active_id() == Some(tab_id) {
            let query = self
                .find
                .as_ref()
                .map(|find| find.query().to_string())
                .unwrap_or_default();
            let rerun = self.find.as_mut().and_then(FindSession::rerun);
            if let Some(seq) = rerun {
                self.run_find_call(tab_id, seq, |view, queue, seq| {
                    browser::find_update(view, queue, seq, &query)
                });
            }
        }
        self.touch_session();
        self.after_engine_update(tab_id);
    }

    /// The engine refused a connection because certificate validation failed.
    /// Altrum never bypasses this: report what failed and record `tls!`.
    fn on_tls_error(&mut self, tab_id: u64, url: &str, reasons: &str) {
        if self.tabs.get(tab_id).is_none() {
            return;
        }
        // A TLS certificate failure is final: an https upgrade that fails
        // this way is never retried as http.
        self.https_fallback.remove(&tab_id);
        if privacy::is_allowed_site_url(url) {
            // The document never committed, so record the URL that failed.
            self.cert_failures.insert(tab_id, url.to_string());
            self.tabs.begin_navigation(tab_id, url);
            self.touch_session();
        }
        self.tabs.set_security(tab_id, Security::CertError);
        self.tabs.set_loading(tab_id, false);
        if self.tabs.active_id() == Some(tab_id) {
            self.update_title();
        }
        let target = if url.is_empty() {
            "this page".to_string()
        } else {
            format!("`{}`", navigation::domain_of(url))
        };
        // Kept short so the "not bypassed" part stays visible at 1280px.
        self.set_notice(format!(
            "cert error for {target}: {reasons} — refused, not bypassed"
        ));
    }

    /// A main-frame load failed (connection refused, DNS failure, offline, …).
    fn on_load_failed(&mut self, tab_id: u64, url: &str, error: &str) {
        let Some(tab) = self.tabs.get(tab_id) else {
            return;
        };
        let cert_failure = tab.security == Security::CertError && tab.url == url;
        self.tabs.set_loading(tab_id, false);
        if cert_failure {
            // The TLS handler already reported the specific reason.
            self.https_fallback.remove(&tab_id);
            self.after_engine_update(tab_id);
            return;
        }
        // HTTPS-first fallback: the automatic https load of an http address
        // could not connect. Retry the original http address once. A TLS
        // certificate error never reaches this point (handled above).
        if let Some(original) = self.https_fallback.remove(&tab_id) {
            if navigation::domain_of(&original) == navigation::domain_of(url) {
                if let Some(view) = self.views.get(&tab_id) {
                    self.tabs.begin_navigation(tab_id, &original);
                    if let Err(error) = view.load_url(&original) {
                        self.set_notice(format!("could not load address: {error}"));
                    }
                    self.touch_session();
                    self.after_engine_update(tab_id);
                    return;
                }
            }
        }
        let target = if url.is_empty() {
            "page".to_string()
        } else {
            format!("`{}`", navigation::domain_of(url))
        };
        let detail = if error.trim().is_empty() {
            "load failed".to_string()
        } else {
            error.trim().to_string()
        };
        if self.tabs.active_id() == Some(tab_id) {
            self.update_title();
        }
        self.push_state();
        self.set_notice(format!("could not load {target}: {detail}"));
    }

    /// A tab's page process ended. Pending find calls for that view can never
    /// be answered, so the queue and any pending find answer are abandoned;
    /// the tab, its URL and its saved state stay, and nothing is reloaded
    /// automatically - the notice tells the user Reload is the way back.
    fn on_process_terminated(&mut self, tab_id: u64, reason: &str) {
        if self.tabs.get(tab_id).is_none() {
            return;
        }
        if let Some(queue) = self.find_queues.get(&tab_id) {
            queue.reset_after_process_death();
        }
        // The document that was running in the crashed process is gone; any
        // request still bound to it (even one behind the frame probe) is
        // stale from here on.
        if let Some(epoch) = self.document_epochs.get(&tab_id) {
            epoch.bump();
        }
        // A crashed page process cannot receive or use an answer.
        if self.invalidate_permission_prompts(tab_id)
            && self.tabs.active_id() == Some(tab_id)
            && self.overlay == Some(OverlayKind::Permission)
            && self.active_permission_prompt().is_none()
        {
            self.switch_overlay(None);
        }
        if self.tabs.active_id() == Some(tab_id) && self.overlay == Some(OverlayKind::Find) {
            if let Some(find) = self.find.as_mut() {
                find.engine_reset();
            }
        }
        self.tabs.set_loading(tab_id, false);
        if self.tabs.active_id() == Some(tab_id) {
            self.update_title();
        }
        // set_notice pushes the updated state as well.
        self.set_notice(format!(
            "page process {reason} — press Ctrl+R to reload this tab"
        ));
    }

    fn after_engine_update(&mut self, tab_id: u64) {
        if self.tabs.active_id() == Some(tab_id) {
            self.update_title();
        }
        self.push_state();
    }

    // --- commands ------------------------------------------------------------

    fn handle_command(&mut self, command: UiCommand) {
        // Keep the settings list, counts and exports in step with decisions
        // changed by other running Altrum windows.
        self.refresh_permissions_cache();
        match command {
            UiCommand::Ready {
                header_height,
                status_height,
            } => {
                let header = header_height.clamp(44, 260);
                let status = status_height.min(header);
                self.header_h = header;
                self.status_h = status;
                self.ui_ready = true;
                self.ensure_active_view();
                self.apply_layout();
                self.update_title();
                self.push_state();
                self.focus_active(false);
            }
            UiCommand::SetUrl { input } => self.set_url(&input),
            UiCommand::NewTab => self.new_tab(),
            UiCommand::RestoreTab => self.restore_tab(),
            UiCommand::CloseTab { id } => self.close_tab(id),
            UiCommand::CycleTab { delta, linear } => self.cycle_tabs(delta, linear),
            UiCommand::ActivateTab { id } => self.activate_tab(id),
            UiCommand::DuplicateTab { id } => self.duplicate_tab(id),
            UiCommand::PinTab { id, pinned } => {
                if self.tabs.set_pinned(id, pinned) {
                    self.touch_session();
                    self.push_state();
                }
            }
            UiCommand::MoveTab { id, delta } => {
                if self.tabs.move_by(id, delta) {
                    self.touch_session();
                    self.push_state();
                }
            }
            UiCommand::Back => self.history(false),
            UiCommand::Forward => self.history(true),
            UiCommand::Reload { hard } => self.reload(hard),
            UiCommand::Stop => self.stop(),
            UiCommand::ZoomIn => self.zoom(1),
            UiCommand::ZoomOut => self.zoom(-1),
            UiCommand::ZoomReset => self.zoom(0),
            UiCommand::Print => self.print(),
            UiCommand::FocusContent => self.focus_content(),
            UiCommand::Window { action } => self.window_action(action),
            UiCommand::DragWindow => {
                let _ = self.window.drag_window();
            }
            UiCommand::ResizeWindow { edge } => {
                let direction = match edge {
                    ResizeEdge::North => ResizeDirection::North,
                    ResizeEdge::South => ResizeDirection::South,
                    ResizeEdge::East => ResizeDirection::East,
                    ResizeEdge::West => ResizeDirection::West,
                    ResizeEdge::NorthEast => ResizeDirection::NorthEast,
                    ResizeEdge::NorthWest => ResizeDirection::NorthWest,
                    ResizeEdge::SouthEast => ResizeDirection::SouthEast,
                    ResizeEdge::SouthWest => ResizeDirection::SouthWest,
                };
                let _ = self.window.drag_resize_window(direction);
            }
            UiCommand::Overlay { kind, open } => self.overlay_command(kind, open),
            UiCommand::FindHeight { height } => self.set_find_height(height),
            UiCommand::FindUpdate { query } => self.find_update(&query),
            UiCommand::FindNext => self.find_step(true),
            UiCommand::FindPrevious => self.find_step(false),
            UiCommand::FindClose => {
                if self.overlay == Some(OverlayKind::Find) {
                    self.switch_overlay(None);
                }
            }

            // --- internal pages --------------------------------------------
            UiCommand::OpenInternal { page } => self.navigate_internal(page),
            UiCommand::InternalSearch { page, query } => self.internal_search(page, query),

            // --- history ---------------------------------------------------
            UiCommand::DeleteHistory { id } => self.delete_history(id),
            UiCommand::ClearHistory => self.clear_history(),

            // --- bookmarks -------------------------------------------------
            // `BookmarkCurrent` and `EditBookmark { id: None }` both derive a
            // draft from the active page (editing it when already saved).
            UiCommand::BookmarkCurrent | UiCommand::EditBookmark { id: None } => {
                self.edit_bookmark(None)
            }
            UiCommand::EditBookmark { id: Some(id) } => self.edit_bookmark(Some(id)),
            UiCommand::SaveBookmark {
                id,
                url,
                title,
                folder,
                tags,
            } => self.save_bookmark(id, &url, &title, &folder, &tags),
            UiCommand::DeleteBookmark { id } => self.delete_bookmark(id),
            UiCommand::ImportBookmarks => self.import_bookmarks(),
            UiCommand::ExportBookmarks => self.export_bookmarks(),

            // --- downloads -------------------------------------------------
            UiCommand::CancelDownload { id } => self.cancel_download(id),
            UiCommand::OpenDownload { id } => self.open_download(id, false),
            UiCommand::RevealDownload { id } => self.open_download(id, true),
            UiCommand::ClearFinishedDownloads => self.clear_finished_downloads(),

            // --- shortcuts, palette, settings and omnibox ------------------
            UiCommand::Shortcut { action } => match Action::from_id(&action) {
                Some(action) => self.handle_action(action),
                None => self.set_notice(format!("unknown shortcut action: {action}")),
            },
            UiCommand::SetShortcut { action, bindings } => self.set_shortcut(&action, &bindings),
            UiCommand::ResetKeybindings => self.reset_keybindings(),
            UiCommand::OmniQuery { query } => self.set_omni_query(&query),
            UiCommand::UpdateSettings { patch } => self.update_settings(&patch),
            UiCommand::ResetSettings => self.reset_settings(),
            UiCommand::PaletteRun { id } => self.palette_run(&id),

            // --- privacy, permissions and local data ------------------------
            UiCommand::PermissionDecision { id, decision } => {
                self.on_permission_decision(id, decision)
            }
            UiCommand::RevokePermission { origin, kind } => self.revoke_permission(&origin, &kind),
            UiCommand::ClearPermissions => self.clear_permissions(),
            UiCommand::ClearData { category } => self.clear_data(category),
            UiCommand::DeleteSiteData { site } => self.delete_site_data(&site),
            UiCommand::RefreshSiteData => self.refresh_site_data(),
            UiCommand::ExportData {
                kind,
                confirm_persistent,
            } => self.export_data(kind, confirm_persistent),
            UiCommand::GenerateDiagnostic => self.generate_diagnostic(),
            UiCommand::DeleteDiagnostic { name } => self.delete_diagnostic(&name),
            UiCommand::ClearNetworkLog => {
                self.network_log.borrow_mut().clear();
                self.set_notice("outbound request log cleared");
            }
            UiCommand::DisableAllConsent => self.disable_all_consent(),
            UiCommand::ArtworkRandom => self.random_artwork(),
        }
    }

    fn active_view(&self) -> Option<&WebView> {
        let id = self.tabs.active_id()?;
        self.views.get(&id)
    }

    fn set_url(&mut self, input: &str) {
        // Internal pages are recognised before URL/search resolution so
        // `browser://history/` (typed or sent from the omnibox) opens the
        // native page instead of being rejected as a non-web address.
        if let Some(page) = privacy::internal_page(input) {
            self.navigate_internal(page);
            return;
        }
        let resolved = match navigation::resolve(input, &self.config.search) {
            Ok(resolved) => resolved,
            Err(navigation::NavError::Empty) => {
                // Nothing typed: behave like closing the omnibox.
                if self.overlay.is_some() {
                    self.switch_overlay(None);
                }
                return;
            }
            Err(error) => {
                self.set_notice(error.to_string());
                return;
            }
        };
        let (mut url, is_search) = match resolved {
            navigation::Resolved::NewTab => {
                self.new_tab();
                return;
            }
            navigation::Resolved::Url(url) => (url, false),
            navigation::Resolved::Search { url, .. } => (url, true),
        };
        if !privacy::is_allowed_site_url(&url) {
            self.set_notice("blocked: that address is not a web page");
            return;
        }
        // Outbound transparency: record the origin only (never the query or
        // the full URL) in the bounded in-memory request log.
        {
            let context = if self.private { "private" } else { "normal" };
            let mut log = self.network_log.borrow_mut();
            if is_search {
                log.record_search(&url, context);
            } else {
                log.record_navigation(&url, context, false);
            }
        }

        self.end_overlay();
        self.drop_notice();
        if self.tabs.active_id().is_none() {
            self.tabs.add_newtab();
        }
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        let was_newtab = self.tabs.get(id).map(|tab| tab.is_newtab()).unwrap_or(true);

        // HTTPS-first: an http:// address the user asked for is tried over
        // https first when enabled. The original is remembered for this tab
        // so a connection failure can fall back once; a certificate error
        // is never bypassed or downgraded.
        if self.config.privacy.https_first
            && !is_search
            && url.starts_with("http://")
            && navigation::https_first_applies(&url)
        {
            let upgraded = url::Url::parse(&url).ok().and_then(|mut parsed| {
                parsed.set_scheme("https").ok()?;
                let text = parsed.to_string();
                (text != url).then_some(text)
            });
            match upgraded {
                Some(upgraded) => {
                    self.https_fallback.insert(id, url.clone());
                    url = upgraded;
                }
                None => {
                    self.https_fallback.remove(&id);
                }
            }
        } else {
            self.https_fallback.remove(&id);
        }

        if let Some(view) = self.views.get(&id) {
            self.tabs.begin_navigation(id, &url);
            if let Err(error) = view.load_url(&url) {
                self.set_notice(format!("could not load address: {error}"));
            }
        } else {
            // Lazy view creation loads the tab's current URL, so record the
            // new URL first.
            self.tabs.begin_navigation(id, &url);
            self.ensure_view(id);
            if let Some(view) = self.views.get(&id) {
                browser::set_zoom(view, self.tabs.get(id).map(|t| t.zoom).unwrap_or(1.0));
                // The builder already started the load. If the URL was somehow
                // rejected, this is harmless.
            }
        }

        self.touch_session();
        self.ensure_active_view();
        self.apply_layout();
        self.update_title();
        self.push_state();
        if was_newtab {
            self.focus_active(true);
        } else {
            self.focus_active(false);
        }
    }

    fn new_tab(&mut self) {
        if self.tabs.len() >= MAX_TABS {
            self.set_notice(format!(
                "tab limit reached ({MAX_TABS}); close a tab before opening another"
            ));
            return;
        }
        self.end_overlay();
        self.tabs.add_newtab();
        self.sync_after_tab_change(true, true);
    }

    fn close_tab(&mut self, requested: Option<u64>) {
        let Some(id) = requested.or_else(|| self.tabs.active_id()) else {
            return;
        };
        if self.tabs.get(id).is_none() {
            return;
        }
        let was_active = self.tabs.active_id() == Some(id);
        if was_active {
            self.end_overlay();
        }
        if let Some(view) = self.views.remove(&id) {
            // Wry destroys the GTK widget on drop.
            drop(view);
        }
        self.find_queues.remove(&id);
        self.popup_budget.remove(&id);
        self.last_recorded.remove(&id);
        self.cert_failures.remove(&id);
        self.https_fallback.remove(&id);
        // Requests from a closed tab can never be answered: deny them, and
        // move the tab's document generation so a probe callback still in
        // flight for this tab rejects its request as stale.
        self.invalidate_permission_prompts(id);
        if let Some(epoch) = self.document_epochs.remove(&id) {
            epoch.bump();
        }
        if let Some(closed) = self.tabs.close(id) {
            self.closed.push(closed);
            if self.closed.len() > CLOSED_STACK_LIMIT {
                self.closed.remove(0);
            }
        }
        if self.tabs.is_empty() {
            self.tabs.add_newtab();
        }
        self.sync_after_tab_change(was_active, false);
    }

    fn restore_tab(&mut self) {
        if self.tabs.len() >= MAX_TABS {
            self.set_notice(format!(
                "tab limit reached ({MAX_TABS}); close a tab before restoring another"
            ));
            return;
        }
        let Some(closed) = self.closed.pop() else {
            self.set_notice("no recently closed tab to restore");
            return;
        };
        self.end_overlay();
        let id = self.tabs.restore(closed, None);
        self.ensure_view(id);
        self.sync_after_tab_change(true, false);
    }

    fn cycle_tabs(&mut self, delta: i32, linear: bool) {
        if delta == 0 {
            return;
        }
        self.end_overlay();
        let changed = if linear || !self.config.behavior.ctrl_tab_mru {
            self.tabs.cycle_linear(delta)
        } else {
            self.tabs.cycle_mru(delta)
        };
        if changed {
            self.sync_after_tab_change(true, false);
        }
    }

    fn activate_tab(&mut self, id: u64) {
        if self.tabs.get(id).is_none() {
            return;
        }
        let changed = self.tabs.activate(id);
        self.end_overlay();
        if changed {
            self.sync_after_tab_change(true, false);
        } else {
            // Re-clicking the active tab is a no-op besides closing overlays.
            self.sync_after_tab_change(true, false);
        }
    }

    fn duplicate_tab(&mut self, id: u64) {
        if self.tabs.len() >= MAX_TABS {
            self.set_notice(format!(
                "tab limit reached ({MAX_TABS}); close a tab before duplicating"
            ));
            return;
        }
        self.end_overlay();
        if let Some(new_id) = self.tabs.duplicate(id) {
            self.ensure_view(new_id);
            self.sync_after_tab_change(true, false);
        }
    }

    /// Open a page-requested new tab (`window.open`, `target=_blank`). Every
    /// request is rate limited per source tab, and only web URLs open real
    /// site tabs; no native window is ever created for page content.
    fn open_in_new_tab(&mut self, source: u64, url: &str) {
        let now = Instant::now();
        let budget = self
            .popup_budget
            .entry(source)
            .or_insert_with(|| PopupBudget::new(now));
        if !budget.allow(now) {
            self.set_notice("blocked: this page is opening tabs too quickly");
            return;
        }
        if url.is_empty() || url == "about:blank" {
            self.new_tab();
            return;
        }
        if !privacy::is_allowed_site_url(url) {
            let scheme = url.split(':').next().unwrap_or("unknown");
            self.set_notice(format!(
                "blocked new window to `{scheme}:` — Altrum only loads http(s) pages"
            ));
            return;
        }
        if self.tabs.len() >= MAX_TABS {
            self.set_notice(format!(
                "tab limit reached ({MAX_TABS}); close a tab before opening another"
            ));
            return;
        }
        self.end_overlay();
        let id = self.tabs.add_page(url, "", false, 1.0);
        self.tabs.activate(id);
        self.ensure_view(id);
        self.sync_after_tab_change(true, false);
    }

    fn history(&mut self, forward: bool) {
        let Some(view) = self.active_view() else {
            return;
        };
        let result = if forward {
            view.go_forward()
        } else {
            view.go_back()
        };
        if let Err(error) = result {
            self.set_notice(format!("history navigation failed: {error}"));
        }
    }

    fn reload(&mut self, hard: bool) {
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        if !self.views.contains_key(&id) {
            return;
        }
        self.drop_notice();
        let result = match self.views.get(&id) {
            Some(view) if hard => {
                browser::reload_hard(view);
                Ok(())
            }
            Some(view) => view.reload(),
            None => return,
        };
        match result {
            Ok(()) => {
                self.tabs.set_loading(id, true);
                self.push_state();
            }
            Err(error) => self.set_notice(format!("could not reload: {error}")),
        }
    }

    fn stop(&mut self) {
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        if let Some(view) = self.views.get(&id) {
            browser::stop_loading(view);
            self.tabs.set_loading(id, false);
            self.push_state();
        }
    }

    fn zoom(&mut self, direction: i32) {
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        let Some(tab) = self.tabs.get(id) else {
            return;
        };
        if !tab.is_site() {
            return;
        }
        let zoom = match direction {
            d if d > 0 => self.tabs.zoom_in(id),
            d if d < 0 => self.tabs.zoom_out(id),
            _ => self.tabs.zoom_reset(id),
        };
        if let Some(zoom) = zoom {
            if let Some(view) = self.views.get(&id) {
                browser::set_zoom(view, zoom);
            }
            self.touch_session();
            self.push_state();
        }
    }

    fn print(&mut self) {
        let Some(view) = self.active_view() else {
            return;
        };
        if let Err(error) = browser::print(view) {
            self.set_notice(format!("print dialog failed: {error}"));
        }
    }

    fn focus_content(&mut self) {
        if self.overlay.is_some() {
            return;
        }
        if let Some(view) = self.active_view() {
            browser::focus(view);
        }
    }

    fn window_action(&mut self, action: WindowAction) {
        match action {
            WindowAction::Minimize => self.window.set_minimized(true),
            WindowAction::ToggleMaximize => {
                let maximized = self.window.is_maximized();
                self.window.set_maximized(!maximized);
            }
            WindowAction::Close => {
                // Same path as the window's own close button: honours
                // clear-on-exit before the process leaves.
                self.request_close();
            }
        }
    }

    fn overlay_command(&mut self, kind: OverlayKind, open: bool) {
        if open {
            if kind == OverlayKind::Find {
                // Goes through `open_find` so pressing Ctrl+F while the find
                // strip is already open re-focuses and re-selects the query.
                self.open_find();
                return;
            }
            if kind == OverlayKind::Omnibox && self.overlay != Some(OverlayKind::Omnibox) {
                self.omni_query.clear();
            }
            if kind == OverlayKind::Bookmark && self.bookmark_editor.is_none() {
                // Opened without a prepared draft: treat like Ctrl+D.
                self.edit_bookmark(None);
                return;
            }
            self.switch_overlay(Some(kind));
        } else if self.overlay == Some(kind) {
            self.switch_overlay(None);
        }
    }

    fn find_update(&mut self, query: &str) {
        if self.overlay != Some(OverlayKind::Find) {
            return;
        }
        // Bound the length of the query handed to the engine.
        let query: String = query.chars().take(FIND_QUERY_MAX).collect();
        let Some(find) = self.find.as_mut() else {
            return;
        };
        let seq = find.update(&query);
        if let Some(id) = self.tabs.active_id() {
            self.run_find_call(id, seq, |view, queue, seq| {
                browser::find_update(view, queue, seq, &query)
            });
        }
        self.push_state();
    }

    /// Next / previous match. The engine's answer to a step is tagged with
    /// its own sequence number so it can never be taken for a query answer.
    fn find_step(&mut self, forward: bool) {
        if self.overlay != Some(OverlayKind::Find) {
            return;
        }
        let Some(find) = self.find.as_mut() else {
            return;
        };
        let seq = find.step();
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        self.run_find_call(id, seq, |view, queue, seq| {
            if forward {
                browser::find_next(view, queue, seq)
            } else {
                browser::find_previous(view, queue, seq)
            }
        });
    }

    /// Issue one engine find call for `tab_id`. A `false` answer with a full
    /// queue means the engine stopped answering: the pending obligations are
    /// dropped and the session reset, so the UI is never left waiting on an
    /// answer that cannot arrive. (A missing controller is silently ignored.)
    fn run_find_call(
        &mut self,
        tab_id: u64,
        seq: u64,
        call: impl FnOnce(&WebView, &FindQueue, u64) -> bool,
    ) {
        let issued = match (self.views.get(&tab_id), self.find_queues.get(&tab_id)) {
            (Some(view), Some(queue)) => call(view, queue, seq),
            _ => return,
        };
        if !issued
            && self
                .find_queues
                .get(&tab_id)
                .is_some_and(|queue| queue.pending() >= browser::MAX_FIND_PENDING)
        {
            self.on_find_saturated();
        }
    }

    fn on_find_saturated(&mut self) {
        if let Some(queue) = self.find_queues.get(&self.tabs.active_id().unwrap_or(0)) {
            queue.reset_after_process_death();
        }
        self.find = None;
        if self.overlay == Some(OverlayKind::Find) {
            self.switch_overlay(None);
        }
        self.set_notice(
            "find stopped responding; the search was reset — press Ctrl+F to try again",
        );
    }

    // --- shortcuts (site focus) ---------------------------------------------

    fn handle_shortcut(&mut self, action: Action) {
        self.handle_action(action);
    }

    /// Run a browser action. Every entry point — native key handlers on site
    /// views, the chrome keymap, the command palette and help — funnels here,
    /// so a binding and a palette entry can never disagree about what an
    /// action does. Actions that need a site page are dropped on internal
    /// pages (there is no site view to act on).
    fn handle_action(&mut self, action: Action) {
        let is_site = self.tabs.active().map(|tab| tab.is_site()).unwrap_or(false);
        if action.site_only() && !is_site {
            return;
        }
        match action {
            Action::NewTab => self.new_tab(),
            Action::NewPrivateWindow => self.spawn_private_window(),
            Action::CloseTab => {
                if let Some(id) = self.tabs.active_id() {
                    self.close_tab(Some(id));
                }
            }
            Action::RestoreTab => self.restore_tab(),
            Action::FocusOmnibox => match self.overlay {
                Some(OverlayKind::Omnibox) => {
                    browser::focus(&self.chrome);
                    ui::send_event(&self.chrome, &UiEvent::FocusOmnibox);
                }
                _ => {
                    self.omni_query.clear();
                    self.switch_overlay(Some(OverlayKind::Omnibox));
                    ui::send_event(&self.chrome, &UiEvent::FocusOmnibox);
                }
            },
            Action::NextTab => self.cycle_tabs(1, false),
            Action::PreviousTab => self.cycle_tabs(-1, false),
            Action::NextTabLinear => self.cycle_tabs(1, true),
            Action::PreviousTabLinear => self.cycle_tabs(-1, true),
            Action::Reload => self.reload(false),
            Action::HardReload => self.reload(true),
            Action::Back => self.history(false),
            Action::Forward => self.history(true),
            Action::Stop => self.stop(),
            Action::ZoomIn => self.zoom(1),
            Action::ZoomOut => self.zoom(-1),
            Action::ZoomReset => self.zoom(0),
            Action::Find => self.open_find(),
            Action::Print => self.print(),
            Action::Help => self.toggle_help(),
            Action::CommandPalette => match self.overlay {
                Some(OverlayKind::Palette) => self.switch_overlay(None),
                _ => self.switch_overlay(Some(OverlayKind::Palette)),
            },
            Action::BookmarkCurrent => self.edit_bookmark(None),
            Action::History => self.navigate_internal(InternalPage::History),
            Action::Bookmarks => self.navigate_internal(InternalPage::Bookmarks),
            Action::Downloads => self.navigate_internal(InternalPage::Downloads),
            Action::Settings => self.navigate_internal(InternalPage::Settings),
            Action::About => self.navigate_internal(InternalPage::About),
            Action::MinimizeWindow => self.window_action(WindowAction::Minimize),
            Action::ToggleMaximizeWindow => self.window_action(WindowAction::ToggleMaximize),
            Action::CloseWindow => self.window_action(WindowAction::Close),
        }
    }

    // --- internal pages ------------------------------------------------------

    /// Show native internal page `page`: reuse the active tab when it already
    /// shows an internal page, otherwise open a new tab for it. Internal pages
    /// are rendered by the privileged chrome document and never get a site
    /// WebView of their own.
    fn navigate_internal(&mut self, page: InternalPage) {
        self.end_overlay();
        self.drop_notice();
        self.internal_query.clear();
        match self.tabs.active() {
            Some(tab) if tab.is_internal() => {
                let id = tab.id;
                self.tabs.set_internal(id, page);
                if let Some(view) = self.views.get(&id) {
                    browser::set_visible(view, false);
                }
            }
            _ => {
                if self.tabs.len() >= MAX_TABS {
                    self.set_notice(format!(
                        "tab limit reached ({MAX_TABS}); close a tab before opening another"
                    ));
                    return;
                }
                self.tabs.add_internal(page);
            }
        }
        self.sync_after_tab_change(true, false);
        if page == InternalPage::Settings {
            // Refresh the website-data list whenever the dashboard opens.
            self.refresh_site_data();
        }
    }

    fn internal_search(&mut self, page: InternalPage, query: String) {
        if !self.internal_page_active(page) {
            return;
        }
        self.internal_query = query.chars().take(MAX_OMNI_CHARS).collect();
        self.push_state();
    }

    // --- history -------------------------------------------------------------

    fn delete_history(&mut self, id: u64) {
        let Some(store) = self.store.clone() else {
            self.set_notice("history storage is unavailable this session");
            return;
        };
        match store.delete_history(id as i64) {
            Ok(true) => self.set_notice("history entry deleted"),
            Ok(false) => self.set_notice("that history entry no longer exists"),
            Err(error) => self.set_notice(format!("could not delete history entry: {error}")),
        }
    }

    fn clear_history(&mut self) {
        let Some(store) = self.store.clone() else {
            self.set_notice("history storage is unavailable this session");
            return;
        };
        match store.clear_history(Scope::Normal) {
            Ok(count) => self.set_notice(format!(
                "history cleared ({count} {} removed)",
                if count == 1 { "entry" } else { "entries" }
            )),
            Err(error) => self.set_notice(format!("could not clear history: {error}")),
        }
    }

    // --- bookmarks -----------------------------------------------------------

    /// Open the bookmark editor for `id`, or — with `None` — for the active
    /// page (editing the existing bookmark when the page is already saved).
    fn edit_bookmark(&mut self, id: Option<u64>) {
        if let Some(id) = id {
            let existing = self
                .store
                .as_ref()
                .and_then(|store| store.bookmark_by_id(id as i64).ok().flatten());
            match existing {
                Some(bookmark) => self.open_bookmark_editor(&bookmark),
                None => self.set_notice("that bookmark no longer exists"),
            }
            return;
        }
        let Some(tab) = self.tabs.active() else {
            return;
        };
        if !tab.is_site() || !privacy::is_allowed_site_url(&tab.url) {
            self.set_notice("bookmarks can only be added for web pages");
            return;
        }
        let Some(url) = privacy::session_url(&tab.url) else {
            self.set_notice("bookmarks can only be added for web pages");
            return;
        };
        let existing = self
            .store
            .as_ref()
            .and_then(|store| store.bookmark_by_url(&url).ok().flatten());
        if let Some(bookmark) = existing {
            self.open_bookmark_editor(&bookmark);
            return;
        }
        let title = history::normalize_title(&tab.title);
        let title = if title.is_empty() {
            history::fallback_title(&url)
        } else {
            title
        };
        self.bookmark_editor = Some(UiBookmarkEditor {
            id: None,
            url,
            title,
            // Reuse the folder of the most recent bookmark so repeated saves
            // into one folder need no retyping.
            folder: self
                .store
                .as_ref()
                .and_then(|store| store.all_bookmarks().ok())
                .and_then(|rows| rows.into_iter().next())
                .map(|bookmark| bookmark.folder)
                .unwrap_or_default(),
            tags: String::new(),
            existing: false,
        });
        self.open_bookmark_overlay();
    }

    fn open_bookmark_editor(&mut self, bookmark: &bookmarks::Bookmark) {
        self.bookmark_editor = Some(UiBookmarkEditor {
            id: Some(bookmark.id),
            url: bookmark.url.clone(),
            title: bookmark.title.clone(),
            folder: bookmark.folder.clone(),
            tags: bookmark.tags.join(" "),
            existing: true,
        });
        self.open_bookmark_overlay();
    }

    fn open_bookmark_overlay(&mut self) {
        if self.overlay == Some(OverlayKind::Bookmark) {
            self.push_state();
            browser::focus(&self.chrome);
        } else {
            self.switch_overlay(Some(OverlayKind::Bookmark));
        }
    }

    fn save_bookmark(&mut self, id: Option<u64>, url: &str, title: &str, folder: &str, tags: &str) {
        let Some(store) = self.store.clone() else {
            self.set_notice("bookmark storage is unavailable this session");
            return;
        };
        let draft = match bookmarks::make_draft(url, title, folder, &[tags.to_string()]) {
            Ok(draft) => draft,
            Err(error) => {
                self.set_notice(format!("bookmark not saved: {error}"));
                return;
            }
        };
        let now = history::now_unix();
        let result = match id {
            Some(id) => match store.update_bookmark(id as i64, &draft, now) {
                Ok(true) => Ok(format!("bookmark updated: {}", draft.title)),
                Ok(false) => Err("that bookmark no longer exists".to_string()),
                Err(error) => Err(error),
            },
            None => store
                .insert_bookmark(&draft, now)
                .map(|bookmark| format!("bookmark added: {}", bookmark.title)),
        };
        match result {
            Ok(message) => {
                self.bookmark_editor = None;
                if self.overlay == Some(OverlayKind::Bookmark) {
                    self.switch_overlay(None);
                } else {
                    self.push_state();
                }
                self.set_notice(message);
            }
            // The editor stays open (its draft is kept by the UI) so the user
            // can fix the field and retry.
            Err(error) => self.set_notice(format!("bookmark not saved: {error}")),
        }
    }

    fn delete_bookmark(&mut self, id: u64) {
        let Some(store) = self.store.clone() else {
            self.set_notice("bookmark storage is unavailable this session");
            return;
        };
        match store.delete_bookmark(id as i64) {
            Ok(true) => self.set_notice("bookmark deleted"),
            Ok(false) => self.set_notice("that bookmark no longer exists"),
            Err(error) => self.set_notice(format!("could not delete bookmark: {error}")),
        }
    }

    /// Merge a Netscape-format bookmark HTML file chosen by the user. Existing
    /// URLs are kept (never overwritten) and invalid entries are skipped.
    fn import_bookmarks(&mut self) {
        let Some(store) = self.store.clone() else {
            self.set_notice("bookmark storage is unavailable this session");
            return;
        };
        use gtk::prelude::{FileChooserExt, NativeDialogExt};
        let dialog = gtk::FileChooserNative::new(
            Some("Import bookmarks"),
            None::<&gtk::Window>,
            gtk::FileChooserAction::Open,
            Some("Import"),
            Some("Cancel"),
        );
        dialog.set_modal(true);
        let _ = dialog.set_current_folder(storage::app_data_dir());
        let response = dialog.run();
        let path = dialog.filename();
        dialog.hide();
        if response != gtk::ResponseType::Accept {
            return;
        }
        let Some(path) = path else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.set_notice(format!("could not read {}: {error}", path.display()));
                return;
            }
        };
        if bytes.len() > bookmarks::MAX_IMPORT_BYTES {
            self.set_notice(format!(
                "import file is too large (limit {} MiB)",
                bookmarks::MAX_IMPORT_BYTES / (1024 * 1024)
            ));
            return;
        }
        let text = String::from_utf8_lossy(&bytes);
        let (drafts, skipped) = bookmarks::parse_html(&text);
        if drafts.is_empty() && skipped == 0 {
            self.set_notice("no bookmarks found in that file");
            return;
        }
        match store.import_bookmarks(&drafts, history::now_unix()) {
            Ok(summary) => {
                let mut message = format!("bookmarks imported: {summary}");
                if skipped > 0 && summary.skipped_invalid == 0 {
                    message.push_str(&format!(", {skipped} skipped"));
                }
                self.set_notice(message);
            }
            Err(error) => self.set_notice(format!("import failed: {error}")),
        }
    }

    /// Write every bookmark to the documented Netscape bookmark HTML file.
    fn export_bookmarks(&mut self) {
        let Some(store) = self.store.clone() else {
            self.set_notice("bookmark storage is unavailable this session");
            return;
        };
        let html = match store.export_bookmarks(history::now_unix()) {
            Ok(html) => html,
            Err(error) => {
                self.set_notice(format!("could not export bookmarks: {error}"));
                return;
            }
        };
        let path = storage::bookmarks_export_path();
        match storage::write_atomic(&path, html.as_bytes()) {
            Ok(()) => self.set_notice(format!("bookmarks exported to {}", path.display())),
            Err(error) => self.set_notice(format!("could not export bookmarks: {error}")),
        }
    }

    // --- downloads -----------------------------------------------------------

    fn cancel_download(&mut self, id: u64) {
        if !self.downloads.cancel(id as i64) {
            self.set_notice("that download is no longer active");
        }
    }

    /// Open (`reveal == false`) a completed download with the system's default
    /// handler, or show it in the file manager (`reveal == true`). Only ever
    /// called from an explicit user command; Altrum never launches a download
    /// on its own.
    fn open_download(&mut self, id: u64, reveal: bool) {
        // Negative ids are the bridge's non-persistent records (private
        // window, no database, or a failed insert).
        let record = if (id as i64) < 0 {
            self.downloads.ephemeral_record(id as i64)
        } else if self.private {
            None
        } else {
            self.store
                .as_ref()
                .and_then(|store| store.download_by_id(id as i64).ok().flatten())
        };
        let Some(record) = record else {
            self.set_notice("that download is not in history");
            return;
        };
        let exists = !record.path.is_empty() && std::path::Path::new(&record.path).exists();
        if record.state != DownloadState::Completed || !exists {
            self.set_notice(if record.state == DownloadState::Completed {
                "the downloaded file is no longer on disk"
            } else {
                "only completed downloads can be opened"
            });
            return;
        }
        let result = if reveal {
            browser::reveal_path(&record.path)
        } else {
            browser::open_path(&record.path)
        };
        if let Err(error) = result {
            self.set_notice(format!("could not open the download: {error}"));
        }
    }

    fn clear_finished_downloads(&mut self) {
        let mut count = 0usize;
        // Ephemeral (private or non-persisted) records are forgotten in a
        // private window too; persisted rows are only touched in normal ones.
        if !self.private {
            if let Some(store) = &self.store {
                match store.clear_finished_downloads() {
                    Ok(cleared) => count += cleared,
                    Err(error) => {
                        self.set_notice(format!("could not clear download history: {error}"));
                        return;
                    }
                }
            }
        }
        count += self.downloads.clear_ephemeral_finished();
        self.set_notice(format!(
            "cleared {count} finished {} from download history (downloaded files were kept)",
            if count == 1 { "download" } else { "downloads" }
        ));
    }

    // --- local data management (privacy dashboard) ---------------------------

    /// Clear one category of browser-managed local data. Files on disk
    /// (downloaded files, exports, bookmarks) are never deleted here.
    fn clear_data(&mut self, category: DataCategory) {
        match category {
            DataCategory::History => {
                if self.private {
                    self.set_notice("history is not recorded in a private window");
                    return;
                }
                let Some(store) = self.store.clone() else {
                    self.set_notice("history storage is unavailable this session");
                    return;
                };
                match store.clear_history(Scope::Normal) {
                    Ok(count) => self.set_notice(format!(
                        "history cleared ({count} {} removed; bookmarks and downloaded files were kept)",
                        if count == 1 { "entry" } else { "entries" }
                    )),
                    Err(error) => self.set_notice(format!("could not clear history: {error}")),
                }
            }
            DataCategory::DownloadHistory => self.clear_finished_downloads(),
            DataCategory::Permissions => self.clear_permissions(),
            DataCategory::Cookies => self.clear_site_scope(WebsiteDataTypes::COOKIES, "cookies"),
            DataCategory::Cache => self.clear_site_scope(
                WebsiteDataTypes::MEMORY_CACHE
                    | WebsiteDataTypes::DISK_CACHE
                    | WebsiteDataTypes::DOM_CACHE,
                "cache",
            ),
            DataCategory::WebsiteStorage => self.clear_site_scope(
                WebsiteDataTypes::LOCAL_STORAGE
                    | WebsiteDataTypes::SESSION_STORAGE
                    | WebsiteDataTypes::INDEXEDDB_DATABASES
                    | WebsiteDataTypes::WEBSQL_DATABASES
                    | WebsiteDataTypes::OFFLINE_APPLICATION_CACHE
                    | WebsiteDataTypes::SERVICE_WORKER_REGISTRATIONS
                    | WebsiteDataTypes::PLUGIN_DATA
                    | WebsiteDataTypes::HSTS_CACHE
                    | WebsiteDataTypes::ITP
                    | WebsiteDataTypes::DEVICE_ID_HASH_SALT,
                "storage",
            ),
            DataCategory::Diagnostics => {
                let files = consent::list_diagnostics();
                let mut removed = 0usize;
                let mut last_error: Option<String> = None;
                for file in &files {
                    match consent::delete_diagnostic(&file.name) {
                        Ok(true) => removed += 1,
                        Ok(false) => {}
                        Err(error) => last_error = Some(error),
                    }
                }
                self.diagnostics = consent::list_diagnostics();
                match last_error {
                    Some(error) => self.set_notice(format!(
                        "removed {removed} local diagnostic {}; some could not be deleted: {error}",
                        if removed == 1 { "report" } else { "reports" }
                    )),
                    None => self.set_notice(format!(
                        "removed {removed} local diagnostic {}",
                        if removed == 1 { "report" } else { "reports" }
                    )),
                }
            }
        }
    }

    fn clear_site_scope(&mut self, types: WebsiteDataTypes, scope: &str) {
        let Some(manager) = self.site_data.clone() else {
            self.set_notice("website data storage is unavailable in this build");
            return;
        };
        self.website_data_pending = true;
        browser::clear_website_data(&manager, types, scope, self.sink.clone());
        self.push_state();
    }

    fn refresh_site_data(&mut self) {
        let Some(manager) = self.site_data.clone() else {
            self.set_notice("website data storage is unavailable in this build");
            return;
        };
        self.website_data_pending = true;
        browser::fetch_website_data(&manager, self.sink.clone());
        self.push_state();
    }

    fn delete_site_data(&mut self, site: &str) {
        let Some(manager) = self.site_data.clone() else {
            self.set_notice("website data storage is unavailable in this build");
            return;
        };
        let host = site.trim().trim_start_matches('.').to_ascii_lowercase();
        let valid = !host.is_empty()
            && host.len() <= 253
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
        if !valid {
            self.set_notice("not a valid site name");
            return;
        }
        self.website_data_pending = true;
        browser::remove_site_data(&manager, &host, self.sink.clone());
        self.push_state();
    }

    /// Remove one local diagnostic report by file name.
    fn delete_diagnostic(&mut self, name: &str) {
        if !consent::valid_diagnostic_name(name) {
            self.set_notice("not a diagnostic report name");
            return;
        }
        match consent::delete_diagnostic(name) {
            Ok(true) => {
                self.diagnostics = consent::list_diagnostics();
                self.set_notice("diagnostic report deleted");
            }
            Ok(false) => {
                self.diagnostics = consent::list_diagnostics();
                self.set_notice("that diagnostic report no longer exists");
            }
            Err(error) => self.set_notice(format!("could not delete diagnostic report: {error}")),
        }
    }

    /// Write a scrubbed diagnostic report to the local diagnostics folder.
    /// Nothing is transmitted: no endpoint exists, and the report holds no
    /// URLs, titles, queries or identifiers.
    fn generate_diagnostic(&mut self) {
        let report = DiagnosticReport {
            format: consent::DIAGNOSTIC_FORMAT,
            generated_at: history::now_unix(),
            altrum_version: env!("CARGO_PKG_VERSION").to_string(),
            engine: format!("{ENGINE_NAME} {ENGINE_VERSION}"),
            os: std::env::consts::OS.to_string(),
            theme: self.config.theme.name.clone(),
            artwork_mode: self.config.artwork.mode.clone(),
            font_size: self.config.font_size,
            density: self.config.density.clone(),
            tabs_open: self.tabs.len() as u32,
            config_warnings: (self.config_warnings.len() + self.registry_warnings.len()) as u32,
            store_status: self.store_status.label().to_string(),
            blocking_enabled: self.content_filter.is_active(),
            permission_grants: self
                .permissions_cache
                .iter()
                .filter(|record| record.decision == "allow")
                .count() as u32,
            history_enabled: self.config.history.enabled,
            clear_on_exit: self.config.privacy.clear_on_exit,
            private_window: self.private,
            note: "Generated locally in Altrum. No URLs, titles, queries or identifiers are included. Nothing was transmitted.".to_string(),
        };
        match consent::save_diagnostic(&report) {
            Ok((path, _)) => {
                self.diagnostics = consent::list_diagnostics();
                let context = if self.private { "private" } else { "normal" };
                self.network_log
                    .borrow_mut()
                    .record_diagnostic_unavailable(Category::PerformanceDiagnostics, context);
                self.set_notice(format!(
                    "diagnostic report saved locally to {} (nothing was transmitted)",
                    path.display()
                ));
            }
            Err(error) => self.set_notice(format!("could not save diagnostic report: {error}")),
        }
    }

    /// Switch off every optional data-sharing category in one step.
    fn disable_all_consent(&mut self) {
        let before = self.config.consent.clone();
        let patch = SettingsPatch {
            consent: Some(ConsentPatch {
                usage_stats: Some(false),
                performance_diagnostics: Some(false),
                crash_reports: Some(false),
                error_reports: Some(false),
                feature_usage: Some(false),
                remote_suggestions: Some(false),
            }),
            ..SettingsPatch::default()
        };
        self.update_settings(&patch);
        // Only claim success when the saved config really is all-off.
        if consent::all_disabled(&self.config.consent) && self.config.consent == before {
            self.set_notice("all optional data sharing was already off");
        } else if consent::all_disabled(&self.config.consent) {
            self.set_notice("all optional data sharing is off");
        }
    }

    /// Switch the artwork to a different random animated mode (never the
    /// static placeholder) and save it.
    fn random_artwork(&mut self) {
        let current = self.config.artwork.mode.clone();
        let mode = artwork::random_mode(Some(&current)).to_string();
        let patch = SettingsPatch {
            artwork: Some(ArtworkPatch {
                enabled: Some(true),
                mode: Some(mode.clone()),
                ..ArtworkPatch::default()
            }),
            ..SettingsPatch::default()
        };
        self.update_settings(&patch);
        if self.config.artwork.mode == mode {
            if let Some(info) = artwork::mode(&mode) {
                self.set_notice(format!("artwork: {} — {}", info.label, info.description));
            }
        }
    }

    /// Write one category of local data to the exports folder in a readable
    /// format. Never includes cookies, passwords, tokens or private browsing
    /// activity such as visited addresses. The one thing a private window can
    /// export that exists only because of private browsing is the list of
    /// sites the user chose to remember a permission for in this window; that
    /// export creates a persistent file, so it is refused unless the UI sent
    /// confirm_persistent after explaining exactly which file is written.
    fn export_data(&mut self, kind: ExportKind, confirm_persistent: bool) {
        let dir = storage::app_data_dir().join("exports");
        if let Err(error) = storage::ensure_private_dir(&dir) {
            self.set_notice(format!("could not prepare the exports folder: {error}"));
            return;
        }
        let stamp = history::now_unix();
        let write = |path: PathBuf, text: &str| -> Result<(PathBuf, usize), String> {
            storage::write_atomic(&path, text.as_bytes())?;
            Ok((path, text.len()))
        };
        let result: Result<(PathBuf, usize), String> = match kind {
            ExportKind::History => {
                if self.private {
                    Err(
                        "history is not saved from a private window, so there is nothing to export"
                            .to_string(),
                    )
                } else if let Some(store) = &self.store {
                    store.export_history(Scope::Normal).and_then(|rows| {
                        let history: Vec<serde_json::Value> = rows
                            .iter()
                            .map(|row| {
                                serde_json::json!({
                                    "url": row.url,
                                    "title": row.title,
                                    "visitCount": row.visit_count,
                                    "firstVisit": row.first_visit,
                                    "lastVisit": row.last_visit
                                })
                            })
                            .collect();
                        let payload = serde_json::json!({
                            "format": "altrum-history",
                            "version": 1,
                            "exportedAt": stamp,
                            "note": "Normal-window history only. Private window activity is never recorded. Deleting this file does not remove any copies you made elsewhere.",
                            "history": history
                        });
                        let text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
                        write(dir.join(format!("history-{stamp}.json")), &text)
                    })
                } else {
                    Err("history storage is unavailable this session".to_string())
                }
            }
            ExportKind::Bookmarks => {
                if let Some(store) = &self.store {
                    store
                        .export_bookmarks(stamp)
                        .and_then(|html| write(dir.join(format!("bookmarks-{stamp}.html")), &html))
                } else {
                    Err("bookmark storage is unavailable this session".to_string())
                }
            }
            ExportKind::Settings => {
                let text = self.config.to_toml();
                write(dir.join(format!("settings-{stamp}.toml")), &text)
            }
            ExportKind::Permissions => {
                // Private-window decisions live in memory only; writing them
                // out turns them into a persistent file. The guard names that
                // file and refuses until the caller explicitly confirms.
                let path = dir.join(format!("permissions-{stamp}.json"));
                if let Some(refusal) =
                    private_permission_export_refusal(self.private, confirm_persistent, &path)
                {
                    Err(refusal)
                } else {
                    let rows: Vec<serde_json::Value> = self
                        .permissions_cache
                        .iter()
                        .map(|record| {
                            serde_json::json!({
                                "origin": record.origin,
                                "kind": record.kind,
                                "decision": record.decision,
                                "updatedAt": record.updated_at
                            })
                        })
                        .collect();
                    let note = if self.private {
                        "Decisions remembered in a private window and kept in memory until now. This persistent file lists the sites you chose to remember while browsing privately; delete it when you no longer need it. No page content or credentials are included."
                    } else {
                        "Stored allow/deny decisions only; no page content or credentials. Private-window decisions are never included."
                    };
                    let payload = serde_json::json!({
                        "format": "altrum-permissions",
                        "version": 1,
                        "exportedAt": stamp,
                        "privateWindow": self.private,
                        "note": note,
                        "permissions": rows
                    });
                    match serde_json::to_string_pretty(&payload) {
                        Ok(text) => write(path, &text),
                        Err(error) => Err(error.to_string()),
                    }
                }
            }
            ExportKind::Diagnostics => {
                let mut reports = Vec::new();
                for file in consent::list_diagnostics() {
                    let path = consent::diagnostics_dir().join(&file.name);
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                            reports.push(value);
                        }
                    }
                }
                let payload = serde_json::json!({
                    "format": "altrum-diagnostics",
                    "version": 1,
                    "exportedAt": stamp,
                    "note": "Scrubbed local diagnostic reports. Nothing here was transmitted by Altrum.",
                    "reports": reports
                });
                match serde_json::to_string_pretty(&payload) {
                    Ok(text) => write(dir.join(format!("diagnostics-{stamp}.json")), &text),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        match result {
            Ok((path, bytes)) => self.set_notice(format!(
                "exported to {} ({bytes} bytes) — readable local file, nothing was transmitted",
                path.display()
            )),
            Err(error) => self.set_notice(format!("could not export: {error}")),
        }
    }

    // --- settings, keybindings -------------------------------------------------

    /// Validate a settings patch, save the whole config atomically, and only
    /// then apply it. A rejected or unsaved patch changes nothing.
    fn update_settings(&mut self, patch: &SettingsPatch) {
        if patch.is_empty() {
            return;
        }
        let mut next = self.config.clone();
        if let Err(error) = next.apply_patch(patch) {
            self.set_notice(format!("setting not changed: {error}"));
            return;
        }
        if let Err(error) = next.save_to(&config::config_path()) {
            self.set_notice(format!("could not save settings: {error}"));
            return;
        }
        let previous_consent = self.config.consent.clone();
        self.config = next;
        self.note_newly_enabled_consent(&previous_consent);
        self.after_settings_applied();
    }

    /// Record in the transparency log that an optional category was switched
    /// on: its preference is stored, but no endpoint exists so nothing is
    /// sent. The log row says exactly that.
    fn note_newly_enabled_consent(&mut self, previous: &ConsentConfig) {
        let context = if self.private { "private" } else { "normal" };
        let mut log = self.network_log.borrow_mut();
        for category in Category::ALL {
            let was = previous.get(category.id()).unwrap_or(false);
            let now = self.config.consent.get(category.id()).unwrap_or(false);
            if now && !was {
                log.record_diagnostic_unavailable(category, context);
            }
        }
    }

    /// Restore every non-keybinding setting to its built-in default (the
    /// keybinding overrides are kept; use ResetKeybindings for those).
    /// Open a private window. Private browsing runs in a separate process
    /// (altrum --private) with ephemeral WebKit contexts and no persistence,
    /// so it shares no cookies, storage, caches, history or permissions with
    /// this window. Spawning through a fresh process group detaches it from
    /// this window's lifetime: closing this window leaves it open (and vice
    /// versa).
    fn spawn_private_window(&mut self) {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                self.set_notice(format!("could not open a private window: {error}"));
                return;
            }
        };
        match Command::new(exe)
            .arg("--private")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
        {
            Ok(mut child) => {
                // Reap the child when it exits: a closed private window must
                // not linger as a zombie still answering kill -0.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                self.set_notice(
                    "opened a private window: its history, cookies, storage and permissions are temporary and kept separately",
                );
            }
            Err(error) => self.set_notice(format!("could not open a private window: {error}")),
        }
    }

    fn reset_settings(&mut self) {
        let next = AppConfig {
            keybindings: self.config.keybindings.clone(),
            ..AppConfig::default()
        };
        if let Err(error) = next.save_to(&config::config_path()) {
            self.set_notice(format!("could not save settings: {error}"));
            return;
        }
        self.config = next;
        self.after_settings_applied();
    }

    /// Apply the settings that live outside the chrome document: download
    /// behaviour, history retention, the shortcut registry, cookie policy,
    /// content blocking, per-view privacy and layout.
    fn after_settings_applied(&mut self) {
        self.downloads.set_settings(
            self.config.downloads.ask,
            self.config.downloads.effective_dir(),
        );
        self.prune_history();
        self.apply_registry_from_config();
        if let Some(manager) = &self.site_data {
            browser::apply_cookie_policy(
                manager,
                &self.config.privacy.cookie_policy,
                self.config.privacy.itp,
            );
        }
        self.apply_blocking_plan();
        // Re-apply every per-view privacy setting to views that already
        // exist. GPC/DNT scripts are injected at document start, so a page
        // that is already open sees a change after it is reloaded.
        let privacy = self.site_privacy();
        let (gpc, dnt) = (self.config.privacy.gpc, self.config.privacy.dnt);
        let views: Vec<(u64, String)> = self
            .views
            .keys()
            .filter_map(|id| self.tabs.get(*id).map(|tab| (*id, tab.url.clone())))
            .collect();
        for (tab_id, url) in views {
            if let Some(view) = self.views.get(&tab_id) {
                browser::apply_site_privacy(view, &privacy);
                browser::apply_gpc_dnt(view, gpc, dnt);
                if self.content_filter.is_active()
                    && !blocking::is_exempt(&url, &self.config.blocking)
                {
                    self.content_filter.apply(view);
                } else {
                    ContentFilter::remove_from(view);
                }
            }
        }
        self.apply_layout();
        self.push_state();
    }

    /// Recompile the content filter when the configured rules changed. On a
    /// compile failure the previous filter (if any) stays active and the
    /// settings dashboard says why.
    fn apply_blocking_plan(&mut self) {
        let plan = blocking::build_plan(&self.config.blocking);
        let changed = plan.fingerprint != self.blocking_plan.fingerprint
            || plan.active != self.content_filter.is_active();
        if changed {
            let mut applied = true;
            if plan.active {
                let json = plan.json.clone().unwrap_or_default();
                match self
                    .content_filter
                    .install(FILTER_IDENTIFIER, &json, &plan.fingerprint)
                {
                    Ok(()) => self.blocking_note.clear(),
                    Err(error) => {
                        self.blocking_note =
                            format!("Content filter could not be compiled: {error}");
                        applied = false;
                    }
                }
            } else {
                self.content_filter.uninstall();
                self.blocking_note.clear();
            }
            if applied {
                self.blocking_plan = plan;
            }
        }
    }

    fn apply_registry_from_config(&mut self) {
        let (registry, warnings) = Registry::from_overrides(&self.config.keybindings);
        *self.registry.borrow_mut() = registry;
        self.registry_warnings = warnings;
    }

    fn set_omni_query(&mut self, query: &str) {
        self.omni_query = query.chars().take(MAX_OMNI_CHARS).collect();
        if self.overlay == Some(OverlayKind::Omnibox) {
            self.push_state();
        }
    }

    fn shortcut_label(&self, action: Action) -> String {
        self.registry
            .try_borrow()
            .map(|registry| registry.primary_label(action))
            .unwrap_or_default()
    }

    /// Replace one action's bindings. Every chord must parse and must not
    /// collide with another action; on any error nothing changes.
    fn set_shortcut(&mut self, action_id: &str, bindings: &[String]) {
        let Some(action) = Action::from_id(action_id) else {
            self.set_notice(format!("unknown shortcut action: {action_id}"));
            return;
        };
        let mut chords = Vec::with_capacity(bindings.len());
        for raw in bindings {
            match Chord::parse(raw) {
                Ok(chord) => chords.push(chord),
                Err(error) => {
                    self.set_notice(format!("shortcut not changed: {error}"));
                    return;
                }
            }
        }
        let conflict = match self.registry.try_borrow() {
            Ok(registry) => registry.conflict_for(action, &chords),
            Err(_) => return,
        };
        if let Some((other, chord)) = conflict {
            self.set_notice(format!(
                "shortcut not changed: {} is already used by {}",
                chord.display(),
                other.label()
            ));
            return;
        }
        let overrides = match self.registry.try_borrow_mut() {
            Ok(mut registry) => {
                registry.set_bindings(action, chords);
                registry.overrides()
            }
            Err(_) => return,
        };
        let mut next = self.config.clone();
        next.keybindings = overrides;
        if let Err(error) = next.save_to(&config::config_path()) {
            // Persisting failed: roll the live registry back to the config.
            self.apply_registry_from_config();
            self.set_notice(format!("could not save keybindings: {error}"));
            return;
        }
        self.config = next;
        self.set_notice(format!("shortcut updated: {}", action.label()));
    }

    fn reset_keybindings(&mut self) {
        let mut next = self.config.clone();
        next.keybindings.clear();
        if let Err(error) = next.save_to(&config::config_path()) {
            self.set_notice(format!("could not save keybindings: {error}"));
            return;
        }
        self.config = next;
        self.apply_registry_from_config();
        self.set_notice("keybindings restored to defaults");
    }

    // --- command palette -------------------------------------------------------

    fn palette_item(
        id: impl Into<String>,
        title: impl Into<String>,
        category: &str,
        shortcut: String,
        enabled: bool,
    ) -> UiPaletteItem {
        UiPaletteItem {
            id: id.into(),
            title: title.into(),
            category: category.to_string(),
            shortcut,
            enabled,
        }
    }

    /// Every palette entry with its availability computed from the current
    /// state. Unavailable entries are still sent (with `enabled: false`) so
    /// the UI can omit them; each id is re-validated natively on execution.
    fn palette_items(&self) -> Vec<UiPaletteItem> {
        let mut items: Vec<UiPaletteItem> = Vec::new();
        let active = self.tabs.active();
        let active_id = self.tabs.active_id();
        let active_site = active.map(|tab| tab.is_site()).unwrap_or(false);
        let loading = active.map(|tab| tab.loading).unwrap_or(false);
        let can_back = active.map(|tab| tab.can_go_back).unwrap_or(false);
        let can_forward = active.map(|tab| tab.can_go_forward).unwrap_or(false);
        let has_store = self.store.is_some();
        let label = |action: Action| self.shortcut_label(action);

        // Open tabs first: switching is the most frequent palette use.
        for tab in self.tabs.tabs() {
            let mut title = format!("Switch to: {}", tab.display_title());
            if Some(tab.id) == active_id {
                title.push_str(" (current)");
            }
            items.push(Self::palette_item(
                format!("tab.goto.{}", tab.id),
                title,
                "Open tabs",
                String::new(),
                true,
            ));
        }

        items.push(Self::palette_item(
            "tab.new",
            Action::NewTab.label(),
            "Tabs",
            label(Action::NewTab),
            self.tabs.len() < MAX_TABS,
        ));
        items.push(Self::palette_item(
            "window.private",
            Action::NewPrivateWindow.label(),
            "Window",
            label(Action::NewPrivateWindow),
            true,
        ));
        items.push(Self::palette_item(
            "tab.close",
            Action::CloseTab.label(),
            "Tabs",
            label(Action::CloseTab),
            active.is_some(),
        ));
        items.push(Self::palette_item(
            "tab.restore",
            Action::RestoreTab.label(),
            "Tabs",
            label(Action::RestoreTab),
            !self.closed.is_empty(),
        ));
        items.push(Self::palette_item(
            "tab.next",
            Action::NextTab.label(),
            "Tabs",
            label(Action::NextTab),
            self.tabs.len() > 1,
        ));
        items.push(Self::palette_item(
            "tab.prev",
            Action::PreviousTab.label(),
            "Tabs",
            label(Action::PreviousTab),
            self.tabs.len() > 1,
        ));

        // Page actions only exist on a site tab.
        items.push(Self::palette_item(
            "page.reload",
            Action::Reload.label(),
            "Page",
            label(Action::Reload),
            active_site,
        ));
        items.push(Self::palette_item(
            "page.hard_reload",
            Action::HardReload.label(),
            "Page",
            label(Action::HardReload),
            active_site,
        ));
        items.push(Self::palette_item(
            "page.stop",
            Action::Stop.label(),
            "Page",
            label(Action::Stop),
            active_site && loading,
        ));
        items.push(Self::palette_item(
            "page.back",
            Action::Back.label(),
            "Page",
            label(Action::Back),
            active_site && can_back,
        ));
        items.push(Self::palette_item(
            "page.forward",
            Action::Forward.label(),
            "Page",
            label(Action::Forward),
            active_site && can_forward,
        ));
        items.push(Self::palette_item(
            "page.find",
            Action::Find.label(),
            "Page",
            label(Action::Find),
            active_site,
        ));
        items.push(Self::palette_item(
            "page.zoom_in",
            Action::ZoomIn.label(),
            "Page",
            label(Action::ZoomIn),
            active_site,
        ));
        items.push(Self::palette_item(
            "page.zoom_out",
            Action::ZoomOut.label(),
            "Page",
            label(Action::ZoomOut),
            active_site,
        ));
        items.push(Self::palette_item(
            "page.zoom_reset",
            Action::ZoomReset.label(),
            "Page",
            label(Action::ZoomReset),
            active_site,
        ));
        items.push(Self::palette_item(
            "page.print",
            Action::Print.label(),
            "Page",
            label(Action::Print),
            active_site,
        ));

        // Internal pages.
        items.push(Self::palette_item(
            "page.history",
            InternalPage::History.title(),
            "Go",
            label(Action::History),
            true,
        ));
        items.push(Self::palette_item(
            "page.bookmarks",
            InternalPage::Bookmarks.title(),
            "Go",
            label(Action::Bookmarks),
            true,
        ));
        items.push(Self::palette_item(
            "page.downloads",
            InternalPage::Downloads.title(),
            "Go",
            label(Action::Downloads),
            true,
        ));
        items.push(Self::palette_item(
            "page.settings",
            InternalPage::Settings.title(),
            "Go",
            label(Action::Settings),
            true,
        ));
        items.push(Self::palette_item(
            "page.about",
            InternalPage::About.title(),
            "Go",
            label(Action::About),
            true,
        ));

        // Library actions.
        items.push(Self::palette_item(
            "bookmark.current",
            "Bookmark this page…",
            "Library",
            label(Action::BookmarkCurrent),
            active_site,
        ));
        items.push(Self::palette_item(
            "bookmark.import",
            "Import bookmarks (HTML)…",
            "Library",
            String::new(),
            has_store,
        ));
        items.push(Self::palette_item(
            "bookmark.export",
            "Export bookmarks (HTML)",
            "Library",
            String::new(),
            has_store,
        ));
        items.push(Self::palette_item(
            "history.clear",
            "Clear all history…",
            "Library",
            String::new(),
            has_store,
        ));
        items.push(Self::palette_item(
            "downloads.clear_finished",
            "Clear finished downloads",
            "Library",
            String::new(),
            has_store || !self.downloads.ephemeral_records().is_empty(),
        ));

        // Themes.
        for name in Palette::THEMES {
            let current = self.config.theme.name == name;
            let title = if current {
                format!("Theme: {name} (current)")
            } else {
                format!("Theme: {name}")
            };
            items.push(Self::palette_item(
                format!("theme.{name}"),
                title,
                "Appearance",
                String::new(),
                true,
            ));
        }

        items.push(Self::palette_item(
            "artwork.random",
            "Artwork: random mode",
            "Appearance",
            String::new(),
            true,
        ));

        // Privacy presets: the same named starting points the settings page
        // offers, reachable from the keyboard. "custom" is not an action.
        for preset in ["standard", "strict", "maximum"] {
            let current = self.config.privacy.preset == preset;
            let title = if current {
                format!("Privacy: {} preset (current)", preset)
            } else {
                format!("Privacy: {} preset", preset)
            };
            items.push(Self::palette_item(
                format!("privacy.preset.{preset}"),
                title,
                "Privacy",
                String::new(),
                true,
            ));
        }

        // Browser and window.
        items.push(Self::palette_item(
            "consent.disable_all",
            "Privacy: disable all optional data sharing",
            "Browser",
            String::new(),
            !consent::all_disabled(&self.config.consent),
        ));
        items.push(Self::palette_item(
            "help.show",
            Action::Help.label(),
            "Browser",
            label(Action::Help),
            true,
        ));
        items.push(Self::palette_item(
            "settings.reset",
            "Restore default settings",
            "Browser",
            String::new(),
            true,
        ));
        items.push(Self::palette_item(
            "shortcuts.reset",
            "Restore default keybindings",
            "Browser",
            String::new(),
            true,
        ));
        items.push(Self::palette_item(
            "window.minimize",
            Action::MinimizeWindow.label(),
            "Window",
            label(Action::MinimizeWindow),
            true,
        ));
        items.push(Self::palette_item(
            "window.maximize",
            Action::ToggleMaximizeWindow.label(),
            "Window",
            label(Action::ToggleMaximizeWindow),
            true,
        ));
        items.push(Self::palette_item(
            "window.close",
            Action::CloseWindow.label(),
            "Window",
            label(Action::CloseWindow),
            true,
        ));
        items
    }

    /// Execute one palette entry by its stable id. The id is validated here
    /// against the same fixed catalog and current state; nothing arbitrary is
    /// ever executed.
    fn palette_run(&mut self, id: &str) {
        if self.overlay == Some(OverlayKind::Palette) {
            self.switch_overlay(None);
        }
        let is_site = self.tabs.active().map(|tab| tab.is_site()).unwrap_or(false);
        match id {
            "tab.new" => self.new_tab(),
            "window.private" => self.spawn_private_window(),
            "artwork.random" => self.random_artwork(),
            "consent.disable_all" => self.disable_all_consent(),
            "tab.close" => {
                if let Some(tab_id) = self.tabs.active_id() {
                    self.close_tab(Some(tab_id));
                }
            }
            "tab.restore" => self.restore_tab(),
            "tab.next" => self.cycle_tabs(1, false),
            "tab.prev" => self.cycle_tabs(-1, false),
            "page.reload" if is_site => self.reload(false),
            "page.hard_reload" if is_site => self.reload(true),
            "page.stop" if is_site => self.stop(),
            "page.back" if is_site => self.history(false),
            "page.forward" if is_site => self.history(true),
            "page.find" if is_site => self.open_find(),
            "page.zoom_in" if is_site => self.zoom(1),
            "page.zoom_out" if is_site => self.zoom(-1),
            "page.zoom_reset" if is_site => self.zoom(0),
            "page.print" if is_site => self.print(),
            "page.history" => self.navigate_internal(InternalPage::History),
            "page.bookmarks" => self.navigate_internal(InternalPage::Bookmarks),
            "page.downloads" => self.navigate_internal(InternalPage::Downloads),
            "page.settings" => self.navigate_internal(InternalPage::Settings),
            "page.about" => self.navigate_internal(InternalPage::About),
            "bookmark.current" if is_site => self.edit_bookmark(None),
            "bookmark.import" => self.import_bookmarks(),
            "bookmark.export" => self.export_bookmarks(),
            "history.clear" => self.clear_history(),
            "downloads.clear_finished" => self.clear_finished_downloads(),
            "help.show" => self.switch_overlay(Some(OverlayKind::Help)),
            "settings.reset" => self.reset_settings(),
            "shortcuts.reset" => self.reset_keybindings(),
            "window.minimize" => self.window_action(WindowAction::Minimize),
            "window.maximize" => self.window_action(WindowAction::ToggleMaximize),
            "window.close" => self.window_action(WindowAction::Close),
            other => {
                if let Some(rest) = other.strip_prefix("tab.goto.") {
                    if let Ok(tab_id) = rest.parse::<u64>() {
                        self.activate_tab(tab_id);
                        return;
                    }
                } else if let Some(name) = other.strip_prefix("theme.") {
                    if Palette::named(name).is_some() {
                        let patch = SettingsPatch {
                            theme: Some(name.to_string()),
                            ..SettingsPatch::default()
                        };
                        self.update_settings(&patch);
                        return;
                    }
                } else if let Some(preset) = other.strip_prefix("privacy.preset.") {
                    // Private windows share the profile config for privacy
                    // switches (like every other setting); the patch goes
                    // through validation and the atomic save path.
                    if config::PRIVACY_PRESETS.contains(&preset) && preset != "custom" {
                        let patch = SettingsPatch {
                            privacy: Some(PrivacyPatch {
                                preset: Some(preset.to_string()),
                                ..PrivacyPatch::default()
                            }),
                            ..SettingsPatch::default()
                        };
                        self.update_settings(&patch);
                        let label = preset;
                        self.set_notice(format!("privacy preset set to {label}; every switch can still be changed on its own"));
                        return;
                    }
                }
                self.set_notice(format!("unknown palette command: {other}"));
            }
        }
    }

    // --- omnibox ---------------------------------------------------------------

    fn omni_push(
        items: &mut Vec<UiOmniItem>,
        seen: &mut HashSet<String>,
        item: UiOmniItem,
        key: Option<String>,
    ) {
        if items.len() >= OMNI_LIMIT {
            return;
        }
        if let Some(key) = key {
            if !seen.insert(key) {
                return;
            }
        }
        items.push(item);
    }

    /// Rank and de-duplicate local omnibox suggestions for `query`:
    /// direct address/search → open tabs → bookmarks → history, first wins
    /// for the same target URL. Everything comes from memory or the local
    /// store; no query ever leaves the machine.
    fn omni_items(&self, query: &str) -> Vec<UiOmniItem> {
        let mut items: Vec<UiOmniItem> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let trimmed = query.trim();

        if !trimmed.is_empty() {
            if let Some(page) = privacy::internal_page(trimmed) {
                Self::omni_push(
                    &mut items,
                    &mut seen,
                    UiOmniItem {
                        kind: "url".into(),
                        tag: "altrum".into(),
                        text: page.url().to_string(),
                        sub: format!("open internal page · {}", page.title()),
                        input: Some(page.url().to_string()),
                        tab_id: None,
                    },
                    Some(page.url().to_string()),
                );
            } else {
                match navigation::resolve(trimmed, &self.config.search) {
                    Ok(navigation::Resolved::Url(url)) => Self::omni_push(
                        &mut items,
                        &mut seen,
                        UiOmniItem {
                            kind: "url".into(),
                            tag: "url".into(),
                            text: trimmed.to_string(),
                            sub: "open address".into(),
                            input: Some(trimmed.to_string()),
                            tab_id: None,
                        },
                        Some(url.to_lowercase()),
                    ),
                    Ok(navigation::Resolved::Search { engine, url }) => Self::omni_push(
                        &mut items,
                        &mut seen,
                        UiOmniItem {
                            kind: "search".into(),
                            tag: format!("search · {engine}"),
                            text: trimmed.to_string(),
                            sub: "search the web".into(),
                            input: Some(trimmed.to_string()),
                            tab_id: None,
                        },
                        Some(url.to_lowercase()),
                    ),
                    Ok(navigation::Resolved::NewTab) | Err(_) => {}
                }
            }
        }

        // Open tabs: every tab for an empty query, otherwise tabs whose
        // title or address contains every query term.
        let terms = history::query_terms(trimmed);
        for tab in self.tabs.tabs() {
            if !terms.is_empty() {
                let haystack = format!(
                    "{}
{}
{}",
                    tab.display_title(),
                    tab.url,
                    navigation::pretty_url(&tab.url)
                )
                .to_lowercase();
                if !terms.iter().all(|term| haystack.contains(term)) {
                    continue;
                }
            }
            let domain = navigation::domain_of(&tab.url);
            let sub = if domain.is_empty() {
                "altrum · switch to tab".to_string()
            } else {
                format!("{domain} · switch to tab")
            };
            Self::omni_push(
                &mut items,
                &mut seen,
                UiOmniItem {
                    kind: "tab".into(),
                    tag: "tab".into(),
                    text: tab.display_title(),
                    sub,
                    input: None,
                    tab_id: Some(tab.id),
                },
                Some(tab.url.to_lowercase()),
            );
        }

        if let Some(store) = &self.store {
            if !trimmed.is_empty() {
                match store.search_bookmarks(trimmed, 6) {
                    Ok(rows) => {
                        for bookmark in rows {
                            Self::omni_push(
                                &mut items,
                                &mut seen,
                                UiOmniItem {
                                    kind: "bookmark".into(),
                                    tag: "bookmark".into(),
                                    sub: navigation::pretty_url(&bookmark.url),
                                    text: bookmark.title,
                                    input: Some(bookmark.url.clone()),
                                    tab_id: None,
                                },
                                Some(bookmark.url.to_lowercase()),
                            );
                        }
                    }
                    Err(error) => eprintln!("altrum: omnibox bookmark search failed: {error}"),
                }
            }
            // Recent history for an empty query, matching entries otherwise.
            // A private window never suggests from saved history: nothing
            // from the normal profile appears while browsing privately.
            let limit = if trimmed.is_empty() { 6 } else { 8 };
            let history_rows = if self.private {
                Ok(Vec::new())
            } else {
                store.search_history(trimmed, limit, Scope::Normal)
            };
            match history_rows {
                Ok(rows) => {
                    for entry in rows {
                        let title = if entry.title.trim().is_empty() {
                            history::fallback_title(&entry.url)
                        } else {
                            entry.title.clone()
                        };
                        let sub = format!(
                            "{} · visited {}×",
                            navigation::pretty_url(&entry.url),
                            entry.visit_count
                        );
                        Self::omni_push(
                            &mut items,
                            &mut seen,
                            UiOmniItem {
                                kind: "history".into(),
                                tag: "history".into(),
                                text: title,
                                sub,
                                input: Some(entry.url.clone()),
                                tab_id: None,
                            },
                            Some(entry.url.to_lowercase()),
                        );
                    }
                }
                Err(error) => eprintln!("altrum: omnibox history search failed: {error}"),
            }
        }
        items
    }

    fn toggle_help(&mut self) {
        if self.overlay == Some(OverlayKind::Help) {
            self.switch_overlay(None);
        } else {
            self.switch_overlay(Some(OverlayKind::Help));
        }
    }
}

fn ui_bookmark(bookmark: bookmarks::Bookmark) -> UiBookmark {
    UiBookmark {
        id: bookmark.id,
        url: bookmark.url,
        title: bookmark.title,
        folder: bookmark.folder,
        tags: bookmark.tags,
        created: bookmark.created,
        updated: bookmark.updated,
    }
}

/// Keep the unused-import checker honest on non-Linux builds where the
/// compile_error above is the only diagnostic users should see first.
#[allow(dead_code)]
fn _unused(_: Option<&EventLoopWindowTarget<AppEvent>>) {}

/// Refusal for exporting the in-memory permission decisions of a private
/// window: without an explicit confirmation the export is refused with a
/// message that names the persistent file it would create. Returns None when
/// the export may proceed (normal windows, or a confirmed private export).
fn private_permission_export_refusal(
    private: bool,
    confirm_persistent: bool,
    path: &std::path::Path,
) -> Option<String> {
    if private && !confirm_persistent {
        Some(format!(
            "permission decisions remembered in this private window are kept in memory only. Exporting them creates a persistent file, {}, that lists the sites you chose to remember here. Confirm the export to write it.",
            path.display()
        ))
    } else {
        None
    }
}

/// Apply the outcome of re-reading stored permission decisions. Success
/// replaces the cache and marks it verified. Failure (database locked,
/// damaged, removed, or any other read error) clears every cached decision
/// and marks the cache unverified, so an earlier "allow" never survives a
/// read that could not confirm it. Returns true when a failure dropped the
/// cache, so the caller can log the transition without spamming.
fn apply_permission_refresh(
    cache: &mut Vec<PermissionRecord>,
    verified: &mut bool,
    result: Result<Vec<PermissionRecord>, String>,
) -> bool {
    match result {
        Ok(records) => {
            *cache = records;
            *verified = true;
            false
        }
        Err(_) => {
            cache.clear();
            *verified = false;
            true
        }
    }
}

/// The stored decision that may be applied automatically for an origin and
/// kind. Returns None unless the cache was verified by a successful read for
/// this request: a stale or unverified cache is never consulted, in either
/// direction, so an "allow" that may have been revoked cannot be reused and
/// an unreadable database never turns into a silent grant.
fn stored_decision(
    cache: &[PermissionRecord],
    verified: bool,
    origin: &str,
    kind: &str,
) -> Option<&'static str> {
    if !verified {
        return None;
    }
    cache
        .iter()
        .find(|record| record.origin == origin && record.kind == kind)
        .map(|record| {
            if record.decision == "allow" {
                "allow"
            } else {
                "deny"
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    fn permission(origin: &str, kind: &str, decision: &str) -> PermissionRecord {
        PermissionRecord {
            origin: origin.to_string(),
            kind: kind.to_string(),
            decision: decision.to_string(),
            updated_at: 1,
        }
    }

    #[test]
    fn permission_cache_fails_closed_when_a_refresh_fails_and_recovers_on_success() {
        let mut cache = vec![
            permission("https://video.example", "camera", "allow"),
            permission("https://maps.example", "geolocation", "allow"),
        ];
        let mut verified = true;
        assert_eq!(
            stored_decision(&cache, verified, "https://video.example", "camera"),
            Some("allow")
        );

        // A failed read (locked or damaged database) must not leave the old
        // grants usable: the cache is emptied and marked unverified.
        let dropped = apply_permission_refresh(
            &mut cache,
            &mut verified,
            Err("database is locked".to_string()),
        );
        assert!(dropped);
        assert!(cache.is_empty());
        assert!(!verified);
        // Even if a record were somehow still present, an unverified cache
        // is never consulted for automatic answers.
        let stale = vec![permission("https://video.example", "camera", "allow")];
        assert_eq!(
            stored_decision(&stale, false, "https://video.example", "camera"),
            None
        );
        assert_eq!(
            stored_decision(&stale, false, "https://video.example", "geolocation"),
            None
        );

        // A second failure while already unverified is not reported as a
        // fresh transition.
        let dropped_again = apply_permission_refresh(
            &mut cache,
            &mut verified,
            Err("database is locked".to_string()),
        );
        assert!(dropped_again);
        assert!(!verified);

        // Recovery: the next successful read replaces the cache and makes
        // stored decisions usable again.
        let dropped = apply_permission_refresh(
            &mut cache,
            &mut verified,
            Ok(vec![permission("https://video.example", "camera", "deny")]),
        );
        assert!(!dropped);
        assert!(verified);
        assert_eq!(
            stored_decision(&cache, verified, "https://video.example", "camera"),
            Some("deny")
        );
        assert_eq!(
            stored_decision(&cache, verified, "https://video.example", "microphone"),
            None
        );
    }

    #[test]
    fn private_permission_export_is_refused_until_confirmed_and_names_the_file() {
        let path = std::path::Path::new("/data/exports/permissions-1700000000.json");
        // A private window's decisions are memory-only: the first attempt is
        // refused and the refusal names the persistent file it would create.
        let refusal = private_permission_export_refusal(true, false, path)
            .expect("an unconfirmed private export must be refused");
        assert!(refusal.contains("/data/exports/permissions-1700000000.json"));
        assert!(refusal.contains("persistent file"));
        assert!(refusal.contains("private window"));
        // Explicit confirmation lets the export proceed.
        assert!(private_permission_export_refusal(true, true, path).is_none());
        // Normal windows export their stored decisions without that step.
        assert!(private_permission_export_refusal(false, false, path).is_none());
        assert!(private_permission_export_refusal(false, true, path).is_none());
    }

    #[test]
    fn fallback_header_tracks_density_and_font_size() {
        let mut config = AppConfig::default();
        let comfortable = fallback_header_height(&config);
        config.density = "compact".into();
        let compact = fallback_header_height(&config);
        config.density = "roomy".into();
        let roomy = fallback_header_height(&config);
        assert!(compact < comfortable && comfortable < roomy);

        config.density = "comfortable".into();
        config.font_size = 18;
        assert!(fallback_header_height(&config) > comfortable);
    }

    #[test]
    fn popup_budget_allows_three_per_window_then_refills() {
        let start = Instant::now();
        let mut budget = PopupBudget::new(start);
        assert!(budget.allow(start));
        assert!(budget.allow(start + Duration::from_millis(100)));
        assert!(budget.allow(start + Duration::from_millis(200)));
        assert!(!budget.allow(start + Duration::from_millis(300)));
        assert!(!budget.allow(start + Duration::from_millis(999)));
        // Once the window has elapsed the allowance refills.
        assert!(budget.allow(start + Duration::from_millis(1000)));
        assert!(budget.allow(start + Duration::from_millis(1100)));
        assert!(budget.allow(start + Duration::from_millis(1200)));
        assert!(!budget.allow(start + Duration::from_millis(1300)));
    }
}
