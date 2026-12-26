//! WebView construction and native WebKit hooks for the Linux backend.
//!
//! Trust boundary in one sentence: **only [`build_chrome`] installs an IPC
//! handler and a `browser:` protocol**; [`build_content`] is used for every
//! untrusted page and can only emit read-only engine events into the app's
//! event channel.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use webkit2gtk::{
    Download, DownloadExt, FindControllerExt, FindOptions, NavigationPolicyDecision,
    NavigationPolicyDecisionExt, NetworkError, PolicyDecisionExt, PolicyDecisionType,
    URIRequestExt, URIResponseExt, WebContextExt, WebProcessTerminationReason, WebViewExt,
};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::http;
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtUnix, WebViewExtUnix,
};

pub mod controls;
pub use controls::*;

use crate::app::keys::Registry;
use crate::app::{AppEvent, EventSink};
use crate::commands::UiCommand;
use crate::downloads::{self, DownloadRecord, DownloadState, NewDownload};
use crate::find::FIND_MATCH_CAP as FIND_CAP;
use crate::history;
use crate::navigation::Security;
use crate::privacy;
use crate::store::{Store, MAX_DOWNLOAD_ROWS};
use crate::ui;

pub const CHROME_BG: (u8, u8, u8, u8) = (9, 9, 9, 255);
/// Canvas color behind site pages. WebKitGTK paints this wherever a page
/// does not set its own background, so it must be the web default (white);
/// a dark value here made unstyled pages render black-on-black. The browser
/// chrome keeps its own dark background.
pub const SITE_BG: (u8, u8, u8, u8) = (255, 255, 255, 255);

/// Find options used for every in-page search: case-insensitive and wrapping.
pub const FIND_OPTIONS: u32 =
    FindOptions::CASE_INSENSITIVE.bits() | FindOptions::WRAP_AROUND.bits();
/// Upper bound on matches searched per query. When it is reached WebKit
/// reports `u32::MAX`; the UI treats [`crate::find::FIND_MATCH_CAP`] as
/// "cap or more".
pub const FIND_MATCH_CAP: u32 = FIND_CAP as u32;

mod canvas_impl {
    use gtk::glib;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Canvas;

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "AltrumCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Fixed;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        // Report nothing so the window's minimum size comes from tao's
        // geometry hints instead of the largest WebView bound.
        fn preferred_width(&self) -> (i32, i32) {
            (0, 0)
        }

        fn preferred_height(&self) -> (i32, i32) {
            (0, 0)
        }
    }

    impl ContainerImpl for Canvas {}
    impl FixedImpl for Canvas {}
}

gtk::glib::wrapper! {
    pub struct Canvas(ObjectSubclass<canvas_impl::Canvas>)
        @extends gtk::Fixed, gtk::Container, gtk::Widget,
        @implements gtk::Buildable;
}

impl Default for Canvas {
    fn default() -> Self {
        gtk::glib::Object::new()
    }
}

/// Create the container that holds the chrome and site WebViews.
///
/// wry positions a WebView inside a `GtkFixed` by setting the WebView's size
/// request to its bounds, and GTK folds a window child's requisition into the
/// window's minimum size. With a plain `GtkFixed` the window could therefore
/// never shrink below its largest WebView (at startup, the full-window
/// chrome), which broke maximize and grip resizing. [`Canvas`] keeps the same
/// child layout while contributing no minimum size of its own.
pub fn canvas() -> gtk::Fixed {
    Canvas::default().upcast()
}

/// Build a positioned rectangle in logical pixels.
pub fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(width.max(1), height.max(1)).into(),
    }
}

fn serve_asset(request: &http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> {
    let uri = request.uri().to_string();
    let path = privacy::trusted_asset_path(&uri);
    let resolved = path
        .as_deref()
        .and_then(|p| ui::asset(p).map(|asset| (p, asset)));

    match resolved {
        Some((path, (mime, bytes))) => {
            let mut builder = http::Response::builder()
                .status(200)
                .header("content-type", mime)
                .header("x-content-type-options", "nosniff")
                .header("cache-control", "no-store")
                .header("referrer-policy", "no-referrer");
            if path == "index.html" {
                builder = builder.header("content-security-policy", ui::content_security_policy());
            }
            builder
                .body(Cow::Owned(bytes.to_vec()))
                .unwrap_or_else(|_| http::Response::new(Cow::Borrowed(&b"not found"[..])))
        }
        None => http::Response::builder()
            .status(404)
            .header("content-type", "text/plain; charset=utf-8")
            .header("x-content-type-options", "nosniff")
            .body(Cow::Borrowed(&b"not found"[..]))
            .expect("static 404 response is valid"),
    }
}

/// Create the single privileged chrome WebView. It is the only WebView that
/// receives an IPC handler or lives in the context where the `browser:`
/// custom protocol is registered. `ctx` is the chrome-only [`WebContext`];
/// site views use a separate context so they cannot resolve `browser:` URLs.
pub fn build_chrome(
    fixed: &gtk::Fixed,
    width: u32,
    height: u32,
    sink: EventSink,
    ctx: &mut WebContext,
) -> Result<WebView, String> {
    let nav_sink = sink.clone();
    let builder = WebViewBuilder::new_with_web_context(ctx)
        .with_id("altrum-chrome")
        .with_bounds(rect(0, 0, width, height))
        .with_background_color(CHROME_BG)
        .with_focused(true)
        .with_devtools(cfg!(debug_assertions))
        .with_custom_protocol("browser".into(), move |_id, request| serve_asset(&request))
        .with_navigation_handler(move |url| {
            if privacy::is_trusted_ui_url(&url) {
                true
            } else {
                nav_sink.send(AppEvent::BlockedChromeNavigation(url));
                false
            }
        })
        .with_ipc_handler(move |request| match UiCommand::parse(request.body()) {
            Ok(command) => sink.send(AppEvent::UiCommand(command)),
            Err(error) => sink.send(AppEvent::UiError(error.to_string())),
        })
        .with_url(privacy::CHROME_URL);

    builder
        .build_gtk(fixed)
        .map_err(|error| format!("could not create chrome view: {error}"))
}

/// Hard cap on calls waiting for an engine answer in one WebView. A healthy
/// engine answers every call, so the queue stays at a handful of entries (the
/// UI coalesces keystrokes to one call per animation frame); the cap only
/// stops memory growth if an engine stops emitting signals altogether. When
/// reached, further controller calls are not issued (and therefore create no
/// new obligation to answer).
pub const MAX_FIND_PENDING: usize = 1024;

/// Per-tab FIFO of sequence numbers for in-page find calls.
///
/// WebKitGTK's `FindController` emits untagged `found-text` /
/// `failed-to-find-text` signals. The documented contract, confirmed in
/// WebKit's `FindController`/`FindStringCallbackAggregator` sources and by
/// measurement against WebKitGTK 2.54.5, is that every `search`, `search_next`,
/// `search_previous` and clear call emits exactly one terminal signal, in
/// issue order, even when superseded by a newer search or when the page
/// navigates. [`FindQueue`] pairs each call with its sequence number; the
/// signal handlers pop the oldest one, so a late answer can be recognised as
/// stale by [`crate::find::FindSession`].
///
/// Identifiers come from the app-wide [`crate::find::RequestIds`] allocator,
/// so they strictly increase over the life of the queue; `push` asserts that,
/// which is what makes reuse across find sessions impossible.
#[derive(Clone, Debug, Default)]
pub struct FindQueue {
    pending: Rc<RefCell<VecDeque<u64>>>,
    last_pushed: Rc<RefCell<u64>>,
}

impl FindQueue {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&self, seq: u64) {
        debug_assert!(
            seq > *self.last_pushed.borrow(),
            "find request id {seq} is not newer than the previous one"
        );
        *self.last_pushed.borrow_mut() = seq;
        self.pending.borrow_mut().push_back(seq);
    }

    fn pop(&self) -> Option<u64> {
        self.pending.borrow_mut().pop_front()
    }

    /// Number of calls still waiting for an engine answer.
    pub fn pending(&self) -> usize {
        self.pending.borrow().len()
    }

    fn has_capacity(&self) -> bool {
        self.pending() < MAX_FIND_PENDING
    }

    /// Forget every awaited answer. Only valid when the engine that owed
    /// them can no longer send them: the web process died (its pending IPC
    /// replies are lost), so keeping the entries would permanently shift
    /// every later signal onto the wrong request.
    pub fn reset_after_process_death(&self) {
        self.pending.borrow_mut().clear();
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.pending.borrow().len()
    }
}

/// What WebKitGTK reports for a navigation. Returned separately so tests can
/// check the policy without a display.
fn navigation_allowed(uri: &str) -> bool {
    // WebKitGTK's decide-policy signal has no API to tell the main frame from
    // a subframe (measured: `frame_name` is `None` for both, and the same
    // signal fires for iframe loads). One rule therefore applies to both:
    // web URLs and `about:blank` as before, plus `about:srcdoc` so documents
    // using inline `srcdoc` frames render. `about:srcdoc` cannot be used for a
    // top-level document. `data:`, `file:`, `javascript:` and custom schemes
    // stay refused everywhere; App-level handlers additionally reject any
    // non-web URL that reaches a main-frame event.
    privacy::is_allowed_site_url(uri) || uri == "about:srcdoc"
}

/// Create an untrusted site WebView for one tab. No IPC handler, no custom
/// protocol access, default-deny permissions, and web-only navigation.
///
/// Returns the view together with the [`FindQueue`] that correlates its find
/// calls; the caller must hand that queue to every find call on the view.
/// The shared site WebKit context's WebsiteDataManager (cookie policy,
/// website-data listing and clearing). wry keeps its WebKit context private,
/// so this builds one hidden, never-loaded probe view on the same context and
/// reads the manager from it. The context itself is owned by the caller and
/// outlives the probe.
pub fn site_data_manager(
    fixed: &gtk::Fixed,
    ctx: &mut WebContext,
) -> Option<webkit2gtk::WebsiteDataManager> {
    let probe = WebViewBuilder::new_with_web_context(ctx)
        .with_visible(false)
        .with_focused(false)
        .build_gtk(fixed)
        .ok()?;
    let manager = probe
        .webview()
        .web_context()
        .and_then(|context| context.website_data_manager());
    drop(probe);
    manager
}

#[allow(clippy::too_many_arguments)]
pub fn build_content(
    fixed: &gtk::Fixed,
    tab_id: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    url: &str,
    visible: bool,
    zoom: f64,
    private: bool,
    sink: EventSink,
    ctx: &mut WebContext,
    registry: Rc<RefCell<Registry>>,
    pending: PendingPermissions,
    epoch: DocumentEpoch,
) -> Result<(WebView, FindQueue), String> {
    let id = format!("site-{tab_id}");
    let title_sink = sink.clone();
    let load_sink = sink.clone();
    let window_sink = sink.clone();

    // wry's built-in download handler is deliberately not installed: it
    // connects a new context-level `download-started` handler for every view
    // built on the same context, so once two site views share a context a
    // single download is handled (and cancelled) several times over. The
    // DownloadBridge's own handler, installed once per context by
    // DownloadBridge::hook, owns the whole download lifecycle instead.
    let mut builder = WebViewBuilder::new_with_web_context(ctx)
        .with_id(id.as_str())
        .with_bounds(rect(x, y, width, height))
        .with_background_color(SITE_BG)
        .with_visible(visible)
        .with_focused(false)
        .with_devtools(cfg!(debug_assertions))
        .with_new_window_req_handler(move |target, _features| {
            // `Deny` tells wry not to create a window of its own; the URL is
            // handed to the app's single, rate-limited new-tab path instead.
            window_sink.send(AppEvent::OpenInNewTab {
                source: tab_id,
                url: target,
            });
            NewWindowResponse::Deny
        })
        .with_document_title_changed_handler(move |title| {
            title_sink.send(AppEvent::EngineTitleChanged { tab_id, title });
        })
        .with_on_page_load_handler(move |event, target| match event {
            // wry reports `Committed` as `Started`: the URL is the final one
            // after redirects and only main-frame loads emit these events.
            PageLoadEvent::Started => load_sink.send(AppEvent::EngineLoadStarted {
                tab_id,
                url: target,
            }),
            PageLoadEvent::Finished => load_sink.send(AppEvent::EngineLoadFinished {
                tab_id,
                url: target,
            }),
        })
        .with_url(url);
    if private {
        // Ephemeral context per view: no cookies, cache, storage or
        // permission grants outlive the view, and nothing is shared with
        // normal windows or other private tabs.
        builder = builder.with_incognito(true);
    }

    let view = builder
        .build_gtk(fixed)
        .map_err(|error| format!("could not create site view: {error}"))?;

    let _ = view.zoom(zoom);
    let widget = view.webview();
    install_navigation_policy(&widget, tab_id, sink.clone());
    install_load_and_security_hooks(&widget, tab_id, sink.clone());
    let queue = FindQueue::new();
    connect_find_events(&widget, tab_id, queue.clone(), sink.clone());
    install_permission_handler(&widget, tab_id, sink.clone(), pending, epoch);
    install_site_key_handler(&widget, sink, registry);
    Ok((view, queue))
}

/// Allow only web destinations; everything else is ignored and reported.
/// WebKitGTK's decide-policy fires for links, script navigations, redirects
/// and iframe loads alike (main frame and subframes cannot be distinguished).
fn install_navigation_policy(widget: &webkit2gtk::WebView, tab_id: u64, sink: EventSink) {
    widget.connect_decide_policy(move |_widget, decision, policy_type| {
        if policy_type != PolicyDecisionType::NavigationAction {
            return false;
        }
        let Some(policy) = decision.dynamic_cast_ref::<NavigationPolicyDecision>() else {
            return false;
        };
        let Some(action) = policy.navigation_action() else {
            return false;
        };
        let uri = action
            .request()
            .and_then(|request| request.uri())
            .map(|uri| uri.to_string())
            .unwrap_or_default();
        if navigation_allowed(&uri) {
            decision.use_();
        } else {
            sink.send(AppEvent::BlockedNavigation { tab_id, url: uri });
            decision.ignore();
        }
        true
    });
}

/// Human-readable TLS certificate problems, from the flags WebKit reports.
fn tls_error_reasons(flags: gtk::gio::TlsCertificateFlags) -> Vec<&'static str> {
    use gtk::gio::TlsCertificateFlags as F;
    let mut reasons = Vec::new();
    if flags.contains(F::UNKNOWN_CA) {
        reasons.push("untrusted certificate authority");
    }
    if flags.contains(F::BAD_IDENTITY) {
        reasons.push("hostname mismatch");
    }
    if flags.contains(F::EXPIRED) {
        reasons.push("expired certificate");
    }
    if flags.contains(F::NOT_ACTIVATED) {
        reasons.push("certificate not yet valid");
    }
    if flags.contains(F::REVOKED) {
        reasons.push("revoked certificate");
    }
    if flags.contains(F::INSECURE) {
        reasons.push("insecure certificate algorithm");
    }
    if flags.contains(F::GENERIC_ERROR) {
        reasons.push("certificate validation failed");
    }
    if reasons.is_empty() {
        reasons.push("certificate could not be verified");
    }
    reasons
}

/// Short human-readable reason for a `web-process-terminated` signal. The
/// app puts it in the status notice; newer WebKit reasons map to the generic
/// fallback instead of being hidden.
fn termination_reason_text(reason: WebProcessTerminationReason) -> &'static str {
    match reason {
        WebProcessTerminationReason::Crashed => "crashed",
        WebProcessTerminationReason::ExceededMemoryLimit => "ran out of memory",
        WebProcessTerminationReason::TerminatedByApi => "was terminated",
        _ => "ended unexpectedly",
    }
}

/// Attach main-frame load notifications, URL changes, TLS failures and
/// network failures to a site WebView.
fn install_load_and_security_hooks(widget: &webkit2gtk::WebView, tab_id: u64, sink: EventSink) {
    // `notify::uri` fires on document commit, fragment changes and
    // History-API updates, and (measured) does not fire for subframe or
    // pushState-less navigation; it is the main-frame URL signal.
    let uri_sink = sink.clone();
    widget.connect_uri_notify(move |webview| {
        if let Some(uri) = webview.uri() {
            uri_sink.send(AppEvent::EngineUrlChanged {
                tab_id,
                url: uri.to_string(),
            });
        }
    });

    // Certificate failures: report them and return `false` so the load fails.
    // Returning `true` would mean "handled" and let a page load over an
    // invalid certificate, which Altrum never does.
    let tls_sink = sink.clone();
    widget.connect_load_failed_with_tls_errors(
        move |_webview, failing_uri, _certificate, flags| {
            tls_sink.send(AppEvent::EngineTlsError {
                tab_id,
                url: failing_uri.to_string(),
                reasons: tls_error_reasons(flags).join(", "),
            });
            false
        },
    );

    // A page's web process ended (crash, memory limit, API termination). The
    // pending find calls can never be answered and are discarded by the app;
    // the tab itself is kept and only the user's Reload starts a new process.
    let term_sink = sink.clone();
    widget.connect_web_process_terminated(move |_webview, reason| {
        term_sink.send(AppEvent::EngineProcessTerminated {
            tab_id,
            reason: termination_reason_text(reason).to_string(),
        });
    });

    // Network-level failures (refused connection, DNS failure, offline, …).
    // User stops surface as `Cancelled` and are not failures.
    widget.connect_load_failed(move |_webview, _event, failing_uri, error| {
        if error.matches(NetworkError::Cancelled) {
            return false;
        }
        sink.send(AppEvent::EngineLoadFailed {
            tab_id,
            url: failing_uri.to_string(),
            error: error.message().to_string(),
        });
        false
    });
}

/// Transport security for the committed document in `view`: the URL decides
/// the scheme, and only WebKit's own TLS information for the main resource
/// can promote an `https:` page to [`Security::Verified`].
pub fn site_security(view: &WebView, url: &str) -> Security {
    let base = Security::from_url(url);
    if base != Security::HttpsPending {
        return base;
    }
    match view.webview().tls_info() {
        Some((_certificate, flags)) if flags.is_empty() => Security::Verified,
        Some(_) => Security::CertError,
        None => Security::HttpsPending,
    }
}

/// Attach browser shortcuts directly to a site WebView's GTK widget. Page
/// scripts never see a mapped shortcut because GTK stops propagation here;
/// unmapped keys (typing, Escape, text-editing chords, …) proceed normally.
///
/// The lookup goes through the shared [`Registry`] (the same table the
/// chrome UI receives in its keymap snapshot), so user overrides and disabled
/// shortcuts apply identically to site pages and to the browser chrome.
fn install_site_key_handler(
    widget: &webkit2gtk::WebView,
    sink: EventSink,
    registry: Rc<RefCell<Registry>>,
) {
    widget.connect_key_press_event(move |_widget, event| {
        let state = event.state();
        let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gtk::gdk::ModifierType::MOD1_MASK);
        let Some(key) = crate::app::keys::key_name_from_gdk(event.keyval()) else {
            return gtk::glib::Propagation::Proceed;
        };
        let action = registry
            .try_borrow()
            .ok()
            .and_then(|registry| registry.action_for(ctrl, shift, alt, &key));
        match action {
            Some(action) => {
                sink.send(AppEvent::Shortcut(action));
                gtk::glib::Propagation::Stop
            }
            None => gtk::glib::Propagation::Proceed,
        }
    });
}

/// Re-stack the chrome WebView above all site WebViews in the shared
/// `GtkFixed`. Wry's Linux backend parents each WebView directly to the fixed
/// container; GTK draws later children on top, so removing and re-putting the
/// chrome widget raises it without touching site views.
pub fn raise_chrome(fixed: &gtk::Fixed, chrome: &WebView) {
    let widget = chrome.webview();
    let Some(parent) = widget.parent() else {
        return;
    };
    if parent != *fixed.upcast_ref::<gtk::Widget>() {
        return;
    }
    fixed.remove(&widget);
    fixed.put(&widget, 0, 0);
    widget.show_all();
}

// --- engine operations used by the app -------------------------------------

pub fn set_visible(view: &WebView, visible: bool) {
    let _ = view.set_visible(visible);
}

pub fn focus(view: &WebView) {
    let _ = view.focus();
}

pub fn set_zoom(view: &WebView, zoom: f64) {
    let _ = view.zoom(zoom);
}

pub fn set_bounds(view: &WebView, x: i32, y: i32, width: u32, height: u32) {
    let _ = view.set_bounds(rect(x, y, width, height));
}

pub fn stop_loading(view: &WebView) {
    view.webview().stop_loading();
}

pub fn reload_hard(view: &WebView) {
    view.webview().reload_bypass_cache();
}

pub fn print(view: &WebView) -> Result<(), String> {
    view.print().map_err(|error| error.to_string())
}

/// Title WebKit currently reports for the committed document.
pub fn document_title(view: &WebView) -> String {
    view.webview()
        .title()
        .map(|title| title.to_string())
        .unwrap_or_default()
}

fn find_controller(view: &WebView) -> Option<webkit2gtk::FindController> {
    view.webview().find_controller()
}

fn connect_find_events(
    widget: &webkit2gtk::WebView,
    tab_id: u64,
    queue: FindQueue,
    sink: EventSink,
) {
    let Some(controller) = widget.find_controller() else {
        return;
    };
    // Verified against WebKitGTK 2.54.5: every controller call ends in exactly
    // one `found-text` (carrying the total match count, or `u32::MAX` when
    // the cap is hit) or `failed-to-find-text` (no matches / cleared), in call
    // order. `counted-matches` is not connected: on engines that emit it in
    // addition it would consume two queue entries for one call.
    let found_queue = queue.clone();
    let found_sink = sink.clone();
    controller.connect_found_text(move |_controller, match_num| {
        let Some(seq) = found_queue.pop() else {
            return;
        };
        let count = if match_num == u32::MAX {
            FIND_MATCH_CAP as usize
        } else {
            (match_num as usize).min(FIND_MATCH_CAP as usize)
        };
        found_sink.send(AppEvent::FindMatches { tab_id, seq, count });
    });
    controller.connect_failed_to_find_text(move |_controller| {
        if let Some(seq) = queue.pop() {
            sink.send(AppEvent::FindMatches {
                tab_id,
                seq,
                count: 0,
            });
        }
    });
}

/// Record `seq` as awaiting an engine answer and run `issue`, unless the
/// queue is saturated. Returns `false` only when the call was *not* issued
/// because the queue is full: the caller must then reset the find session
/// instead of waiting for an answer that will never come.
fn find_issue(queue: &FindQueue, seq: u64, issue: impl FnOnce()) -> bool {
    if !queue.has_capacity() {
        return false;
    }
    queue.push(seq);
    issue();
    true
}

/// Start a fresh in-page search (an empty query clears highlights). `seq`
/// must come from the session's `update` / `rerun` call. Returns `false` when
/// the call could not be issued because the queue is saturated.
pub fn find_update(view: &WebView, queue: &FindQueue, seq: u64, query: &str) -> bool {
    let Some(controller) = find_controller(view) else {
        return false;
    };
    find_issue(queue, seq, || {
        if query.is_empty() {
            controller.search("", FIND_OPTIONS, 0);
            controller.search_finish();
        } else {
            controller.search(query, FIND_OPTIONS, FIND_MATCH_CAP);
        }
    })
}

pub fn find_next(view: &WebView, queue: &FindQueue, seq: u64) -> bool {
    let Some(controller) = find_controller(view) else {
        return false;
    };
    find_issue(queue, seq, || controller.search_next())
}

pub fn find_previous(view: &WebView, queue: &FindQueue, seq: u64) -> bool {
    let Some(controller) = find_controller(view) else {
        return false;
    };
    find_issue(queue, seq, || controller.search_previous())
}

/// Clear highlights without starting a new query. `seq` comes from the
/// session's `update("")` call; its answer is discarded along with the session.
pub fn find_clear(view: &WebView, queue: &FindQueue, seq: u64) -> bool {
    let Some(controller) = find_controller(view) else {
        return false;
    };
    find_issue(queue, seq, || {
        controller.search("", FIND_OPTIONS, 0);
        controller.search_finish();
    })
}

// --- downloads (WebKitGTK) --------------------------------------------------

/// User-configurable download behaviour. Kept in an `Rc<RefCell<..>>` so a
/// settings change applies to the next download without rebuilding the bridge.
#[derive(Clone, Debug)]
pub struct DownloadSettings {
    /// Show a native "Save as" dialog for every download.
    pub ask: bool,
    /// Directory used when `ask` is false (created on demand).
    pub dir: PathBuf,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            ask: true,
            dir: downloads::fallback_dir(),
        }
    }
}

/// State of one in-flight download, owned by the bridge and shared with the
/// WebKit signal handlers connected for that download.
struct RuntimeDownload {
    download: Download,
    /// Request URI the download was started for (matches wry's callback).
    /// File name as saved (may change once the destination is chosen).
    filename: String,
    /// Expected total size in bytes (0 when the server did not say).
    total: u64,
    /// Set by [`DownloadBridge::cancel`]; distinguishes user cancellation
    /// from network failure in the `failed` signal.
    cancelled: bool,
    /// Destination chosen in `decide-destination` (absolute path).
    chosen_path: Option<PathBuf>,
    /// True when the chosen destination already existed before WebKit opened
    /// it for this transfer. A destination that pre-existed is never treated
    /// as downloaded content when no bytes arrived, and is only cleaned up
    /// after WebKit actually wrote (and truncated) it.
    preexisting: bool,
    last_emit: Option<Instant>,
}

/// In-memory download records kept when a download is not persisted: private
/// windows, a run without a usable database, and rows whose insert failed.
/// They behave like history rows for the lifetime of the process and vanish
/// when it exits.
const EPHEMERAL_LIMIT: usize = 200;

/// Bridge between WebKitGTK's download API and the app.
///
/// WebKitGTK owns the transfer: it suggests a file name, asks where to save
/// (via `decide-destination`), writes the file and emits `received-data`,
/// `finished` or `failed`. The bridge only answers the destination question,
/// keeps the app's download history row in sync and forwards bounded
/// progress events. Nothing here opens or executes a downloaded file.
///
/// wry's view builder registers a default context-level `download-started`
/// handler whose `decide-destination` callback saves to the system download
/// directory (or the process working directory) and returns `true`, which
/// would stop emission before this bridge's handler runs. `on_started`
/// removes those foreign handlers from each download object before connecting
/// this bridge's own `decide-destination` handler, so the destination is
/// always chosen here from the user's download settings.
#[derive(Clone)]
pub struct DownloadBridge {
    sink: EventSink,
    store: Option<Store>,
    settings: Rc<RefCell<DownloadSettings>>,
    runtime: Rc<RefCell<HashMap<i64, RuntimeDownload>>>,
    /// Negative ids handed out when the store is unavailable for this run so
    /// downloads still work (with live progress) without persistence.
    next_local_id: Rc<Cell<i64>>,
    /// Instance id recorded as the owner of new download rows, so another
    /// Altrum starting on the same profile never marks our active downloads
    /// interrupted.
    owner: Rc<RefCell<String>>,
    /// Non-persistent download records (negative ids), newest last.
    ephemeral: Rc<RefCell<Vec<DownloadRecord>>>,
}

/// Remove every `decide-destination` handler already attached to `download`.
///
/// wry's WebView builder registers a default context-level
/// `download-started` handler on each context; for every download it attaches
/// a callback that saves into the system download directory (or the working
/// directory when no XDG user dirs are configured) and returns `true`. GObject
/// stops signal emission at the first handler that returns `true`, so that
/// callback must be detached before the bridge's own handler can decide.
fn detach_wry_decide_destination(download: &Download) {
    use gtk::glib::gobject_ffi;
    use gtk::glib::translate::IntoGlib;
    use gtk::glib::types::StaticType;
    let signal = unsafe {
        gobject_ffi::g_signal_lookup(
            c"decide-destination".as_ptr(),
            Download::static_type().into_glib(),
        )
    };
    if signal == 0 {
        return;
    }
    unsafe {
        let instance = download.as_ptr() as *mut gobject_ffi::GObject;
        gobject_ffi::g_signal_handlers_disconnect_matched(
            instance,
            gobject_ffi::G_SIGNAL_MATCH_ID,
            signal,
            0,
            std::ptr::null_mut::<gobject_ffi::GClosure>(),
            std::ptr::null_mut::<std::ffi::c_void>(),
            std::ptr::null_mut::<std::ffi::c_void>(),
        );
    }
}

impl DownloadBridge {
    pub fn new(sink: EventSink, store: Option<Store>) -> Self {
        Self {
            sink,
            store,
            settings: Rc::new(RefCell::new(DownloadSettings::default())),
            runtime: Rc::new(RefCell::new(HashMap::new())),
            next_local_id: Rc::new(Cell::new(-1)),
            owner: Rc::new(RefCell::new(String::new())),
            ephemeral: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Set the instance id stored with new download rows (see Store
    /// instance registration). Defaults to empty (no owner).
    pub fn set_owner(&self, owner: &str) {
        *self.owner.borrow_mut() = owner.to_string();
    }

    /// Apply the user's current download settings to future downloads.
    pub fn set_settings(&self, ask: bool, dir: PathBuf) {
        *self.settings.borrow_mut() = DownloadSettings { ask, dir };
    }

    /// Non-persistent download records (private window, no database, or a
    /// failed row insert), newest first.
    pub fn ephemeral_records(&self) -> Vec<DownloadRecord> {
        let mut rows = self.ephemeral.borrow().clone();
        rows.reverse();
        rows
    }

    /// One non-persistent record by its negative id.
    pub fn ephemeral_record(&self, id: i64) -> Option<DownloadRecord> {
        self.ephemeral
            .borrow()
            .iter()
            .find(|record| record.id == id)
            .cloned()
    }

    /// Drop finished non-persistent records (never active ones); returns how
    /// many were forgotten.
    pub fn clear_ephemeral_finished(&self) -> usize {
        let mut rows = self.ephemeral.borrow_mut();
        let before = rows.len();
        rows.retain(|record| record.state.is_active());
        before - rows.len()
    }

    fn ephemeral_insert(&self, record: DownloadRecord) {
        let mut rows = self.ephemeral.borrow_mut();
        rows.push(record);
        // Bound memory: drop the oldest finished records first.
        while rows.len() > EPHEMERAL_LIMIT {
            if let Some(index) = rows.iter().position(|row| !row.state.is_active()) {
                rows.remove(index);
            } else {
                break;
            }
        }
    }

    fn ephemeral_update(&self, id: i64, change: impl FnOnce(&mut DownloadRecord)) {
        if let Some(record) = self
            .ephemeral
            .borrow_mut()
            .iter_mut()
            .find(|record| record.id == id)
        {
            change(record);
        }
    }

    /// Connect the context-level `download-started` handler on the WebKit
    /// context shared by every site view. Called with each new site view;
    /// the handler is connected at most once per context. Because wry's own
    /// download hooks are not installed, this handler receives every download
    /// and takes it over completely through `decide-destination`.
    pub fn hook(&self, webview: &webkit2gtk::WebView) {
        use gtk::glib::translate::ToGlibPtr;
        let Some(ctx) = webview.web_context() else {
            return;
        };
        // The marker lives on the WebKit context object itself, so each
        // context gets the handler exactly once even though private views
        // each bring their own ephemeral context (and a context's pointer
        // may be reused after it is freed).
        static KEY: &[u8] = b"altrum-download-hook\0";
        let raw: *mut webkit2gtk::ffi::WebKitWebContext = ctx.to_glib_none().0;
        let object = raw as *mut gtk::glib::gobject_ffi::GObject;
        unsafe {
            let key = KEY.as_ptr() as *const std::os::raw::c_char;
            if !gtk::glib::gobject_ffi::g_object_get_data(object, key).is_null() {
                return;
            }
            gtk::glib::gobject_ffi::g_object_set_data(
                object,
                key,
                std::ptr::dangling_mut::<std::ffi::c_void>(),
            );
        }
        let bridge = self.clone();
        ctx.connect_download_started(move |_context, download| {
            bridge.on_started(download);
        });
    }

    /// Cancel an in-flight download. Returns `false` when `id` is not an
    /// active download (already finished, unknown or not persisted).
    pub fn cancel(&self, id: i64) -> bool {
        let download = {
            let mut runtime = self.runtime.borrow_mut();
            match runtime.get_mut(&id) {
                Some(entry) if !entry.cancelled => {
                    entry.cancelled = true;
                    Some(entry.download.clone())
                }
                _ => None,
            }
        };
        match download {
            Some(download) => {
                // `failed` fires for the cancelled download and records it.
                download.cancel();
                true
            }
            None => false,
        }
    }

    /// Number of downloads currently in flight (used by tests and notices).
    pub fn active_count(&self) -> usize {
        self.runtime.borrow().len()
    }

    fn on_started(&self, download: &Download) {
        let uri = download
            .request()
            .and_then(|request| request.uri())
            .map(|uri| uri.to_string())
            .unwrap_or_default();
        if !privacy::is_allowed_site_url(&uri) {
            let scheme = uri.split(':').next().unwrap_or("unknown").to_string();
            self.sink.send(AppEvent::DownloadRejected {
                reason: format!("downloads over `{scheme}:` are not allowed"),
            });
            download.cancel();
            return;
        }
        let response = download.response();
        let total = response
            .as_ref()
            .map(|response| response.content_length())
            .unwrap_or(0);
        let suggested = response
            .as_ref()
            .and_then(|response| response.suggested_filename())
            .map(|name| name.to_string())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| downloads::filename_from_url(&uri));
        let filename = downloads::sanitize_filename(&suggested);
        let new = NewDownload {
            // Credentials embedded in the URL are never stored.
            url: privacy::session_url(&uri).unwrap_or_else(|| uri.clone()),
            origin: downloads::origin_of(&uri),
            filename: filename.clone(),
            path: String::new(),
            bytes_total: total,
            started_at: history::now_unix(),
        };
        let owner = self.owner.borrow().clone();
        let store_id = match &self.store {
            Some(store) => match store.insert_download_owned(&new, &owner) {
                Ok(id) => Some(id),
                Err(error) => {
                    eprintln!("altrum: could not record download: {error}");
                    None
                }
            },
            None => None,
        };
        let id = match store_id {
            Some(id) => id,
            None => {
                // Not persisted: give it a negative id and keep the record in
                // memory so the downloads page still shows progress, failures
                // and completed files for this session.
                let id = self.next_local_id.get();
                self.next_local_id.set(id - 1);
                self.ephemeral_insert(DownloadRecord {
                    id,
                    url: new.url.clone(),
                    origin: new.origin.clone(),
                    filename: filename.clone(),
                    path: String::new(),
                    state: DownloadState::Downloading,
                    reason: String::new(),
                    bytes_total: total,
                    bytes_received: 0,
                    started_at: new.started_at,
                    finished_at: None,
                });
                id
            }
        };
        self.runtime.borrow_mut().insert(
            id,
            RuntimeDownload {
                download: download.clone(),
                filename: filename.clone(),
                total,
                cancelled: false,
                chosen_path: None,
                preexisting: false,
                last_emit: None,
            },
        );
        self.sink.send(AppEvent::DownloadStarted { id, filename });

        // wry's view builder installs its own default download handler on
        // every context. Its `decide-destination` callback saves into the
        // system download directory (or the process working directory) and
        // returns `true`, which stops emission before this bridge's handler
        // is consulted. Drop any handlers already attached to this download
        // so `decide_destination` below is the only decision maker. (If this
        // handler is connected before wry's, ours is first and returning
        // `true` stops wry's from running anyway.)
        detach_wry_decide_destination(download);
        let bridge = self.clone();
        download.connect_decide_destination(move |download, suggested| {
            bridge.decide_destination(download, id, suggested)
        });
        let bridge = self.clone();
        download.connect_received_data(move |download, _chunk_len| {
            bridge.on_received_data(download, id)
        });
        let bridge = self.clone();
        download
            .connect_failed(move |download, error| bridge.on_failed(download, id, error.message()));
        let bridge = self.clone();
        download.connect_finished(move |download| bridge.on_finished(download, id));
    }

    /// WebKit asks where to save the file. Returning `true` means the signal
    /// was handled: either a destination was set or the download was
    /// cancelled/failed here.
    fn decide_destination(&self, download: &Download, id: i64, suggested: &str) -> bool {
        if let Some(path) = self.choose_destination(download, id, suggested) {
            // WebKit's `set_destination` takes a URI or an absolute path; an
            // absolute local path is accepted (wry passes paths this way too).
            download.set_destination(&path.to_string_lossy());
        }
        true
    }

    /// Work out where the file goes, record it on the runtime entry and in
    /// the store, and return the absolute path. `None` means the download
    /// was cancelled or failed here (already recorded as such).
    fn choose_destination(&self, download: &Download, id: i64, suggested: &str) -> Option<PathBuf> {
        {
            let runtime = self.runtime.borrow();
            let entry = runtime.get(&id)?;
            if entry.chosen_path.is_some() || entry.cancelled {
                return None;
            }
        }
        let filename = downloads::sanitize_filename(suggested);
        let settings = self.settings.borrow().clone();
        let chosen: Option<PathBuf> = if settings.ask {
            let chooser = gtk::FileChooserNative::new(
                Some("Save download"),
                None::<&gtk::Window>,
                gtk::FileChooserAction::Save,
                Some("Save"),
                Some("Cancel"),
            );
            chooser.set_modal(true);
            chooser.set_do_overwrite_confirmation(true);
            chooser.set_current_name(&filename);
            let _ = std::fs::create_dir_all(&settings.dir);
            if settings.dir.is_dir() {
                chooser.set_current_folder(&settings.dir);
            }
            let response = chooser.run();
            let picked = (response == gtk::ResponseType::Accept)
                .then(|| chooser.filename())
                .flatten();
            chooser.hide();
            picked
        } else {
            match std::fs::create_dir_all(&settings.dir) {
                Ok(()) => Some(downloads::unique_destination(&settings.dir, &filename)),
                Err(error) => {
                    let reason = format!(
                        "cannot use download folder {}: {error}",
                        settings.dir.display()
                    );
                    let received = download.received_data_length();
                    let total = self.runtime.borrow().get(&id).map(|r| r.total).unwrap_or(0);
                    download.cancel();
                    self.finish(id, DownloadState::Failed, received, total, None, &reason);
                    return None;
                }
            }
        };
        let Some(path) = chosen else {
            // The user dismissed the save dialog: no file is written.
            let received = download.received_data_length();
            let total = self.runtime.borrow().get(&id).map(|r| r.total).unwrap_or(0);
            download.cancel();
            self.finish(
                id,
                DownloadState::Cancelled,
                received,
                total,
                None,
                "cancelled by user",
            );
            return None;
        };
        // Never let WebKit overwrite an existing file: the destination picked
        // here was either confirmed in the save dialog or made unique.
        if !settings.ask {
            download.set_allow_overwrite(false);
        }
        let saved_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| filename.clone());
        let path_text = path.to_string_lossy().into_owned();
        let total = download
            .response()
            .map(|response| response.content_length())
            .unwrap_or(0);
        // Record whether the destination already existed before WebKit opened
        // it: cleanup must never delete an unrelated pre-existing file.
        let preexisting = path.exists();
        {
            let mut runtime = self.runtime.borrow_mut();
            if let Some(entry) = runtime.get_mut(&id) {
                entry.filename = saved_name.clone();
                entry.chosen_path = Some(path.clone());
                entry.preexisting = preexisting;
                if total > 0 {
                    entry.total = total;
                }
            }
        }
        if id > 0 {
            if let Some(store) = &self.store {
                if let Err(error) = store.set_download_destination(id, &saved_name, &path_text) {
                    eprintln!("altrum: could not record download destination: {error}");
                }
            }
        } else {
            self.ephemeral_update(id, |record| {
                record.filename = saved_name.clone();
                record.path = path_text.clone();
                if total > 0 {
                    record.bytes_total = total;
                }
            });
        }
        Some(path)
    }

    fn on_received_data(&self, download: &Download, id: i64) {
        let received = download.received_data_length();
        let now = Instant::now();
        let (total, emit) = {
            let mut runtime = self.runtime.borrow_mut();
            let Some(entry) = runtime.get_mut(&id) else {
                return;
            };
            let due = entry
                .last_emit
                .map(|last| now.saturating_duration_since(last) >= Duration::from_millis(200))
                .unwrap_or(true);
            if due {
                entry.last_emit = Some(now);
            }
            (entry.total, due)
        };
        if emit {
            if id > 0 {
                if let Some(store) = &self.store {
                    let _ = store.update_download_progress(id, received, total);
                }
            } else {
                self.ephemeral_update(id, |record| {
                    record.bytes_received = received;
                    if total > 0 {
                        record.bytes_total = total;
                    }
                });
            }
            self.sink.send(AppEvent::DownloadProgress {
                id,
                received,
                total,
            });
        }
    }

    fn on_failed(&self, download: &Download, id: i64, message: &str) {
        let cancelled = {
            let runtime = self.runtime.borrow();
            match runtime.get(&id) {
                Some(entry) => entry.cancelled || message.to_ascii_lowercase().contains("cancel"),
                None => return, // already terminal (or cancelled in decide-destination)
            }
        };
        let received = download.received_data_length();
        let total = self.runtime.borrow().get(&id).map(|r| r.total).unwrap_or(0);
        let (state, reason) = if cancelled {
            (DownloadState::Cancelled, "cancelled".to_string())
        } else {
            (DownloadState::Failed, message.trim().to_string())
        };
        self.finish(id, state, received, total, None, &reason);
    }

    fn on_finished(&self, download: &Download, id: i64) {
        let (total, chosen, filename, preexisting) = {
            let runtime = self.runtime.borrow();
            match runtime.get(&id) {
                Some(entry) => (
                    entry.total,
                    entry
                        .chosen_path
                        .clone()
                        .or_else(|| download.destination().map(PathBuf::from)),
                    entry.filename.clone(),
                    entry.preexisting,
                ),
                None => return, // already terminal
            }
        };
        let mut received = download.received_data_length();
        let path = chosen.filter(|path| path.is_file());
        let Some(path) = path else {
            self.finish(
                id,
                DownloadState::Failed,
                received,
                total,
                None,
                "the file was not written to disk",
            );
            return;
        };
        // A destination that already existed before this download was chosen
        // is never mistaken for downloaded content when WebKit wrote nothing:
        // the untouched original is neither reported as a completed download
        // nor cleaned up.
        if received == 0 && preexisting {
            self.finish(
                id,
                DownloadState::Failed,
                0,
                total,
                None,
                "no data was received; the existing file was left untouched",
            );
            return;
        }
        if received == 0 {
            received = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        }
        // WebKit has been seen to emit `finished` for a connection that was
        // cut short. A short file is an interrupted transfer, not a completed
        // download: remove the partial data and report it as failed. Only
        // bytes WebKit actually wrote are removed, so a pre-existing file that
        // was never touched can never be deleted by this cleanup.
        if total > 0 && received < total {
            if !preexisting || received > 0 {
                let _ = std::fs::remove_file(&path);
            }
            let reason = format!("transfer interrupted: received {received} of {total} bytes");
            self.finish(id, DownloadState::Failed, received, total, None, &reason);
            return;
        }
        let final_total = if total > 0 { total } else { received };
        let path_text = path.to_string_lossy().into_owned();
        self.finish_with_name(
            id,
            DownloadState::Completed,
            received,
            final_total,
            Some(path_text),
            "",
            Some(filename),
        );
    }

    fn finish(
        &self,
        id: i64,
        state: DownloadState,
        received: u64,
        total: u64,
        path: Option<String>,
        reason: &str,
    ) {
        self.finish_with_name(id, state, received, total, path, reason, None);
    }

    /// Record a terminal state exactly once per download and notify the app.
    #[allow(clippy::too_many_arguments)]
    fn finish_with_name(
        &self,
        id: i64,
        state: DownloadState,
        received: u64,
        total: u64,
        path: Option<String>,
        reason: &str,
        filename_override: Option<String>,
    ) {
        let Some(entry) = self.runtime.borrow_mut().remove(&id) else {
            return;
        };
        let filename = filename_override.unwrap_or(entry.filename);
        let finished_at = history::now_unix();
        if id > 0 {
            if let Some(store) = &self.store {
                if let Err(error) = store.finish_download(
                    id,
                    state,
                    received,
                    total,
                    path.as_deref(),
                    reason,
                    finished_at,
                ) {
                    eprintln!("altrum: could not record finished download: {error}");
                }
                let _ = store.prune_downloads(MAX_DOWNLOAD_ROWS);
            }
        } else {
            let reason = reason.to_string();
            self.ephemeral_update(id, |record| {
                record.state = state;
                record.reason = reason;
                record.bytes_received = received;
                if total > 0 {
                    record.bytes_total = total;
                }
                if let Some(path) = &path {
                    record.path = path.clone();
                }
                record.finished_at = Some(finished_at);
                if !filename.is_empty() {
                    record.filename = filename.clone();
                }
            });
        }
        if state == DownloadState::Completed {
            self.sink.send(AppEvent::DownloadFinished { id, filename });
        } else {
            self.sink.send(AppEvent::DownloadFailed {
                id,
                reason: reason.to_string(),
                cancelled: state == DownloadState::Cancelled,
            });
        }
    }
}

/// Open `path` with the system's default handler. Only called from an
/// explicit user command for a completed download; Altrum itself never
/// launches a downloaded file.
pub fn open_path(path: &str) -> Result<(), String> {
    let uri = gtk::glib::filename_to_uri(path, None).map_err(|error| error.to_string())?;
    // `0` is GDK_CURRENT_TIME: the handler stamps the request with its own time.
    gtk::show_uri_on_window(None::<&gtk::Window>, &uri, 0)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Show a file in the system file manager (opens its parent directory).
pub fn reveal_path(path: &str) -> Result<(), String> {
    let target = std::path::Path::new(path);
    let dir = if target.is_dir() {
        target
    } else {
        target.parent().unwrap_or(target)
    };
    open_path(&dir.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_are_never_zero_sized() {
        let r = rect(10, 20, 0, 0);
        assert_eq!(
            r.position.to_logical::<i32>(1.0),
            LogicalPosition::new(10, 20)
        );
        assert_eq!(r.size.to_logical::<i32>(1.0), LogicalSize::new(1, 1));
    }

    #[test]
    fn navigation_policy_allows_web_and_blank_pages_only() {
        for allowed in [
            "http://example.com/",
            "https://example.com/path?q=1#frag",
            "http://127.0.0.1:8765/",
            "http://[::1]:8080/",
            "about:blank",
            "about:srcdoc",
        ] {
            assert!(navigation_allowed(allowed), "{allowed} should be allowed");
        }
        for blocked in [
            "browser://newtab/",
            "browser://newtab/index.html",
            "file:///etc/passwd",
            "data:text/html,<p>x</p>",
            "javascript:alert(1)",
            "mailto:a@example.com",
            "ftp://example.com/",
            "blob:https://example.com/123",
            "chrome://settings",
            "about:config",
        ] {
            assert!(!navigation_allowed(blocked), "{blocked} should be blocked");
        }
    }

    #[test]
    fn tls_flags_become_readable_reasons() {
        use gtk::gio::TlsCertificateFlags as F;
        let reasons = tls_error_reasons(F::UNKNOWN_CA);
        assert_eq!(reasons, vec!["untrusted certificate authority"]);
        let reasons = tls_error_reasons(F::EXPIRED | F::BAD_IDENTITY);
        assert_eq!(reasons, vec!["hostname mismatch", "expired certificate"]);
        let empty = tls_error_reasons(F::empty());
        assert_eq!(empty, vec!["certificate could not be verified"]);
        assert!(tls_error_reasons(F::VALIDATE_ALL).len() >= 4);
    }

    #[test]
    fn process_termination_reasons_map_to_short_text() {
        use webkit2gtk::WebProcessTerminationReason as R;
        assert_eq!(termination_reason_text(R::Crashed), "crashed");
        assert_eq!(
            termination_reason_text(R::ExceededMemoryLimit),
            "ran out of memory"
        );
        assert_eq!(
            termination_reason_text(R::TerminatedByApi),
            "was terminated"
        );
        assert_eq!(
            termination_reason_text(R::__Unknown(999)),
            "ended unexpectedly"
        );
    }

    #[test]
    fn find_queue_is_fifo_and_ignores_stray_signals() {
        let queue = FindQueue::new();
        assert_eq!(queue.pop(), None);
        queue.push(1);
        queue.push(2);
        queue.push(3);
        assert_eq!(queue.pending(), 3);
        assert_eq!(queue.pop(), Some(1));
        assert_eq!(queue.pop(), Some(2));
        assert_eq!(queue.pop(), Some(3));
        assert_eq!(queue.pop(), None);
        // Clones share the same queue.
        let clone = queue.clone();
        clone.push(4);
        assert_eq!(queue.pop(), Some(4));
    }

    #[test]
    fn queue_reset_only_forgets_answers_that_can_no_longer_arrive() {
        let queue = FindQueue::new();
        queue.push(1);
        queue.push(2);
        queue.reset_after_process_death();
        assert_eq!(queue.len(), 0);
        // The next signal has no entry to pop: an unexpected signal is ignored
        // instead of being matched to a dead request.
        assert_eq!(queue.pop(), None);
        queue.push(3);
        assert_eq!(queue.pop(), Some(3));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn stale_answers_queued_by_a_closed_session_are_rejected_and_fresh_ones_accepted() {
        // End-to-end simulation of the browser bridge with a shared clock:
        // old session's search + clear are still queued when the overlay is
        // reopened and a new search is issued. The engine answers all three in
        // order; only the new session's own answer may be applied.
        use crate::find::{FindSession, RequestIds};

        let ids = RequestIds::new();
        let queue = FindQueue::new();
        let mut old = FindSession::new(ids.clone());
        let old_search = old.update("zed");
        queue.push(old_search);
        let old_clear = old.update("");
        queue.push(old_clear);
        drop(old);

        let mut new = FindSession::new(ids.clone());
        let fresh = new.update("zed");
        queue.push(fresh);

        // Old search and clear answers drain first and are both stale.
        assert!(!new.apply(queue.pop().unwrap(), FIND_CAP));
        assert!(!new.apply(queue.pop().unwrap(), 0));
        assert!(new.pending());
        // Then the fresh answer arrives and is accepted.
        let seq = queue.pop().unwrap();
        assert_eq!(seq, fresh);
        assert!(new.apply(seq, 3));
        assert!(!new.pending());
        assert_eq!(new.matches(), 3);
        // A duplicated signal once the queue has drained is ignored.
        assert_eq!(queue.pop(), None);
        assert!(!new.apply(fresh, 99));
        assert_eq!(new.matches(), 3);
    }

    #[test]
    fn saturated_find_queue_resets_instead_of_leaving_the_ui_pending() {
        // An engine that stops answering fills the queue. The next request is
        // not issued at all and reports `false`, which is the app's signal to
        // forget the stuck obligations and reset the session so the UI never
        // waits forever on an answer that cannot arrive.
        use crate::find::{FindSession, RequestIds};
        let ids = RequestIds::new();
        let queue = FindQueue::new();
        // Fill the queue the way the app does: identifiers come from the
        // same allocator the session uses, so they keep increasing.
        for _ in 0..MAX_FIND_PENDING {
            queue.push(ids.issue());
        }
        let mut session = FindSession::new(ids.clone());
        let seq = session.update("needle");
        let mut issued_calls = 0;
        let issued = find_issue(&queue, seq, || issued_calls += 1);
        assert!(!issued, "a full queue must refuse the call");
        assert_eq!(issued_calls, 0, "no engine call is made when full");
        assert!(session.pending());

        // What the app does on `false`: reset the saturated queue and drop
        // the find session, so nothing is left waiting on the lost answers.
        queue.reset_after_process_death();
        drop(session);
        assert_eq!(queue.pending(), 0);

        // The find UI works again after the reset: reopening find starts a
        // fresh session, a new call is issued and its answer is accepted.
        let mut session = FindSession::new(ids);
        let seq = session.update("needle");
        assert!(find_issue(&queue, seq, || {}));
        assert_eq!(queue.pending(), 1);
        assert!(session.pending());
        assert!(session.apply(seq, 2));
        assert_eq!(session.matches(), 2);
        assert!(!session.pending());
    }

    #[test]
    fn find_queue_is_bounded_when_the_engine_stops_answering() {
        let queue = FindQueue::new();
        for seq in 1..=(MAX_FIND_PENDING as u64) {
            assert!(queue.has_capacity());
            queue.push(seq);
        }
        assert_eq!(queue.len(), MAX_FIND_PENDING);
        assert!(!queue.has_capacity());
        // Draining one entry makes room again.
        assert_eq!(queue.pop(), Some(1));
        assert!(queue.has_capacity());
    }
}
