//! Engine choice and version pinning.
//!
//! Phase 1 embeds the platform webview through Wry. On Linux that is
//! WebKitGTK 4.1 (the `webkit2gtk-4.1` pkg-config module), reached through
//! Wry's `gtk` feature. Windows and macOS builds will use Wry's WebView2 and
//! WKWebView backends; their site-event hooks live in `browser`.

/// Documented engine facts shown on the about surface and used in diagnostics.
pub const ENGINE_NAME: &str = "WebKitGTK 4.1 (via wry)";
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Schemes a site WebView is allowed to navigate to.
pub const SITE_SCHEMES: &[&str] = &["http", "https", "about"];

/// Returns true when the build uses the Linux WebKitGTK backend.
pub const fn is_webkitgtk() -> bool {
    cfg!(target_os = "linux")
}
