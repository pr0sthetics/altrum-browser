//! Download value types and pure helpers: file-name sanitising, collision
//! avoidance, destination directory expansion and origin extraction.
//!
//! The WebKitGTK download bridge lives in [`crate::browser`]; history is
//! persisted through [`crate::store`]. Nothing here executes, opens or
//! launches a downloaded file: opening and revealing are explicit user
//! commands handled by the app layer.

use std::path::{Component, Path, PathBuf};

pub const MAX_FILENAME_CHARS: usize = 200;
const MAX_EXTENSION_CHARS: usize = 16;
/// How many collisions are tried before giving up on a unique name.
const MAX_COLLISION_ATTEMPTS: u32 = 10_000;
/// Largest byte count shown in the UI without clamping the stored value.
pub const MAX_URL_CHARS: usize = 4096;

/// Lifecycle of one download. `Downloading` is the only non-terminal state:
/// every other state is final and never changes again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadState {
    Downloading,
    Completed,
    Cancelled,
    Failed,
    Interrupted,
}

impl DownloadState {
    pub fn as_str(self) -> &'static str {
        match self {
            DownloadState::Downloading => "downloading",
            DownloadState::Completed => "completed",
            DownloadState::Cancelled => "cancelled",
            DownloadState::Failed => "failed",
            DownloadState::Interrupted => "interrupted",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "downloading" => Some(DownloadState::Downloading),
            "completed" => Some(DownloadState::Completed),
            "cancelled" => Some(DownloadState::Cancelled),
            "failed" => Some(DownloadState::Failed),
            "interrupted" => Some(DownloadState::Interrupted),
            _ => None,
        }
    }

    pub fn is_active(self) -> bool {
        self == DownloadState::Downloading
    }
}

/// One row of download history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: i64,
    pub url: String,
    pub origin: String,
    pub filename: String,
    /// Final absolute path; empty until a destination has been chosen.
    pub path: String,
    pub state: DownloadState,
    pub reason: String,
    pub bytes_total: u64,
    pub bytes_received: u64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

/// Fields known when a download is first accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewDownload {
    pub url: String,
    pub origin: String,
    pub filename: String,
    pub path: String,
    pub bytes_total: u64,
    pub started_at: i64,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Best-effort file name from a download URL's last path segment.
pub fn filename_from_url(raw: &str) -> String {
    let Ok(url) = url::Url::parse(raw) else {
        return "download".into();
    };
    let last = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or("");
    let decoded = percent_decode(last);
    let cleaned = sanitize_filename(&decoded);
    if cleaned == "download" {
        "download".into()
    } else {
        cleaned
    }
}

fn is_reserved_device_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    match upper.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => {
            let bytes = upper.as_bytes();
            bytes.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && bytes[3].is_ascii_digit()
        }
    }
}

/// Turn an untrusted suggested file name into a single safe path component.
///
/// - Only the final component is kept (both `/` and `\` are treated as
///   separators), so the result can never traverse directories.
/// - Control characters and characters invalid on common filesystems are
///   replaced with `_`.
/// - Leading dots are removed so a download can never create a hidden file
///   (or `.`, `..`); trailing dots and spaces are trimmed.
/// - The base name is capped at [`MAX_FILENAME_CHARS`] characters while
///   keeping a short extension, and reserved device names are prefixed.
/// - An empty result becomes `download`.
pub fn sanitize_filename(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or(suggested);
    let mut cleaned = String::with_capacity(base.len());
    for c in base.chars() {
        let bad = c.is_control()
            || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\u{7f}')
            || (c as u32) < 0x20;
        cleaned.push(if bad { '_' } else { c });
    }
    let cleaned = cleaned.trim_matches(|c: char| c == ' ' || c == '.' || c == '\t');
    let cleaned = cleaned.trim_start_matches('.');
    let mut name: String = cleaned.to_string();
    if name.is_empty() {
        return "download".into();
    }
    // Split into stem and extension for the length cap. A leading-dot-only
    // extension (`.bashrc`) is not treated as an extension.
    let (stem, ext) = match name.rfind('.') {
        Some(idx) if idx > 0 && name.len() - idx - 1 <= MAX_EXTENSION_CHARS => {
            let (s, e) = name.split_at(idx);
            (s.to_string(), e.to_string())
        }
        _ => (name.clone(), String::new()),
    };
    if stem.chars().count() > MAX_FILENAME_CHARS - ext.chars().count() {
        let keep = MAX_FILENAME_CHARS - ext.chars().count();
        name = format!(
            "{}{}",
            stem.chars()
                .take(keep)
                .collect::<String>()
                .trim_end_matches([' ', '.']),
            ext
        );
    }
    let stem_only = name.split('.').next().unwrap_or(&name);
    if is_reserved_device_name(stem_only) {
        name = format!("_{name}");
    }
    if name.is_empty() || name == "." || name == ".." {
        return "download".into();
    }
    name
}

/// Split `filename` into stem and extension (including the dot) for
/// collision suffixes. Hidden-dot names and names without an extension keep
/// the whole name as the stem.
fn split_extension(filename: &str) -> (&str, &str) {
    match filename.rfind('.') {
        Some(idx) if idx > 0 => (&filename[..idx], &filename[idx..]),
        _ => (filename, ""),
    }
}

/// True when something already exists at `path` (including a dangling
/// symlink, which `Path::exists` would miss).
fn path_taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Choose a path in `dir` for `filename` that does not exist yet. On a
/// collision `name.ext` becomes `name (1).ext`, `name (2).ext`, and so on.
/// Never overwrites an existing file or symlink.
pub fn unique_destination(dir: &Path, filename: &str) -> PathBuf {
    let safe = sanitize_filename(filename);
    let candidate = dir.join(&safe);
    if !path_taken(&candidate) {
        return candidate;
    }
    let (stem, ext) = split_extension(&safe);
    for n in 1..=MAX_COLLISION_ATTEMPTS {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !path_taken(&candidate) {
            return candidate;
        }
    }
    // Practically unreachable: fall back to a pid-tagged name that still cannot
    // overwrite anything unless it also exists, in which case the caller's
    // exclusive file creation will report the error.
    dir.join(format!("{stem} (overflow {}){ext}", std::process::id()))
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Expand and validate a configured download directory. `~` expands to the
/// user's home directory; relative paths and paths containing `..` are
/// rejected so the effective destination is always an unambiguous absolute
/// path.
pub fn expand_dir(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let expanded = if trimmed == "~" {
        home_dir()?
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        home_dir()?.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    if !expanded.is_absolute() {
        return None;
    }
    if expanded
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return None;
    }
    Some(expanded)
}

/// The download directory used when the config leaves it empty.
pub fn fallback_dir() -> PathBuf {
    home_dir()
        .map(|home| home.join("Downloads"))
        .unwrap_or_else(|| PathBuf::from("Downloads"))
}

/// Short origin label (`scheme://host[:port]`) for a download URL.
pub fn origin_of(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(url) => {
            let origin = url.origin().ascii_serialization();
            if origin == "null" {
                "unknown".into()
            } else {
                origin
            }
        }
        Err(_) => "unknown".into(),
    }
}

/// Human-readable byte size for notices.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "altrum-downloads-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_keeps_a_plain_name() {
        assert_eq!(sanitize_filename("report.pdf"), "report.pdf");
        assert_eq!(
            sanitize_filename("My File (final).tar.gz"),
            "My File (final).tar.gz"
        );
        assert_eq!(sanitize_filename("caf\u{e9}.txt"), "caf\u{e9}.txt");
    }

    #[test]
    fn sanitize_removes_paths_and_traversal() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("/etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("..\\..\\Windows\\win.ini"), "win.ini");
        assert_eq!(sanitize_filename(".."), "download");
        assert_eq!(sanitize_filename("."), "download");
        assert_eq!(sanitize_filename("dir/"), "download");
        assert_eq!(sanitize_filename("...."), "download");
        assert_eq!(sanitize_filename("..hidden"), "hidden");
        assert_eq!(sanitize_filename(".bashrc"), "bashrc");
        assert_eq!(sanitize_filename("evil\u{0}.txt"), "evil_.txt");
    }

    #[test]
    fn sanitize_replaces_forbidden_characters_and_handles_devices() {
        assert_eq!(
            sanitize_filename("a:b*c?d\"e<f>g|h.txt"),
            "a_b_c_d_e_f_g_h.txt"
        );
        assert_eq!(sanitize_filename("line\nbreak.txt"), "line_break.txt");
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("nul.txt"), "_nul.txt");
        assert_eq!(sanitize_filename("COM1"), "_COM1");
        assert_eq!(sanitize_filename("com10.txt"), "com10.txt");
        assert_eq!(sanitize_filename("   "), "download");
        assert_eq!(sanitize_filename(""), "download");
    }

    #[test]
    fn sanitize_caps_length_but_keeps_the_extension() {
        let long = format!("{}.pdf", "a".repeat(400));
        let out = sanitize_filename(&long);
        assert_eq!(out.chars().count(), MAX_FILENAME_CHARS);
        assert!(out.ends_with(".pdf"));
        let no_ext = sanitize_filename(&"b".repeat(400));
        assert_eq!(no_ext.chars().count(), MAX_FILENAME_CHARS);
    }

    #[test]
    fn filenames_from_urls_are_decoded_and_sanitised() {
        assert_eq!(
            filename_from_url("https://example.com/files/my%20report.pdf?x=1"),
            "my report.pdf"
        );
        assert_eq!(filename_from_url("https://example.com/"), "download");
        assert_eq!(
            filename_from_url("https://example.com/a/..%2F..%2Fsecret"),
            "secret"
        );
        assert_eq!(filename_from_url("not a url"), "download");
    }

    #[test]
    fn origin_and_bytes_formatting() {
        assert_eq!(
            origin_of("https://example.com:8443/a/b"),
            "https://example.com:8443"
        );
        assert_eq!(origin_of("http://example.com/a"), "http://example.com");
        assert_eq!(origin_of("not a url"), "unknown");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn existing_files_and_dangling_symlinks_are_never_overwritten() {
        let dir = temp_dir("collide");
        let first = unique_destination(&dir, "file.txt");
        assert_eq!(first, dir.join("file.txt"));
        fs::write(&first, b"one").unwrap();
        let second = unique_destination(&dir, "file.txt");
        assert_eq!(second, dir.join("file (1).txt"));
        fs::write(&second, b"two").unwrap();
        fs::write(dir.join("file (2).txt"), b"three").unwrap();
        // A dangling symlink still occupies the name.
        std::os::unix::fs::symlink(dir.join("nowhere"), dir.join("file (3).txt")).unwrap();
        let next = unique_destination(&dir, "file.txt");
        assert_eq!(next, dir.join("file (4).txt"));
        assert_eq!(fs::read(&first).unwrap(), b"one");

        // Traversal attempts in the suggested name are reduced to the file name.
        let escaped = unique_destination(&dir, "../outside.txt");
        assert_eq!(escaped, dir.join("outside.txt"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_without_an_extension_get_a_numeric_suffix_after_the_name() {
        let dir = temp_dir("noext");
        fs::write(dir.join("README"), b"x").unwrap();
        assert_eq!(unique_destination(&dir, "README"), dir.join("README (1)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_directory_must_be_absolute_and_expands_tilde() {
        assert_eq!(expand_dir(""), None);
        assert_eq!(expand_dir("relative/dir"), None);
        assert_eq!(expand_dir("/tmp/a/../b"), None);
        assert_eq!(
            expand_dir("/tmp/altrum-downloads"),
            Some(PathBuf::from("/tmp/altrum-downloads"))
        );
        if let Some(home) = home_dir() {
            assert_eq!(expand_dir("~/"), Some(home.clone()));
            assert_eq!(expand_dir("~/Downloads"), Some(home.join("Downloads")));
        }
    }

    #[test]
    fn states_round_trip_through_their_db_names() {
        for state in [
            DownloadState::Downloading,
            DownloadState::Completed,
            DownloadState::Cancelled,
            DownloadState::Failed,
            DownloadState::Interrupted,
        ] {
            assert_eq!(DownloadState::from_db(state.as_str()), Some(state));
        }
        assert_eq!(DownloadState::from_db("paused"), None);
        assert!(DownloadState::Downloading.is_active());
        assert!(!DownloadState::Completed.is_active());
    }
}
