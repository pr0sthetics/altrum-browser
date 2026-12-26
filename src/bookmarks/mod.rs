//! Bookmark value types, normalisation and Netscape bookmark HTML
//! import/export.
//!
//! Bookmarks are stored in SQLite through [`crate::store`]; a bookmark is
//! unique by URL. Folders are a single `/`-separated path (for example
//! `Work/Docs`) so there is no separate folder table to keep consistent.
//! Tags are normalised to lowercase, de-duplicated and stored space-joined.
//!
//! Import/export uses the Netscape bookmark file format (`<!DOCTYPE
//! NETSCAPE-Bookmark-file-1>` with nested `<DL><DT><H3>` folders and
//! `<DT><A HREF>` links), which browsers and bookmark tools widely understand.
//! The parser is deliberately tolerant: unknown tags and attributes are
//! skipped, malformed entries are ignored, and only http(s) links are kept.

use std::collections::BTreeMap;

use crate::privacy;

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_FOLDER_CHARS: usize = 128;
pub const MAX_FOLDER_DEPTH: usize = 8;
const MAX_FOLDER_SEGMENT_CHARS: usize = 48;
pub const MAX_TAGS: usize = 16;
pub const MAX_TAG_CHARS: usize = 32;
pub const MAX_URL_CHARS: usize = 4096;
/// Maximum number of stored bookmarks.
pub const MAX_BOOKMARKS: usize = 5000;
/// Largest bookmark HTML file accepted for import.
pub const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;
/// Most `<A HREF>` entries inspected in one import.
pub const MAX_IMPORT_ITEMS: usize = 10_000;

/// A saved bookmark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub folder: String,
    pub tags: Vec<String>,
    pub created: i64,
    pub updated: i64,
}

/// User-supplied bookmark fields before normalisation or once validated.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BookmarkDraft {
    pub url: String,
    pub title: String,
    pub folder: String,
    pub tags: Vec<String>,
}

/// Result of merging an import into the store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub added: usize,
    pub skipped_existing: usize,
    pub skipped_invalid: usize,
    pub limited: usize,
}

impl std::fmt::Display for ImportSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} added, {} already present",
            self.added, self.skipped_existing
        )?;
        if self.skipped_invalid > 0 {
            write!(f, ", {} skipped", self.skipped_invalid)?;
        }
        if self.limited > 0 {
            write!(f, ", {} over the limit", self.limited)?;
        }
        Ok(())
    }
}

/// Normalise a folder path: split on `/`, trim, drop empty and control-only
/// segments, cap depth and total length. `Work / Docs` becomes `Work/Docs`.
pub fn normalize_folder(raw: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for segment in raw.split('/') {
        let cleaned: String = segment
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if cleaned.is_empty() {
            continue;
        }
        if parts.len() >= MAX_FOLDER_DEPTH {
            break;
        }
        parts.push(cleaned.chars().take(MAX_FOLDER_SEGMENT_CHARS).collect());
    }
    let mut out = parts.join("/");
    while out.chars().count() > MAX_FOLDER_CHARS {
        out.pop();
    }
    out
}

/// Normalise a free-form tag string or list into lowercase, unique tags.
pub fn normalize_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    'outer: for raw in tags {
        for piece in raw.split(|c: char| c.is_whitespace() || c == ',') {
            let tag: String = piece
                .trim_start_matches('#')
                .chars()
                .filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>' | '&'))
                .take(MAX_TAG_CHARS)
                .collect::<String>()
                .to_lowercase();
            if tag.is_empty() || out.contains(&tag) {
                continue;
            }
            if out.len() >= MAX_TAGS {
                break 'outer;
            }
            out.push(tag);
        }
    }
    out
}

/// Normalise a title for a bookmark: control characters and newlines removed,
/// whitespace collapsed.
pub fn normalize_title(raw: &str) -> String {
    crate::history::normalize_title(&raw.chars().take(MAX_TITLE_CHARS * 2).collect::<String>())
}

/// Validate and normalise user-entered bookmark fields. The URL must be a
/// plain http(s) page; credentials are stripped. An empty title falls back to
/// the site's domain.
pub fn make_draft(
    url: &str,
    title: &str,
    folder: &str,
    tags: &[String],
) -> Result<BookmarkDraft, String> {
    let url =
        privacy::session_url(url).ok_or_else(|| "that address cannot be bookmarked".to_string())?;
    if url.chars().count() > MAX_URL_CHARS {
        return Err("that address is too long to bookmark".into());
    }
    let mut title = normalize_title(title);
    if title.is_empty() {
        title = crate::history::fallback_title(&url);
    }
    let folder = normalize_folder(folder);
    let tag_refs: Vec<&str> = tags.iter().map(String::as_str).collect();
    let tags = normalize_tags(tag_refs);
    Ok(BookmarkDraft {
        url,
        title,
        folder,
        tags,
    })
}

// ---------------------------------------------------------------------------
// Netscape bookmark HTML
// ---------------------------------------------------------------------------

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Decode the HTML entities commonly found in bookmark files. Unknown or
/// malformed entities are left as literal text.
pub fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(semi) = tail[..tail.len().min(12)].find(';') else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Default)]
struct FolderNode<'a> {
    folders: BTreeMap<String, FolderNode<'a>>,
    links: Vec<&'a Bookmark>,
}

fn render_node(node: &FolderNode<'_>, depth: usize, out: &mut String) {
    let indent = "    ".repeat(depth);
    for b in &node.links {
        let tags = if b.tags.is_empty() {
            String::new()
        } else {
            format!(" TAGS=\"{}\"", escape_html(&b.tags.join(",")))
        };
        out.push_str(&format!(
            "{indent}<DT><A HREF=\"{}\" ADD_DATE=\"{}\" LAST_MODIFIED=\"{}\"{tags}>{}</A>\n",
            escape_html(&b.url),
            b.created,
            b.updated,
            escape_html(&b.title)
        ));
    }
    for (name, child) in &node.folders {
        out.push_str(&format!("{indent}<DT><H3>{}</H3>\n", escape_html(name)));
        out.push_str(&format!("{indent}<DL><p>\n"));
        render_node(child, depth + 1, out);
        out.push_str(&format!("{indent}</DL><p>\n"));
    }
}

/// Serialise bookmarks as a Netscape bookmark HTML document. Folders become
/// nested `<DL>` lists; tags are written as the `TAGS` attribute used by
/// Firefox and compatible tools.
pub fn export_html(bookmarks: &[Bookmark], now: i64) -> String {
    let mut root = FolderNode::default();
    for b in bookmarks {
        let mut node = &mut root;
        for segment in b.folder.split('/').filter(|s| !s.is_empty()) {
            node = node.folders.entry(segment.to_string()).or_default();
        }
        node.links.push(b);
    }
    let mut out = String::new();
    out.push_str("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n");
    out.push_str("<!-- This is an automatically generated Altrum bookmarks file. -->\n");
    out.push_str("<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n");
    out.push_str("<TITLE>Bookmarks</TITLE>\n");
    out.push_str("<H1>Bookmarks</H1>\n");
    out.push_str(&format!("<!-- exported {now} -->\n"));
    out.push_str("<DL><p>\n");
    render_node(&root, 1, &mut out);
    out.push_str("</DL><p>\n");
    out
}

/// Parse a sequence of `name=value` attributes from the inside of a tag.
/// Attribute names are lowercased; quoted and unquoted values are accepted.
fn parse_attributes(tag_body: &str) -> Vec<(String, String)> {
    let bytes = tag_body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    // Skip the tag name.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = tag_body[start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let vstart = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = tag_body[vstart..i.min(tag_body.len())].to_string();
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let vstart = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = tag_body[vstart..i].to_string();
            }
        }
        if !name.is_empty() {
            out.push((name, decode_entities(&value)));
        }
    }
    out
}

fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
}

/// Parse a Netscape bookmark HTML document into validated drafts. Entries
/// with non-http(s) or malformed URLs are skipped; folder nesting is
/// preserved as `Parent/Child` paths; `TAGS` attributes are honoured.
pub fn parse_html(source: &str) -> (Vec<BookmarkDraft>, usize) {
    // Bound the work on hostile input before tokenising.
    let source: &str = if source.len() > MAX_IMPORT_BYTES {
        let mut end = MAX_IMPORT_BYTES;
        while end > 0 && !source.is_char_boundary(end) {
            end -= 1;
        }
        &source[..end]
    } else {
        source
    };
    let lower = source.to_ascii_lowercase();
    let bytes = source.as_bytes();

    let mut drafts = Vec::new();
    let mut skipped_invalid = 0usize;
    let mut folder_stack: Vec<String> = Vec::new();
    let mut pending_folder: Option<String> = None;
    let mut inspected = 0usize;
    let mut i = 0usize;

    while i < source.len() {
        let Some(rel) = source[i..].find('<') else {
            break;
        };
        i += rel;
        let Some(end_rel) = source[i..].find('>') else {
            break;
        };
        let tag_end = i + end_rel;
        let body = &source[i + 1..tag_end];
        let trimmed = body.trim_start();
        let closing = trimmed.starts_with('/');
        let name_part = trimmed.trim_start_matches('/').trim_start();
        let name_len = name_part
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(name_part.len());
        let name = name_part[..name_len].to_ascii_lowercase();
        i = tag_end + 1;

        match (name.as_str(), closing) {
            ("dl", false) => folder_stack.push(pending_folder.take().unwrap_or_default()),
            ("dl", true) => {
                folder_stack.pop();
            }
            ("h3", false) => {
                let text_end = lower[i..].find("</h3>").map(|p| i + p).unwrap_or(i);
                let text = strip_tags(&source[i..text_end]);
                let cleaned = normalize_folder(&text);
                pending_folder = (!cleaned.is_empty()).then_some(cleaned);
                if let Some(after) = lower[text_end..].find("</h3>") {
                    i = text_end + after + 5;
                }
            }
            ("a", false) => {
                let attrs = parse_attributes(body);
                let href = attrs
                    .iter()
                    .find(|(k, _)| k == "href")
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                let tags_attr = attrs
                    .iter()
                    .find(|(k, _)| k == "tags")
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                // The link text may contain inline markup, so look for the
                // matching `</a>`. If another structural tag (a new `<DT>`,
                // `<DL>`, `<H3>` or `<A`) appears first, the closing tag is
                // missing: take the text up to that tag instead of swallowing
                // the rest of the file.
                let next_lt = source[i..].find('<').map(|p| i + p).unwrap_or(source.len());
                let text_end = match lower[i..].find("</a>") {
                    Some(rel_end) => {
                        let candidate = i + rel_end;
                        let between = &lower[i..candidate];
                        let crosses_structure = between.match_indices('<').any(|(pos, _)| {
                            let rest = &between[pos..];
                            rest.starts_with("<dt")
                                || rest.starts_with("<dl")
                                || rest.starts_with("<h3")
                                || rest.starts_with("<a ")
                                || rest.starts_with("<a\t")
                                || rest.starts_with("<a\n")
                        });
                        if crosses_structure {
                            None
                        } else {
                            Some(candidate)
                        }
                    }
                    None => None,
                };
                let (text, next) = match text_end {
                    Some(text_end) => (strip_tags(&source[i..text_end]), text_end + 4),
                    None => (strip_tags(&source[i..next_lt]), next_lt),
                };
                i = next;
                inspected += 1;
                if inspected > MAX_IMPORT_ITEMS {
                    skipped_invalid += 1;
                    continue;
                }
                let folder = folder_stack
                    .iter()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("/");
                let tags: Vec<String> = tags_attr.split(',').map(|tag| tag.to_string()).collect();
                match make_draft(&href, &text, &folder, &tags) {
                    Ok(draft) => drafts.push(draft),
                    Err(_) => skipped_invalid += 1,
                }
            }
            _ => {}
        }
        let _ = bytes;
    }
    (drafts, skipped_invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_normalised_segment_by_segment() {
        assert_eq!(normalize_folder(" Work / Docs "), "Work/Docs");
        assert_eq!(normalize_folder("//a//b/"), "a/b");
        assert_eq!(normalize_folder("a\nb"), "ab");
        let deep = (0..20)
            .map(|i| format!("f{i}"))
            .collect::<Vec<_>>()
            .join("/");
        assert_eq!(normalize_folder(&deep).split('/').count(), MAX_FOLDER_DEPTH);
        let long = "x".repeat(500);
        assert_eq!(
            normalize_folder(&long).chars().count(),
            MAX_FOLDER_SEGMENT_CHARS
        );
    }

    #[test]
    fn tags_are_lowercased_deduped_and_bounded() {
        assert_eq!(
            normalize_tags(["Rust, CLI", "rust", "#Docs", "", "  "]),
            vec!["rust", "cli", "docs"]
        );
        let many = (0..40)
            .map(|i| format!("t{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(normalize_tags([many.as_str()]).len(), MAX_TAGS);
        assert!(normalize_tags(["bad\"<&>tag"]).contains(&"badtag".to_string()));
    }

    #[test]
    fn drafts_require_web_urls_and_fill_empty_titles() {
        let draft =
            make_draft("https://user:pw@example.com/x", "  ", "Work", &["a".into()]).unwrap();
        assert_eq!(draft.url, "https://example.com/x");
        assert_eq!(draft.title, "example.com");
        assert_eq!(draft.folder, "Work");
        assert_eq!(draft.tags, vec!["a"]);
        for bad in [
            "browser://history/",
            "javascript:alert(1)",
            "file:///etc/passwd",
        ] {
            assert!(make_draft(bad, "x", "", &[]).is_err(), "{bad}");
        }
    }

    #[test]
    fn entity_decoding_handles_named_and_numeric_forms() {
        assert_eq!(
            decode_entities(
                "a &amp; b &lt;c&gt; &quot;d&quot; &#39;e&#39; &#x41; &nbsp; &bogus; &"
            ),
            "a & b <c> \"d\" 'e' A   &bogus; &"
        );
    }

    fn sample_bookmark(id: i64, url: &str, title: &str, folder: &str, tags: &[&str]) -> Bookmark {
        Bookmark {
            id,
            url: url.into(),
            title: title.into(),
            folder: folder.into(),
            tags: normalize_tags(tags.iter().copied()),
            created: 1_700_000_000 + id,
            updated: 1_700_000_100 + id,
        }
    }

    #[test]
    fn html_round_trip_preserves_urls_titles_folders_and_tags() {
        let bookmarks = vec![
            sample_bookmark(1, "https://example.com/?a=1&b=2", "A & B <sample>", "", &[]),
            sample_bookmark(
                2,
                "https://rust-lang.org/",
                "Rust",
                "Work/Docs",
                &["rust", "lang"],
            ),
            sample_bookmark(
                3,
                "https://news.example/",
                "News \"daily\"",
                "Reading",
                &["news"],
            ),
            sample_bookmark(4, "https://docs.example/", "Nested", "Work/Docs/Deep", &[]),
        ];
        let html = export_html(&bookmarks, 1_700_000_500);
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        assert!(html.contains("TAGS=\"rust,lang\""));
        let (drafts, skipped) = parse_html(&html);
        assert_eq!(skipped, 0);
        assert_eq!(drafts.len(), 4);
        assert_eq!(drafts[0].url, "https://example.com/?a=1&b=2");
        assert_eq!(drafts[0].title, "A & B <sample>");
        let by_url = |url: &str| drafts.iter().find(|d| d.url == url).unwrap().clone();
        assert_eq!(by_url("https://rust-lang.org/").folder, "Work/Docs");
        assert_eq!(by_url("https://rust-lang.org/").tags, vec!["rust", "lang"]);
        assert_eq!(by_url("https://news.example/").title, "News \"daily\"");
        assert_eq!(by_url("https://docs.example/").folder, "Work/Docs/Deep");
    }

    #[test]
    fn parser_is_tolerant_of_foreign_markup_and_skips_non_web_links() {
        let html = r#"
            <!DOCTYPE NETSCAPE-Bookmark-file-1>
            <TITLE>Bookmarks</TITLE>
            <H1>Bookmarks</H1>
            <DL><p>
                <DT><A HREF="javascript:alert(1)" ADD_DATE="1">Bad</A>
                <DT><A HREF="place:type=6">Place</A>
                <DT><A HREF='https://ok.example/a' ICON="data:image/png;base64,xx">OK <b>bold</b></A>
                <DT><H3 ADD_DATE="1">Folder &amp; Sons</H3>
                <DL><p>
                    <DT><A HREF=https://unquoted.example/>Unquoted</A>
                    <DT><A HREF="https://bad.example/" TAGS="one, two">No closing tag
                </DL><p>
                <DT><A HREF="https://after.example/">After folder</A>
            </DL><p>
        "#;
        let (drafts, skipped) = parse_html(html);
        let urls: Vec<&str> = drafts.iter().map(|d| d.url.as_str()).collect();
        assert_eq!(
            urls,
            vec![
                "https://ok.example/a",
                "https://unquoted.example/",
                "https://bad.example/",
                "https://after.example/",
            ]
        );
        assert_eq!(skipped, 2);
        assert_eq!(drafts[0].title, "OK bold");
        assert_eq!(drafts[1].folder, "Folder & Sons");
        assert_eq!(drafts[1].title, "Unquoted");
        assert_eq!(drafts[2].folder, "Folder & Sons");
        assert_eq!(drafts[2].tags, vec!["one", "two"]);
        assert_eq!(drafts[3].folder, "");
    }

    #[test]
    fn parser_handles_garbage_without_panicking() {
        for junk in [
            "",
            "<<<<>>>>",
            "<A HREF=",
            "<DL><DL><DL></DL>",
            "\u{0}\u{1}<a href='\">",
        ] {
            let (drafts, _) = parse_html(junk);
            assert!(drafts.is_empty(), "{junk:?} => {drafts:?}");
        }
    }
}
