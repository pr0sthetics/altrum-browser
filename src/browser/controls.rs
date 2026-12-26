//! Website-facing privacy controls: permission prompts, per-view privacy
//! settings, GPC/DNT signals, cookie policy and content blocking.
//!
//! Everything here is driven by the app (src/app/mod.rs), which owns the
//! user's settings and the privacy dashboard. Nothing in this module sends
//! data anywhere; it only configures WebKitGTK for views and the site
//! context.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use webkit2gtk::{
    CookieAcceptPolicy, CookieManagerExt, DeviceInfoPermissionRequest,
    GeolocationPermissionRequest, MediaKeySystemPermissionRequest, NotificationPermissionRequest,
    PermissionRequest, PermissionRequestExt, PointerLockPermissionRequest,
    SettingsExt as WebKitSettingsExt, UserContentInjectedFrames, UserContentManagerExt,
    UserMediaPermissionRequest, UserMediaPermissionRequestExt, UserScript, UserScriptInjectionTime,
    WebViewExt, WebsiteData, WebsiteDataAccessPermissionRequest,
    WebsiteDataAccessPermissionRequestExt, WebsiteDataManager, WebsiteDataManagerExt,
    WebsiteDataManagerExtManual, WebsiteDataTypes,
};
use wry::{WebView, WebViewExtUnix as _};

use crate::app::{AppEvent, EventSink};

/// Every permission kind Altrum can ask about and remember, with the label
/// shown in the prompt. WebKitGTK request classes that are not in this list
/// (for example "install missing media plugins" or XR sessions) map to the
/// pseudo-kind "other" and are denied outright: Altrum never asks about them
/// and never stores a decision for them, so no generic grant can come to
/// cover an unrelated class that WebKitGTK adds later. "clipboard" is a
/// distinct kind identified by its GObject class name because the
/// webkit2gtk bindings Altrum builds against do not wrap that class.
pub const PERMISSION_KINDS: [(&str, &str); 8] = [
    ("camera", "Use your camera"),
    ("microphone", "Use your microphone"),
    ("geolocation", "Know your location"),
    ("notifications", "Show notifications"),
    ("pointer_lock", "Lock your pointer"),
    ("device_info", "Read device information"),
    ("media_keys", "Use DRM / media keys"),
    ("clipboard", "Read your clipboard"),
];

/// Human label for a permission kind id.
pub fn permission_label(kind: &str) -> &'static str {
    PERMISSION_KINDS
        .iter()
        .find(|(id, _)| *id == kind)
        .map(|(_, label)| *label)
        .unwrap_or("Use a browser feature")
}

/// True when kind is one Altrum knows (used to validate stored decisions).
pub fn known_permission_kind(kind: &str) -> bool {
    PERMISSION_KINDS.iter().any(|(id, _)| *id == kind)
}

/// Most permission requests one window will hold at the same time (waiting
/// for the frame probe, the prompt queue or the user's answer). A page that
/// asks in a loop cannot grow this map without bound: requests beyond the
/// limit are denied immediately.
pub const MAX_PENDING_REQUESTS: usize = 16;

/// Most prompts one tab may have waiting for an answer. Beyond this, further
/// requests from that tab are denied at once instead of being queued, so a
/// page cannot bury the prompt overlay in a pile of dialogs.
pub const MAX_PROMPTS_PER_TAB: usize = 4;

/// How long the frame-safety probe may take before the request is denied.
/// A page whose main thread is blocked never answers evaluate_javascript;
/// without a deadline its request (and the slot it occupies) would leak.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(2000);

/// True when another request may be registered. Pure so the limit can be
/// unit-tested without a live WebKit request object.
pub fn within_pending_limit(current: usize) -> bool {
    current < MAX_PENDING_REQUESTS
}

/// True when another prompt may be queued for a tab that already has
/// "queued" prompts waiting.
pub fn within_prompt_queue_limit(queued: usize) -> bool {
    queued < MAX_PROMPTS_PER_TAB
}

/// Requests that arrived from site pages and are waiting for the user's
/// answer. WebKitGTK keeps the request alive until allow() or deny() is
/// called; dropping a request without answering would leave the page
/// waiting forever, so deny_all() answers everything still open when a tab
/// or the window goes away.
#[derive(Clone)]
pub struct PendingPermissions {
    requests: Rc<RefCell<HashMap<u64, PermissionRequest>>>,
    next_id: Rc<Cell<u64>>,
}

impl Default for PendingPermissions {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingPermissions {
    pub fn new() -> Self {
        Self {
            requests: Rc::new(RefCell::new(HashMap::new())),
            next_id: Rc::new(Cell::new(1)),
        }
    }

    /// Hold a request pending. Returns None when MAX_PENDING_REQUESTS are
    /// already held; the caller must then deny the request itself.
    fn register(&self, request: &PermissionRequest) -> Option<u64> {
        {
            let requests = self.requests.borrow();
            if !within_pending_limit(requests.len()) {
                return None;
            }
        }
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1).max(1));
        self.requests.borrow_mut().insert(id, request.clone());
        Some(id)
    }

    /// Number of requests currently held (for tests and diagnostics).
    pub fn len(&self) -> usize {
        self.requests.borrow().len()
    }

    /// True when nothing is pending.
    pub fn is_empty(&self) -> bool {
        self.requests.borrow().is_empty()
    }

    /// Answer a pending request: true allows it once, false denies it.
    /// Returns false when the id is unknown or was already answered.
    pub fn resolve(&self, id: u64, allow: bool) -> bool {
        let Some(request) = self.requests.borrow_mut().remove(&id) else {
            return false;
        };
        if allow {
            request.allow();
        } else {
            request.deny();
        }
        true
    }

    /// Deny every request still waiting. Used when a tab or window closes.
    pub fn deny_all(&self) {
        let open: Vec<PermissionRequest> = self
            .requests
            .borrow_mut()
            .drain()
            .map(|(_, request)| request)
            .collect();
        for request in open {
            request.deny();
        }
    }
}

/// Per-tab document generation counter, shared between the app and the
/// permission handler installed on that tab's site view. Every committed
/// main-frame document (typed address, link, redirect result, reload, even a
/// reload of the same origin) bumps it; same-document navigations (fragment
/// changes, History API) do not. A permission request remembers the
/// generation it arrived in and is withdrawn as soon as the counter moves,
/// so a request can never be answered for a document that replaced the one
/// that asked — including a same-origin reload, where the origin alone would
/// still match.
#[derive(Clone, Debug, Default)]
pub struct DocumentEpoch(Rc<Cell<u64>>);

impl DocumentEpoch {
    pub fn new() -> Self {
        Self(Rc::new(Cell::new(0)))
    }

    /// Current document generation for the tab.
    pub fn current(&self) -> u64 {
        self.0.get()
    }

    /// A new document was committed for the tab.
    pub fn bump(&self) {
        self.0.set(self.0.get().wrapping_add(1));
    }
}

/// Identity of one pending permission request. Everything needed to decide
/// whether an answer may still be applied lives here: the unique request id,
/// the window's tab, the requesting document's generation and the verified
/// top-level origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionTicket {
    pub id: u64,
    pub tab_id: u64,
    pub document: u64,
    pub origin: String,
}

/// True only while a request still belongs to the live document of an open
/// tab at the same origin. The app checks this when the probe succeeds (to
/// show a prompt) and again immediately before applying the user's answer
/// (to allow or remember a decision). A closed tab, a replaced or reloaded
/// document (same origin or not) or a different committed origin all make
/// the ticket stale. Pure so every combination can be unit-tested.
pub fn ticket_is_current(
    ticket: &PermissionTicket,
    tab_exists: bool,
    current_document: Option<u64>,
    current_origin: Option<&str>,
) -> bool {
    tab_exists
        && current_document == Some(ticket.document)
        && current_origin == Some(ticket.origin.as_str())
}

/// GObject class name of a permission request ("WebKitGeolocationPermissionRequest",
/// ...). Used only to tell apart request classes the compiled bindings do
/// not wrap; the class name comes from the installed WebKitGTK runtime.
fn request_class_name(request: &PermissionRequest) -> String {
    request.type_().name().to_string()
}

/// Map a WebKitGTK permission request to Altrum's kind ids, primary kind
/// first (a combined camera + microphone request lists camera first). Any
/// class Altrum does not support maps to "other".
fn permission_kinds(request: &PermissionRequest) -> Vec<String> {
    if let Some(media) = request.dynamic_cast_ref::<UserMediaPermissionRequest>() {
        let mut kinds = Vec::new();
        if media.is_for_video_device() {
            kinds.push("camera".to_string());
        }
        if media.is_for_audio_device() {
            kinds.push("microphone".to_string());
        }
        if kinds.is_empty() {
            kinds.push("other".to_string());
        }
        return kinds;
    }
    let kind = if request.is::<GeolocationPermissionRequest>() {
        "geolocation"
    } else if request.is::<NotificationPermissionRequest>() {
        "notifications"
    } else if request.is::<PointerLockPermissionRequest>() {
        "pointer_lock"
    } else if request.is::<DeviceInfoPermissionRequest>() {
        "device_info"
    } else if request.is::<MediaKeySystemPermissionRequest>() {
        "media_keys"
    } else if request_class_name(request) == "WebKitClipboardPermissionRequest" {
        // Present in WebKitGTK 2.46+ but not wrapped by the webkit2gtk crate
        // version Altrum builds against. It is a real, distinct permission
        // (reading the system clipboard), so it gets its own kind and its
        // own stored decisions instead of falling into a generic bucket.
        "clipboard"
    } else {
        "other"
    };
    vec![kind.to_string()]
}

/// The origin of the page currently committed in a view, or None when the
/// page has no web origin (about:blank, an error page, an opaque origin).
pub fn request_origin(widget: &webkit2gtk::WebView) -> Option<String> {
    let uri = widget.uri()?;
    let parsed = url::Url::parse(&uri).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let origin = parsed.origin().ascii_serialization();
    if origin.is_empty() || origin == "null" {
        None
    } else {
        Some(origin)
    }
}

/// Isolated script world used for the frame-tree probe. Running there keeps
/// page scripts from replacing the DOM accessors the probe relies on.
const FRAME_PROBE_WORLD: &str = "altrum-permission-probe";

/// Reports how many child browsing contexts and embedded elements the
/// committed top-level document has. The permission handler only treats a
/// request as a top-level page ask when both counts are exactly zero.
const FRAME_PROBE_SCRIPT: &str = r#"(function () {
  try {
    var frames = window.frames.length;
    var nodes = document.querySelectorAll('iframe,frame,object,embed,fencedframe').length;
    return 'frames=' + frames + ';nodes=' + nodes;
  } catch (error) {
    return 'error';
  }
})()"#;

/// The only probe answer that clears a request to be shown as a top-level
/// page permission prompt.
const FRAME_PROBE_CLEAN: &str = "frames=0;nodes=0";

/// Route every sensitive permission request from a site view to the app.
/// The request is held pending; the app answers with
/// PendingPermissions::resolve. A page without a web origin is denied
/// immediately. Before anything is shown, the committed document is probed
/// for embedded frames in an isolated script world: WebKitGTK attributes a
/// frame request to the top-level view and Altrum cannot tell which frame
/// really asked, so any embedded frame or an unreadable frame layout means
/// the requesting origin cannot be identified reliably and the request is
/// denied. The probe is asynchronous, so the request is bound to the
/// tab's DocumentEpoch when it arrives and checked again once the probe
/// answers; a page that changed in between (even to the same origin) is
/// denied as stale, and the app repeats the check before showing a prompt
/// and before applying an answer.
pub fn install_permission_handler(
    widget: &webkit2gtk::WebView,
    tab_id: u64,
    sink: EventSink,
    pending: PendingPermissions,
    epoch: DocumentEpoch,
) {
    widget.connect_permission_request(move |widget, request| {
        // Storage-access requests are made by embedded cross-site frames
        // asking to use their first-party cookies. Altrum never grants that,
        // so it is denied outright instead of occupying a pending slot.
        if let Some(access) = request.dynamic_cast_ref::<WebsiteDataAccessPermissionRequest>() {
            let requester = access
                .requesting_domain()
                .map(|d| d.to_string())
                .unwrap_or_else(|| "embedded site".into());
            let current = access
                .current_domain()
                .map(|d| d.to_string())
                .unwrap_or_else(|| "this page".into());
            access.deny();
            if let Some(origin) = request_origin(widget) {
                sink.send(AppEvent::PermissionRejected {
                    tab_id,
                    origin,
                    kinds: vec!["other".to_string()],
                    reason: format!(
                        "cross-site storage access ({requester} inside {current}) is not allowed"
                    ),
                });
            }
            return true;
        }
        let kinds = permission_kinds(request);
        // Unsupported request classes are denied without a prompt and are
        // never stored: there is no lasting grant that a different class
        // could later fall back to.
        if kinds.iter().any(|kind| !known_permission_kind(kind)) {
            let class = request_class_name(request);
            request.deny();
            if let Some(origin) = request_origin(widget) {
                sink.send(AppEvent::PermissionRejected {
                    tab_id,
                    origin,
                    kinds,
                    reason: format!(
                        "unsupported permission type ({class}); Altrum does not grant it"
                    ),
                });
            }
            return true;
        }
        let Some(origin) = request_origin(widget) else {
            request.deny();
            return true;
        };
        // The document generation this request belongs to, captured before
        // anything asynchronous happens. A commit of any new document for
        // this tab (including a same-origin reload) moves the counter and
        // makes the request stale everywhere it is checked below.
        let document = epoch.current();
        let Some(id) = pending.register(request) else {
            // The window already holds the maximum number of requests. Deny
            // this one at once rather than letting a page grow the queue.
            request.deny();
            sink.send(AppEvent::PermissionRejected {
                tab_id,
                origin,
                kinds,
                reason: "too many permission requests are already waiting for an answer".into(),
            });
            return true;
        };
        // One shared flag decides whether the probe callback or the deadline
        // answers the request; whichever runs first wins and the other is a
        // no-op. PendingPermissions::resolve also lets deny_all() (tab close,
        // shutdown) win without either path sending a rejection.
        let settled = Rc::new(Cell::new(false));
        {
            let timeout_settled = settled.clone();
            let timeout_pending = pending.clone();
            let timeout_sink = sink.clone();
            let timeout_origin = origin.clone();
            let timeout_kinds = kinds.clone();
            gtk::glib::timeout_add_local_once(PROBE_TIMEOUT, move || {
                if timeout_settled.get() {
                    return;
                }
                timeout_settled.set(true);
                if timeout_pending.resolve(id, false) {
                    timeout_sink.send(AppEvent::PermissionRejected {
                        tab_id,
                        origin: timeout_origin,
                        kinds: timeout_kinds,
                        reason: "the page did not answer the safety check in time".into(),
                    });
                }
            });
        }
        let probe_pending = pending.clone();
        let probe_sink = sink.clone();
        let probe_view = widget.clone();
        let probe_check = widget.clone();
        let probe_epoch = epoch.clone();
        let probe_settled = settled;
        probe_view.evaluate_javascript(
            FRAME_PROBE_SCRIPT,
            Some(FRAME_PROBE_WORLD),
            None,
            None::<&gtk::gio::Cancellable>,
            move |result| {
                if probe_settled.get() {
                    return;
                }
                probe_settled.set(true);
                // A new document was committed while the probe ran (typed
                // navigation, redirect, reload of the same origin, ...): the
                // page that asked no longer exists, so the answer is denied.
                if probe_epoch.current() != document {
                    probe_pending.resolve(id, false);
                    probe_sink.send(AppEvent::PermissionRejected {
                        tab_id,
                        origin,
                        kinds,
                        reason: "the page changed while the request was being checked".into(),
                    });
                    return;
                }
                let clean = match result {
                    Ok(value) => value.to_string() == FRAME_PROBE_CLEAN,
                    Err(_) => false,
                };
                if !clean {
                    probe_pending.resolve(id, false);
                    probe_sink.send(AppEvent::PermissionRejected {
                        tab_id,
                        origin,
                        kinds,
                        reason: "it came from a page with embedded frames, so the requesting origin cannot be identified reliably".into(),
                    });
                    return;
                }
                if request_origin(&probe_check).as_deref() != Some(origin.as_str()) {
                    probe_pending.resolve(id, false);
                    probe_sink.send(AppEvent::PermissionRejected {
                        tab_id,
                        origin,
                        kinds,
                        reason: "the page changed while the request was being checked".into(),
                    });
                    return;
                }
                probe_sink.send(AppEvent::PermissionRequested {
                    tab_id,
                    id,
                    document,
                    kinds,
                    origin,
                });
            },
        );
        true
    });
}

/// WebKitGTK settings that are privacy-sensitive and can be toggled per view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SitePrivacy {
    /// When false, WebRTC (including its non-proxied UDP paths) is disabled.
    pub webrtc: bool,
}

/// Apply SitePrivacy to a view's WebKit settings. WebKitGTK exposes no
/// setting for Referrer-Policy beyond page headers, so none is offered.
pub fn apply_site_privacy(view: &WebView, privacy: &SitePrivacy) {
    let widget = view.webview();
    let Some(settings) = WebViewExt::settings(&widget) else {
        return;
    };
    settings.set_enable_webrtc(privacy.webrtc);
    // Deliberately not set here: `enable-dns-prefetching` (deprecated 2.48)
    // and `enable-hyperlink-auditing` (deprecated 2.50) are no-ops in
    // WebKitGTK, so Altrum does not expose switches for them. See
    // docs/LIMITATIONS.md, "Engine settings Altrum cannot control".
}

/// JavaScript installed at document start that exposes the Global Privacy
/// Control and/or Do Not Track signals to page scripts. They are signals a
/// site may honour; they cannot force a site to stop collecting.
pub fn gpc_dnt_script(gpc: bool, dnt: bool) -> Option<String> {
    if !gpc && !dnt {
        return None;
    }
    let mut js = String::from("(function(){try{");
    if gpc {
        js.push_str("Object.defineProperty(navigator,'globalPrivacyControl',{value:true,enumerable:true,configurable:false});");
    }
    if dnt {
        js.push_str("Object.defineProperty(navigator,'doNotTrack',{value:'1',enumerable:true,configurable:false});");
        js.push_str("Object.defineProperty(window,'doNotTrack',{value:'1',enumerable:true,configurable:false});");
    }
    js.push_str("}catch(e){}})();");
    Some(js)
}

/// Replace the view's injected scripts with the current GPC/DNT signal
/// script (or none). Pages already loaded need a reload to see a change.
pub fn apply_gpc_dnt(view: &WebView, gpc: bool, dnt: bool) {
    let Some(manager) = view.webview().user_content_manager() else {
        return;
    };
    manager.remove_all_scripts();
    if let Some(source) = gpc_dnt_script(gpc, dnt) {
        let script = UserScript::new(
            &source,
            UserContentInjectedFrames::AllFrames,
            UserScriptInjectionTime::Start,
            &[],
            &[],
        );
        manager.add_script(&script);
    }
}

/// Apply the cookie policy and ITP setting to the site context's storage.
/// Policy: "allow" | "block_third_party" | "block_all".
pub fn apply_cookie_policy(manager: &WebsiteDataManager, policy: &str, itp: bool) {
    manager.set_itp_enabled(itp);
    let Some(cookies) = manager.cookie_manager() else {
        return;
    };
    let accept = match policy {
        "block_third_party" => CookieAcceptPolicy::NoThirdParty,
        "block_all" => CookieAcceptPolicy::Never,
        _ => CookieAcceptPolicy::Always,
    };
    cookies.set_accept_policy(accept);
}

/// Short names for the WebKitGTK website-data flags, for the dashboard.
fn data_kind_names(types: WebsiteDataTypes) -> Vec<String> {
    use WebsiteDataTypes as T;
    let mut kinds = Vec::new();
    if types.intersects(T::COOKIES) {
        kinds.push("cookies".to_string());
    }
    let storage = T::LOCAL_STORAGE
        | T::SESSION_STORAGE
        | T::INDEXEDDB_DATABASES
        | T::WEBSQL_DATABASES
        | T::OFFLINE_APPLICATION_CACHE
        | T::SERVICE_WORKER_REGISTRATIONS
        | T::PLUGIN_DATA;
    if types.intersects(storage) {
        kinds.push("storage".to_string());
    }
    let cache = T::MEMORY_CACHE | T::DISK_CACHE | T::DOM_CACHE;
    if types.intersects(cache) {
        kinds.push("cache".to_string());
    }
    if types.intersects(T::HSTS_CACHE) {
        kinds.push("hsts".to_string());
    }
    if types.intersects(T::ITP) {
        kinds.push("itp".to_string());
    }
    if types.intersects(T::DEVICE_ID_HASH_SALT) {
        kinds.push("salt".to_string());
    }
    kinds
}

/// Ask WebKitGTK for every site with stored website data. The answer is
/// posted as AppEvent::WebsiteDataListed.
pub fn fetch_website_data(manager: &WebsiteDataManager, sink: EventSink) {
    manager.fetch(
        WebsiteDataTypes::ALL,
        None::<&gtk::gio::Cancellable>,
        move |result| match result {
            Ok(rows) => {
                let listed = rows
                    .iter()
                    .map(|data| {
                        let name = data.name().map(|name| name.to_string()).unwrap_or_default();
                        let size = data.size(WebsiteDataTypes::ALL);
                        (name, size, data_kind_names(data.types()))
                    })
                    .collect();
                sink.send(AppEvent::WebsiteDataListed(listed));
            }
            Err(error) => {
                eprintln!("altrum: could not list website data: {error}");
                sink.send(AppEvent::WebsiteDataListed(Vec::new()));
            }
        },
    );
}

/// Clear all website data of the given types. Scope is echoed back in
/// AppEvent::WebsiteDataCleared.
pub fn clear_website_data(
    manager: &WebsiteDataManager,
    types: WebsiteDataTypes,
    scope: &str,
    sink: EventSink,
) {
    let scope = scope.to_string();
    manager.clear(
        types,
        gtk::glib::TimeSpan(0),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            let (ok, message) = match result {
                Ok(()) => (true, String::new()),
                Err(error) => (false, error.message().to_string()),
            };
            sink.send(AppEvent::WebsiteDataCleared { scope, ok, message });
        },
    );
}

/// True when a WebKit website-data name (host, optionally dot-prefixed)
/// belongs to host or one of its subdomains.
pub fn site_name_matches(name: &str, host: &str) -> bool {
    let name = name.trim_start_matches('.');
    name.eq_ignore_ascii_case(host)
        || (name.len() > host.len()
            && name.as_bytes()[name.len() - host.len() - 1] == b'.'
            && name[name.len() - host.len()..].eq_ignore_ascii_case(host))
}

/// Delete every piece of WebKitGTK website data stored for host and its
/// subdomains. Reports through AppEvent::WebsiteDataCleared with scope
/// "site:<host>".
pub fn remove_site_data(manager: &WebsiteDataManager, host: &str, sink: EventSink) {
    let manager = manager.clone();
    let host = host.to_string();
    let fetch_manager = manager.clone();
    fetch_manager.fetch(
        WebsiteDataTypes::ALL,
        None::<&gtk::gio::Cancellable>,
        move |result| {
            let scope = format!("site:{host}");
            let rows = match result {
                Ok(rows) => rows,
                Err(error) => {
                    sink.send(AppEvent::WebsiteDataCleared {
                        scope,
                        ok: false,
                        message: error.message().to_string(),
                    });
                    return;
                }
            };
            let matching: Vec<WebsiteData> = rows
                .into_iter()
                .filter(|data| {
                    data.name()
                        .map(|name| site_name_matches(&name, &host))
                        .unwrap_or(false)
                })
                .collect();
            if matching.is_empty() {
                sink.send(AppEvent::WebsiteDataCleared {
                    scope,
                    ok: true,
                    message: "no stored data".to_string(),
                });
                return;
            }
            let refs: Vec<&WebsiteData> = matching.iter().collect();
            manager.remove(
                WebsiteDataTypes::ALL,
                &refs,
                None::<&gtk::gio::Cancellable>,
                move |result| {
                    let (ok, message) = match result {
                        Ok(()) => (true, String::new()),
                        Err(error) => (false, error.message().to_string()),
                    };
                    sink.send(AppEvent::WebsiteDataCleared { scope, ok, message });
                },
            );
        },
    );
}

/// Compiled content-blocker rules, shared by every site view's user content
/// manager. The filter JSON ships with Altrum; only WebKitGTK's compiled
/// bytecode is cached in the profile directory.
#[derive(Clone)]
pub struct ContentFilter {
    state: Rc<RefCell<FilterState>>,
}

struct FilterState {
    filter: Option<*mut webkit2gtk::ffi::WebKitUserContentFilter>,
    fingerprint: String,
}

impl Drop for FilterState {
    fn drop(&mut self) {
        if let Some(filter) = self.filter.take() {
            // Safety: the pointer came from
            // webkit_user_content_filter_store_save_finish (transfer full)
            // and is unreferenced exactly once, here or when replaced.
            unsafe { webkit2gtk::ffi::webkit_user_content_filter_unref(filter) };
        }
    }
}

/// How long a compile may block the caller before the previous rules stay.
const FILTER_COMPILE_TIMEOUT: Duration = Duration::from_millis(1500);

impl Default for ContentFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentFilter {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FilterState {
                filter: None,
                fingerprint: String::new(),
            })),
        }
    }

    /// Fingerprint of the rules currently compiled in, empty when none.
    pub fn fingerprint(&self) -> String {
        self.state.borrow().fingerprint.clone()
    }

    /// True once a compiled filter is held.
    pub fn is_active(&self) -> bool {
        self.state.borrow().filter.is_some()
    }

    /// Compile the JSON into the on-disk filter store and make it the active
    /// filter. A no-op when fingerprint matches the active rules. On any
    /// failure the previously active filter (if any) stays in place.
    pub fn install(&self, identifier: &str, json: &str, fingerprint: &str) -> Result<(), String> {
        use gtk::glib::translate::ToGlibPtr;
        use webkit2gtk::ffi;

        if self.state.borrow().filter.is_some() && self.state.borrow().fingerprint == fingerprint {
            return Ok(());
        }
        let dir = crate::storage::app_data_dir()
            .join("webkit")
            .join("blocking");
        crate::storage::ensure_private_dir(&dir)?;
        let c_dir = std::ffi::CString::new(dir.to_string_lossy().as_bytes())
            .map_err(|_| "invalid content filter store path".to_string())?;
        let c_id = std::ffi::CString::new(identifier)
            .map_err(|_| "invalid content filter identifier".to_string())?;
        let store = unsafe { ffi::webkit_user_content_filter_store_new(c_dir.as_ptr()) };
        if store.is_null() {
            return Err("could not open the content filter store".to_string());
        }

        // One strong Rc reference is handed to the async callback through
        // Rc::into_raw; the callback takes it back with Rc::from_raw. Keeping
        // slot here as well means the callback can never touch freed memory,
        // even if it fires after this function stops waiting.
        let slot: Rc<RefCell<Option<Result<usize, String>>>> = Rc::new(RefCell::new(None));
        let raw = Rc::into_raw(slot.clone());
        let bytes = gtk::glib::Bytes::from(json.as_bytes());
        unsafe {
            ffi::webkit_user_content_filter_store_save(
                store,
                c_id.as_ptr(),
                bytes.to_glib_none().0,
                std::ptr::null_mut(),
                Some(filter_saved_cb),
                raw as gtk::glib::ffi::gpointer,
            );
        }

        // Wait (bounded) for the compile. The bundled rule set is small and
        // compiles in well under the timeout; iterating the default main
        // context without blocking lets the completion callback run while
        // the outer Tao loop is paused inside this call.
        let deadline = Instant::now() + FILTER_COMPILE_TIMEOUT;
        let context = gtk::glib::MainContext::default();
        loop {
            if slot.borrow().is_some() || Instant::now() >= deadline {
                break;
            }
            if !context.iteration(false) {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        // The store is only needed to start the async save; the callback's
        // source object keeps it alive until completion.
        unsafe { gtk::glib::gobject_ffi::g_object_unref(store as *mut _) };

        let outcome = slot.borrow_mut().take();
        let Some(outcome) = outcome else {
            return Err(
                "content filter compilation did not finish in time; protection is unchanged"
                    .to_string(),
            );
        };
        match outcome {
            Ok(ptr) => {
                let filter = ptr as *mut ffi::WebKitUserContentFilter;
                let previous = self.state.borrow_mut().filter.replace(filter);
                if let Some(previous) = previous {
                    unsafe { ffi::webkit_user_content_filter_unref(previous) };
                }
                self.state.borrow_mut().fingerprint = fingerprint.to_string();
                Ok(())
            }
            Err(message) => Err(message),
        }
    }

    /// Forget the active filter (content blocking switched off).
    pub fn uninstall(&self) {
        let mut state = self.state.borrow_mut();
        if let Some(filter) = state.filter.take() {
            unsafe { webkit2gtk::ffi::webkit_user_content_filter_unref(filter) };
        }
        state.fingerprint.clear();
    }

    /// Remove every content filter from a view's user content manager (used
    /// for exempt sites and when blocking is switched off).
    pub fn remove_from(view: &WebView) {
        if let Some(manager) = view.webview().user_content_manager() {
            manager.remove_all_filters();
        }
    }

    /// Replace any filter on the view's user content manager with the active
    /// one (or none when no filter is compiled).
    pub fn apply(&self, view: &WebView) {
        use gtk::glib::translate::ToGlibPtr;
        let Some(manager) = view.webview().user_content_manager() else {
            return;
        };
        manager.remove_all_filters();
        let state = self.state.borrow();
        if let Some(filter) = state.filter {
            // webkit_user_content_manager_add_filter is not exposed by the
            // safe bindings (only remove_all_filters is), so the raw function
            // is used; the manager adds its own reference to the filter.
            unsafe {
                webkit2gtk::ffi::webkit_user_content_manager_add_filter(
                    manager.to_glib_none().0,
                    filter,
                );
            }
        }
    }
}

/// Completion callback for webkit_user_content_filter_store_save.
///
/// Safety: user_data must be the pointer produced by Rc::into_raw in
/// ContentFilter::install, handed over exactly once.
unsafe extern "C" fn filter_saved_cb(
    source: *mut gtk::glib::gobject_ffi::GObject,
    result: *mut gtk::gio::ffi::GAsyncResult,
    user_data: gtk::glib::ffi::gpointer,
) {
    use webkit2gtk::ffi;
    // Take back the strong reference that Rc::into_raw handed over.
    let slot = Rc::from_raw(user_data as *const RefCell<Option<Result<usize, String>>>);
    let mut error: *mut gtk::glib::ffi::GError = std::ptr::null_mut();
    let filter = ffi::webkit_user_content_filter_store_save_finish(
        source as *mut ffi::WebKitUserContentFilterStore,
        result,
        &mut error,
    );
    let outcome = if !filter.is_null() {
        Ok(filter as usize)
    } else if !error.is_null() {
        let error: gtk::glib::Error = gtk::glib::translate::from_glib_full(error);
        Err(format!("WebKitGTK rejected the content filter: {error}"))
    } else {
        Err("WebKitGTK rejected the content filter".to_string())
    };
    *slot.borrow_mut() = Some(outcome);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_labels_cover_every_known_kind() {
        for (id, label) in PERMISSION_KINDS {
            assert!(known_permission_kind(id));
            assert_eq!(permission_label(id), label);
            assert!(!label.is_empty());
        }
        // "clipboard" is a distinct supported kind; "other" is the
        // pseudo-kind for unsupported classes and is never a known kind, so
        // it can never be stored or reused as a generic grant.
        assert!(known_permission_kind("clipboard"));
        assert!(!known_permission_kind("other"));
        assert_eq!(permission_label("clipboard"), "Read your clipboard");
        assert_eq!(permission_label("other"), "Use a browser feature");
        assert_eq!(permission_label("unknown-kind"), "Use a browser feature");
    }

    #[test]
    fn permission_tickets_are_bound_to_tab_document_and_origin() {
        let ticket = PermissionTicket {
            id: 7,
            tab_id: 3,
            document: 4,
            origin: "https://camera.example".to_string(),
        };
        // The live document of an open tab at the same origin: still valid.
        assert!(ticket_is_current(
            &ticket,
            true,
            Some(4),
            Some("https://camera.example")
        ));
        // Closed tab.
        assert!(!ticket_is_current(
            &ticket,
            false,
            Some(4),
            Some("https://camera.example")
        ));
        // Same-origin reload or navigation: origin matches, document moved.
        assert!(!ticket_is_current(
            &ticket,
            true,
            Some(5),
            Some("https://camera.example")
        ));
        // No current document (tab without a view / unknown epoch).
        assert!(!ticket_is_current(
            &ticket,
            true,
            None,
            Some("https://camera.example")
        ));
        // Different committed origin (different scheme, port or host).
        assert!(!ticket_is_current(
            &ticket,
            true,
            Some(4),
            Some("http://camera.example")
        ));
        assert!(!ticket_is_current(
            &ticket,
            true,
            Some(4),
            Some("https://camera.example:8443")
        ));
        assert!(!ticket_is_current(
            &ticket,
            true,
            Some(4),
            Some("https://other.example")
        ));
        assert!(!ticket_is_current(&ticket, true, Some(4), None));

        // The epoch wraps only after 2^64 commits and a bump is always seen
        // by every clone sharing the counter (the handler and the app each
        // hold one).
        let epoch = DocumentEpoch::new();
        let handler_side = epoch.clone();
        assert_eq!(epoch.current(), 0);
        epoch.bump();
        assert_eq!(handler_side.current(), 1);
        handler_side.bump();
        assert_eq!(epoch.current(), 2);
    }

    #[test]
    fn gpc_and_dnt_scripts_are_absent_unless_requested() {
        assert!(gpc_dnt_script(false, false).is_none());
        let gpc = gpc_dnt_script(true, false).unwrap();
        assert!(gpc.contains("globalPrivacyControl"));
        assert!(!gpc.contains("doNotTrack"));
        let dnt = gpc_dnt_script(false, true).unwrap();
        assert!(!dnt.contains("globalPrivacyControl"));
        assert!(dnt.contains("navigator,'doNotTrack'"));
        assert!(dnt.contains("window,'doNotTrack'"));
        let both = gpc_dnt_script(true, true).unwrap();
        assert!(both.contains("globalPrivacyControl") && both.contains("doNotTrack"));
    }

    #[test]
    fn site_names_match_hosts_and_subdomains_only() {
        assert!(site_name_matches("example.com", "example.com"));
        assert!(site_name_matches(".example.com", "example.com"));
        assert!(site_name_matches("sub.example.com", "example.com"));
        assert!(!site_name_matches("notexample.com", "example.com"));
        assert!(!site_name_matches("example.com.evil.test", "example.com"));
        assert!(!site_name_matches("example.org", "example.com"));
    }

    #[test]
    fn pending_request_and_prompt_queue_limits_are_finite_and_pure() {
        // A page asking in a loop must hit a hard limit, never grow the
        // held-request map or the tab's prompt queue without bound.
        assert!(within_pending_limit(0));
        assert!(within_pending_limit(MAX_PENDING_REQUESTS - 1));
        assert!(!within_pending_limit(MAX_PENDING_REQUESTS));
        assert!(!within_pending_limit(usize::MAX));
        assert!(within_prompt_queue_limit(0));
        assert!(within_prompt_queue_limit(MAX_PROMPTS_PER_TAB - 1));
        assert!(!within_prompt_queue_limit(MAX_PROMPTS_PER_TAB));
        assert!(!within_prompt_queue_limit(usize::MAX));
        // Relations between constants are checked at compile time.
        const { assert!(MAX_PROMPTS_PER_TAB <= MAX_PENDING_REQUESTS) };
        // The probe deadline is short enough to free a wedged slot quickly
        // and long enough for a healthy page to answer.
        const {
            assert!(PROBE_TIMEOUT.as_millis() >= 500);
            assert!(PROBE_TIMEOUT.as_millis() <= 5000);
        }
        // A fresh registry holds nothing and accepts up to the limit.
        let pending = PendingPermissions::new();
        assert!(pending.is_empty());
        assert_eq!(pending.len(), 0);
        assert!(!pending.resolve(1, true));
    }
}
