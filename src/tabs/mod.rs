//! Tab state and invariants, independent of any web engine.
//!
//! `TabSet` knows nothing about WebViews. The app layer keeps one optional
//! engine view per tab id and follows the lifecycle decisions made here.

use crate::config::NEWTAB_URL;
use crate::internal::InternalPage;
use crate::navigation::Security;

pub const ZOOM_STEPS: [f64; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];
pub const MIN_ZOOM: f64 = 0.5;
pub const MAX_ZOOM: f64 = 3.0;
pub const DEFAULT_ZOOM: f64 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub zoom: f64,
    pub pinned: bool,
    /// Transport security as last reported by the engine (never guessed from
    /// the URL alone; see [`Security`]).
    pub security: Security,
    /// Set when this tab shows a native internal page (`browser://history`,
    /// ...). Such tabs have no site WebView; they are rendered by the chrome.
    pub internal: Option<InternalPage>,
}

impl Tab {
    pub fn is_newtab(&self) -> bool {
        self.internal == Some(InternalPage::NewTab)
    }

    /// True for every native internal page, including the new-tab page.
    pub fn is_internal(&self) -> bool {
        self.internal.is_some()
    }

    /// True for ordinary web pages (the only tabs backed by a site WebView).
    pub fn is_site(&self) -> bool {
        self.internal.is_none()
    }

    /// Title suitable for the tab strip and window title.
    pub fn display_title(&self) -> String {
        if let Some(page) = self.internal {
            return page.title().into();
        }
        let title = self.title.trim();
        if !title.is_empty() {
            return title.to_string();
        }
        let domain = crate::navigation::domain_of(&self.url);
        if domain.is_empty() {
            "untitled".into()
        } else {
            domain
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClosedTab {
    pub tab: Tab,
    /// Position in `tabs` at the moment it was closed (before pinned grouping
    /// is re-applied on restore).
    pub index: usize,
}

#[derive(Clone, Debug, Default)]
pub struct TabSet {
    tabs: Vec<Tab>,
    active: Option<u64>,
    /// Most-recently-used first. Explicit activations put the active tab at
    /// index 0; MRU *cycling* walks this list without reordering it, so
    /// repeated Ctrl+Tab presses visit each tab exactly once.
    mru: Vec<u64>,
    next_id: u64,
}

impl TabSet {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            mru: Vec::new(),
            next_id: 1,
        }
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_id(&self) -> Option<u64> {
        self.active
    }

    pub fn active(&self) -> Option<&Tab> {
        let id = self.active?;
        self.get(id)
    }

    pub fn get(&self, id: u64) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// Tab ids in most-recently-used order (active first).
    pub fn mru_order(&self) -> &[u64] {
        &self.mru
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|tab| tab.pinned).count()
    }

    fn push_front_mru(&mut self, id: u64) {
        self.mru.retain(|&existing| existing != id);
        self.mru.insert(0, id);
    }

    /// Append a new-tab tab and make it active.
    pub fn add_newtab(&mut self) -> u64 {
        self.add_internal(InternalPage::NewTab)
    }

    /// Append an internal page tab and make it active.
    pub fn add_internal(&mut self, page: InternalPage) -> u64 {
        let id = self.alloc_id();
        self.tabs.push(Tab {
            id,
            url: page.url().into(),
            title: page.title().into(),
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            zoom: DEFAULT_ZOOM,
            pinned: false,
            security: Security::Local,
            internal: Some(page),
        });
        self.active = Some(id);
        self.push_front_mru(id);
        id
    }

    /// Switch an existing tab to another internal page in place. Returns
    /// true when the tab's page (or URL) changed.
    pub fn set_internal(&mut self, id: u64, page: InternalPage) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        let changed = tab.internal != Some(page);
        tab.internal = Some(page);
        tab.url = page.url().into();
        tab.title = page.title().into();
        tab.loading = false;
        tab.can_go_back = false;
        tab.can_go_forward = false;
        tab.security = Security::Local;
        changed
    }

    /// Insert a page tab (used for session restore, `window.open` targets and
    /// explicit new-tab page opens). Does not change the active tab.
    pub fn add_page(&mut self, url: &str, title: &str, pinned: bool, zoom: f64) -> u64 {
        let id = self.alloc_id();
        let tab = Tab {
            id,
            url: url.to_string(),
            title: title.to_string(),
            loading: !url.eq_ignore_ascii_case("about:blank"),
            can_go_back: false,
            can_go_forward: false,
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
            pinned,
            security: Security::from_url(url),
            internal: None,
        };
        if pinned {
            let at = self.pinned_count();
            self.tabs.insert(at, tab);
        } else {
            self.tabs.push(tab);
        }
        id
    }

    /// Clear the loading flag on every tab except `keep`. Session restore
    /// creates engine views lazily, so a background tab cannot finish a load
    /// until it is first activated; without this it would spin forever.
    pub fn settle_background_loads(&mut self, keep: u64) -> bool {
        let mut changed = false;
        for tab in &mut self.tabs {
            if tab.id != keep && tab.loading {
                tab.loading = false;
                changed = true;
            }
        }
        changed
    }

    /// Make `id` active. Returns true only when the active tab changed.
    pub fn activate(&mut self, id: u64) -> bool {
        if self.active == Some(id) || self.get(id).is_none() {
            return false;
        }
        self.active = Some(id);
        self.push_front_mru(id);
        true
    }

    /// Close a tab, choosing the right neighbour (or left when closing the
    /// last position) if it was active. Returns the closed record for the
    /// restore stack, or `None` for an unknown id.
    pub fn close(&mut self, id: u64) -> Option<ClosedTab> {
        let index = self.index_of(id)?;
        let was_active = self.active == Some(id);
        let tab = self.tabs.remove(index);
        self.mru.retain(|&existing| existing != id);
        if was_active {
            let next = if index < self.tabs.len() {
                Some(self.tabs[index].id)
            } else if index > 0 {
                Some(self.tabs[index - 1].id)
            } else {
                None
            };
            self.active = next;
            if let Some(next) = next {
                self.push_front_mru(next);
            }
        }
        Some(ClosedTab { tab, index })
    }

    /// Reinsert a closed tab. Pinned tabs are placed at the end of the pinned
    /// block; unpinned tabs return to their old position when possible. The
    /// restored tab becomes active.
    pub fn restore(&mut self, closed: ClosedTab, title: Option<String>) -> u64 {
        let mut tab = closed.tab;
        tab.id = self.alloc_id();
        tab.loading = !tab.is_internal() && tab.url != "about:blank";
        tab.security = if tab.is_internal() {
            Security::Local
        } else {
            Security::from_url(&tab.url)
        };
        tab.can_go_back = false;
        tab.can_go_forward = false;
        if tab.is_internal() {
            let page = tab.internal.unwrap_or(InternalPage::NewTab);
            tab.url = page.url().into();
            tab.title = page.title().into();
            tab.loading = false;
        } else if let Some(title) = title {
            tab.title = title;
        }
        let id = tab.id;
        if tab.pinned {
            let at = self.pinned_count();
            self.tabs.insert(at, tab);
        } else {
            // `index` refers to the old layout; pinned-group normalisation may
            // have shifted things, so clamp to the unpinned region.
            let pinned = self.pinned_count();
            let at = closed.index.clamp(pinned, self.tabs.len());
            self.tabs.insert(at, tab);
        }
        self.active = Some(id);
        self.push_front_mru(id);
        id
    }

    /// Duplicate a tab next to the original and activate the copy.
    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        let index = self.index_of(id)?;
        let mut copy = self.tabs[index].clone();
        copy.id = self.alloc_id();
        if let Some(page) = copy.internal {
            copy.title = page.title().into();
            copy.url = page.url().into();
            copy.loading = false;
            copy.security = Security::Local;
        } else {
            copy.title = String::new();
            copy.loading = copy.url != "about:blank";
            copy.security = Security::from_url(&copy.url);
        }
        copy.can_go_back = false;
        copy.can_go_forward = false;
        let new_id = copy.id;
        self.tabs.insert(index + 1, copy);
        self.active = Some(new_id);
        self.push_front_mru(new_id);
        Some(new_id)
    }

    /// Move a tab one slot left or right inside its pinned/unpinned group.
    pub fn move_by(&mut self, id: u64, delta: i32) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let to = from as i32 + delta;
        if to < 0 || to as usize >= self.tabs.len() {
            return false;
        }
        let to = to as usize;
        if self.tabs[from].pinned != self.tabs[to].pinned {
            return false;
        }
        self.tabs.swap(from, to);
        true
    }

    /// Pin or unpin a tab. Pinning moves the tab to the end of the pinned
    /// block; unpinning moves it to the start of the unpinned block. Returns
    /// true when the state changed.
    pub fn set_pinned(&mut self, id: u64, pinned: bool) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        if self.tabs[index].pinned == pinned {
            return false;
        }
        let mut tab = self.tabs.remove(index);
        tab.pinned = pinned;
        // After removing an unpinned tab, `pinned_count()` is the end of the
        // pinned block (where a newly pinned tab belongs). After removing a
        // pinned tab, it is the start of the unpinned block (where a newly
        // unpinned tab belongs). Both cases are the same insertion point.
        let at = self.pinned_count();
        self.tabs.insert(at, tab);
        true
    }

    /// Step to the next (`delta > 0`) or previous (`delta < 0`) tab in the
    /// most-recently-used list. The list is intentionally left untouched so
    /// that pressing Ctrl+Tab repeatedly walks every tab once (the order
    /// captured before the first press) instead of bouncing between two tabs.
    /// Regular activations (`activate`, `add_newtab`, `restore`, …) refresh the
    /// list by moving the newly active tab to the front.
    pub fn cycle_mru(&mut self, delta: i32) -> bool {
        if self.tabs.len() < 2 || delta == 0 {
            return false;
        }
        let Some(active) = self.active else {
            return false;
        };
        let Some(pos) = self.mru.iter().position(|&id| id == active) else {
            return false;
        };
        let len = self.mru.len();
        let next_pos = if delta > 0 {
            (pos + 1) % len
        } else {
            (pos + len - 1) % len
        };
        let next = self.mru[next_pos];
        if next == active || self.get(next).is_none() {
            return false;
        }
        self.active = Some(next);
        true
    }

    /// Next tab left-to-right (wrapping). Used when MRU cycling is disabled.
    pub fn cycle_linear(&mut self, delta: i32) -> bool {
        if self.tabs.len() < 2 || delta == 0 {
            return false;
        }
        let Some(active) = self.active else {
            return false;
        };
        let Some(pos) = self.index_of(active) else {
            return false;
        };
        let len = self.tabs.len();
        let next_pos = if delta > 0 {
            (pos + 1) % len
        } else {
            (pos + len - 1) % len
        };
        let next = self.tabs[next_pos].id;
        self.activate(next)
    }

    // --- field setters used by engine events ---------------------------------

    pub fn begin_navigation(&mut self, id: u64, url: &str) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        tab.url = url.to_string();
        tab.internal = None;
        tab.loading = true;
        tab.can_go_back = false;
        tab.can_go_forward = false;
        tab.security = Security::from_url(url);
        if url == NEWTAB_URL {
            tab.title = "new tab".into();
            tab.loading = false;
            tab.security = Security::Local;
            tab.internal = Some(InternalPage::NewTab);
        } else {
            tab.title.clear();
        }
        true
    }

    /// Mark a load as finished. Returns true only when something changed.
    ///
    /// `engine_title` is the title WebKit reports for the committed document
    /// when the load completes. WebKit may still report no title at that
    /// instant (the document title is often published a moment later on a
    /// `title-notify`), so an empty engine title keeps a title already set
    /// for this document, or keeps the domain fallback when none was set.
    /// An existing title can only belong to this document: every commit runs
    /// `begin_navigation`, which clears the previous page's title. `None`
    /// behaves the same way: keep what is there, fall back to the domain.
    pub fn finish_load(&mut self, id: u64, url: Option<&str>, engine_title: Option<&str>) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        let mut changed = false;
        if let Some(url) = url {
            if !url.is_empty() && tab.url != url {
                tab.url = url.to_string();
                changed = true;
            }
        }
        if tab.loading {
            tab.loading = false;
            changed = true;
        }
        if tab.is_internal() {
            return changed;
        }
        let title = match engine_title {
            Some(raw) => {
                let reported: String = raw.trim().chars().take(200).collect();
                if !reported.is_empty() {
                    reported
                } else if tab.title.trim().is_empty() {
                    crate::navigation::domain_of(&tab.url)
                } else {
                    return changed;
                }
            }
            None if tab.title.trim().is_empty() => crate::navigation::domain_of(&tab.url),
            None => return changed,
        };
        if !title.is_empty() && tab.title != title {
            tab.title = title;
            changed = true;
        }
        changed
    }

    pub fn set_title(&mut self, id: u64, title: &str) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        let title = title.trim();
        if title.is_empty() {
            return false;
        }
        let title: String = title.chars().take(200).collect();
        if tab.title == title {
            return false;
        }
        tab.title = title;
        true
    }

    pub fn set_loading(&mut self, id: u64, loading: bool) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        if tab.loading == loading {
            return false;
        }
        tab.loading = loading;
        true
    }

    pub fn set_nav_state(&mut self, id: u64, back: bool, forward: bool) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        if tab.can_go_back == back && tab.can_go_forward == forward {
            return false;
        }
        tab.can_go_back = back;
        tab.can_go_forward = forward;
        true
    }

    pub fn set_url_from_engine(&mut self, id: u64, url: &str) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        if url.is_empty() || tab.url == url {
            return false;
        }
        tab.url = url.to_string();
        tab.internal = None;
        // Same-document navigation (fragment, History API) must not downgrade
        // an already verified HTTPS state back to "pending". Anything else is
        // re-derived from the new URL, which for https means pending until the
        // engine reports a certificate for the new document.
        let derived = Security::from_url(url);
        let stays_https = matches!(
            tab.security,
            Security::HttpsPending | Security::Verified | Security::CertError
        ) && derived == Security::HttpsPending;
        let stays_plain = tab.security == Security::Plain && derived == Security::Plain;
        if !stays_https && !stays_plain {
            tab.security = derived;
        }
        true
    }

    /// Record the transport security state reported by the engine. Returns
    /// true only when it changed.
    pub fn set_security(&mut self, id: u64, security: Security) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        if tab.security == security {
            return false;
        }
        tab.security = security;
        true
    }

    pub fn zoom_in(&mut self, id: u64) -> Option<f64> {
        let tab = self.get_mut(id)?;
        let next = ZOOM_STEPS
            .iter()
            .copied()
            .find(|&step| step > tab.zoom + 0.001)
            .unwrap_or(MAX_ZOOM);
        tab.zoom = next;
        Some(tab.zoom)
    }

    pub fn zoom_out(&mut self, id: u64) -> Option<f64> {
        let tab = self.get_mut(id)?;
        let next = ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|&step| step < tab.zoom - 0.001)
            .unwrap_or(MIN_ZOOM);
        tab.zoom = next;
        Some(tab.zoom)
    }

    pub fn zoom_reset(&mut self, id: u64) -> Option<f64> {
        let tab = self.get_mut(id)?;
        tab.zoom = DEFAULT_ZOOM;
        Some(tab.zoom)
    }

    pub fn set_zoom(&mut self, id: u64, zoom: f64) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        let zoom = if zoom.is_finite() {
            zoom.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            DEFAULT_ZOOM
        };
        tab.zoom = zoom;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three_tabs() -> (TabSet, u64, u64, u64) {
        let mut set = TabSet::new();
        let a = set.add_newtab();
        let b = set.add_page("https://b.example/", "B", false, 1.0);
        let c = set.add_page("https://c.example/", "C", false, 1.0);
        // b and c were added without activating; activate a explicitly after
        // adding pages so the set behaves like a restored session.
        set.mru.clear();
        set.active = Some(a);
        set.activate(b);
        set.activate(c);
        set.activate(a);
        (set, a, b, c)
    }

    #[test]
    fn add_newtab_activates_and_appends() {
        let mut set = TabSet::new();
        let a = set.add_newtab();
        let b = set.add_newtab();
        assert_eq!(set.len(), 2);
        assert_eq!(set.active_id(), Some(b));
        let ids: Vec<u64> = set.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![a, b]);
        assert!(set.tabs()[0].is_newtab());
    }

    #[test]
    fn ids_never_repeat_after_close() {
        let mut set = TabSet::new();
        let a = set.add_newtab();
        set.close(a);
        let b = set.add_newtab();
        assert!(b > a);
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn closing_active_selects_right_then_left_then_none() {
        let (mut set, a, b, c) = three_tabs();
        set.activate(a);
        set.close(a);
        assert_eq!(set.active_id(), Some(b));
        set.activate(b);
        set.close(b);
        assert_eq!(set.active_id(), Some(c));
        set.close(c);
        assert_eq!(set.active_id(), None);
        assert!(set.is_empty());
    }

    #[test]
    fn closing_inactive_keeps_active() {
        let (mut set, a, b, _c) = three_tabs();
        set.activate(a);
        let closed = set.close(b).unwrap();
        assert_eq!(closed.tab.id, b);
        assert_eq!(set.active_id(), Some(a));
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn restore_reinserts_at_index_and_activates() {
        let (mut set, a, b, c) = three_tabs();
        let closed = set.close(b).unwrap();
        let restored = set.restore(closed, Some("B2".into()));
        assert!(restored > c);
        let ids: Vec<u64> = set.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![a, restored, c]);
        assert_eq!(set.active_id(), Some(restored));
        assert_eq!(set.get(restored).unwrap().title, "B2");
        assert_eq!(set.get(restored).unwrap().url, "https://b.example/");
    }

    #[test]
    fn duplicate_is_adjacent_and_active() {
        let (mut set, a, b, c) = three_tabs();
        let copy = set.duplicate(a).unwrap();
        assert_eq!(set.active_id(), Some(copy));
        let ids: Vec<u64> = set.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![a, copy, b, c]);
        assert!(set.get(copy).unwrap().is_newtab());
        assert!(set.duplicate(999).is_none());
    }

    #[test]
    fn pinning_groups_tabs_and_restricts_movement() {
        let (mut set, a, b, c) = three_tabs();
        assert!(set.set_pinned(b, true));
        let ids: Vec<u64> = set.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![b, a, c]);
        assert!(!set.set_pinned(b, true), "no-op pin reports no change");

        // b is pinned; a and c are not. Moving b right would cross the group.
        let idx = set.index_of(b).unwrap();
        assert!(!set.move_by(b, 1));
        assert_eq!(set.index_of(b), Some(idx));

        // a and c can swap.
        let a_idx = set.index_of(a).unwrap();
        let c_idx = set.index_of(c).unwrap();
        assert!(set.move_by(c, -1));
        assert_eq!(set.index_of(a), Some(c_idx));
        assert_eq!(set.index_of(c), Some(a_idx));

        // Unpinning b places it at the start of the unpinned block.
        assert!(set.set_pinned(b, false));
        assert!(!set.get(b).unwrap().pinned);
        assert_eq!(set.index_of(b), Some(0));
    }

    #[test]
    fn pinned_restore_stays_in_pinned_block() {
        let (mut set, _a, b, _c) = three_tabs();
        set.set_pinned(b, true);
        let closed = set.close(b).unwrap();
        assert!(closed.tab.pinned);
        let restored = set.restore(closed, None);
        assert_eq!(set.index_of(restored), Some(0));
        assert!(set.get(restored).unwrap().pinned);
    }

    #[test]
    fn ctrl_tab_uses_mru_and_linear_wraps() {
        let (mut set, a, b, c) = three_tabs();
        // Activation history above ended with a active; MRU is [a, c, b].
        assert_eq!(set.active_id(), Some(a));
        assert_eq!(set.mru_order(), &[a, c, b]);
        assert!(set.cycle_mru(1));
        assert_eq!(set.active_id(), Some(c));
        assert!(set.cycle_mru(1));
        assert_eq!(set.active_id(), Some(b));
        assert!(set.cycle_mru(-1));
        assert_eq!(set.active_id(), Some(c));

        set.activate(a);
        // Linear order is [a, b, c]; activate(b) moves MRU but order unchanged.
        set.cycle_linear(-1);
        assert_eq!(set.active_id(), Some(c));
        set.cycle_linear(1);
        assert_eq!(set.active_id(), Some(a));
    }

    #[test]
    fn zoom_steps_clamp_and_reset() {
        let mut set = TabSet::new();
        let id = set.add_newtab();
        assert_eq!(set.zoom_in(id), Some(1.1));
        assert_eq!(set.zoom_in(id), Some(1.25));
        for _ in 0..20 {
            set.zoom_in(id);
        }
        assert_eq!(set.get(id).unwrap().zoom, MAX_ZOOM);
        for _ in 0..40 {
            set.zoom_out(id);
        }
        assert_eq!(set.get(id).unwrap().zoom, MIN_ZOOM);
        assert_eq!(set.zoom_reset(id), Some(1.0));
        assert_eq!(set.get_mut(id).unwrap().zoom, 1.0);
    }

    #[test]
    fn engine_field_updates_are_deduplicated() {
        let mut set = TabSet::new();
        let id = set.add_page("https://example.com/", "", false, 1.0);
        assert!(set.get(id).unwrap().loading);
        assert!(set.finish_load(id, Some("https://example.com/final"), None));
        assert_eq!(set.get(id).unwrap().url, "https://example.com/final");
        assert_eq!(set.get(id).unwrap().title, "example.com");
        assert!(!set.finish_load(id, Some("https://example.com/final"), None));
        // The engine's title at load completion wins over the domain fallback.
        assert!(set.finish_load(id, None, Some("  Example Domain  ")));
        assert_eq!(set.get(id).unwrap().title, "Example Domain");
        assert!(!set.finish_load(id, None, Some("Example Domain")));
        // An empty engine title at load completion is not authoritative: the
        // engine may publish the document title a moment later. A title
        // already reported for this document survives...
        let mut late = TabSet::new();
        let lid = late.add_page("https://late.example/", "", false, 1.0);
        assert!(late.finish_load(lid, None, Some("")));
        assert_eq!(late.get(lid).unwrap().title, "late.example");
        assert!(late.set_title(lid, "Late Title"));
        assert!(!late.finish_load(lid, None, Some("")));
        assert_eq!(late.get(lid).unwrap().title, "Late Title");
        // ...and a fresh document with no title at all gets the domain
        // fallback.
        assert!(set.begin_navigation(id, "https://example.com/next"));
        assert!(set.finish_load(id, None, Some("")));
        assert_eq!(set.get(id).unwrap().title, "example.com");
        assert!(set.set_title(id, "  Example Domain  "));
        assert_eq!(set.get(id).unwrap().display_title(), "Example Domain");
        assert!(!set.set_title(id, "Example Domain"));
        assert!(!set.set_title(id, "   "));
        assert!(set.set_nav_state(id, true, false));
        assert!(!set.set_nav_state(id, true, false));
    }

    #[test]
    fn background_restored_tabs_do_not_claim_to_be_loading() {
        let mut set = TabSet::new();
        let a = set.add_page("https://a.example/", "A", false, 1.0);
        let b = set.add_page("https://b.example/", "B", false, 1.0);
        let c = set.add_page("https://c.example/", "C", false, 1.0);
        set.activate(b);
        assert!(set.settle_background_loads(b));
        assert!(set.get(b).unwrap().loading);
        assert!(!set.get(a).unwrap().loading);
        assert!(!set.get(c).unwrap().loading);
        assert!(!set.settle_background_loads(b));
        // Activating a settled tab later still goes through a fresh load.
        let c_again = set.activate(c);
        assert!(c_again);
        assert!(!set.get(c).unwrap().loading);
    }

    #[test]
    fn begin_navigation_clears_stale_page_metadata() {
        let mut set = TabSet::new();
        let id = set.add_page("https://a.example/", "A", false, 1.0);
        set.finish_load(id, None, None);
        assert!(set.begin_navigation(id, "https://b.example/"));
        let tab = set.get(id).unwrap();
        assert_eq!(tab.url, "https://b.example/");
        assert!(tab.title.is_empty());
        assert!(tab.loading);
        assert!(!tab.can_go_back && !tab.can_go_forward);
        // Ending the load without a title notification still yields a usable
        // label, even after an intermediate title was discarded.
        assert!(set.set_title(id, "intermediate"));
        assert!(set.begin_navigation(id, "https://c.example/"));
        assert!(set.finish_load(id, None, Some("C page")));
        assert_eq!(set.get(id).unwrap().title, "C page");
    }

    #[test]
    fn security_state_is_never_verified_from_the_url_alone() {
        let mut set = TabSet::new();
        let nt = set.add_newtab();
        assert_eq!(set.get(nt).unwrap().security, Security::Local);
        let plain = set.add_page("http://example.com/", "P", false, 1.0);
        assert_eq!(set.get(plain).unwrap().security, Security::Plain);
        let tls = set.add_page("https://example.com/", "T", false, 1.0);
        assert_eq!(set.get(tls).unwrap().security, Security::HttpsPending);
        assert_ne!(set.get(tls).unwrap().security.label(), "tls");

        // Only the engine can promote an HTTPS tab to verified.
        assert!(set.set_security(tls, Security::Verified));
        assert!(!set.set_security(tls, Security::Verified));
        assert_eq!(set.get(tls).unwrap().security.label(), "tls");

        // Same-document URL changes keep the verified state...
        assert!(set.set_url_from_engine(tls, "https://example.com/other#frag"));
        assert_eq!(set.get(tls).unwrap().security, Security::Verified);

        // ...but starting a fresh navigation to a new document resets it.
        assert!(set.begin_navigation(tls, "https://example.com/next"));
        assert_eq!(set.get(tls).unwrap().security, Security::HttpsPending);
        assert!(set.set_security(tls, Security::CertError));
        assert_eq!(set.get(tls).unwrap().security.label(), "tls!");

        // Switching schemes re-derives the state.
        let mixed = set.add_page("https://example.com/", "M", false, 1.0);
        assert!(set.set_url_from_engine(mixed, "http://example.com/"));
        assert_eq!(set.get(mixed).unwrap().security, Security::Plain);
    }

    #[test]
    fn duplicate_and_restore_start_unverified_and_newtab_restore_is_local() {
        let mut set = TabSet::new();
        let tls = set.add_page("https://example.com/", "T", false, 1.0);
        set.set_security(tls, Security::Verified);
        let copy = set.duplicate(tls).unwrap();
        assert_eq!(set.get(copy).unwrap().security, Security::HttpsPending);
        let closed = set.close(tls).unwrap();
        let restored = set.restore(closed, None);
        assert_eq!(set.get(restored).unwrap().security, Security::HttpsPending);

        let nt = set.add_newtab();
        let closed = set.close(nt).unwrap();
        let restored = set.restore(closed, None);
        assert_eq!(set.get(restored).unwrap().security, Security::Local);
    }

    #[test]
    fn unpin_and_pin_insert_at_group_boundaries() {
        let (mut set, a, b, c) = three_tabs();
        // Pin c and a: pinned block keeps insertion order [c, a] before b.
        assert!(set.set_pinned(c, true));
        assert!(set.set_pinned(a, true));
        let ids: Vec<u64> = set.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![c, a, b]);
        // Unpin a (middle of pinned block): it lands at the start of the
        // unpinned block, i.e. directly after the remaining pinned tab.
        assert!(set.set_pinned(a, false));
        let ids: Vec<u64> = set.tabs().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![c, a, b]);
        assert!(set.get(c).unwrap().pinned && !set.get(a).unwrap().pinned);
    }
}
