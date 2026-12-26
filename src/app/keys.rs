//! Central keyboard shortcut registry.
//!
//! One table is shared by everything that needs to know about shortcuts:
//! - native GDK key events on site WebViews (`install_site_key_handler`),
//! - the privileged chrome UI (which receives a compiled keymap in every
//!   snapshot and never hard-codes a chord),
//! - the keyboard help overlay, menu labels and the command palette,
//! - the `[keybindings]` table in `config.toml`.
//!
//! Bindings are [`Chord`]s: logical modifiers plus a toolkit-independent key
//! name. Defaults preserve the Phase 1 shortcuts; users can add alternatives,
//! replace a chord or disable an action (empty list) in the config file or
//! from the settings page. Conflicts are resolved in favour of the first
//! action that claims a chord, and reported to the user.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

/// Every browser-level action that can be bound to a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    NewTab,
    NewPrivateWindow,
    CloseTab,
    RestoreTab,
    FocusOmnibox,
    NextTab,
    PreviousTab,
    NextTabLinear,
    PreviousTabLinear,
    Reload,
    HardReload,
    Back,
    Forward,
    Stop,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Find,
    Print,
    Help,
    CommandPalette,
    BookmarkCurrent,
    History,
    Bookmarks,
    Downloads,
    Settings,
    About,
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindow,
}

impl Action {
    /// Stable order: help overlay groups, the palette and conflict resolution
    /// all follow this list, so earlier actions win a contested chord.
    pub const ALL: &'static [Action] = &[
        Action::NewTab,
        Action::NewPrivateWindow,
        Action::CloseTab,
        Action::RestoreTab,
        Action::NextTab,
        Action::PreviousTab,
        Action::NextTabLinear,
        Action::PreviousTabLinear,
        Action::FocusOmnibox,
        Action::CommandPalette,
        Action::Reload,
        Action::HardReload,
        Action::Stop,
        Action::Back,
        Action::Forward,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::ZoomReset,
        Action::Find,
        Action::Print,
        Action::Help,
        Action::BookmarkCurrent,
        Action::History,
        Action::Bookmarks,
        Action::Downloads,
        Action::Settings,
        Action::About,
        Action::MinimizeWindow,
        Action::ToggleMaximizeWindow,
        Action::CloseWindow,
    ];

    /// Stable identifier used in `config.toml`, IPC and the keymap snapshot.
    pub fn id(self) -> &'static str {
        match self {
            Action::NewTab => "new_tab",
            Action::NewPrivateWindow => "new_private_window",
            Action::CloseTab => "close_tab",
            Action::RestoreTab => "restore_tab",
            Action::FocusOmnibox => "focus_omnibox",
            Action::NextTab => "next_tab",
            Action::PreviousTab => "previous_tab",
            Action::NextTabLinear => "next_tab_linear",
            Action::PreviousTabLinear => "previous_tab_linear",
            Action::Reload => "reload",
            Action::HardReload => "hard_reload",
            Action::Back => "back",
            Action::Forward => "forward",
            Action::Stop => "stop",
            Action::ZoomIn => "zoom_in",
            Action::ZoomOut => "zoom_out",
            Action::ZoomReset => "zoom_reset",
            Action::Find => "find",
            Action::Print => "print",
            Action::Help => "help",
            Action::CommandPalette => "command_palette",
            Action::BookmarkCurrent => "bookmark_current",
            Action::History => "history",
            Action::Bookmarks => "bookmarks",
            Action::Downloads => "downloads",
            Action::Settings => "settings",
            Action::About => "about",
            Action::MinimizeWindow => "minimize_window",
            Action::ToggleMaximizeWindow => "toggle_maximize_window",
            Action::CloseWindow => "close_window",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|action| action.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::NewTab => "New tab",
            Action::NewPrivateWindow => "New private window",
            Action::CloseTab => "Close tab",
            Action::RestoreTab => "Reopen closed tab",
            Action::FocusOmnibox => "Focus address bar",
            Action::NextTab => "Next tab",
            Action::PreviousTab => "Previous tab",
            Action::NextTabLinear => "Next tab (left to right)",
            Action::PreviousTabLinear => "Previous tab (left to right)",
            Action::Reload => "Reload",
            Action::HardReload => "Reload, bypassing the cache",
            Action::Back => "Back",
            Action::Forward => "Forward",
            Action::Stop => "Stop loading",
            Action::ZoomIn => "Zoom in",
            Action::ZoomOut => "Zoom out",
            Action::ZoomReset => "Reset zoom",
            Action::Find => "Find in page",
            Action::Print => "Print",
            Action::Help => "Keyboard help",
            Action::CommandPalette => "Command palette",
            Action::BookmarkCurrent => "Bookmark this page",
            Action::History => "History",
            Action::Bookmarks => "Bookmarks",
            Action::Downloads => "Downloads",
            Action::Settings => "Settings",
            Action::About => "About Altrum",
            Action::MinimizeWindow => "Minimize window",
            Action::ToggleMaximizeWindow => "Toggle maximize",
            Action::CloseWindow => "Close window",
        }
    }

    /// Grouping used by the help overlay and the palette.
    pub fn category(self) -> &'static str {
        match self {
            Action::NewTab
            | Action::NewPrivateWindow
            | Action::CloseTab
            | Action::RestoreTab
            | Action::NextTab
            | Action::PreviousTab
            | Action::NextTabLinear
            | Action::PreviousTabLinear => "Tabs",
            Action::FocusOmnibox | Action::CommandPalette => "Address and search",
            Action::Reload
            | Action::HardReload
            | Action::Stop
            | Action::Back
            | Action::Forward
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::ZoomReset
            | Action::Find
            | Action::Print => "Page",
            Action::Help | Action::Settings | Action::About => "Browser",
            Action::BookmarkCurrent | Action::Bookmarks | Action::History | Action::Downloads => {
                "Library"
            }
            Action::MinimizeWindow | Action::ToggleMaximizeWindow | Action::CloseWindow => "Window",
        }
    }

    /// Actions that only make sense on a web page (no site view exists for
    /// internal pages, so they are refused there and omitted from the
    /// palette).
    pub fn site_only(self) -> bool {
        matches!(
            self,
            Action::Reload
                | Action::HardReload
                | Action::Stop
                | Action::Back
                | Action::Forward
                | Action::ZoomIn
                | Action::ZoomOut
                | Action::ZoomReset
                | Action::Find
                | Action::Print
        )
    }

    /// Built-in bindings. The first entry is the one shown in help, menus and
    /// the palette; later entries are alternatives.
    pub fn default_bindings(self) -> &'static [&'static str] {
        match self {
            Action::NewTab => &["Ctrl+T"],
            Action::NewPrivateWindow => &["Ctrl+Shift+N"],
            Action::CloseTab => &["Ctrl+W"],
            Action::RestoreTab => &["Ctrl+Shift+T"],
            Action::FocusOmnibox => &["Ctrl+L"],
            Action::NextTab => &["Ctrl+Tab"],
            Action::PreviousTab => &["Ctrl+Shift+Tab"],
            Action::NextTabLinear => &["Ctrl+PageDown"],
            Action::PreviousTabLinear => &["Ctrl+PageUp"],
            Action::Reload => &["Ctrl+R", "F5"],
            Action::HardReload => &["Ctrl+Shift+R", "Ctrl+F5"],
            Action::Back => &["Alt+Left"],
            Action::Forward => &["Alt+Right"],
            Action::Stop => &[],
            Action::ZoomIn => &["Ctrl++", "Ctrl+="],
            Action::ZoomOut => &["Ctrl+-"],
            Action::ZoomReset => &["Ctrl+0"],
            Action::Find => &["Ctrl+F"],
            Action::Print => &["Ctrl+P"],
            Action::Help => &["F1"],
            Action::CommandPalette => &["Ctrl+Shift+P"],
            Action::BookmarkCurrent => &["Ctrl+D"],
            Action::History => &["Ctrl+H"],
            Action::Bookmarks => &["Ctrl+Shift+O"],
            Action::Downloads => &["Ctrl+J"],
            Action::Settings => &[],
            Action::About => &[],
            Action::MinimizeWindow => &[],
            Action::ToggleMaximizeWindow => &[],
            Action::CloseWindow => &[],
        }
    }
}

/// Non-modifier key of a chord, normalised to a lowercase name.
fn normalize_key(raw: &str) -> Result<String, String> {
    let key = raw.trim();
    if key.is_empty() {
        return Err("missing key".into());
    }
    let lower = key.to_ascii_lowercase();
    let named = match lower.as_str() {
        "esc" | "escape" => Some("escape"),
        "return" | "enter" => Some("enter"),
        "space" | "spacebar" => Some("space"),
        "tab" => Some("tab"),
        "backtab" => Some("backtab"),
        "pageup" | "pgup" => Some("pageup"),
        "pagedown" | "pgdn" => Some("pagedown"),
        "home" => Some("home"),
        "end" => Some("end"),
        "up" => Some("up"),
        "down" => Some("down"),
        "left" => Some("left"),
        "right" => Some("right"),
        "delete" | "del" => Some("delete"),
        "backspace" => Some("backspace"),
        "insert" | "ins" => Some("insert"),
        "plus" => Some("+"),
        "minus" => Some("-"),
        _ => None,
    };
    if let Some(name) = named {
        return Ok(name.to_string());
    }
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u8>() {
            if (1..=12).contains(&number) && !lower.contains('+') {
                return Ok(format!("f{number}"));
            }
        }
    }
    if lower == "," {
        return Ok(",".into());
    }
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() || "+-*/=.,;'[]\\`".contains(c) {
            return Ok(c.to_ascii_lowercase().to_string());
        }
    }
    Err(format!("unknown key `{key}`"))
}

/// A logical key combination: modifiers plus a normalised key name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Normalised key name: `"t"`, `"5"`, `"tab"`, `"pagedown"`, `"f5"`, ...
    pub key: String,
}

impl Chord {
    /// Parse strings such as `Ctrl+Shift+P`, `Alt+Left`, `F5`, `Ctrl++`,
    /// `Ctrl+=` or `Ctrl+Shift+Tab`.
    ///
    /// Super/Meta is rejected (the window manager owns it), and an unmodified
    /// letter/digit would steal typing from pages, so such bindings are
    /// refused unless the key is a function key.
    pub fn parse(raw: &str) -> Result<Chord, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty key binding".into());
        }
        // A trailing `++` means the key itself is `+` (e.g. `Ctrl++`).
        let (mods_part, key_part) = if let Some(rest) = trimmed.strip_suffix("++") {
            (rest, "+")
        } else if trimmed == "+" {
            ("", "+")
        } else if let Some((mods, key)) = trimmed.rsplit_once('+') {
            (mods, key)
        } else {
            ("", trimmed)
        };
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        if !mods_part.is_empty() {
            for part in mods_part.split('+') {
                match part.trim().to_ascii_lowercase().as_str() {
                    "ctrl" | "control" => ctrl = true,
                    "shift" => shift = true,
                    "alt" | "option" => alt = true,
                    "meta" | "super" | "cmd" | "command" => {
                        return Err("the Super/Meta modifier is not supported".into())
                    }
                    "" => return Err("empty modifier".into()),
                    other => return Err(format!("unknown modifier `{other}`")),
                }
            }
        }
        let mut key = normalize_key(key_part)?;
        // BackTab is Shift+Tab delivered as its own keyval.
        if key == "backtab" {
            key = "tab".into();
            shift = true;
        }
        let is_function =
            key.starts_with('f') && key[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n));
        if !is_function && !ctrl && !alt {
            return Err("bindings need Ctrl or Alt (only function keys may stand alone)".into());
        }
        if key == "tab" && !ctrl && !alt {
            return Err("Tab needs Ctrl or Alt".into());
        }
        Ok(Chord {
            ctrl,
            shift,
            alt,
            key,
        })
    }

    /// Human-readable canonical form: `Ctrl+Shift+P`, `Ctrl++`, `F5`.
    pub fn display(&self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        if self.alt {
            out.push_str("Alt+");
        }
        out.push_str(&display_key(&self.key));
        out
    }

    /// True when this chord is exactly the given key event.
    ///
    /// Symbol keys carry Shift in the produced character on most layouts
    /// (`Shift+=` arrives as `+`, `Shift+-` as `_`), so for those keys the
    /// Shift modifier is not compared separately.
    pub fn matches(&self, ctrl: bool, shift: bool, alt: bool, key: &str) -> bool {
        if self.ctrl != ctrl || self.alt != alt {
            return false;
        }
        if let Some(expected) = symbol_key(&self.key) {
            return symbol_key(key) == Some(expected);
        }
        self.shift == shift && self.key == key
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

fn display_key(key: &str) -> String {
    let named = match key {
        "escape" => Some("Esc"),
        "enter" => Some("Enter"),
        "space" => Some("Space"),
        "tab" => Some("Tab"),
        "pageup" => Some("PageUp"),
        "pagedown" => Some("PageDown"),
        "home" => Some("Home"),
        "end" => Some("End"),
        "up" => Some("Up"),
        "down" => Some("Down"),
        "left" => Some("Left"),
        "right" => Some("Right"),
        "delete" => Some("Delete"),
        "backspace" => Some("Backspace"),
        "insert" => Some("Insert"),
        _ => None,
    };
    if let Some(name) = named {
        return name.to_string();
    }
    if let Some(rest) = key.strip_prefix('f') {
        if rest.parse::<u8>().is_ok() {
            return format!("F{rest}");
        }
    }
    if key.chars().count() == 1 {
        return key.to_ascii_uppercase();
    }
    key.to_string()
}

/// Symbol keys whose Shift variant produces a different character. Map the
/// shifted character back to the base key so `Ctrl++` and `Ctrl+-` match the
/// physical chords on every layout.
fn symbol_key(key: &str) -> Option<&'static str> {
    match key {
        "+" => Some("+"),
        "=" => Some("="),
        "-" | "_" => Some("-"),
        _ => None,
    }
}

/// A binding as shown in the UI keymap snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiBinding {
    pub action: String,
    pub label: String,
    pub category: String,
    /// Display strings of the primary chord first. Empty when unbound.
    pub keys: Vec<String>,
    /// Built-in default bindings, so the settings page can reset one action
    /// without keeping its own copy of the defaults.
    pub defaults: Vec<String>,
    pub site_only: bool,
}

/// The live shortcut table: action → ordered chords, with reverse lookup.
#[derive(Clone, Debug)]
pub struct Registry {
    bindings: Vec<(Action, Vec<Chord>)>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl Registry {
    pub fn with_defaults() -> Self {
        let bindings = Action::ALL
            .iter()
            .map(|&action| {
                let chords = action
                    .default_bindings()
                    .iter()
                    .filter_map(|raw| Chord::parse(raw).ok())
                    .collect();
                (action, chords)
            })
            .collect();
        Self { bindings }
    }

    /// Build a registry from `[keybindings]` raw overrides (action id →
    /// binding strings; an empty list disables the action). Unknown actions
    /// and unparseable bindings are skipped with a warning. When two actions
    /// claim the same chord, the action listed first in [`Action::ALL`] — a
    /// default action before an overridden one — keeps it and the later
    /// binding is dropped with a warning.
    pub fn from_overrides(overrides: &BTreeMap<String, Vec<String>>) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut requested: Vec<(Action, Vec<Chord>)> = Vec::new();
        let mut overridden: Vec<Action> = Vec::new();
        for (id, raw_list) in overrides {
            let Some(action) = Action::from_id(id) else {
                warnings.push(format!("keybindings: unknown action `{id}`; ignored"));
                continue;
            };
            let mut chords = Vec::new();
            for raw in raw_list {
                match Chord::parse(raw) {
                    Ok(chord) => {
                        if chords.contains(&chord) {
                            continue;
                        }
                        chords.push(chord);
                    }
                    Err(error) => warnings.push(format!(
                        "keybindings.{id}: `{raw}` is not a valid binding ({error}); skipped"
                    )),
                }
            }
            overridden.push(action);
            requested.push((action, chords));
        }

        let mut bindings: Vec<(Action, Vec<Chord>)> = Vec::new();
        for &action in Action::ALL {
            let chords = if let Some((_, chords)) = requested.iter().find(|(a, _)| *a == action) {
                chords.clone()
            } else {
                action
                    .default_bindings()
                    .iter()
                    .filter_map(|raw| Chord::parse(raw).ok())
                    .collect()
            };
            bindings.push((action, chords));
        }

        // Resolve conflicts: an overridden action is checked first so that
        // rebinding Ctrl+D to another action actually takes it away from
        // `bookmark_current` (whose default is then dropped with a warning)
        // — unless the user also rebound the earlier action explicitly, in
        // which case the overridden list order wins. Default bindings never
        // displace a default binding of an action listed earlier.
        let mut claimed: Vec<(Chord, Action)> = Vec::new();
        let mut resolved: Vec<(Action, Vec<Chord>)> = bindings
            .iter()
            .map(|(action, _)| (*action, Vec::new()))
            .collect();

        // Pass 1: explicit overrides in config order.
        for action in &overridden {
            let chords = bindings
                .iter()
                .find(|(a, _)| a == action)
                .map(|(_, c)| c.clone())
                .unwrap_or_default();
            for chord in chords {
                if let Some((_, owner)) = claimed.iter().find(|(c, _)| *c == chord) {
                    warnings.push(format!(
                        "keybindings: `{}` is already used by `{}`; dropped from `{}`",
                        chord,
                        owner.id(),
                        action.id()
                    ));
                } else {
                    claimed.push((chord.clone(), *action));
                    if let Some((_, list)) = resolved.iter_mut().find(|(a, _)| a == action) {
                        list.push(chord);
                    }
                }
            }
        }
        // Pass 2: add every binding that is still unclaimed, in registry
        // order. Chords already claimed by this action came from pass 1;
        // chords claimed by another action were either reported in pass 1
        // (override vs override) or are a default displaced by an override
        // (reported here).
        for (action, chords) in &bindings {
            for chord in chords {
                match claimed.iter().find(|(c, _)| c == chord) {
                    Some((_, owner)) if owner == action => continue,
                    Some((_, owner)) => {
                        if !overridden.contains(action) {
                            warnings.push(format!(
                                "keybindings: `{}` for `{}` is already used by `{}`; dropped",
                                chord,
                                action.id(),
                                owner.id()
                            ));
                        }
                        continue;
                    }
                    None => {}
                }
                claimed.push((chord.clone(), *action));
                if let Some((_, list)) = resolved.iter_mut().find(|(a, _)| a == action) {
                    list.push(chord.clone());
                }
            }
        }
        (Self { bindings: resolved }, warnings)
    }

    /// Chords currently bound to `action` (empty when disabled or unknown).
    pub fn bindings(&self, action: Action) -> &[Chord] {
        self.bindings
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, chords)| chords.as_slice())
            .unwrap_or(&[])
    }

    /// Display strings for `action`, primary first.
    pub fn display_bindings(&self, action: Action) -> Vec<String> {
        self.bindings(action).iter().map(Chord::display).collect()
    }

    /// Primary binding label (empty when unbound). Used by the palette and
    /// menu labels so they always match the registry.
    pub fn primary_label(&self, action: Action) -> String {
        self.bindings(action)
            .first()
            .map(Chord::display)
            .unwrap_or_default()
    }

    /// Replace every binding of `action` with `chords` (deduplicated, order
    /// preserved). Callers check [`Registry::conflict_for`] first.
    pub fn set_bindings(&mut self, action: Action, chords: Vec<Chord>) {
        let mut unique = Vec::new();
        for chord in chords {
            if !unique.contains(&chord) {
                unique.push(chord);
            }
        }
        if let Some((_, list)) = self.bindings.iter_mut().find(|(a, _)| *a == action) {
            *list = unique;
        }
    }

    /// Resolve a key event to the action that owns it.
    pub fn action_for(&self, ctrl: bool, shift: bool, alt: bool, key: &str) -> Option<Action> {
        for (action, chords) in &self.bindings {
            if chords
                .iter()
                .any(|chord| chord.matches(ctrl, shift, alt, key))
            {
                return Some(*action);
            }
        }
        None
    }

    /// Check whether binding `action` to `chords` would collide with another
    /// action. Returns the conflicting action and chord.
    pub fn conflict_for(&self, action: Action, chords: &[Chord]) -> Option<(Action, Chord)> {
        for (other, bound) in &self.bindings {
            if *other == action {
                continue;
            }
            for chord in chords {
                if bound.contains(chord) {
                    return Some((*other, chord.clone()));
                }
            }
        }
        None
    }

    /// Serialise the keymap for the chrome UI. Every action is listed,
    /// including unbound ones, so help and settings can show them.
    pub fn ui_bindings(&self) -> Vec<UiBinding> {
        self.bindings
            .iter()
            .map(|(action, chords)| UiBinding {
                action: action.id().to_string(),
                label: action.label().to_string(),
                category: action.category().to_string(),
                keys: chords.iter().map(Chord::display).collect(),
                defaults: action
                    .default_bindings()
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                site_only: action.site_only(),
            })
            .collect()
    }

    /// Normalise `action → bindings` into the override map stored in the
    /// config: only actions whose current bindings differ from the defaults
    /// are written, so the file stays minimal and future default changes
    /// still apply to untouched actions.
    pub fn overrides(&self) -> BTreeMap<String, Vec<String>> {
        let mut map = BTreeMap::new();
        for (action, chords) in &self.bindings {
            let current: Vec<String> = chords.iter().map(Chord::display).collect();
            let defaults: Vec<String> = action
                .default_bindings()
                .iter()
                .filter_map(|raw| Chord::parse(raw).ok())
                .map(|chord| chord.display())
                .collect();
            if current != defaults {
                map.insert(action.id().to_string(), current);
            }
        }
        map
    }
}

/// Convert a GDK keyval into the registry's normalised key name. Returns
/// `None` for keys the browser never binds (e.g. Page Up is included, plain
/// modifier keys are not).
#[cfg(target_os = "linux")]
pub fn key_name_from_gdk(keyval: gtk::gdk::keys::Key) -> Option<String> {
    use gtk::gdk::keys::constants as gk;
    let named = match keyval {
        gk::Tab | gk::KP_Tab => Some("tab"),
        gk::ISO_Left_Tab => Some("tab"),
        gk::Page_Down | gk::KP_Page_Down => Some("pagedown"),
        gk::Page_Up | gk::KP_Page_Up => Some("pageup"),
        gk::Escape => Some("escape"),
        gk::Return | gk::KP_Enter => Some("enter"),
        gk::space => Some("space"),
        gk::Home | gk::KP_Home => Some("home"),
        gk::End | gk::KP_End => Some("end"),
        gk::Left | gk::KP_Left => Some("left"),
        gk::Right | gk::KP_Right => Some("right"),
        gk::Up | gk::KP_Up => Some("up"),
        gk::Down | gk::KP_Down => Some("down"),
        gk::Delete | gk::KP_Delete => Some("delete"),
        gk::BackSpace => Some("backspace"),
        gk::Insert | gk::KP_Insert => Some("insert"),
        gk::F1 => Some("f1"),
        gk::F2 => Some("f2"),
        gk::F3 => Some("f3"),
        gk::F4 => Some("f4"),
        gk::F5 => Some("f5"),
        gk::F6 => Some("f6"),
        gk::F7 => Some("f7"),
        gk::F8 => Some("f8"),
        gk::F9 => Some("f9"),
        gk::F10 => Some("f10"),
        gk::F11 => Some("f11"),
        gk::F12 => Some("f12"),
        gk::plus | gk::KP_Add => Some("+"),
        gk::minus | gk::KP_Subtract => Some("-"),
        gk::asterisk | gk::KP_Multiply => Some("*"),
        gk::slash | gk::KP_Divide => Some("/"),
        gk::equal | gk::KP_Equal => Some("="),
        gk::_0 | gk::KP_0 => Some("0"),
        gk::_1 | gk::KP_1 => Some("1"),
        gk::_2 | gk::KP_2 => Some("2"),
        gk::_3 | gk::KP_3 => Some("3"),
        gk::_4 | gk::KP_4 => Some("4"),
        gk::_5 | gk::KP_5 => Some("5"),
        gk::_6 | gk::KP_6 => Some("6"),
        gk::_7 | gk::KP_7 => Some("7"),
        gk::_8 | gk::KP_8 => Some("8"),
        gk::_9 | gk::KP_9 => Some("9"),
        other => {
            let ch = other.to_unicode()?;
            if ch.is_ascii_alphanumeric() {
                return Some(ch.to_ascii_lowercase().to_string());
            }
            None
        }
    };
    named.map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(raw: &str) -> Chord {
        Chord::parse(raw).unwrap_or_else(|e| panic!("{raw}: {e}"))
    }

    fn ctrl_key(registry: &Registry, key: &str, shift: bool) -> Option<Action> {
        registry.action_for(true, shift, false, key)
    }

    #[test]
    fn default_shortcuts_match_phase_one_and_two() {
        let registry = Registry::with_defaults();
        assert_eq!(ctrl_key(&registry, "t", false), Some(Action::NewTab));
        assert_eq!(ctrl_key(&registry, "t", true), Some(Action::RestoreTab));
        assert_eq!(ctrl_key(&registry, "w", false), Some(Action::CloseTab));
        assert_eq!(ctrl_key(&registry, "w", true), None);
        assert_eq!(ctrl_key(&registry, "l", false), Some(Action::FocusOmnibox));
        assert_eq!(ctrl_key(&registry, "r", false), Some(Action::Reload));
        assert_eq!(ctrl_key(&registry, "r", true), Some(Action::HardReload));
        assert_eq!(ctrl_key(&registry, "f", false), Some(Action::Find));
        assert_eq!(ctrl_key(&registry, "p", false), Some(Action::Print));
        assert_eq!(ctrl_key(&registry, "p", true), Some(Action::CommandPalette));
        assert_eq!(
            ctrl_key(&registry, "d", false),
            Some(Action::BookmarkCurrent)
        );
        assert_eq!(ctrl_key(&registry, "h", false), Some(Action::History));
        assert_eq!(ctrl_key(&registry, "j", false), Some(Action::Downloads));
        assert_eq!(ctrl_key(&registry, "o", true), Some(Action::Bookmarks));
        assert_eq!(ctrl_key(&registry, "T", false), None, "keys are normalised");
    }

    #[test]
    fn zoom_shortcuts_accept_symbols_and_alternatives() {
        let registry = Registry::with_defaults();
        for key in ["+", "="] {
            assert_eq!(
                registry.action_for(true, false, false, key),
                Some(Action::ZoomIn),
                "{key}"
            );
        }
        assert_eq!(
            registry.action_for(true, true, false, "+"),
            Some(Action::ZoomIn),
            "Ctrl+Shift++ arrives as `+` on many layouts"
        );
        for key in ["-", "_"] {
            assert_eq!(
                registry.action_for(true, false, false, key),
                Some(Action::ZoomOut)
            );
        }
        assert_eq!(ctrl_key(&registry, "0", false), Some(Action::ZoomReset));
        assert_eq!(registry.action_for(false, true, false, "+"), None);
        assert_eq!(registry.action_for(false, false, false, "="), None);
        // The primary label is what help shows.
        assert_eq!(registry.primary_label(Action::ZoomIn), "Ctrl++");
    }

    #[test]
    fn tab_cycling_variants() {
        let registry = Registry::with_defaults();
        assert_eq!(
            registry.action_for(true, false, false, "tab"),
            Some(Action::NextTab)
        );
        assert_eq!(
            registry.action_for(true, true, false, "tab"),
            Some(Action::PreviousTab)
        );
        assert_eq!(
            registry.action_for(true, false, false, "pagedown"),
            Some(Action::NextTabLinear)
        );
        assert_eq!(
            registry.action_for(true, false, false, "pageup"),
            Some(Action::PreviousTabLinear)
        );
        assert_eq!(
            registry.action_for(false, false, false, "tab"),
            None,
            "plain Tab goes to the page"
        );
    }

    #[test]
    fn reload_help_and_history_variants() {
        let registry = Registry::with_defaults();
        assert_eq!(
            registry.action_for(false, false, false, "f5"),
            Some(Action::Reload)
        );
        assert_eq!(
            registry.action_for(true, false, false, "f5"),
            Some(Action::HardReload)
        );
        assert_eq!(
            registry.action_for(true, false, true, "f5"),
            None,
            "Ctrl+Alt+F5 is not a shortcut"
        );
        assert_eq!(
            registry.action_for(false, false, false, "f1"),
            Some(Action::Help)
        );
        assert_eq!(
            registry.action_for(false, false, true, "left"),
            Some(Action::Back)
        );
        assert_eq!(
            registry.action_for(false, false, true, "right"),
            Some(Action::Forward)
        );
        assert_eq!(registry.action_for(true, false, true, "left"), None);
        assert_eq!(registry.action_for(false, false, false, "left"), None);
    }

    #[test]
    fn text_editing_and_page_keys_are_not_intercepted() {
        let registry = Registry::with_defaults();
        for key in ["a", "c", "v", "x", "z", "y", "s", "k", "n"] {
            assert_eq!(ctrl_key(&registry, key, false), None, "Ctrl+{key}");
        }
        assert_eq!(ctrl_key(&registry, "f", true), None);
        assert_eq!(registry.action_for(false, false, false, "t"), None);
        assert_eq!(registry.action_for(false, false, false, "escape"), None);
        assert_eq!(registry.action_for(true, false, false, "escape"), None);
        assert_eq!(registry.action_for(false, true, false, "escape"), None);
    }

    #[test]
    fn chord_parsing_normalises_and_rejects_bad_input() {
        assert_eq!(chord("ctrl + shift + p").display(), "Ctrl+Shift+P");
        assert_eq!(chord("Ctrl++").key, "+");
        assert!(!chord("Ctrl++").shift);
        assert_eq!(chord("ctrl+plus").display(), "Ctrl++");
        assert_eq!(chord("Ctrl+Shift++").display(), "Ctrl+Shift++");
        assert_eq!(chord("Alt+Left").display(), "Alt+Left");
        assert_eq!(chord("F5").display(), "F5");
        assert_eq!(chord("shift+ctrl+backtab").display(), "Ctrl+Shift+Tab");
        assert_eq!(chord("Ctrl+PageDown").key, "pagedown");
        for bad in [
            "",
            "Ctrl+",
            "Ctrl+Shift",
            "Meta+T",
            "Super+T",
            "Ctrl+Banana",
            "T",
            "Ctrl+ab",
            "Hyper+Left",
        ] {
            assert!(Chord::parse(bad).is_err(), "should reject `{bad}`");
        }
        assert_eq!(
            Chord::parse("Ctrl+D").unwrap(),
            Chord {
                ctrl: true,
                shift: false,
                alt: false,
                key: "d".into()
            }
        );
    }

    #[test]
    fn overrides_replace_disable_and_conflict() {
        let mut overrides = BTreeMap::new();
        overrides.insert("find".to_string(), vec!["Ctrl+Shift+F".to_string()]);
        overrides.insert("zoom_in".to_string(), vec![]);
        overrides.insert("history".to_string(), vec!["Ctrl+Shift+F".to_string()]);
        overrides.insert("bogus_action".to_string(), vec!["Ctrl+Q".to_string()]);
        overrides.insert(
            "reload".to_string(),
            vec!["Ctrl+Alt+R".to_string(), "Nope".into()],
        );
        let (registry, warnings) = Registry::from_overrides(&overrides);

        // Replaced binding is gone; the default no longer triggers.
        assert_eq!(
            registry.display_bindings(Action::Find),
            vec!["Ctrl+Shift+F"]
        );
        assert_eq!(ctrl_key(&registry, "f", false), None);
        // Disabled action has no bindings.
        assert!(registry.bindings(Action::ZoomIn).is_empty());
        // Config-order conflict: `find` was listed before `history`.
        assert_eq!(ctrl_key(&registry, "f", true), Some(Action::Find));
        assert!(registry.bindings(Action::History).is_empty());
        // An override replaces the whole list; a bad entry is skipped and
        // the valid one survives.
        assert_eq!(
            registry.display_bindings(Action::Reload),
            vec!["Ctrl+Alt+R"]
        );
        assert!(warnings.iter().any(|w| w.contains("bogus_action")));
        assert!(warnings.iter().any(|w| w.contains("Nope")));
        assert!(warnings.iter().any(|w| w.contains("history")));
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("`Ctrl+Shift+F`") && w.contains("find")),
            "{warnings:?}"
        );
    }

    #[test]
    fn stealing_a_default_chord_reports_the_displaced_default() {
        // Rebinding `find` to Ctrl+D must take Ctrl+D away from bookmarks.
        let mut overrides = BTreeMap::new();
        overrides.insert("find".to_string(), vec!["Ctrl+D".to_string()]);
        let (registry, warnings) = Registry::from_overrides(&overrides);
        assert_eq!(ctrl_key(&registry, "d", false), Some(Action::Find));
        assert!(registry.bindings(Action::BookmarkCurrent).is_empty());
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("Ctrl+D") && w.contains("bookmark_current")),
            "{warnings:?}"
        );
        // The overridden action no longer owns Ctrl+F.
        assert_eq!(ctrl_key(&registry, "f", false), None);
    }

    #[test]
    fn conflict_ahead_of_time_is_detected_for_the_settings_ui() {
        let registry = Registry::with_defaults();
        let wanted = [chord("Ctrl+T")];
        assert_eq!(
            registry.conflict_for(Action::Find, &wanted),
            Some((Action::NewTab, chord("Ctrl+T")))
        );
        // Re-binding an action to one of its own chords is not a conflict.
        assert_eq!(registry.conflict_for(Action::NewTab, &wanted), None);
        assert_eq!(
            registry.conflict_for(Action::Find, &[chord("Ctrl+Alt+F")]),
            None
        );
    }

    #[test]
    fn overrides_round_trip_through_the_config_map() {
        let mut overrides = BTreeMap::new();
        overrides.insert("find".to_string(), vec!["Ctrl+Shift+F".to_string()]);
        overrides.insert("downloads".to_string(), vec![]);
        let (registry, _) = Registry::from_overrides(&overrides);
        let exported = registry.overrides();
        assert_eq!(
            exported.get("find").map(Vec::as_slice),
            Some(&["Ctrl+Shift+F".to_string()][..])
        );
        assert_eq!(exported.get("downloads").map(Vec::as_slice), Some(&[][..]));
        assert!(
            !exported.contains_key("new_tab"),
            "defaults are not written"
        );
        let (again, warnings) = Registry::from_overrides(&exported);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(again.display_bindings(Action::Find), vec!["Ctrl+Shift+F"]);
        assert!(again.bindings(Action::Downloads).is_empty());
    }

    #[test]
    fn keymap_snapshot_lists_every_action() {
        let registry = Registry::with_defaults();
        let ui = registry.ui_bindings();
        assert_eq!(ui.len(), Action::ALL.len());
        let palette = ui.iter().find(|b| b.action == "command_palette").unwrap();
        assert_eq!(palette.keys, vec!["Ctrl+Shift+P"]);
        assert_eq!(palette.label, "Command palette");
        let find = ui.iter().find(|b| b.action == "find").unwrap();
        assert!(find.site_only);
        assert!(!find.keys.is_empty());
        let stop = ui.iter().find(|b| b.action == "stop").unwrap();
        assert!(stop.keys.is_empty());
    }
}
