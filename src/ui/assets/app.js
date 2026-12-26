/* Bowser chrome UI.
 *
 * Native code is the single source of truth. This script renders snapshots
 * pushed through window.__bowserReceive, handles local UI state that never
 * leaves the chrome WebView (omnibox selection, palette filtering, menu focus,
 * ASCII artwork) and validates nothing: every command is re-checked natively.
 */
(() => {
  'use strict';

  // ---------------------------------------------------------------------
  // Small helpers
  // ---------------------------------------------------------------------

  const $ = (id) => document.getElementById(id);
  const root = document.documentElement;

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function clamp(value, min, max) {
    return Math.min(max, Math.max(min, value));
  }

  function send(cmd) {
    try {
      if (window.ipc && typeof window.ipc.postMessage === 'function') {
        window.ipc.postMessage(JSON.stringify(cmd));
        return true;
      }
      console.error('bowser: native bridge is unavailable', cmd);
    } catch (error) {
      console.error('bowser: could not send command', error);
    }
    return false;
  }

  function prettyUrl(raw) {
    const text = String(raw || '');
    return text.replace(/^https?:\/\//i, '').replace(/\/$/, '') || text;
  }

  function formatBytes(bytes) {
    const n = Number(bytes);
    if (!Number.isFinite(n) || n <= 0) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let value = n;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024;
      unit += 1;
    }
    if (unit === 0) return `${Math.round(value)} B`;
    return `${value.toFixed(value >= 100 ? 0 : value >= 10 ? 1 : 2)} ${units[unit]}`;
  }

  function fmtTime(unixSeconds) {
    const seconds = Number(unixSeconds);
    if (!Number.isFinite(seconds) || seconds <= 0) return '';
    const date = new Date(seconds * 1000);
    if (Number.isNaN(date.getTime())) return '';
    const pad = (n) => String(n).padStart(2, '0');
    const time = `${pad(date.getHours())}:${pad(date.getMinutes())}`;
    const now = new Date();
    const sameDay =
      date.getFullYear() === now.getFullYear() &&
      date.getMonth() === now.getMonth() &&
      date.getDate() === now.getDate();
    if (sameDay) return `today ${time}`;
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${time}`;
  }

  // ---------------------------------------------------------------------
  // Element references
  // ---------------------------------------------------------------------

  const dom = {
    header: $('chrome-header'),
    statusRow: $('status-row'),
    tabs: $('tabs'),
    addTab: $('add-tab'),
    brand: $('brand'),
    brandPrivate: $('brand-private'),
    promptHint: $('prompt-hint'),
    artWrap: $('art-wrap'),
    tabstripFill: $('tabstrip-fill'),
    winMin: $('win-min'),
    winMax: $('win-max'),
    winClose: $('win-close'),
    back: $('nav-back'),
    forward: $('nav-forward'),
    reload: $('nav-reload'),
    addressWrap: $('address-wrap'),
    addressPrefix: $('address-prefix'),
    addressTag: $('address-tag'),
    omnibox: $('omnibox'),
    zoom: $('btn-zoom'),
    help: $('btn-help'),
    menu: $('btn-menu'),
    stState: $('st-state'),
    stDomain: $('st-domain'),
    stDomainSep: $('st-domain-sep'),
    stSecurity: $('st-security'),
    stSecuritySep: $('st-security-sep'),
    stEngine: $('st-engine'),
    stArtSep: $('st-art-sep'),
    stArt: $('st-art'),
    stNotice: $('st-notice'),
    stHints: $('st-hints'),
    stage: $('stage'),
    newtab: $('newtab'),
    prompt: $('prompt'),
    configWarnings: $('config-warnings'),
    artStage: $('art-stage'),
    artReadout: $('art-readout'),
    newtabEngine: $('newtab-engine'),
    internal: $('internal'),
    internalName: $('internal-name'),
    internalTitle: $('internal-title'),
    internalNote: $('internal-note'),
    internalSearchRow: $('internal-search-row'),
    internalSearch: $('internal-search'),
    internalCount: $('internal-count'),
    storageBanner: $('storage-banner'),
    internalBody: $('internal-body'),
    internalFoot: $('internal-foot'),
    overlay: $('overlay'),
    overlayOmnibox: $('overlay-omnibox'),
    overlayMenu: $('overlay-menu'),
    overlayHelp: $('overlay-help'),
    overlayFind: $('overlay-find'),
    overlayPalette: $('overlay-palette'),
    overlayBookmark: $('overlay-bookmark'),
    overlayPermission: $('overlay-permission'),
    permissionTab: $('permission-tab'),
    permissionOrigin: $('permission-origin'),
    permissionKinds: $('permission-kinds'),
    permissionActions: $('permission-actions'),
    permissionHint: $('permission-hint'),
    suggestions: $('suggestions'),
    omniTitle: $('omni-title'),
    omniboxFoot: $('omnibox-foot'),
    menuItems: $('menu-items'),
    menuNote: $('menu-note'),
    helpEngine: $('help-engine'),
    helpConfig: $('help-config'),
    helpClose: $('help-close'),
    helpGrid: $('help-grid'),
    paletteInput: $('palette-input'),
    paletteItems: $('palette-items'),
    paletteCount: $('palette-count'),
    paletteFoot: $('palette-foot'),
    bookmarkForm: $('bookmark-form'),
    bookmarkTitle: $('bookmark-title'),
    bookmarkNote: $('bookmark-note'),
    bookmarkTitleInput: $('bookmark-title-input'),
    bookmarkUrlInput: $('bookmark-url-input'),
    bookmarkFolderInput: $('bookmark-folder-input'),
    bookmarkTagsInput: $('bookmark-tags-input'),
    bookmarkCancel: $('bookmark-cancel'),
    bookmarkState: $('bookmark-state'),
    findInput: $('find-input'),
    findCount: $('find-count'),
    findPrev: $('find-prev'),
    findNext: $('find-next'),
    findClose: $('find-close'),
    findNote: $('find-note'),
    ariaLive: $('aria-live'),
    cellProbe: $('cell-probe'),
    resizeGrips: $('resize-grips'),
  };

  // ---------------------------------------------------------------------
  // Client state (never sent anywhere)
  // ---------------------------------------------------------------------

  const state = {
    snapshot: null,
    overlay: null,
    omniOpen: false,
    suggestions: { items: [], selected: 0, forQuery: null },
    promptTabId: null,
    menuFocusAction: null,
    configKey: '',
    helpWasOpen: false,
    findWasOpen: false,
    menuWasOpen: false,
    paletteWasOpen: false,
    bookmarkWasOpen: false,
    permissionWasOpen: false,
    lastNotice: null,
    lastHeaderH: 0,
    lastStatusH: 0,
    lastFindH: 0,
    measureScheduled: false,
    spinnerTimer: null,
    spinnerFrame: 0,
    // Command palette (filtering is local; execution is always native).
    palette: { items: [], visible: [], selected: 0, armed: null },
    // Bookmark editor session and two-step confirm buttons.
    bookmarkKey: null,
    confirm: null,
    // Internal pages.
    internalKind: null,
    internalSearchTimer: 0,
    settingsBuilt: false,
    settingsControls: null,
    // Shuffle-on-launch runs once, on the first state of this window.
    artShuffleDone: false,
    keymapKey: null,
    // Re-render keys for the custom dashboard sections (typing is preserved).
    sectionKeys: {},
  };

  const SPINNER_FRAMES = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

  // Mirrors browser::FIND_MATCH_CAP: when the engine stops at the cap it
  // reports the cap itself, which means "this many or more".
  const FIND_MATCH_CAP = 10000;

  function activeTab(snap) {
    if (!snap) return null;
    return snap.tabs.find((tab) => tab.id === snap.active) || null;
  }

  function isNewtabActive(snap) {
    const tab = activeTab(snap);
    return !tab || tab.isNewtab;
  }

  // True only for ordinary web pages (the tabs backed by a site WebView).
  function isSiteTab(tab) {
    return Boolean(tab && !tab.isNewtab && !tab.isInternal);
  }

  function defaultEngine(snap) {
    const search = snap.config.search;
    return (
      search.engines.find((engine) => engine.name.toLowerCase() === search.defaultEngine.toLowerCase()) ||
      search.engines[0] ||
      null
    );
  }

  function quoteFont(family) {
    const clean = String(family || '').replace(/["\\<>{};]/g, '').trim() || 'monospace';
    return `"${clean}"`;
  }

  // ---------------------------------------------------------------------
  // Keymap helpers (the registry is native; nothing here hard-codes a
  // shortcut combo — every label and every chord comes from snap.keymap)
  // ---------------------------------------------------------------------

  function keymapEntry(snap, actionId) {
    if (!snap || !Array.isArray(snap.keymap)) return null;
    return snap.keymap.find((entry) => entry.action === actionId) || null;
  }

  function shortcutFor(snap, actionId) {
    const entry = keymapEntry(snap, actionId);
    if (!entry || !Array.isArray(entry.keys) || entry.keys.length === 0) return '';
    return entry.keys[0];
  }

  const KEY_NAMES = {
    Escape: 'escape',
    Enter: 'enter',
    ' ': 'space',
    Tab: 'tab',
    // X11/GTK report Shift+Tab as ISO_Left_Tab; mirror the native handler,
    // which folds it into `tab` with the Shift modifier still set.
    ISO_Left_Tab: 'tab',
    ArrowUp: 'up',
    ArrowDown: 'down',
    ArrowLeft: 'left',
    ArrowRight: 'right',
    PageUp: 'pageup',
    PageDown: 'pagedown',
    Home: 'home',
    End: 'end',
    Delete: 'delete',
    Backspace: 'backspace',
    Insert: 'insert',
  };

  // Mirrors app::keys::key_name_from_gdk: the browser's normalised key name
  // for a DOM KeyboardEvent, or null for keys that can never be bound.
  function keyNameFromEvent(key) {
    if (typeof key !== 'string' || key.length === 0) return null;
    if (Object.prototype.hasOwnProperty.call(KEY_NAMES, key)) return KEY_NAMES[key];
    if (/^F([1-9]|1[0-2])$/.test(key)) return key.toLowerCase();
    if (key.length === 1) {
      const ch = key.toLowerCase();
      if (ch === '_') return '-';
      if (ch === '+') return '+';
      return ch;
    }
    return null;
  }

  // Fallback for events whose `key` is "Unidentified" (WebKitGTK reports
  // Shift+Tab that way, because GDK delivers ISO_Left_Tab). `code` is still
  // the physical key, so Ctrl+Shift+Tab stays bindable from the chrome UI.
  function keyNameFromCode(code) {
    if (typeof code !== 'string' || code.length === 0) return null;
    if (Object.prototype.hasOwnProperty.call(KEY_NAMES, code)) return KEY_NAMES[code];
    if (/^F([1-9]|1[0-2])$/.test(code)) return code.toLowerCase();
    const letter = /^Key([A-Z])$/.exec(code);
    if (letter) return letter[1].toLowerCase();
    const digit = /^Digit([0-9])$/.exec(code);
    if (digit) return digit[1];
    return null;
  }

  // Lowercased lookup of the named keys above, so a display string such as
  // `Ctrl+PageUp` or `F5` resolves the same way the native parser does.
  const KEY_DISPLAY_LOOKUP = (() => {
    const table = {};
    for (const [name, value] of Object.entries(KEY_NAMES)) table[name.toLowerCase()] = value;
    table.esc = 'escape';
    table.return = 'enter';
    table.space = 'space';
    return table;
  })();

  // Mirrors app::keys::Chord::parse for a display string such as `Ctrl++`.
  function parseChordDisplay(display) {
    const trimmed = String(display || '').trim();
    if (!trimmed) return null;
    let mods;
    let key;
    if (trimmed.endsWith('++')) {
      mods = trimmed.slice(0, -2);
      key = '+';
    } else {
      const at = trimmed.lastIndexOf('+');
      if (at === -1) {
        mods = '';
        key = trimmed;
      } else {
        mods = trimmed.slice(0, at);
        key = trimmed.slice(at + 1);
      }
    }
    const chord = { ctrl: false, shift: false, alt: false, key: '' };
    if (mods) {
      for (const part of mods.split('+')) {
        const name = part.trim().toLowerCase();
        if (name === 'ctrl' || name === 'control') chord.ctrl = true;
        else if (name === 'shift') chord.shift = true;
        else if (name === 'alt' || name === 'option') chord.alt = true;
        else return null;
      }
    }
    const lower = key.trim().toLowerCase();
    if (Object.prototype.hasOwnProperty.call(KEY_DISPLAY_LOOKUP, lower)) {
      chord.key = KEY_DISPLAY_LOOKUP[lower];
    } else if (key === '+') {
      chord.key = '+';
    } else if (key === ' ') {
      chord.key = 'space';
    } else if (/^f([1-9]|1[0-2])$/.test(lower)) {
      chord.key = lower;
    } else if (key.length === 1) {
      chord.key = key === '_' ? '-' : lower;
    } else {
      return null;
    }
    if (chord.key === 'esc') chord.key = 'escape';
    if (chord.key === 'return') chord.key = 'enter';
    return chord;
  }

  function symbolKey(key) {
    if (key === '+') return '+';
    if (key === '=') return '=';
    if (key === '-' || key === '_') return '-';
    return null;
  }

  // Mirrors app::keys::Chord::matches: symbol keys carry Shift in the
  // produced character (`Shift+=` arrives as `+`), so Shift is not compared
  // separately for those keys.
  function chordMatches(bound, event) {
    if (bound.ctrl !== event.ctrl || bound.alt !== event.alt) return false;
    const expected = symbolKey(bound.key);
    if (expected !== null) return symbolKey(event.key) === expected;
    return bound.shift === event.shift && bound.key === event.key;
  }

  // Resolve a keydown to the bound action id, using only the native keymap.
  function matchChord(snap, event) {
    if (!snap || !Array.isArray(snap.keymap)) return null;
    for (const entry of snap.keymap) {
      if (!Array.isArray(entry.keys)) continue;
      for (const display of entry.keys) {
        const chord = parseChordDisplay(display);
        if (chord && chordMatches(chord, event)) return entry.action;
      }
    }
    return null;
  }

  // ---------------------------------------------------------------------
  // Theme and typography
  // ---------------------------------------------------------------------

  function applyConfig(config) {
    const palette = config.theme;
    const vars = {
      '--bg': palette.bg,
      '--panel': palette.panel,
      '--line': palette.line,
      '--text': palette.text,
      '--muted': palette.muted,
      '--dim': palette.dim,
      '--accent': palette.accent,
      '--accent-soft': palette.accentSoft,
      '--selection-bg': palette.selectionBg,
      '--selection-fg': palette.selectionFg,
    };
    for (const [name, value] of Object.entries(vars)) {
      root.style.setProperty(name, value);
    }
    root.style.setProperty('--font-mono', `${quoteFont(config.fontFamily)}, "DejaVu Sans Mono", "Liberation Mono", monospace`);
    root.style.setProperty('--font-size', `${clamp(Number(config.fontSize) || 13, 10, 22)}px`);
    root.dataset.density = ['compact', 'comfortable', 'roomy'].includes(config.density)
      ? config.density
      : 'comfortable';

    const art = config.artwork;
    dom.artWrap.hidden = !art.enabled;
    const configKey = [
      config.fontFamily,
      config.fontSize,
      config.density,
      art.enabled,
      art.mode,
      art.density,
      art.glyphs,
      art.accent,
      art.speed,
      art.fps,
      art.performance,
      art.renderScale,
      art.amplitudePct,
      art.horizonPct,
      art.shuffleOnLaunch,
      JSON.stringify(art.params || {}),
    ].join('\u0001');
    if (configKey !== state.configKey) {
      state.configKey = configKey;
      scheduleMeasure();
      scheduleArtResize();
    }
    return configKey;
  }

  // ---------------------------------------------------------------------
  // Header measurement (tells native where the site WebView can start)
  // ---------------------------------------------------------------------

  function measureChrome(force) {
    if (!document.body) return;
    const headerH = Math.round(dom.header.getBoundingClientRect().height);
    const statusH = Math.round(dom.statusRow.getBoundingClientRect().height);
    root.style.setProperty('--header-h', `${headerH}px`);
    if (force || headerH !== state.lastHeaderH || statusH !== state.lastStatusH) {
      state.lastHeaderH = headerH;
      state.lastStatusH = statusH;
      send({ cmd: 'ready', header_height: headerH, status_height: statusH });
    }
  }

  function scheduleMeasure() {
    if (state.measureScheduled) return;
    state.measureScheduled = true;
    requestAnimationFrame(() => {
      state.measureScheduled = false;
      measureChrome(false);
    });
  }

  // ---------------------------------------------------------------------
  // Find strip measurement (native shrinks the chrome view to fit it so the
  // page and its match highlights stay visible while find is open)
  // ---------------------------------------------------------------------

  function measureFind(force) {
    const snap = state.snapshot;
    if (!snap || snap.overlay !== 'find' || !isSiteTab(activeTab(snap))) return;
    const height = Math.ceil(dom.overlayFind.getBoundingClientRect().height);
    if (height <= 0) return;
    if (force || height !== state.lastFindH) {
      state.lastFindH = height;
      send({ cmd: 'find_height', height });
    }
  }

  // ---------------------------------------------------------------------
  // Tabs
  // ---------------------------------------------------------------------

  function renderTabs(snap) {
    const fragment = document.createDocumentFragment();
    for (const tab of snap.tabs) {
      const node = el('div', 'tab');
      node.dataset.id = String(tab.id);
      node.setAttribute('role', 'tab');
      node.setAttribute('aria-selected', tab.active ? 'true' : 'false');
      node.setAttribute('tabindex', '-1');
      node.title = `${tab.title}\n${tab.displayUrl}`;
      if (tab.active) node.classList.add('active');
      if (tab.pinned) node.classList.add('pinned');
      if (tab.loading) node.classList.add('loading');
      if (tab.isInternal) node.classList.add('internal-tab');

      const key = el('span', 'tab-key', tab.pinned ? '◆' : tab.key);
      key.setAttribute('aria-hidden', 'true');
      node.appendChild(key);

      const spinner = el('span', 'tab-spinner', tab.loading ? SPINNER_FRAMES[state.spinnerFrame % SPINNER_FRAMES.length] : '');
      spinner.setAttribute('aria-hidden', 'true');
      node.appendChild(spinner);

      const title = el('span', 'tab-title', tab.title);
      node.appendChild(title);

      const close = el('button', 'tab-close ctl', '[x]');
      close.type = 'button';
      close.setAttribute('aria-label', `Close tab ${tab.title}`);
      close.dataset.close = String(tab.id);
      node.appendChild(close);

      fragment.appendChild(node);
    }
    dom.tabs.replaceChildren(fragment);

    const activeNode = dom.tabs.querySelector('.tab.active');
    if (activeNode && typeof activeNode.scrollIntoView === 'function') {
      activeNode.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    syncSpinner(snap.tabs.some((tab) => tab.loading));
  }

  function syncSpinner(anyLoading) {
    if (anyLoading && state.spinnerTimer === null) {
      state.spinnerTimer = window.setInterval(() => {
        state.spinnerFrame = (state.spinnerFrame + 1) % SPINNER_FRAMES.length;
        const glyph = SPINNER_FRAMES[state.spinnerFrame];
        dom.tabs.querySelectorAll('.tab.loading .tab-spinner').forEach((node) => {
          node.textContent = glyph;
        });
      }, 90);
    } else if (!anyLoading && state.spinnerTimer !== null) {
      window.clearInterval(state.spinnerTimer);
      state.spinnerTimer = null;
    }
  }

  dom.tabs.addEventListener('click', (event) => {
    const closeBtn = event.target.closest('.tab-close');
    if (closeBtn) {
      event.stopPropagation();
      send({ cmd: 'close_tab', id: Number(closeBtn.dataset.close) });
      return;
    }
    const tabNode = event.target.closest('.tab');
    if (tabNode) send({ cmd: 'activate_tab', id: Number(tabNode.dataset.id) });
  });

  dom.tabs.addEventListener('auxclick', (event) => {
    if (event.button !== 1) return;
    const tabNode = event.target.closest('.tab');
    if (tabNode) {
      event.preventDefault();
      send({ cmd: 'close_tab', id: Number(tabNode.dataset.id) });
    }
  });

  dom.tabs.addEventListener('wheel', (event) => {
    if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
      dom.tabs.scrollLeft += event.deltaY;
    }
  }, { passive: true });

  dom.addTab.addEventListener('click', () => send({ cmd: 'new_tab' }));
  dom.winMin.addEventListener('click', () => send({ cmd: 'window', action: 'minimize' }));
  dom.winMax.addEventListener('click', () => send({ cmd: 'window', action: 'toggle_maximize' }));
  dom.winClose.addEventListener('click', () => send({ cmd: 'window', action: 'close' }));

  // Window move drag from the brand and the empty strip area.
  function beginWindowDrag(event) {
    if (event.button !== 0) return;
    event.preventDefault();
    send({ cmd: 'drag_window' });
  }
  dom.brand.addEventListener('mousedown', beginWindowDrag);
  dom.tabstripFill.addEventListener('mousedown', beginWindowDrag);
  dom.brand.addEventListener('dblclick', () => send({ cmd: 'window', action: 'toggle_maximize' }));
  dom.tabstripFill.addEventListener('dblclick', () => send({ cmd: 'window', action: 'toggle_maximize' }));

  // Resize grips around the window edge (only while the chrome covers it).
  dom.resizeGrips.addEventListener('mousedown', (event) => {
    const grip = event.target.closest('.grip');
    if (!grip || event.button !== 0) return;
    event.preventDefault();
    send({ cmd: 'resize_window', edge: grip.dataset.edge });
  });

  // ---------------------------------------------------------------------
  // Toolbar
  // ---------------------------------------------------------------------

  function renderToolbar(snap) {
    const tab = activeTab(snap);
    const site = isSiteTab(tab);
    dom.back.disabled = !(tab && tab.canGoBack);
    dom.forward.disabled = !(tab && tab.canGoForward);

    const loading = Boolean(tab && tab.loading);
    dom.reload.textContent = loading ? '[x]' : '[r]';
    dom.reload.setAttribute('aria-label', loading ? 'Stop loading' : 'Reload');
    dom.reload.classList.toggle('is-active', loading);
    dom.reload.disabled = Boolean(tab && tab.isInternal && !tab.isNewtab);

    dom.zoom.textContent = `[${tab ? tab.zoomPct : 100}%]`;
    dom.zoom.disabled = !site;
    dom.zoom.setAttribute('aria-label', `Reset zoom, currently ${tab ? tab.zoomPct : 100} percent`);

    dom.help.classList.toggle('is-active', snap.overlay === 'help');
    dom.menu.classList.toggle('is-active', snap.overlay === 'menu');
    if (dom.brandPrivate) dom.brandPrivate.hidden = !snap.private;
    root.dataset.private = snap.private ? '1' : '0';

    const editing = snap.overlay === 'omnibox';
    dom.addressWrap.classList.toggle('editing', editing);
    dom.addressPrefix.textContent = editing ? '>' : ':';
    dom.addressTag.textContent = editing ? 'esc' : '';
    dom.omnibox.readOnly = !editing;
    if (!editing) {
      dom.omnibox.value = tab ? tab.displayUrl : '';
    }
  }

  dom.back.addEventListener('click', () => send({ cmd: 'back' }));
  dom.forward.addEventListener('click', () => send({ cmd: 'forward' }));
  dom.reload.addEventListener('click', () => {
    const tab = activeTab(state.snapshot);
    if (!isSiteTab(tab)) return;
    if (tab.loading) send({ cmd: 'stop' });
    else send({ cmd: 'reload', hard: false });
  });
  dom.zoom.addEventListener('click', () => send({ cmd: 'zoom_reset' }));
  dom.help.addEventListener('click', () => toggleOverlay('help'));
  dom.menu.addEventListener('click', () => toggleOverlay('menu'));

  function toggleOverlay(kind) {
    if (state.snapshot && state.snapshot.overlay === kind) {
      send({ cmd: 'overlay', kind, open: false });
    } else {
      send({ cmd: 'overlay', kind, open: true });
    }
  }

  // ---------------------------------------------------------------------
  // Status row
  // ---------------------------------------------------------------------

  function artStatusText(snap) {
    const art = snap.config.artwork;
    if (!art.enabled) return 'art disabled';
    let motion = 'animated';
    if (art.mode === 'static') motion = 'still';
    else if (art.speed <= 0) motion = 'frozen (speed 0)';
    else if (art.fps <= 1) motion = 'still frame (fps ≤ 1)';
    else if (prefersReducedMotion()) motion = 'paused (reduced motion)';
    else if (artState.pausedByVisibility) motion = 'paused (hidden)';
    const preset = art.performance && art.performance !== 'quality' ? ' · ' + String(art.performance).replace('_', '-') : '';
    return `art ${art.mode} · ${art.fps}fps · ${motion}${preset}`;
  }

  function renderStatus(snap) {
    const tab = activeTab(snap);
    const isNewtab = isNewtabActive(snap);
    const site = isSiteTab(tab);
    const loading = Boolean(tab && tab.loading);

    let label = 'NO TAB';
    if (isNewtab) label = 'NEWTAB';
    else if (loading) label = 'LOADING';
    else label = 'READY';
    dom.stState.textContent = label;
    dom.stState.classList.toggle('is-loading', loading);

    dom.stDomain.textContent = site ? tab.domain : '';
    dom.stDomainSep.hidden = !(site && tab.domain);

    dom.stSecurity.textContent = tab ? tab.security : '';
    dom.stSecurity.dataset.level = tab ? tab.security : '';
    dom.stSecuritySep.hidden = !tab;

    dom.stEngine.textContent = snap.engine.name;

    const showArt = Boolean(tab && tab.isNewtab);
    dom.stArtSep.hidden = !showArt;
    dom.stArt.hidden = !showArt;
    dom.stArt.textContent = showArt ? artStatusText(snap) : '';

    // Hints come from the live keymap so they always match the bindings.
    if (dom.stHints) {
      const hints = [];
      const addHint = (actionId) => {
        const key = shortcutFor(snap, actionId);
        if (key) hints.push(key);
      };
      addHint('new_tab');
      addHint('focus_omnibox');
      addHint('find');
      addHint('command_palette');
      addHint('help');
      dom.stHints.textContent = hints.join('  ');
      dom.stHints.title = hints.length ? 'active shortcuts (change them in settings)' : '';
    }

    const notice = snap.notice || '';
    dom.stNotice.textContent = notice;
    if (notice !== state.lastNotice) {
      state.lastNotice = notice;
      if (notice) dom.ariaLive.textContent = notice;
    }
  }

  // ---------------------------------------------------------------------
  // New-tab page
  // ---------------------------------------------------------------------

  function renderNewtab(snap) {
    const tab = activeTab(snap);
    const isNewtab = !tab || tab.isNewtab;
    dom.newtab.hidden = !isNewtab;

    const warnings = snap.configWarnings || [];
    dom.configWarnings.hidden = warnings.length === 0;
    if (warnings.length > 0) {
      const fragment = document.createDocumentFragment();
      fragment.appendChild(el('div', 'banner-title', `config warnings (${warnings.length}) — defaults are used for these values`));
      for (const warning of warnings) {
        fragment.appendChild(el('div', '', `· ${warning}`));
      }
      dom.configWarnings.replaceChildren(fragment);
    }

    dom.newtabEngine.textContent = `${snap.engine.name} · ${snap.engine.backend}`;
    if (dom.promptHint) {
      dom.promptHint.textContent = snap.private
        ? 'private window · history, cookies and site data are not saved · not anonymity'
        : 'Enter open · local suggestions only · optional data sharing off by default';
    }

    if (isNewtab && tab && tab.id !== state.promptTabId) {
      state.promptTabId = tab.id;
      dom.prompt.value = '';
    }
    if (!isNewtab) dom.prompt.blur();
  }

  dom.prompt.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault();
      const input = dom.prompt.value.trim();
      if (input) send({ cmd: 'set_url', input });
    }
  });

  // ---------------------------------------------------------------------
  // Overlay shell
  // ---------------------------------------------------------------------

  function renderOverlayShell(snap) {
    const overlay = snap.overlay;
    dom.overlay.hidden = overlay === null || overlay === undefined;
    dom.overlayOmnibox.hidden = overlay !== 'omnibox';
    dom.overlayMenu.hidden = overlay !== 'menu';
    dom.overlayHelp.hidden = overlay !== 'help';
    dom.overlayFind.hidden = overlay !== 'find';
    dom.overlayPalette.hidden = overlay !== 'palette';
    dom.overlayBookmark.hidden = overlay !== 'bookmark';
    dom.overlayPermission.hidden = overlay !== 'permission';
  }

  // --- Omnibox suggestions (native-ranked, local only) ---------------------

  let omniTimer = 0;

  function cancelOmniQuery() {
    if (omniTimer) {
      window.clearTimeout(omniTimer);
      omniTimer = 0;
    }
  }

  function requestOmniSuggestions() {
    if (!state.omniOpen) return;
    const query = dom.omnibox.value.slice(0, 512);
    state.suggestions.forQuery = query;
    send({ cmd: 'omni_query', query });
  }

  function scheduleOmniQuery() {
    cancelOmniQuery();
    omniTimer = window.setTimeout(() => {
      omniTimer = 0;
      requestOmniSuggestions();
    }, 40);
  }

  function renderSuggestions() {
    const { items, selected } = state.suggestions;
    const fragment = document.createDocumentFragment();
    const query = dom.omnibox.value.trim();

    if (!query) {
      fragment.appendChild(el('div', 'suggestion-section', 'open tabs · recent history'));
    }
    if (items.length === 0) {
      fragment.appendChild(el(
        'div',
        'suggestions-empty',
        query
          ? 'no local matches — press Enter to open or search the typed text'
          : 'no open tabs or recent history — type an address or search'
      ));
    }
    items.forEach((item, index) => {
      const node = el('button', `suggestion kind-${item.kind}`);
      node.type = 'button';
      node.setAttribute('role', 'option');
      node.setAttribute('aria-selected', index === selected ? 'true' : 'false');
      node.dataset.index = String(index);
      if (index === selected) node.classList.add('selected');
      node.appendChild(el('span', 'suggestion-tag', `[${item.tag}]`));
      node.appendChild(el('span', 'suggestion-text', item.text));
      if (item.sub) node.appendChild(el('span', 'suggestion-sub', item.sub));
      fragment.appendChild(node);
    });
    dom.suggestions.replaceChildren(fragment);

    dom.omniTitle.textContent = query ? 'go' : 'search or enter address';
    dom.omniboxFoot.textContent = items.length
      ? '↑↓ select   Tab complete   Enter open   Esc close'
      : 'type an address or search   Esc close';
  }

  function applyOmniSnapshot(snap) {
    const items = Array.isArray(snap.omnibox) ? snap.omnibox : [];
    state.suggestions.items = items;
    state.suggestions.forQuery = snap.omniQuery === undefined || snap.omniQuery === null ? null : snap.omniQuery;
    state.suggestions.selected = clamp(state.suggestions.selected, 0, Math.max(0, items.length - 1));
    renderSuggestions();
    const active = dom.suggestions.querySelector('.suggestion.selected');
    if (active && typeof active.scrollIntoView === 'function') {
      active.scrollIntoView({ block: 'nearest' });
    }
  }

  function moveSuggestion(delta) {
    const count = state.suggestions.items.length;
    if (count === 0) return;
    state.suggestions.selected = (state.suggestions.selected + delta + count) % count;
    renderSuggestions();
    const active = dom.suggestions.querySelector('.suggestion.selected');
    if (active && typeof active.scrollIntoView === 'function') {
      active.scrollIntoView({ block: 'nearest' });
    }
  }

  function executeSuggestion(index) {
    const item = state.suggestions.items[index];
    if (!item) return;
    if (item.kind === 'tab') {
      if (item.tabId !== null && item.tabId !== undefined) send({ cmd: 'activate_tab', id: item.tabId });
    } else if (item.input !== null && item.input !== undefined) {
      send({ cmd: 'set_url', input: item.input });
    }
  }

  function completeSuggestion() {
    const item = state.suggestions.items[state.suggestions.selected];
    if (!item) return;
    const snap = state.snapshot;
    if (item.kind === 'tab') {
      const tab = snap && item.tabId !== null && item.tabId !== undefined
        ? snap.tabs.find((entry) => entry.id === item.tabId)
        : null;
      if (!tab) return;
      dom.omnibox.value = tab.url;
      dom.omnibox.setSelectionRange(tab.url.length, tab.url.length);
      requestOmniSuggestions();
      return;
    }
    if (item.input) {
      dom.omnibox.value = item.input;
      dom.omnibox.setSelectionRange(item.input.length, item.input.length);
      requestOmniSuggestions();
    }
  }

  function beginOmniboxEdit(rawValue) {
    if (state.omniOpen) return;
    state.omniOpen = true;
    const snap = state.snapshot;
    const tab = activeTab(snap);
    dom.addressWrap.classList.add('editing');
    dom.addressPrefix.textContent = '>';
    dom.addressTag.textContent = 'esc';
    dom.omnibox.readOnly = false;
    dom.omnibox.value = rawValue !== undefined ? rawValue : (tab ? tab.url : '');
    state.suggestions.items = [];
    state.suggestions.selected = 0;
    state.suggestions.forQuery = null;
    renderSuggestions();
  }

  function endOmniboxEdit() {
    if (!state.omniOpen) return;
    state.omniOpen = false;
    cancelOmniQuery();
    state.suggestions.items = [];
    state.suggestions.selected = 0;
    state.suggestions.forQuery = null;
    dom.suggestions.replaceChildren();
    dom.addressWrap.classList.remove('editing');
    dom.addressPrefix.textContent = ':';
    dom.addressTag.textContent = '';
    dom.omnibox.readOnly = true;
    const tab = activeTab(state.snapshot);
    dom.omnibox.value = tab ? tab.displayUrl : '';
    if (document.activeElement === dom.omnibox) dom.omnibox.blur();
  }

  function requestOmnibox() {
    if (state.omniOpen) return;
    beginOmniboxEdit();
    dom.omnibox.focus();
    dom.omnibox.select();
    send({ cmd: 'overlay', kind: 'omnibox', open: true });
  }

  dom.omnibox.addEventListener('focus', () => {
    if (!state.omniOpen) requestOmnibox();
  });

  dom.omnibox.addEventListener('click', () => {
    if (!state.omniOpen) requestOmnibox();
  });

  dom.omnibox.addEventListener('input', () => {
    if (!state.omniOpen) return;
    state.suggestions.selected = 0;
    scheduleOmniQuery();
  });

  dom.omnibox.addEventListener('keydown', (event) => {
    if (!state.omniOpen) return;
    if (event.isComposing) return;
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        moveSuggestion(1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        moveSuggestion(-1);
        break;
      case 'Tab':
        event.preventDefault();
        completeSuggestion();
        break;
      case 'Enter': {
        event.preventDefault();
        const typed = dom.omnibox.value.trim();
        if (!typed) break;
        const asked = state.suggestions.forQuery;
        const current = asked === null || asked === undefined ? null : String(asked).trim();
        if (current !== typed || state.suggestions.items.length === 0) {
          // The snapshot answers older text: open exactly what was typed and
          // let native resolve it as an address, search or internal page.
          send({ cmd: 'set_url', input: typed });
          break;
        }
        executeSuggestion(state.suggestions.selected);
        break;
      }
      case 'Escape':
        event.preventDefault();
        event.stopPropagation();
        send({ cmd: 'overlay', kind: 'omnibox', open: false });
        break;
      default:
        break;
    }
  });

  dom.suggestions.addEventListener('mousedown', (event) => {
    // Keep keyboard focus in the address input while clicking a suggestion.
    event.preventDefault();
  });

  dom.suggestions.addEventListener('mousemove', (event) => {
    const node = event.target.closest('.suggestion');
    if (!node) return;
    const index = Number(node.dataset.index);
    if (Number.isInteger(index) && index !== state.suggestions.selected) {
      state.suggestions.selected = index;
      renderSuggestions();
    }
  });

  dom.suggestions.addEventListener('click', (event) => {
    const node = event.target.closest('.suggestion');
    if (!node) return;
    executeSuggestion(Number(node.dataset.index));
  });

  dom.overlayOmnibox.addEventListener('mousedown', (event) => {
    if (event.target.closest('.suggestion')) return;
    event.preventDefault();
    if (state.omniOpen) send({ cmd: 'overlay', kind: 'omnibox', open: false });
  });

  // --- Menu ---------------------------------------------------------------

  function buildMenuItems(snap) {
    const tab = activeTab(snap);
    const site = isSiteTab(tab);
    const items = [];
    const key = (actionId) => shortcutFor(snap, actionId);
    const add = (action, label, shortcut, options = {}) => {
      items.push({
        action,
        label,
        key: shortcut || '',
        disabled: Boolean(options.disabled),
        keepOpen: Boolean(options.keepOpen),
        command: options.command,
      });
    };
    const action = (actionId) => ({ cmd: 'shortcut', action: actionId });

    add('new_tab', 'New tab', key('new_tab'), { command: { cmd: 'new_tab' } });
    add('restore_tab', 'Reopen closed tab', key('restore_tab'), {
      disabled: !snap.canRestore,
      command: { cmd: 'restore_tab' },
    });
    items.push({ separator: true });
    add('duplicate_tab', 'Duplicate tab', '', {
      disabled: !tab,
      command: tab ? { cmd: 'duplicate_tab', id: tab.id } : null,
    });
    add('pin_tab', tab && tab.pinned ? 'Unpin tab' : 'Pin tab', '', {
      disabled: !tab,
      command: tab ? { cmd: 'pin_tab', id: tab.id, pinned: !tab.pinned } : null,
    });
    add('move_left', 'Move tab left', '', {
      disabled: !tab || tab.order === 0,
      command: tab ? { cmd: 'move_tab', id: tab.id, delta: -1 } : null,
    });
    add('move_right', 'Move tab right', '', {
      disabled: !tab || tab.order === snap.tabs.length - 1,
      command: tab ? { cmd: 'move_tab', id: tab.id, delta: 1 } : null,
    });
    items.push({ separator: true });
    add('reload', 'Reload', key('reload'), {
      disabled: !site,
      command: { cmd: 'reload', hard: false },
    });
    add('hard_reload', 'Reload, bypassing the cache', key('hard_reload'), {
      disabled: !site,
      command: { cmd: 'reload', hard: true },
    });
    add('stop', 'Stop loading', key('stop'), {
      disabled: !(site && tab && tab.loading),
      command: { cmd: 'stop' },
    });
    add('zoom_out', 'Zoom out', key('zoom_out'), {
      disabled: !site,
      command: { cmd: 'zoom_out' },
      keepOpen: true,
    });
    add('zoom_reset', `Reset zoom (${tab ? tab.zoomPct : 100}%)`, key('zoom_reset'), {
      disabled: !site,
      command: { cmd: 'zoom_reset' },
      keepOpen: true,
    });
    add('zoom_in', 'Zoom in', key('zoom_in'), {
      disabled: !site,
      command: { cmd: 'zoom_in' },
      keepOpen: true,
    });
    items.push({ separator: true });
    add('find', 'Find in page', key('find'), {
      disabled: !site,
      command: { cmd: 'overlay', kind: 'find', open: true },
    });
    add('print', 'Print…', key('print'), {
      disabled: !site,
      command: { cmd: 'print' },
    });
    add('bookmark_current', 'Bookmark this page…', key('bookmark_current'), {
      disabled: !site,
      command: { cmd: 'bookmark_current' },
    });
    items.push({ separator: true });
    add('history', 'History', key('history'), {
      command: { cmd: 'open_internal', page: 'history' },
    });
    add('bookmarks', 'Bookmarks', key('bookmarks'), {
      command: { cmd: 'open_internal', page: 'bookmarks' },
    });
    add('downloads', 'Downloads', key('downloads'), {
      command: { cmd: 'open_internal', page: 'downloads' },
    });
    items.push({ separator: true });
    add('command_palette', 'Command palette', key('command_palette'), {
      command: action('command_palette'),
    });
    add('focus_address', 'Focus address bar', key('focus_omnibox'), {
      command: { cmd: 'overlay', kind: 'omnibox', open: true },
    });
    add('settings', 'Settings', key('settings'), {
      command: { cmd: 'open_internal', page: 'settings' },
    });
    add('help', 'Keyboard help', key('help'), {
      command: action('help'),
    });
    add('about', 'About Bowser', key('about'), {
      command: { cmd: 'open_internal', page: 'about' },
    });
    return items;
  }

  function renderMenu(snap, restoreFocus) {
    const items = buildMenuItems(snap);
    const fragment = document.createDocumentFragment();
    let focusTarget = null;
    let firstEnabled = null;

    for (const item of items) {
      if (item.separator) {
        fragment.appendChild(el('div', 'menu-sep'));
        continue;
      }
      const button = el('button', 'menu-item');
      button.type = 'button';
      button.setAttribute('role', 'menuitem');
      button.dataset.action = item.action;
      button.disabled = item.disabled;
      button.appendChild(el('span', 'menu-label', item.label));
      if (item.key) button.appendChild(el('span', 'menu-key', item.key));
      fragment.appendChild(button);

      if (!item.disabled) {
        if (!firstEnabled) firstEnabled = button;
        if (restoreFocus && item.action === state.menuFocusAction) focusTarget = button;
      }
    }
    dom.menuItems.replaceChildren(fragment);
    dom.menuNote.textContent = activeTab(snap)
      ? `tab ${(activeTab(snap).order || 0) + 1}/${snap.tabs.length} · ${activeTab(snap).title}`
      : '';

    if (restoreFocus) {
      const target = focusTarget || firstEnabled;
      if (target) target.focus();
    } else {
      state.menuFocusAction = null;
      const selected = dom.menuItems.querySelector('.menu-item:focus');
      state.menuFocusAction = selected ? selected.dataset.action : null;
    }
  }

  function runMenuItem(actionId) {
    const snap = state.snapshot;
    if (!snap) return;
    const item = buildMenuItems(snap).find((entry) => entry.action === actionId);
    if (!item || item.disabled || !item.command) return;
    if (!item.keepOpen) {
      // Close the menu first so the page becomes visible/focusable, then run
      // the action. Commands that switch tabs also close overlays natively.
      send({ cmd: 'overlay', kind: 'menu', open: false });
    }
    send(item.command);
  }

  dom.menuItems.addEventListener('click', (event) => {
    const button = event.target.closest('.menu-item');
    if (!button || button.disabled) return;
    runMenuItem(button.dataset.action);
  });

  dom.menuItems.addEventListener('focusin', (event) => {
    const button = event.target.closest('.menu-item');
    if (button) state.menuFocusAction = button.dataset.action;
  });

  dom.menuItems.addEventListener('keydown', (event) => {
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    const buttons = Array.from(dom.menuItems.querySelectorAll('.menu-item:not(:disabled)'));
    if (buttons.length === 0) return;
    event.preventDefault();
    const current = buttons.indexOf(document.activeElement);
    let next = current;
    if (event.key === 'ArrowDown') next = (current + 1 + buttons.length) % buttons.length;
    if (event.key === 'ArrowUp') next = (current - 1 + buttons.length) % buttons.length;
    if (event.key === 'Home') next = 0;
    if (event.key === 'End') next = buttons.length - 1;
    buttons[next].focus();
  });

  // --- Help ---------------------------------------------------------------

  dom.helpClose.addEventListener('click', () => send({ cmd: 'overlay', kind: 'help', open: false }));

  function renderHelp(snap) {
    const keymap = Array.isArray(snap.keymap) ? snap.keymap : [];
    const groups = [];
    for (const entry of keymap) {
      let group = groups.find((candidate) => candidate.category === entry.category);
      if (!group) {
        group = { category: entry.category, entries: [] };
        groups.push(group);
      }
      group.entries.push(entry);
    }
    // Two balanced columns of whole categories (registry order preserved).
    const columns = [[], []];
    const totals = [0, 0];
    for (const group of groups) {
      const target = totals[0] <= totals[1] ? 0 : 1;
      columns[target].push(group);
      totals[target] += group.entries.length;
    }
    const fragment = document.createDocumentFragment();
    for (const column of columns) {
      const col = el('div', 'help-col');
      for (const group of column) {
        col.appendChild(el('h3', '', group.category));
        for (const entry of group.entries) {
          const row = el('div', 'keyrow');
          const keys = Array.isArray(entry.keys) ? entry.keys : [];
          row.appendChild(el('kbd', keys.length ? '' : 'dim', keys.length ? keys.join(' / ') : 'unbound'));
          row.appendChild(el('span', '', entry.siteOnly ? `${entry.label} (web pages only)` : entry.label));
          col.appendChild(row);
        }
      }
      if (column.length) fragment.appendChild(col);
    }
    dom.helpGrid.replaceChildren(fragment);
  }

  // --- Find ---------------------------------------------------------------
  let findPending = false;
  let findRaf = 0;

  function cancelFindFlush() {
    findPending = false;
    if (findRaf) {
      window.cancelAnimationFrame(findRaf);
      findRaf = 0;
    }
  }

  function sendFindUpdate() {
    const query = dom.findInput.value.slice(0, 256);
    findPending = false;
    findRaf = 0;
    send({ cmd: 'find_update', query });
  }

  dom.findInput.addEventListener('input', () => {
    if (findPending) return;
    findPending = true;
    findRaf = window.requestAnimationFrame(sendFindUpdate);
  });

  dom.findInput.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      // Flush a debounced edit first so Enter steps through the text that is
      // actually in the field; the pending frame must not fire a second time.
      if (findPending) {
        cancelFindFlush();
        sendFindUpdate();
      }
      send({ cmd: event.shiftKey ? 'find_previous' : 'find_next' });
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      send({ cmd: 'find_close' });
    }
  });

  dom.findNext.addEventListener('click', () => send({ cmd: 'find_next' }));
  dom.findPrev.addEventListener('click', () => send({ cmd: 'find_previous' }));
  dom.findClose.addEventListener('click', () => send({ cmd: 'find_close' }));

  function renderFind(snap) {
    const find = snap.find;
    const query = dom.findInput.value.slice(0, 256);
    dom.findCount.classList.remove('none');
    if (!query) {
      dom.findCount.textContent = 'type to search';
    } else if (!find || find.pending || find.query !== query) {
      // Never show a count that belongs to older text: while the native
      // engine is still answering (or the edit is still debounced), the count
      // is unknown rather than zero or the previous query's result.
      dom.findCount.textContent = 'searching…';
      dom.findCount.classList.add('none');
    } else if (find.matches === 0) {
      dom.findCount.textContent = 'no matches';
      dom.findCount.classList.add('none');
    } else if (find.matches >= FIND_MATCH_CAP) {
      dom.findCount.textContent = '10,000+ matches';
    } else {
      dom.findCount.textContent = find.matches === 1 ? '1 match' : `${find.matches} matches`;
    }
    const tab = activeTab(snap);
    dom.findNote.textContent = tab
      ? `searching ${tab.domain || 'page'} · case-insensitive · wraps around`
      : 'case-insensitive · wraps around';
  }

  // --- Overlay transitions ------------------------------------------------

  function handleOverlayTransitions(snap) {
    const overlay = snap.overlay;
    const prev = state.overlay;

    if (overlay === 'omnibox') {
      if (!state.omniOpen) {
        beginOmniboxEdit();
        dom.omnibox.focus();
        dom.omnibox.select();
      }
      applyOmniSnapshot(snap);
    } else if (state.omniOpen) {
      endOmniboxEdit();
    }

    if (overlay === 'menu') {
      // Always focus (last used or first enabled) so arrows/Enter work at once.
      renderMenu(snap, true);
    }
    state.menuWasOpen = overlay === 'menu';

    if (overlay === 'palette') {
      if (!state.paletteWasOpen) {
        dom.paletteInput.value = '';
        state.palette.selected = 0;
        renderPalette(snap);
        dom.paletteInput.focus();
        dom.paletteInput.select();
      } else {
        renderPalette(snap);
      }
    } else if (state.paletteWasOpen) {
      state.palette.items = [];
      state.palette.visible = [];
      state.palette.selected = 0;
      state.palette.armed = null;
      dom.paletteInput.value = '';
      dom.paletteItems.replaceChildren();
    }
    state.paletteWasOpen = overlay === 'palette';

    if (overlay === 'permission') {
      renderPermission(snap, !state.permissionWasOpen);
    }
    state.permissionWasOpen = overlay === 'permission';

    if (overlay === 'bookmark') {
      renderBookmarkEditor(snap, !state.bookmarkWasOpen);
    } else if (state.bookmarkWasOpen) {
      state.bookmarkKey = null;
      dom.bookmarkState.textContent = '';
    }
    state.bookmarkWasOpen = overlay === 'bookmark';

    if (overlay === 'help') {
      dom.helpEngine.textContent = `${snap.engine.name} · ${snap.engine.backend}`;
      const c = snap.config;
      dom.helpConfig.textContent =
        `theme ${c.theme.name} · font ${c.fontFamily} ${c.fontSize}px · density ${c.density} · ` +
        `search ${c.search.defaultEngine} (local suggestions) · config ${snap.configWarnings.length ? `${snap.configWarnings.length} warning(s)` : 'ok'}`;
      renderHelp(snap);
      if (!state.helpWasOpen) dom.helpClose.focus();
    }
    state.helpWasOpen = overlay === 'help';

    if (overlay === 'find') {
      if (!state.findWasOpen) {
        cancelFindFlush();
        dom.findInput.value = snap.find ? snap.find.query || '' : '';
        dom.findInput.focus();
        dom.findInput.select();
      }
      renderFind(snap);
    }
    state.findWasOpen = overlay === 'find';

    if (prev !== overlay && overlay === null) {
      if (document.activeElement && typeof document.activeElement.blur === 'function' &&
          [dom.omnibox, dom.findInput, dom.prompt, dom.paletteInput].includes(document.activeElement)) {
        // Native moves focus to the page or back to the prompt.
        document.activeElement.blur();
      }
    }
    state.overlay = overlay;
  }

  // --- Command palette (filtering is local; execution is native) -----------

  // Returns a score >= 0 when `needle` is a subsequence of `haystack`
  // (both lower-case), or -1 when it is not. Prefix and consecutive matches
  // score higher; ties keep the native catalog order.
  function subsequenceScore(needle, haystack) {
    if (!needle) return 0;
    let score = 0;
    let index = 0;
    let streak = 0;
    for (const ch of needle) {
      const found = haystack.indexOf(ch, index);
      if (found === -1) return -1;
      if (found === index) {
        score += index === 0 ? 6 : 3;
        streak += 1;
      } else {
        streak = 0;
      }
      index = found + 1;
    }
    return score + streak;
  }

  function filterPalette(items, query) {
    const trimmed = String(query || '').trim().toLowerCase();
    const enabled = items.filter((item) => item.enabled);
    if (!trimmed) {
      return enabled.map((item, order) => ({ item, score: 0, order }));
    }
    const terms = trimmed.split(/\s+/).filter(Boolean);
    const scored = [];
    enabled.forEach((item, order) => {
      const title = String(item.title || '').toLowerCase();
      const category = String(item.category || '').toLowerCase();
      const shortcut = String(item.shortcut || '').toLowerCase();
      const combined = `${category} ${title}`;
      let total = 0;
      for (const term of terms) {
        const inTitle = subsequenceScore(term, title);
        if (inTitle >= 0) {
          total += inTitle + 4;
          continue;
        }
        const inCombined = subsequenceScore(term, combined);
        if (inCombined >= 0) {
          total += inCombined;
          continue;
        }
        // Shortcut matches are accepted but rank below title/category hits.
        if (shortcut && subsequenceScore(term, shortcut) >= 0) {
          total += 2;
          continue;
        }
        return;
      }
      if (title.startsWith(trimmed)) total += 6;
      else if (title.includes(trimmed)) total += 3;
      scored.push({ item, score: total, order });
    });
    scored.sort((a, b) => b.score - a.score || a.order - b.order);
    return scored;
  }

  function renderPalette(snap) {
    const items = Array.isArray(snap.palette) ? snap.palette : [];
    state.palette.items = items;
    const query = dom.paletteInput.value;
    const ranked = filterPalette(items, query);
    const visible = ranked.map((entry) => entry.item);
    state.palette.visible = visible;
    const count = visible.length;
    if (count === 0) state.palette.selected = 0;
    else state.palette.selected = clamp(state.palette.selected, 0, count - 1);

    const fragment = document.createDocumentFragment();
    visible.forEach((item, index) => {
      const button = el('button', 'palette-item');
      button.type = 'button';
      button.setAttribute('role', 'option');
      button.setAttribute('aria-selected', index === state.palette.selected ? 'true' : 'false');
      button.dataset.index = String(index);
      if (index === state.palette.selected) button.classList.add('selected');
      const armed = state.palette.armed === item.id;
      if (armed) button.classList.add('armed');
      button.appendChild(el('span', 'palette-cat', `[${item.category}]`));
      button.appendChild(el('span', 'palette-title', armed ? `confirm: ${item.title} — press Enter again` : item.title));
      button.appendChild(el('span', 'palette-key', item.shortcut || ''));
      fragment.appendChild(button);
    });
    if (count === 0) {
      const trimmed = query.trim();
      fragment.appendChild(el('div', 'empty', trimmed
        ? `no available command matches “${trimmed}”`
        : 'no commands are available right now'));
    }
    dom.paletteItems.replaceChildren(fragment);

    const enabledTotal = items.filter((item) => item.enabled).length;
    const noun = enabledTotal === 1 ? 'command' : 'commands';
    dom.paletteCount.textContent = query.trim()
      ? `${count} of ${enabledTotal} ${noun}`
      : `${enabledTotal} ${noun}`;

    const active = dom.paletteItems.querySelector('.palette-item.selected');
    if (active && typeof active.scrollIntoView === 'function') {
      active.scrollIntoView({ block: 'nearest' });
    }
  }

  function movePalette(delta) {
    const count = state.palette.visible.length;
    if (count === 0 || !state.snapshot) return;
    state.palette.selected = (state.palette.selected + delta + count) % count;
    state.palette.armed = null;
    renderPalette(state.snapshot);
  }

  // Commands that discard data need a second Enter on the same selection.
  const DESTRUCTIVE_PALETTE_IDS = ['history.clear', 'downloads.clear_finished', 'settings.reset', 'shortcuts.reset'];

  function runPaletteItem(index) {
    const item = state.palette.visible[index];
    if (!item) return;
    if (DESTRUCTIVE_PALETTE_IDS.includes(item.id) && state.palette.armed !== item.id) {
      state.palette.armed = item.id;
      if (state.snapshot) renderPalette(state.snapshot);
      return;
    }
    state.palette.armed = null;
    // Native closes the palette first, validates the id against its own
    // catalog and current state, then pushes the next snapshot.
    send({ cmd: 'palette_run', id: item.id });
  }

  dom.paletteInput.addEventListener('input', () => {
    state.palette.selected = 0;
    state.palette.armed = null;
    if (state.snapshot) renderPalette(state.snapshot);
  });

  dom.paletteInput.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        movePalette(1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        movePalette(-1);
        break;
      case 'PageDown':
        event.preventDefault();
        movePalette(8);
        break;
      case 'PageUp':
        event.preventDefault();
        movePalette(-8);
        break;
      case 'Home':
        if (state.palette.visible.length === 0) break;
        event.preventDefault();
        state.palette.selected = 0;
        renderPalette(state.snapshot);
        break;
      case 'End':
        if (state.palette.visible.length === 0) break;
        event.preventDefault();
        state.palette.selected = state.palette.visible.length - 1;
        renderPalette(state.snapshot);
        break;
      case 'Enter':
        event.preventDefault();
        event.stopPropagation();
        runPaletteItem(state.palette.selected);
        break;
      case 'Escape':
        event.preventDefault();
        event.stopPropagation();
        send({ cmd: 'overlay', kind: 'palette', open: false });
        break;
      default:
        break;
    }
  });

  dom.paletteItems.addEventListener('mousedown', (event) => {
    // Keep keyboard focus in the filter input while clicking a command.
    event.preventDefault();
  });

  dom.paletteItems.addEventListener('mousemove', (event) => {
    const node = event.target.closest('.palette-item');
    if (!node) return;
    const index = Number(node.dataset.index);
    if (Number.isInteger(index) && index !== state.palette.selected) {
      state.palette.selected = index;
      renderPalette(state.snapshot);
    }
  });

  dom.paletteItems.addEventListener('click', (event) => {
    const node = event.target.closest('.palette-item');
    if (!node) return;
    runPaletteItem(Number(node.dataset.index));
  });

  // --- Bookmark editor (Ctrl+D / Edit bookmark) -----------------------------

  function editorKey(editor) {
    const id = editor.id === null || editor.id === undefined ? 'new' : String(editor.id);
    return `${id}:${editor.existing ? 'existing' : 'new'}:${editor.url}`;
  }

  function renderBookmarkEditor(snap, opening) {
    const editor = snap.bookmarkEditor;
    if (!editor) return;
    const key = editorKey(editor);
    const changed = key !== state.bookmarkKey;
    if (changed) {
      // Only refill the fields for a new editing session so a rejected save
      // keeps the user's draft for correction.
      state.bookmarkKey = key;
      dom.bookmarkTitleInput.value = editor.title || '';
      dom.bookmarkUrlInput.value = editor.url || '';
      dom.bookmarkFolderInput.value = editor.folder || '';
      dom.bookmarkTagsInput.value = editor.tags || '';
    }
    dom.bookmarkTitle.textContent = editor.existing ? 'edit bookmark' : 'add bookmark';
    const keyLabel = shortcutFor(snap, 'bookmark_current');
    dom.bookmarkNote.textContent = editor.existing
      ? 'changes are saved locally'
      : (keyLabel ? `${keyLabel} · saved locally` : 'saved locally');
    dom.bookmarkState.textContent = editor.existing ? `#${editor.id}` : 'new';
    if (opening || changed) {
      dom.bookmarkTitleInput.focus();
      dom.bookmarkTitleInput.select();
    }
  }

  dom.bookmarkForm.addEventListener('submit', (event) => {
    event.preventDefault();
    const snap = state.snapshot;
    const editor = snap ? snap.bookmarkEditor : null;
    if (!editor) return;
    send({
      cmd: 'save_bookmark',
      id: editor.id === undefined ? null : editor.id,
      url: dom.bookmarkUrlInput.value,
      title: dom.bookmarkTitleInput.value,
      folder: dom.bookmarkFolderInput.value,
      tags: dom.bookmarkTagsInput.value,
    });
  });

  dom.bookmarkCancel.addEventListener('click', () => {
    send({ cmd: 'overlay', kind: 'bookmark', open: false });
  });

  // --- Website permission prompt --------------------------------------------

  function renderPermission(snap, opening) {
    const prompt = snap.permissionPrompt;
    if (!prompt) return;
    dom.permissionOrigin.textContent = prompt.origin;
    dom.permissionTab.textContent = prompt.tabTitle ? `tab: ${prompt.tabTitle}` : '';
    const labels = Array.isArray(prompt.labels) && prompt.labels.length ? prompt.labels : prompt.kinds;
    dom.permissionKinds.textContent = `wants to use: ${labels.join(', ')}`;
    dom.permissionHint.textContent = snap.private
      ? 'Private window: “always” choices are kept in memory for this window only and are forgotten when it closes.'
      : '“Always” choices are stored on this machine for this exact origin (scheme and port included) and can be revoked in settings. A page already using a permission keeps it until it reloads.';
    const actions = [
      ['[allow once]', 'allow_once', 'Allow this request once'],
      ['[always allow on this origin]', 'allow_always', `Always allow ${prompt.origin} for this kind of request`],
      ['[deny]', 'deny', 'Deny this request'],
      ['[always deny on this origin]', 'deny_always', `Always deny ${prompt.origin} for this kind of request`],
    ];
    const fragment = document.createDocumentFragment();
    for (const [label, decision, aria] of actions) {
      const button = el('button', 'ctl', label);
      button.type = 'button';
      button.dataset.permissionDecision = decision;
      button.setAttribute('aria-label', aria);
      fragment.appendChild(button);
    }
    dom.permissionActions.replaceChildren(fragment);
    if (opening) {
      const deny = dom.permissionActions.querySelector('[data-permission-decision="deny"]');
      if (deny) deny.focus();
    }
  }

  function sendPermissionDecision(button) {
    const snap = state.snapshot;
    if (!snap || !snap.permissionPrompt) return;
    send({
      cmd: 'permission_decision',
      id: snap.permissionPrompt.id,
      decision: button.dataset.permissionDecision,
    });
  }

  // Keyboard activation (Enter/Space) is answered once the key is released.
  // Resolving on keydown would close the overlay and hand the matching keyup
  // to the site view, where it could activate a focused page control again
  // (for example a full-page "allow notifications" button).
  let pendingPermissionRelease = null;

  function armPermissionDecision(button) {
    if (pendingPermissionRelease) return;
    const release = (event) => {
      if (event) {
        event.preventDefault();
        event.stopPropagation();
      }
      pendingPermissionRelease = null;
      window.removeEventListener('keyup', release, true);
      clearTimeout(timer);
      sendPermissionDecision(button);
    };
    pendingPermissionRelease = release;
    const timer = setTimeout(() => release(null), 250);
    window.addEventListener('keyup', release, true);
  }

  dom.permissionActions.addEventListener('click', (event) => {
    const button = event.target.closest('[data-permission-decision]');
    if (!button) return;
    if (event.detail === 0) {
      event.preventDefault();
      armPermissionDecision(button);
    } else {
      sendPermissionDecision(button);
    }
  });

  // --- Internal pages (history, bookmarks, downloads, settings, about) ------

  const INTERNAL_ROWS = 300;

  const INTERNAL_META = {
    history: {
      name: 'history',
      title: 'history',
      note: 'pages you have visited · stored only on this machine',
      placeholder: 'search history by title or address',
    },
    bookmarks: {
      name: 'bookmarks',
      title: 'bookmarks',
      note: 'saved pages · folders and tags · stored only on this machine',
      placeholder: 'search bookmarks by title, address, folder or tag',
    },
    downloads: {
      name: 'downloads',
      title: 'downloads',
      note: 'files you chose to save · never opened automatically',
    },
    settings: {
      name: 'settings',
      title: 'settings',
      note: 'saved to config.toml · validated before applying',
    },
    about: {
      name: 'about',
      title: 'about',
      note: 'local, keyboard-first browser',
    },
  };

  function storeReady(snap) {
    const status = snap && snap.storage ? snap.storage.status : '';
    return status !== 'incompatible' && status !== 'unavailable';
  }

  function actionButton(label, action, options = {}) {
    const confirmKey = options.confirmKey || '';
    const confirmLabel = options.confirmLabel || label;
    const armed = Boolean(confirmKey && state.confirm === confirmKey);
    const node = el('button', 'ctl irow-btn', armed ? confirmLabel : label);
    node.type = 'button';
    node.dataset.action = action;
    if (options.id !== undefined && options.id !== null) node.dataset.id = String(options.id);
    if (options.url !== undefined && options.url !== null) node.dataset.url = options.url;
    if (options.target !== undefined && options.target !== null) node.dataset.target = options.target;
    if (options.setting !== undefined && options.setting !== null) node.dataset.setting = options.setting;
    if (options.data && typeof options.data === 'object') {
      for (const [key, value] of Object.entries(options.data)) {
        if (value !== undefined && value !== null) node.dataset[key] = String(value);
      }
    }
    if (options.title) node.title = options.title;
    if (confirmKey) {
      node.dataset.confirmKey = confirmKey;
      node.dataset.label = label;
      node.dataset.confirmLabel = confirmLabel;
      node.dataset.baseAria = options.ariaLabel || label;
      node.classList.toggle('irow-confirm', armed);
    }
    node.setAttribute('aria-label', options.ariaLabel || label);
    if (armed) {
      node.setAttribute('aria-label', confirmLabel);
    }
    if (options.disabled) node.disabled = true;
    return node;
  }

  function renderStorageBanner(snap) {
    const storage = snap.storage || {};
    const status = storage.status || 'opened';
    const message = storage.message || '';
    const bad = status === 'recovered' || status === 'incompatible' || status === 'unavailable';
    if (!bad && !message) {
      dom.storageBanner.hidden = true;
      dom.storageBanner.replaceChildren();
      return;
    }
    let title = `storage ${status}`;
    if (status === 'incompatible') title = 'storage incompatible — existing data was left untouched';
    else if (status === 'unavailable') title = 'storage unavailable — the browser keeps working without saving';
    else if (status === 'recovered') title = 'storage recovered — a damaged database was set aside';
    const fragment = document.createDocumentFragment();
    fragment.appendChild(el('div', 'banner-title', title));
    if (message) fragment.appendChild(el('div', '', message));
    dom.storageBanner.hidden = false;
    dom.storageBanner.replaceChildren(fragment);
  }

  let internalPending = null;

  function cancelInternalSearch() {
    if (state.internalSearchTimer) {
      window.clearTimeout(state.internalSearchTimer);
      state.internalSearchTimer = 0;
    }
  }

  function sendInternalSearch() {
    state.internalSearchTimer = 0;
    const kind = state.internalKind;
    if (kind !== 'history' && kind !== 'bookmarks') return;
    const query = dom.internalSearch.value.slice(0, 512);
    internalPending = query;
    send({ cmd: 'internal_search', page: kind, query });
  }

  dom.internalSearch.addEventListener('input', () => {
    if (state.internalKind !== 'history' && state.internalKind !== 'bookmarks') return;
    cancelInternalSearch();
    state.internalSearchTimer = window.setTimeout(sendInternalSearch, 120);
  });

  dom.internalSearch.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    if (dom.internalSearch.value) {
      cancelInternalSearch();
      dom.internalSearch.value = '';
      sendInternalSearch();
    } else {
      dom.internalSearch.blur();
    }
  });

  function renderInternal(snap) {
    const tab = activeTab(snap);
    const show = Boolean(tab && tab.isInternal && !tab.isNewtab);
    dom.internal.hidden = !show;
    if (!show) {
      if (state.internalKind !== null) {
        state.internalKind = null;
        cancelInternalSearch();
        stopArtPreview();
        artPreview.canvas = null;
        internalPending = null;
        state.settingsBuilt = false;
        state.settingsControls = null;
        state.keymapKey = null;
        state.sectionKeys = {};
        dom.internalBody.replaceChildren();
        dom.internalFoot.replaceChildren();
        if (document.activeElement === dom.internalSearch) dom.internalSearch.blur();
      }
      return;
    }
    const kind = tab.internal || 'about';
    const meta = INTERNAL_META[kind] || INTERNAL_META.about;
    const changed = kind !== state.internalKind;
    if (changed) {
      state.internalKind = kind;
      cancelInternalSearch();
      stopArtPreview();
      artPreview.canvas = null;
      internalPending = null;
      state.settingsBuilt = false;
      state.settingsControls = null;
      state.keymapKey = null;
      state.sectionKeys = {};
      dom.internalBody.replaceChildren();
      dom.internalFoot.replaceChildren();
      dom.internalBody.scrollTop = 0;
    }

    // The search box draft is confirmed by the native snapshot answering it.
    if (internalPending !== null && (snap.internalQuery || '') === internalPending) {
      internalPending = null;
    }
    if (changed && document.activeElement === dom.internalSearch) {
      dom.internalSearch.blur();
    }

    dom.internalName.textContent = meta.name;
    dom.internalTitle.textContent = meta.title;
    dom.internalNote.textContent = meta.note;

    const searchable = Boolean(meta.placeholder);
    dom.internalSearchRow.hidden = !searchable;
    dom.internalCount.textContent = '';
    if (searchable) {
      dom.internalSearch.placeholder = meta.placeholder;
      dom.internalSearch.setAttribute('aria-label', meta.placeholder);
      if (changed && dom.internalSearch.value) dom.internalSearch.value = '';
      if (document.activeElement !== dom.internalSearch &&
          !state.internalSearchTimer && internalPending === null) {
        const query = snap.internalQuery || '';
        if (dom.internalSearch.value !== query) dom.internalSearch.value = query;
      }
    } else if (document.activeElement === dom.internalSearch) {
      dom.internalSearch.blur();
    }

    renderStorageBanner(snap);

    switch (kind) {
      case 'history':
        renderHistoryPage(snap);
        break;
      case 'bookmarks':
        renderBookmarksPage(snap);
        break;
      case 'downloads':
        renderDownloadsPage(snap);
        break;
      case 'settings':
        renderSettingsPage(snap);
        break;
      default:
        renderAboutPage(snap);
        break;
    }
  }

  function listCount(rows, singular, plural, query) {
    if (query) return rows.length === 1 ? '1 match' : `${rows.length} matches`;
    if (rows.length === 1) return `1 ${singular}`;
    return `${rows.length} ${plural}`;
  }

  function emptyState(container, text) {
    container.appendChild(el('div', 'empty', text));
  }

  // --- History page ---------------------------------------------------------

  function historyEmptyText(snap, query) {
    if (!storeReady(snap)) return 'history storage is unavailable — nothing can be recorded or listed right now';
    if (query) return `no history entries match “${query}”`;
    if (snap.config && snap.config.history && !snap.config.history.enabled) {
      return 'history recording is turned off in settings — no new pages are being recorded';
    }
    return 'no history yet — pages you visit will appear here';
  }

  function renderHistoryPage(snap) {
    const rows = Array.isArray(snap.history) ? snap.history : [];
    const query = (snap.internalQuery || '').trim();
    const fragment = document.createDocumentFragment();
    if (rows.length === 0) {
      emptyState(fragment, historyEmptyText(snap, query));
    } else {
      for (const entry of rows) {
        const title = (entry.title || '').trim() || entry.displayUrl || entry.url;
        const row = el('div', 'irow');
        const main = el('div', 'irow-main');
        const link = el('button', 'irow-link');
        link.type = 'button';
        link.dataset.action = 'open-url';
        link.dataset.url = entry.url;
        link.appendChild(el('span', 'irow-title', title));
        main.appendChild(link);
        main.appendChild(el('div', 'irow-sub', prettyUrl(entry.displayUrl || entry.url)));
        row.appendChild(main);

        const meta = el('div', 'irow-meta');
        meta.appendChild(el('span', 'irow-dim', fmtTime(entry.lastVisit)));
        meta.appendChild(el('span', 'irow-visits', entry.visitCount === 1 ? '1 visit' : `${entry.visitCount} visits`));
        row.appendChild(meta);

        const actions = el('div', 'irow-actions');
        actions.appendChild(actionButton('[delete]', 'delete-history', {
          id: entry.id,
          ariaLabel: `Delete history entry: ${title}`,
        }));
        row.appendChild(actions);
        fragment.appendChild(row);
      }
    }
    dom.internalBody.replaceChildren(fragment);
    dom.internalCount.textContent = rows.length ? listCount(rows, 'entry', 'entries', query) : '';

    const foot = document.createDocumentFragment();
    foot.appendChild(el('span', 'panel-note',
      rows.length >= INTERNAL_ROWS
        ? `showing the most recent ${INTERNAL_ROWS} — search to narrow the list`
        : 'deleting removes the entry from local history for good'));
    const actions = el('div', 'irow-actions');
    if (storeReady(snap)) {
      actions.appendChild(actionButton('[clear all]', 'clear-history', {
        confirmKey: 'clear-history',
        confirmLabel: '[confirm: clear all history]',
        ariaLabel: 'Clear all history',
        disabled: rows.length === 0 && !query,
      }));
    }
    foot.appendChild(actions);
    dom.internalFoot.replaceChildren(foot);
  }

  // --- Bookmarks page -------------------------------------------------------

  function renderBookmarksPage(snap) {
    const rows = Array.isArray(snap.bookmarks) ? snap.bookmarks : [];
    const query = (snap.internalQuery || '').trim();
    const fragment = document.createDocumentFragment();
    if (rows.length === 0) {
      let text;
      if (!storeReady(snap)) {
        text = 'bookmark storage is unavailable this session';
      } else if (query) {
        text = `no bookmarks match “${query}”`;
      } else {
        const key = shortcutFor(snap, 'bookmark_current');
        text = key
          ? `no bookmarks yet — press ${key} on any web page, or import an HTML bookmark file`
          : 'no bookmarks yet — use “bookmark this page” from the menu, or import an HTML bookmark file';
      }
      emptyState(fragment, text);
    } else {
      for (const bookmark of rows) {
        const title = (bookmark.title || '').trim() || bookmark.url;
        const row = el('div', 'irow');
        const main = el('div', 'irow-main');
        const link = el('button', 'irow-link');
        link.type = 'button';
        link.dataset.action = 'open-url';
        link.dataset.url = bookmark.url;
        link.appendChild(el('span', 'irow-title', title));
        main.appendChild(link);

        const sub = el('div', 'irow-sub');
        sub.appendChild(el('span', '', prettyUrl(bookmark.url)));
        if (bookmark.folder) {
          sub.appendChild(el('span', 'irow-folder', ` · folder: ${bookmark.folder}`));
        }
        for (const tag of Array.isArray(bookmark.tags) ? bookmark.tags : []) {
          sub.appendChild(el('span', 'irow-tag', ` #${tag}`));
        }
        main.appendChild(sub);
        row.appendChild(main);

        const meta = el('div', 'irow-meta');
        meta.appendChild(el('span', 'irow-dim', fmtTime(bookmark.updated || bookmark.created)));
        row.appendChild(meta);

        const actions = el('div', 'irow-actions');
        actions.appendChild(actionButton('[edit]', 'edit-bookmark', {
          id: bookmark.id,
          ariaLabel: `Edit bookmark: ${title}`,
        }));
        actions.appendChild(actionButton('[delete]', 'delete-bookmark', {
          id: bookmark.id,
          confirmKey: `delete-bookmark:${bookmark.id}`,
          confirmLabel: '[confirm delete]',
          ariaLabel: `Delete bookmark: ${title}`,
        }));
        row.appendChild(actions);
        fragment.appendChild(row);
      }
    }
    dom.internalBody.replaceChildren(fragment);
    dom.internalCount.textContent = rows.length ? listCount(rows, 'bookmark', 'bookmarks', query) : '';

    const foot = document.createDocumentFragment();
    const exportPath = snap.storage && snap.storage.exportPath ? snap.storage.exportPath : 'bookmarks.html';
    foot.appendChild(el('span', 'panel-note',
      rows.length >= INTERNAL_ROWS
        ? `showing the first ${INTERNAL_ROWS} — search to narrow the list`
        : `export writes Netscape bookmark HTML to ${exportPath}`));
    const actions = el('div', 'irow-actions');
    if (storeReady(snap)) {
      actions.appendChild(actionButton('[import html…]', 'import-bookmarks', {
        ariaLabel: 'Import bookmarks from an HTML file',
      }));
      actions.appendChild(actionButton('[export html]', 'export-bookmarks', {
        ariaLabel: 'Export bookmarks as HTML',
      }));
    }
    foot.appendChild(actions);
    dom.internalFoot.replaceChildren(foot);
  }

  // --- Downloads page -------------------------------------------------------

  function downloadMeta(download) {
    const stateName = String(download.state || 'unknown');
    return `[${stateName}]`;
  }

  function renderDownloadDetails(main, download) {
    const details = el('div', 'irow-details');
    if (download.active) {
      const progress = el('span', 'dl-progress');
      const bar = el('span', 'dl-bar');
      const fill = el('span', 'dl-fill');
      if (download.total > 0) {
        const pct = clamp((download.received / download.total) * 100, 0, 100);
        fill.style.width = `${pct.toFixed(1)}%`;
      } else {
        // Unknown total: no fill, the bar itself animates as indeterminate.
        bar.classList.add('dl-indeterminate');
        fill.style.width = '0%';
      }
      bar.appendChild(fill);
      progress.appendChild(bar);
      let size = `${formatBytes(download.received)}`;
      if (download.total > 0) size += ` / ${formatBytes(download.total)}`;
      else size += ' / unknown size';
      if (download.speedBps > 0) size += ` · ${formatBytes(download.speedBps)}/s`;
      progress.appendChild(el('span', 'dl-size', size));
      details.appendChild(progress);
    }
    if (download.path && download.state === 'completed') {
      details.appendChild(el('div', 'irow-path', `→ ${download.path}`));
    }
    if (download.reason && (download.state === 'failed' || download.state === 'cancelled' || download.state === 'interrupted')) {
      details.appendChild(el('div', 'irow-reason', download.reason));
    }
    if (details.childNodes.length > 0) main.appendChild(details);
  }

  function renderDownloadsPage(snap) {
    const rows = Array.isArray(snap.downloads) ? snap.downloads : [];
    const fragment = document.createDocumentFragment();
    if (rows.length === 0) {
      emptyState(fragment, storeReady(snap)
        ? (snap.private
          ? 'no downloads yet — private-window downloads appear here while the window is open and are never written to history'
          : 'no downloads yet — files you choose to save from a web page will appear here')
        : 'no downloads yet — download history is not saved this session; downloads still work in memory');
    } else {
      for (const download of rows) {
        const row = el('div', 'irow dl-row');
        const main = el('div', 'irow-main');
        const titleLine = el('div', 'irow-title');
        titleLine.appendChild(el('span', '', download.filename || 'unnamed download'));
        if (download.ephemeral) titleLine.appendChild(el('span', 'dl-ephemeral', ' · not saved to history'));
        main.appendChild(titleLine);
        const source = download.origin || 'unknown source';
        const sub = el('div', 'irow-sub');
        sub.appendChild(el('span', '', source));
        if (download.displayUrl || download.url) {
          sub.appendChild(el('span', 'irow-dim', ` · ${prettyUrl(download.displayUrl || download.url)}`));
        }
        main.appendChild(sub);
        renderDownloadDetails(main, download);
        row.appendChild(main);

        const meta = el('div', 'irow-meta');
        meta.appendChild(el('span', `irow-state state-${download.state}`, downloadMeta(download)));
        meta.appendChild(el('span', 'irow-dim', fmtTime(download.finishedAt || download.startedAt)));
        row.appendChild(meta);

        const actions = el('div', 'irow-actions');
        if (download.active) {
          actions.appendChild(actionButton('[cancel]', 'cancel-download', {
            id: download.id,
            ariaLabel: `Cancel download: ${download.filename}`,
          }));
        } else if (download.state === 'completed') {
          actions.appendChild(actionButton('[open]', 'open-download', {
            id: download.id,
            ariaLabel: `Open downloaded file: ${download.filename}`,
          }));
          actions.appendChild(actionButton('[folder]', 'reveal-download', {
            id: download.id,
            ariaLabel: `Show ${download.filename} in its folder`,
          }));
        }
        row.appendChild(actions);
        fragment.appendChild(row);
      }
    }
    dom.internalBody.replaceChildren(fragment);
    dom.internalCount.textContent = '';

    const foot = document.createDocumentFragment();
    const dir = snap.config && snap.config.downloads && String(snap.config.downloads.dir || '').trim();
    const ask = snap.config && snap.config.downloads ? Boolean(snap.config.downloads.ask) : true;
    const target = ask ? 'asking where to save each file' : `saving to ${dir || '~/Downloads (default)'}`;
    const ephemeralCount = rows.filter((entry) => entry.ephemeral).length;
    const note = `${rows.length === 1 ? '1 download' : `${rows.length} downloads`} · ${target} · pause/resume is not supported by WebKitGTK`;
    foot.appendChild(el('span', 'panel-note',
      ephemeralCount > 0
        ? `${note} · ${ephemeralCount} not saved to history (private window or no database); clearing history never deletes downloaded files`
        : note));
    const actions = el('div', 'irow-actions');
    if (storeReady(snap) || ephemeralCount > 0) {
      const finished = rows.filter((entry) => !entry.active).length;
      actions.appendChild(actionButton('[clear finished]', 'clear-finished', {
        confirmKey: 'clear-finished',
        confirmLabel: '[confirm: clear finished]',
        ariaLabel: 'Clear finished downloads from history (downloaded files are kept)',
        disabled: finished === 0,
      }));
    }
    foot.appendChild(actions);
    dom.internalFoot.replaceChildren(foot);
  }

  // --- Settings page --------------------------------------------------------

  const SETTINGS_GROUPS = [
    {
      title: 'appearance',
      note: 'built-in palettes; custom colours live in the [theme] table of config.toml. Changes apply immediately.',
      rows: [
        { id: 'theme', path: 'theme.name', kind: 'select', label: 'theme', optionsPath: 'themes' },
        { id: 'fontFamily', path: 'fontFamily', kind: 'text', label: 'font family (installed locally, 1–128 chars)', maxlength: 128, placeholder: 'DejaVu Sans Mono' },
        { id: 'fontSize', path: 'fontSize', kind: 'int', label: 'font size in px (10–22)', min: 10, max: 22, step: 1 },
        { id: 'density', path: 'density', kind: 'select', label: 'layout density', options: ['compact', 'comfortable', 'roomy'] },
      ],
    },
    {
      title: 'artwork and animations',
      note: 'local procedural artwork on the new-tab page; nothing is downloaded. Pick from the gallery below, search or filter it by category, and tune each mode. Every mode is generated in this window and honours the system reduced-motion preference.',
      rows: [
        { id: 'artwork.picker', kind: 'custom' },
        { id: 'artwork.enabled', path: 'artwork.enabled', kind: 'bool', label: 'show artwork on the new-tab page (turn off to disable artwork entirely)' },
        { id: 'artwork.speed', path: 'artwork.speed', kind: 'number', label: 'animation speed multiplier (0–4; 0 freezes)', min: 0, max: 4, step: 0.05 },
        { id: 'artwork.fps', path: 'artwork.fps', kind: 'int', label: 'frame rate limit in fps (1–30; 1 keeps a still frame; the performance preset can lower the ceiling)', min: 1, max: 30, step: 1 },
        { id: 'artwork.performance', path: 'artwork.performance', kind: 'select', label: 'performance preset', options: ['quality', 'balanced', 'low_power', 'custom'],
          optionLabels: { quality: 'Quality', balanced: 'Balanced', low_power: 'Low power', custom: 'Custom' },
          help: 'quality: full resolution and detail at your frame rate, no adaptive changes. balanced (default): the same resolution and look, lowering the frame rate in steps when frames run late. low power: at most 6 fps at half resolution, for laptops and remote sessions. custom: your frame rate and render resolution, never adjusted.' },
        { id: 'artwork.renderScale', path: 'artwork.renderScale', kind: 'number', label: 'render resolution as a fraction of device pixels (0.5–1.0; used only by the custom preset)', min: 0.5, max: 1, step: 0.05 },
        { id: 'artwork.density', path: 'artwork.density', kind: 'number', label: 'sampling density / coarseness (0.3–2.5)', min: 0.3, max: 2.5, step: 0.05 },
        { id: 'artwork.glyphs', path: 'artwork.glyphs', kind: 'text', label: 'glyph ramp, dark to bright (2–32 chars; leading spaces kept)', maxlength: 32, trim: false },
        { id: 'artwork.intensity', path: 'artwork.intensity', kind: 'number', label: 'glyph brightness / colour intensity (0.4–1.6)', min: 0.4, max: 1.6, step: 0.05 },
        { id: 'artwork.accent', path: 'artwork.accent', kind: 'bool', label: 'highlight the brightest cells with the accent colour' },
        { id: 'artwork.accentColor', path: 'artwork.accentColor', kind: 'text', label: 'accent colour override (#rrggbb; empty uses the theme accent)', maxlength: 7, trim: true },
        { id: 'artwork.reducedMotion', path: 'artwork.reducedMotion', kind: 'select', label: 'when the system asks for reduced motion', options: ['pause', 'slow', 'ignore'],
          optionLabels: { pause: 'Pause animation', slow: 'Slow down', ignore: 'Animate normally' } },
        { id: 'artwork.amplitudePct', path: 'artwork.amplitudePct', kind: 'int', label: 'mountain span, percent of stage (10–60; Horizon mode)', min: 10, max: 60, step: 1 },
        { id: 'artwork.horizonPct', path: 'artwork.horizonPct', kind: 'int', label: 'horizon position, percent from top (20–80; horizon)', min: 20, max: 80, step: 1 },
        { id: 'artwork.shuffleOnLaunch', path: 'artwork.shuffleOnLaunch', kind: 'bool', label: 'pick a random mode on every launch (Static is never chosen)' },
        { id: 'artwork.params', kind: 'custom' },
      ],
    },
    {
      title: 'search',
      note: 'suggestions are always generated locally; engine templates live in the [[search.engines]] tables of config.toml.',
      rows: [
        { id: 'defaultEngine', path: 'search.defaultEngine', kind: 'select', label: 'default search engine', optionsPath: 'searchEngines' },
      ],
    },
    {
      title: 'browsing behavior',
      rows: [
        { id: 'restoreSession', path: 'behavior.restoreSession', kind: 'bool', label: 'reopen the previous web pages on launch (private windows are never restored)' },
        { id: 'ctrlTabMru', path: 'behavior.ctrlTabMru', kind: 'bool', label: 'walk tabs in most-recently-used order (off: left to right)' },
        { id: 'newTabFocus', path: 'behavior.newTabFocus', kind: 'bool', label: 'move keyboard focus into the new-tab prompt' },
      ],
    },
    {
      title: 'privacy',
      note: 'new profiles start from the Standard preset: third-party cookies blocked, cross-site tracking data blocked, GPC on, HTTPS-first on, WebRTC on, DNT and clear-on-exit off. A preset covers only the switches in this section; it never changes tracking protection or website permissions. Every switch can be changed on its own and is stored in your config file; loading a config never rewrites it. A preset name is kept only while every one of its values still matches — a contradicting config is labelled custom and its values are left alone. Private windows keep history, cookies, cache and site storage out of persistent storage; they are not anonymity.',
      rows: [
        { id: 'historyEnabled', path: 'history.enabled', kind: 'bool', label: 'record pages you visit (off keeps existing entries; private windows never record)' },
        { id: 'historyRetentionDays', path: 'history.retentionDays', kind: 'int', label: 'keep visits for this many days (0 = forever, max 3650)', min: 0, max: 3650, step: 1 },
        { id: 'privacy.preset', path: 'privacy.preset', kind: 'select', label: 'privacy preset', options: ['standard', 'strict', 'maximum', 'custom'],
          optionLabels: { standard: 'Standard', strict: 'Strict', maximum: 'Maximum', custom: 'Custom (individual switches)' },
          help: 'presets change only the privacy switches in this section, never tracking protection or website permissions. standard: block third-party cookies, block cross-site tracking data, send GPC, try HTTPS first, WebRTC on, DNT and clear-on-exit off. strict: standard, plus DNT, clear-on-exit when the last normal window closes, and WebRTC off. maximum: strict, plus reject all website cookies. custom: keep the individual values exactly as they are. Choosing a preset writes every switch below it; changing any switch on its own makes the preset custom. A preset name is kept in your config file only while every one of its values still matches; otherwise the label becomes custom and no value is changed.' },
        { id: 'privacy.cookiePolicy', path: 'privacy.cookiePolicy', kind: 'select', label: 'cookies', options: ['allow', 'block_third_party', 'block_all'],
          optionLabels: { allow: 'Allow cookies', block_third_party: 'Block third-party cookies', block_all: 'Block all cookies' },
          help: 'Allow cookies: accept cookies from any site. Block third-party cookies (default): accept first-party cookies, refuse cookies set by a different site inside a page. Block all cookies: reject website cookies. Enforced by WebKitGTK for pages loaded after the change; session cookies already in memory can last until the window closes.' },
        { id: 'privacy.itp', path: 'privacy.itp', kind: 'bool', label: 'block cross-site tracking data (Intelligent Tracking Prevention)',
          help: 'WebKitGTK\'s Intelligent Tracking Prevention limits storage and cross-site access for trackers it observes. It is enforced by the engine, not by Bowser, and does not stop every tracker.' },
        { id: 'privacy.clearOnExit', path: 'privacy.clearOnExit', kind: 'bool', label: 'clear cookies, cache and website storage on exit (last normal window only)',
          help: 'clears only when the last normal window using this profile closes normally. If another normal Bowser window is still open, closing this one does not clear data that window is using: it leaves a pending request and the last window clears before it exits. If WebKitGTK reports a failed clear, the window stays open with a notice and the request is kept for the next close. Private windows never count and already keep nothing persistent. History, bookmarks, downloaded files and saved passwords are not touched; clear them from Data management. A crash or kill cannot run it.' },
        { id: 'privacy.gpc', path: 'privacy.gpc', kind: 'bool', label: 'send the Global Privacy Control (GPC) signal (on in every preset; a request sites may ignore)',
          help: 'GPC is exposed to page scripts as navigator.globalPrivacyControl. It blocks nothing by itself: a site that ignores it will keep tracking. It is a JavaScript-level signal only, because WebKitGTK does not let Bowser add a Sec-GPC HTTP header; servers that only read headers will not see it.' },
        { id: 'privacy.dnt', path: 'privacy.dnt', kind: 'bool', label: 'send the Do Not Track (DNT) signal (separate from GPC; a request sites may ignore)',
          help: 'independent of GPC: turning it on never turns GPC off, and the reverse. Some sites treat DNT as a fingerprinting signal, which is why it is not enabled by default.' },
        { id: 'privacy.httpsFirst', path: 'privacy.httpsFirst', kind: 'bool', label: 'HTTPS-first navigation',
          help: 'on in every preset. An http:// address you type or open is first tried with https://. If that fails to connect it falls back once to the http:// address; a certificate error is never bypassed. Loopback, private, link-local and single-label local hosts are not upgraded.' },
        { id: 'privacy.webrtc', path: 'privacy.webrtc', kind: 'bool', label: 'allow WebRTC (needed for video calls)',
          help: 'WebRTC lets sites you talk to learn network addresses and can keep connections open in the background. With it off, video-call sites will not work.' },
        { id: 'privacy.engineLimits', kind: 'custom' },
        { id: 'privacy.network', kind: 'custom' },
      ],
    },
    {
      title: 'data sharing and diagnostics',
      note: 'all optional data sharing is off by default and nothing is transmitted unless you turn a category on. History, searches, bookmarks, page content, forms, passwords, cookies or tokens, downloads, local files and private-window activity are never collected.',
      rows: [
        { id: 'consent.controls', kind: 'custom' },
        { id: 'diagnostics.reports', kind: 'custom' },
      ],
    },
    {
      title: 'website permissions',
      note: 'requests are denied unless you answer the prompt. Global blocks below deny a category outright before you are asked; per-site decisions are stored only when you choose “always” and can be revoked here. Private windows never store decisions.',
      rows: [
        { id: 'permissions.blockCamera', path: 'permissions.blockCamera', kind: 'bool', label: 'block camera requests for every site' },
        { id: 'permissions.blockMicrophone', path: 'permissions.blockMicrophone', kind: 'bool', label: 'block microphone requests for every site' },
        { id: 'permissions.blockGeolocation', path: 'permissions.blockGeolocation', kind: 'bool', label: 'block geolocation requests for every site' },
        { id: 'permissions.blockNotifications', path: 'permissions.blockNotifications', kind: 'bool', label: 'block notification requests for every site' },
        { id: 'permissions.blockPointerLock', path: 'permissions.blockPointerLock', kind: 'bool', label: 'block pointer-lock requests for every site' },
        { id: 'permissions.blockDeviceInfo', path: 'permissions.blockDeviceInfo', kind: 'bool', label: 'block device-info requests for every site' },
        { id: 'permissions.blockMediaKeys', path: 'permissions.blockMediaKeys', kind: 'bool', label: 'block media-key-system (DRM) requests for every site' },
        { id: 'permissions.blockOther', path: 'permissions.blockOther', kind: 'bool', label: 'block every other permission request for every site' },
        { id: 'permissions.stored', kind: 'custom' },
      ],
    },
    {
      title: 'cookies and storage',
      note: 'clearing never deletes downloaded files or bookmarks. Website data is managed by WebKitGTK; clearing wakes the engine only for the chosen categories.',
      rows: [
        { id: 'cookies.storage', kind: 'custom' },
      ],
    },
    {
      title: 'content blocking',
      note: 'optional tracker, ad, telemetry and social-widget blocking using the locally bundled rule list compiled by WebKitGTK. No filter list is downloaded. Presets: Standard blocks trackers, ads and telemetry; Strict blocks all four categories; Custom uses the switches below.',
      rows: [
        { id: 'blocking.enabled', path: 'blocking.enabled', kind: 'bool', label: 'enable content blocking' },
        { id: 'blocking.preset', path: 'blocking.preset', kind: 'select', label: 'blocking preset', options: ['standard', 'strict', 'custom'],
          optionLabels: { standard: 'Standard — trackers, ads and telemetry', strict: 'Strict — all four categories', custom: 'Custom — use the switches below' },
          help: 'a named blocking preset decides which categories are blocked; the switches below show what it does and changing one switches the preset to custom. Exceptions and the on/off switch never change the preset.' },
        { id: 'blocking.panel', kind: 'custom' },
      ],
    },
    {
      title: 'downloads',
      note: 'files are saved under sanitized, collision-free names and are never opened automatically.',
      rows: [
        { id: 'downloadsAsk', path: 'downloads.ask', kind: 'bool', label: 'ask where to save each download' },
        { id: 'downloadsDir', path: 'downloads.dir', kind: 'text', label: 'default directory when not asking (empty = ~/Downloads; absolute or ~/ path)', maxlength: 1024, placeholder: '~/Downloads' },
        { id: 'downloads.panel', kind: 'custom' },
      ],
    },
  ];

  function settingDescriptor(id) {
    for (const group of SETTINGS_GROUPS) {
      for (const row of group.rows) {
        if (row.id === id) return row;
      }
    }
    return null;
  }

  function configValue(obj, path) {
    let current = obj;
    for (const part of String(path).split('.')) {
      if (current === null || current === undefined || typeof current !== 'object') return undefined;
      current = current[part];
    }
    return current;
  }

  function patchForSetting(id, value) {
    for (const prefix of ['artwork', 'consent', 'privacy', 'permissions', 'blocking']) {
      const lead = prefix + '.';
      if (id.indexOf(lead) === 0) {
        return { [prefix]: { [id.slice(lead.length)]: value } };
      }
    }
    switch (id) {
      case 'theme': return { theme: value };
      case 'fontFamily': return { fontFamily: value };
      case 'fontSize': return { fontSize: value };
      case 'density': return { density: value };
      case 'defaultEngine': return { defaultEngine: value };
      case 'restoreSession': return { restoreSession: value };
      case 'ctrlTabMru': return { ctrlTabMru: value };
      case 'newTabFocus': return { newTabFocus: value };
      case 'historyEnabled': return { historyEnabled: value };
      case 'historyRetentionDays': return { historyRetentionDays: value };
      case 'downloadsAsk': return { downloadsAsk: value };
      case 'downloadsDir': return { downloadsDir: value };
      default: return null;
    }
  }

  function readControlValue(descriptor, input) {
    if (descriptor.kind === 'bool') return Boolean(input.checked);
    if (descriptor.kind === 'select') return String(input.value);
    if (descriptor.kind === 'text') {
      const raw = String(input.value);
      // The glyph ramp starts with a space, so it is never trimmed here.
      return descriptor.trim === false ? raw : raw.trim();
    }
    const raw = String(input.value).trim();
    if (!raw) return NaN;
    const num = Number(raw);
    if (!Number.isFinite(num)) return NaN;
    return descriptor.kind === 'int' ? Math.round(num) : num;
  }

  function selectOptions(snap, descriptor) {
    if (descriptor.optionsPath === 'themes') return Array.isArray(snap.themes) ? snap.themes : [];
    if (descriptor.optionsPath === 'searchEngines') return Array.isArray(snap.searchEngines) ? snap.searchEngines : [];
    return Array.isArray(descriptor.options) ? descriptor.options : [];
  }

  // Display text for a select option. Values stay exactly as stored in
  // config.toml; only the visible label is made readable ("block_third_party"
  // shows as "Block third-party cookies"), so the stable internal ids never
  // change.
  function selectOptionLabel(descriptor, value) {
    const labels = descriptor && descriptor.optionLabels;
    return labels && Object.prototype.hasOwnProperty.call(labels, value) ? labels[value] : value;
  }

  // Sidebar categories for the settings page. Each entry jumps to a group or
  // a single control; About opens the about page. The sidebar never hides a
  // category, so every control stays reachable by keyboard, search or scroll.
  const SETTINGS_CATEGORIES = [
    { id: 'general', label: 'General', target: 'set-group-search' },
    { id: 'appearance', label: 'Appearance', target: 'set-group-appearance' },
    { id: 'artwork', label: 'ASCII artwork', target: 'set-group-artwork-and-animations' },
    { id: 'performance', label: 'Performance', target: 'set-artwork.performance' },
    { id: 'privacy', label: 'Privacy', target: 'set-group-privacy' },
    { id: 'tracking', label: 'Tracking protection', target: 'set-group-content-blocking' },
    { id: 'permissions', label: 'Website permissions', target: 'set-group-website-permissions' },
    { id: 'data', label: 'Data management', target: 'dash-cookies.storage' },
    { id: 'downloads', label: 'Downloads', target: 'set-group-downloads' },
    { id: 'shortcuts', label: 'Keyboard shortcuts', target: 'set-group-keybindings' },
    { id: 'advanced', label: 'Advanced', target: 'set-group-advanced-settings' },
    { id: 'about', label: 'About', page: 'about' },
  ];

  function focusSettingsTarget(id) {
    const target = id ? document.getElementById(id) : null;
    if (!target) return;
    target.scrollIntoView({ block: 'start' });
    let focusable = null;
    if (target.matches('input, select, textarea, button, [tabindex]')) focusable = target;
    else focusable = target.querySelector('input:not([type="hidden"]), select, textarea, button, a[href], [tabindex]');
    if (!focusable) {
      if (!target.hasAttribute('tabindex')) target.setAttribute('tabindex', '-1');
      focusable = target;
    }
    focusable.focus({ preventScroll: true });
    // Keep the focused control comfortably inside the scrolling body.
    if (focusable.scrollIntoView) focusable.scrollIntoView({ block: 'center' });
  }

  function filterSettingsPage(raw) {
    const content = document.getElementById('set-content');
    if (!content) return;
    const query = String(raw || '').trim().toLowerCase();
    const count = document.getElementById('settings-search-count');
    let shown = 0;
    let total = 0;
    let extraShown = 0;
    let extraTotal = 0;
    for (const section of content.querySelectorAll('.set-group')) {
      let visible = false;
      let rows = 0;
      for (const child of section.children) {
        if (child.classList.contains('set-row')) {
          rows += 1;
          total += 1;
          const hit = !query || child.textContent.toLowerCase().includes(query);
          child.hidden = !hit;
          if (hit) { shown += 1; visible = true; }
        } else if (child.classList.contains('dash-section')) {
          extraTotal += 1;
          const hit = !query || child.textContent.toLowerCase().includes(query);
          child.hidden = !hit;
          if (hit) { visible = true; extraShown += 1; }
        }
      }
      if (rows === 0) {
        // Sections without plain rows (keybindings, advanced) match on their
        // own text.
        const hit = !query || section.textContent.toLowerCase().includes(query);
        section.hidden = !hit;
        if (hit) visible = true;
      } else {
        section.hidden = !visible;
      }
      // The warning banner stays visible whenever it has something to say.
      const banner = section.querySelector('.banner');
      if (banner) banner.hidden = banner.childElementCount === 0;
    }
    if (!count) return;
    if (!query) {
      count.textContent = '';
    } else if (shown === 0 && extraShown === 0) {
      count.textContent = 'no settings match “' + String(raw).trim().slice(0, 60) + '”';
    } else {
      const parts = [];
      if (shown > 0) parts.push(shown + ' of ' + total + ' settings');
      if (extraShown > 0) parts.push(extraShown + ' of ' + extraTotal + ' sections');
      count.textContent = parts.join(' · ');
    }
  }

  function buildSettingsPage(snap) {
    const controls = new Map();
    const fragment = document.createDocumentFragment();
    // Sidebar + content. The sidebar jumps to a category (it never hides
    // another category); the search box filters rows by their visible text.
    const layout = el('div', 'set-layout');
    const nav = el('nav', 'set-nav');
    nav.id = 'set-nav';
    nav.setAttribute('aria-label', 'Settings categories');
    for (const cat of SETTINGS_CATEGORIES) {
      const item = el('button', 'set-nav-item', cat.label);
      item.type = 'button';
      if (cat.page) item.dataset.setNavPage = cat.page;
      else item.dataset.setNav = cat.target;
      nav.appendChild(item);
    }
    nav.addEventListener('click', (event) => {
      const button = event.target.closest('.set-nav-item');
      if (!button) return;
      if (button.dataset.setNavPage) {
        send({ cmd: 'open_internal', page: button.dataset.setNavPage });
        return;
      }
      for (const other of nav.querySelectorAll('.set-nav-item')) other.removeAttribute('aria-current');
      button.setAttribute('aria-current', 'true');
      focusSettingsTarget(button.dataset.setNav);
    });
    layout.appendChild(nav);
    const content = el('div', 'set-content');
    content.id = 'set-content';
    layout.appendChild(content);
    fragment.appendChild(layout);

    const searchRow = el('div', 'set-search');
    const searchLabel = el('label', 'set-search-label', 'search settings');
    searchLabel.setAttribute('for', 'settings-search');
    const searchInput = el('input', 'set-input set-search-input');
    searchInput.type = 'search';
    searchInput.id = 'settings-search';
    searchInput.placeholder = 'search settings (for example: cookies, https, artwork)';
    searchInput.spellcheck = false;
    searchInput.autocomplete = 'off';
    const searchCount = el('span', 'set-search-count', '');
    searchCount.id = 'settings-search-count';
    searchCount.setAttribute('role', 'status');
    searchRow.appendChild(searchLabel);
    searchRow.appendChild(searchInput);
    searchRow.appendChild(searchCount);
    content.appendChild(searchRow);
    searchInput.addEventListener('input', () => filterSettingsPage(searchInput.value));
    searchInput.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && searchInput.value) {
        event.preventDefault();
        searchInput.value = '';
        filterSettingsPage('');
      }
    });

    for (const group of SETTINGS_GROUPS) {
      const section = el('section', 'set-group');
      section.id = 'set-group-' + group.title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
      content.appendChild(section);
      section.appendChild(el('div', 'set-group-title', group.title));
      if (group.note) section.appendChild(el('div', 'set-group-note', group.note));
      for (const row of group.rows) {
        if (row.kind === 'custom') {
          const holder = el('div', 'dash-section');
          holder.id = `dash-${row.id}`;
          section.appendChild(holder);
          continue;
        }
        const rowNode = el('div', 'set-row');
        const label = el('label', 'set-label', row.label);
        label.setAttribute('for', `set-${row.id}`);
        rowNode.appendChild(label);

        let input;
        if (row.kind === 'select') {
          input = el('select', 'set-input set-select');
          for (const option of selectOptions(snap, row)) {
            const node = el('option', '', selectOptionLabel(row, option));
            node.value = option;
            input.appendChild(node);
          }
        } else if (row.kind === 'bool') {
          input = el('input', 'set-check');
          input.type = 'checkbox';
        } else {
          input = el('input', 'set-input');
          input.type = row.kind === 'text' ? 'text' : 'number';
          if (row.kind !== 'text') {
            input.min = String(row.min);
            input.max = String(row.max);
            input.step = String(row.step);
            input.inputMode = 'decimal';
          }
          if (row.maxlength) input.maxLength = row.maxlength;
          if (row.placeholder) input.placeholder = row.placeholder;
          input.spellcheck = false;
          input.autocomplete = 'off';
        }
        input.id = `set-${row.id}`;
        input.dataset.setting = row.id;
        if (row.kind === 'select') {
          // WebKitGTK paints a native (light) select unless appearance is
          // turned off; a wrapper supplies the small caret in the theme colour.
          const wrap = el('span', 'set-select-wrap');
          wrap.appendChild(input);
          rowNode.appendChild(wrap);
        } else {
          rowNode.appendChild(input);
        }

        const reset = actionButton('[reset]', 'reset-setting', {
          setting: row.id,
          title: `restore the default for ${row.label}`,
          ariaLabel: `Reset ${row.label} to its default`,
        });
        reset.classList.add('set-reset');
        rowNode.appendChild(reset);
        if (row.help) {
          // Collapsed by default so labels stay short; native <details> is
          // keyboard- and screen-reader-accessible without extra script.
          const help = el('details', 'set-help');
          const summary = el('summary', 'set-help-summary', 'what does this change?');
          help.appendChild(summary);
          help.appendChild(el('div', 'set-help-text', row.help));
          rowNode.appendChild(help);
        }
        section.appendChild(rowNode);
        controls.set(row.id, input);
      }
    }

    const warnings = el('div', 'banner warn');
    warnings.id = 'settings-warnings';
    warnings.hidden = true;
    content.appendChild(warnings);

    const keys = el('section', 'set-group');
    keys.id = 'set-group-keybindings';
    content.appendChild(keys);
    keys.appendChild(el('div', 'set-group-title', 'keybindings'));
    keys.appendChild(el('div', 'set-group-note',
      'Type one or more chords separated by commas (for example: Ctrl+Shift+K, F2), then press Enter or [set]. ' +
      'Clear the field and press [set] to disable an action. A chord needs Ctrl or Alt unless it is an F-key. ' +
      'Conflicts and unknown keys are rejected and nothing changes; text-editing keys inside fields always keep working.'));
    const keyList = el('div', 'keybind-list');
    keyList.id = 'keybind-list';
    keys.appendChild(keyList);
    keys.appendChild(el('div', 'set-group-note',
      'Bindings marked “web pages only” act on the active site view (and also work from the chrome while viewing one); ' +
      'the rest work whenever the browser chrome has focus. Menus, the status hints, help and the command palette all read this same table.'));
    const keyActions = el('div', 'set-actions');
    keyActions.appendChild(actionButton('[restore all keybindings]', 'keybindings-reset', {
      confirmKey: 'keybindings-reset',
      confirmLabel: '[confirm: restore all keybindings]',
      ariaLabel: 'Restore all keybindings to defaults',
    }));
    keys.appendChild(keyActions);

    const advancedSection = el('section', 'set-group');
    advancedSection.id = 'set-group-advanced-settings';
    content.appendChild(advancedSection);
    advancedSection.appendChild(el('div', 'set-group-title', 'advanced settings'));
    advancedSection.appendChild(el('div', 'set-group-note',
      'Export your local data in readable formats, clear individual data categories, inspect where files live, or restore every setting to its built-in default. Restoring settings returns every value above to its built-in default and keeps your keybindings; exported files and downloaded files are never deleted here.'));
    const advanced = el('div', 'dash-section');
    advanced.id = 'dash-advanced';
    advancedSection.appendChild(advanced);

    dom.internalBody.replaceChildren(fragment);
    state.settingsControls = controls;
    state.settingsBuilt = true;
    state.keymapKey = null;
    state.sectionKeys = {};
  }

  function renderSettingsWarnings(snap) {
    const box = dom.internalBody.querySelector('#settings-warnings');
    if (!box) return;
    const warnings = Array.isArray(snap.configWarnings) ? snap.configWarnings : [];
    box.hidden = warnings.length === 0;
    if (warnings.length === 0) {
      box.replaceChildren();
      return;
    }
    const fragment = document.createDocumentFragment();
    fragment.appendChild(el('div', 'banner-title', `config warnings (${warnings.length}) — defaults are used for these values`));
    for (const warning of warnings) fragment.appendChild(el('div', '', `· ${warning}`));
    box.replaceChildren(fragment);
  }

  function syncSettings(snap, force) {
    const controls = state.settingsControls;
    if (!controls) return;
    for (const [id, input] of controls) {
      const descriptor = settingDescriptor(id);
      if (!descriptor) continue;
      const value = configValue(snap.config, descriptor.path);
      if (descriptor.kind === 'bool') {
        // Checkboxes and selects always reflect what native accepted.
        input.checked = Boolean(value);
      } else if (descriptor.kind === 'select') {
        const options = selectOptions(snap, descriptor);
        const current = Array.from(input.options).map((option) => option.value);
        if (options.length !== current.length || options.some((name, i) => current[i] !== name)) {
          const fragment = document.createDocumentFragment();
          for (const option of options) {
            const node = el('option', '', selectOptionLabel(descriptor, option));
            node.value = option;
            fragment.appendChild(node);
          }
          input.replaceChildren(fragment);
        }
        const text = value === undefined || value === null ? '' : String(value);
        if (input.value !== text) input.value = text;
      } else if (force || document.activeElement !== input) {
        const text = value === undefined || value === null ? '' : String(value);
        if (input.value !== text) input.value = text;
      }
    }
    renderSettingsWarnings(snap);
  }

  function syncKeybindings(snap) {
    const list = dom.internalBody.querySelector('#keybind-list');
    if (!list) return;
    const keymap = Array.isArray(snap.keymap) ? snap.keymap : [];
    const serialized = JSON.stringify(keymap);
    if (serialized === state.keymapKey) return;

    // Keep the caret and draft of the field being edited across rebuilds.
    let focusedAction = null;
    let draft = null;
    let selection = null;
    const active = document.activeElement;
    if (active && active.dataset && active.dataset.keybindInput && list.contains(active)) {
      focusedAction = active.dataset.keybindInput;
      draft = active.value;
      try { selection = [active.selectionStart, active.selectionEnd]; } catch (_) { selection = null; }
    }
    state.keymapKey = serialized;

    const fragment = document.createDocumentFragment();
    let currentCategory = null;
    for (const entry of keymap) {
      if (entry.category !== currentCategory) {
        currentCategory = entry.category;
        fragment.appendChild(el('div', 'keybind-cat', entry.category));
      }
      const row = el('div', 'keybind-row');
      const labelWrap = el('div', 'keybind-label');
      labelWrap.appendChild(el('span', 'keybind-name', entry.siteOnly ? `${entry.label} (web pages only)` : entry.label));
      const defaults = Array.isArray(entry.defaults) ? entry.defaults : [];
      labelWrap.appendChild(el('span', 'keybind-default', `default: ${defaults.length ? defaults.join(', ') : 'unbound'}`));
      row.appendChild(labelWrap);

      const input = el('input', 'set-input keybind-input');
      input.type = 'text';
      input.spellcheck = false;
      input.autocomplete = 'off';
      input.dataset.keybindInput = entry.action;
      input.value = Array.isArray(entry.keys) ? entry.keys.join(', ') : '';
      input.placeholder = 'unbound';
      input.setAttribute('aria-label', `Shortcuts for ${entry.label}`);
      row.appendChild(input);

      const buttons = el('div', 'keybind-buttons');
      buttons.appendChild(actionButton('[set]', 'set-shortcut', {
        target: entry.action,
        title: `apply the shortcuts typed for ${entry.label}`,
        ariaLabel: `Set shortcuts for ${entry.label}`,
      }));
      buttons.appendChild(actionButton('[reset]', 'reset-shortcut', {
        target: entry.action,
        title: `restore the default shortcut for ${entry.label}`,
        ariaLabel: `Reset shortcut for ${entry.label}`,
      }));
      row.appendChild(buttons);
      fragment.appendChild(row);
    }
    list.replaceChildren(fragment);

    if (focusedAction) {
      const restored = list.querySelector(`[data-keybind-input="${focusedAction}"]`);
      if (restored) {
        restored.focus();
        if (draft !== null) restored.value = draft;
        if (selection) {
          try { restored.setSelectionRange(selection[0], selection[1]); } catch (_) { /* type=text only */ }
        }
      }
    }
  }

  function submitShortcut(actionId) {
    const list = dom.internalBody.querySelector('#keybind-list');
    const input = list ? list.querySelector(`[data-keybind-input="${actionId}"]`) : null;
    const raw = input ? input.value : '';
    const bindings = String(raw)
      .split(',')
      .map((part) => part.trim())
      .filter((part) => part.length > 0);
    // Empty list = disable the action; native validates every chord and
    // checks conflicts before anything is saved.
    send({ cmd: 'set_shortcut', action: actionId, bindings });
  }

  // --- Privacy dashboard: custom settings sections ---------------------------

  function buildCustomSection(id, snap) {
    const fragment = document.createDocumentFragment();
    switch (id) {
      case 'artwork.picker': buildArtPicker(fragment, snap); break;
      case 'artwork.params': buildArtParams(fragment, snap); break;
      case 'privacy.engineLimits': buildEngineLimits(fragment); break;
      case 'privacy.network': buildNetworkLog(fragment, snap); break;
      case 'consent.controls': buildConsentSection(fragment, snap); break;
      case 'diagnostics.reports': buildDiagnosticsSection(fragment, snap); break;
      case 'permissions.stored': buildPermissionsSection(fragment, snap); break;
      case 'cookies.storage': buildStorageSection(fragment, snap); break;
      case 'blocking.panel': buildBlockingSection(fragment, snap); break;
      case 'downloads.panel': buildDownloadsSection(fragment, snap); break;
      case 'advanced.export': buildAdvancedSection(fragment, snap); break;
      default: break;
    }
    return fragment;
  }

  function buildEngineLimits(fragment) {
    fragment.appendChild(el('div', 'dash-title', 'limits of this WebKitGTK build'));
    fragment.appendChild(el('div', 'dash-note',
      'These network features are controlled by the browser engine and cannot be turned off by Bowser with the installed WebKitGTK (checked against 2.54.5). There are deliberately no switches for them here, because a switch the engine ignores would be misleading.'));
    const list = el('div', 'dash-list');
    for (const [name, text] of [
      ['hyperlink auditing (“ping” requests)', 'WebKitGTK 2.50 and newer always enables hyperlink auditing: clicking a link with a ping attribute sends the report even though the old enable-hyperlink-auditing setting still exists. That setting is deprecated and does nothing. Bowser cannot disable this from the engine, and does not inject script to fake a block because page script cannot be enforced reliably.'],
      ['DNS prefetching', 'WebKitGTK 2.48 and newer deprecates the DNS prefetching setting; the setter does nothing and the getter always reports false. Bowser has no working control over it and makes no claim about what the engine, a page or the system resolver looks up before you click.'],
    ]) {
      const row = el('div', 'dash-row');
      const main = el('div', 'dash-main');
      main.appendChild(el('div', 'dash-name', name));
      main.appendChild(el('div', 'dash-sub', text));
      row.appendChild(main);
      list.appendChild(row);
    }
    fragment.appendChild(list);
    fragment.appendChild(el('div', 'dash-meta',
      'No other privacy switch relies on a deprecated or no-op WebKitGTK setting; the remaining switches are applied through WebKit APIs that are still supported. Old config files containing dns_prefetch or hyperlink_auditing still load: those keys are ignored, and saving from this page stops writing them.'));
  }

  function buildNetworkLog(fragment, snap) {
    fragment.appendChild(el('div', 'dash-title', 'outbound network transparency'));
    fragment.appendChild(el('div', 'dash-note',
      'Requests Bowser itself makes, recorded in memory for this session newest first. Page-initiated requests are made by WebKitGTK; websites can contact any host they choose and those requests are not all visible here. The log records origins, never full paths or search queries.'));
    const notes = Array.isArray(snap.networkNotes) ? snap.networkNotes : [];
    for (const note of notes) fragment.appendChild(el('div', 'dash-note', `· ${note}`));
    const entries = Array.isArray(snap.networkLog) ? snap.networkLog : [];
    const actions = el('div', 'dash-actions');
    actions.appendChild(actionButton('[clear log]', 'clear-network-log', {
      ariaLabel: 'Clear the in-memory outbound request log',
      disabled: entries.length === 0,
    }));
    actions.appendChild(el('span', 'dash-meta', `${entries.length} recorded ${entries.length === 1 ? 'entry' : 'entries'} · kept in memory only`));
    fragment.appendChild(actions);
    const list = el('div', 'dash-list');
    if (entries.length === 0) {
      list.appendChild(el('div', 'dash-empty', 'no recorded requests yet this session'));
    } else {
      for (const entry of entries) {
        const row = el('div', 'dash-row');
        const main = el('div', 'dash-main');
        main.appendChild(el('div', 'dash-name', `${entry.initiator} → ${entry.destination}`));
        main.appendChild(el('div', 'dash-sub', entry.purpose));
        main.appendChild(el('div', 'dash-meta', `${fmtTime(entry.at)} · context: ${entry.context} · ${entry.outcome}`));
        if (entry.data) main.appendChild(el('div', 'dash-meta', `data category: ${entry.data}`));
        row.appendChild(main);
        list.appendChild(row);
      }
    }
    fragment.appendChild(list);
  }

  function buildConsentSection(fragment, snap) {
    const cats = Array.isArray(snap.consent) ? snap.consent : [];
    const anyEnabled = cats.some((entry) => entry.enabled);
    fragment.appendChild(el('div', 'dash-title', 'optional data sharing'));
    fragment.appendChild(el('div', 'dash-note',
      'Each category is independent and off until you turn it on. Turning one off stops any transmission for that category immediately. There is currently no receiving endpoint, so an enabled category reports “transmission unavailable” and nothing leaves this machine.'));
    const actions = el('div', 'dash-actions');
    actions.appendChild(actionButton('[disable all optional data sharing]', 'disable-all-consent', {
      ariaLabel: 'Turn off every optional data sharing category',
      disabled: !anyEnabled,
    }));
    actions.appendChild(el('span', 'dash-meta', anyEnabled ? 'some categories are on' : 'all optional sharing is off'));
    fragment.appendChild(actions);
    const list = el('div', 'dash-list');
    for (const entry of cats) {
      const row = el('div', 'dash-row');
      const main = el('div', 'dash-main');
      const head = el('label', 'consent-head');
      const check = el('input', 'set-check');
      check.type = 'checkbox';
      check.checked = Boolean(entry.enabled);
      check.dataset.consent = entry.id;
      check.setAttribute('aria-label', `Share ${entry.label}`);
      head.appendChild(check);
      head.appendChild(el('span', 'dash-name', entry.label));
      const stateClass = !entry.enabled ? 'consent-state is-off' : (entry.allowed ? 'consent-state' : 'consent-state is-unavailable');
      head.appendChild(el('span', stateClass, `[${entry.state}]`));
      main.appendChild(head);
      if (entry.description) main.appendChild(el('div', 'dash-sub', entry.description));
      main.appendChild(el('div', 'dash-meta', `who would receive it: ${entry.recipient} · retention: ${entry.retention}`));
      let local;
      if (!entry.enabled) local = 'stored locally: no · nothing is collected or transmitted';
      else if (entry.allowed) local = 'stored locally: yes (you enabled it) · transmission allowed';
      else local = 'stored locally: yes (you enabled it) · transmission unavailable: no endpoint exists';
      main.appendChild(el('div', 'dash-meta', local));
      row.appendChild(main);
      list.appendChild(row);
    }
    fragment.appendChild(list);
  }

  function buildDiagnosticsSection(fragment, snap) {
    fragment.appendChild(el('div', 'dash-title', 'local diagnostic reports'));
    fragment.appendChild(el('div', 'dash-note',
      `Reports are generated locally, scrubbed of URLs, queries, titles, paths and identifiers, and saved under ${snap.diagnosticsDir || '(unknown)'}. They are never transmitted automatically and no endpoint exists; you can inspect, export or delete them yourself.`));
    const reports = Array.isArray(snap.diagnostics) ? snap.diagnostics : [];
    const actions = el('div', 'dash-actions');
    actions.appendChild(actionButton('[generate local report]', 'generate-diagnostic', { ariaLabel: 'Generate a local diagnostic report' }));
    actions.appendChild(actionButton('[export reports]', 'export-data', {
      data: { exportKind: 'diagnostics' },
      ariaLabel: 'Export local diagnostic reports to a readable JSON file',
    }));
    actions.appendChild(actionButton('[delete all reports]', 'clear-data', {
      data: { category: 'diagnostics' },
      confirmKey: 'clear-diagnostics',
      confirmLabel: '[confirm: delete all reports]',
      ariaLabel: 'Delete all locally stored diagnostic reports',
      disabled: reports.length === 0,
    }));
    fragment.appendChild(actions);
    const list = el('div', 'dash-list');
    if (reports.length === 0) {
      list.appendChild(el('div', 'dash-empty', 'no local diagnostic reports stored'));
    } else {
      for (const report of reports) {
        const row = el('div', 'dash-row');
        const main = el('div', 'dash-main');
        main.appendChild(el('div', 'dash-name', report.name));
        main.appendChild(el('div', 'dash-meta', `${formatBytes(report.size)} · ${fmtTime(report.modifiedAt)} · stored locally only`));
        if (report.readable && report.summary) {
          main.appendChild(el('pre', 'dash-report', report.summary));
        } else {
          main.appendChild(el('div', 'dash-meta', '(report contents could not be read)'));
        }
        row.appendChild(main);
        const rowActions = el('div', 'dash-actions');
        rowActions.appendChild(actionButton('[delete]', 'delete-diagnostic', {
          data: { name: report.name },
          confirmKey: `delete-diagnostic:${report.name}`,
          confirmLabel: '[confirm: delete]',
          ariaLabel: `Delete local diagnostic report ${report.name}`,
        }));
        row.appendChild(rowActions);
        list.appendChild(row);
      }
    }
    fragment.appendChild(list);
  }

  function buildPermissionsSection(fragment, snap) {
    fragment.appendChild(el('div', 'dash-title', 'stored permission decisions'));
    fragment.appendChild(el('div', 'dash-note',
      'Only “always allow” and “always deny” choices are listed. Revoking a decision affects future requests; a page that is already using a permission keeps it until it reloads. Prompts you have not answered are denied when the tab or window closes.'));
    const rows = Array.isArray(snap.permissions) ? snap.permissions : [];
    const actions = el('div', 'dash-actions');
    actions.appendChild(actionButton('[clear all permission decisions]', 'clear-permissions', {
      confirmKey: 'clear-permissions',
      confirmLabel: '[confirm: clear all decisions]',
      ariaLabel: 'Clear every stored permission decision',
      disabled: rows.length === 0,
    }));
    fragment.appendChild(actions);
    const list = el('div', 'dash-list');
    if (rows.length === 0) {
      list.appendChild(el('div', 'dash-empty', 'no stored permission decisions — every request asks first and is denied by default'));
    } else {
      for (const row of rows) {
        const node = el('div', 'dash-row');
        const main = el('div', 'dash-main');
        main.appendChild(el('div', 'dash-name', `${row.label} · ${row.origin}`));
        main.appendChild(el('div', 'dash-sub', row.decision === 'allow' ? '[always allow]' : '[always deny]'));
        main.appendChild(el('div', 'dash-meta', `updated ${fmtTime(row.updatedAt)}`));
        node.appendChild(main);
        const rowActions = el('div', 'dash-actions');
        rowActions.appendChild(actionButton('[revoke]', 'revoke-permission', {
          data: { origin: row.origin, kind: row.kind },
          ariaLabel: `Revoke ${row.label} decision for ${row.origin}`,
        }));
        node.appendChild(rowActions);
        list.appendChild(node);
      }
    }
    fragment.appendChild(list);
  }

  function buildStorageSection(fragment, snap) {
    const privacy = snap.config.privacy || {};
    fragment.appendChild(el('div', 'dash-title', 'cookies and site data'));
    fragment.appendChild(el('div', 'dash-note',
      `Cookies: ${({ allow: 'allow cookies', block_third_party: 'block third-party cookies', block_all: 'block all cookies' })[privacy.cookiePolicy] || 'allow cookies'} · tracking protection (ITP): ${privacy.itp ? 'on' : 'off'} · clear on exit: ${privacy.clearOnExit ? 'on' : 'off'} (last normal window only). Clearing cookies, cache or website storage signs you out of sites and removes their local data; bookmarks and downloaded files are kept.`));
    const clearActions = el('div', 'dash-actions');
    clearActions.appendChild(actionButton('[clear cookies]', 'clear-data', {
      data: { category: 'cookies' },
      confirmKey: 'clear-cookies',
      confirmLabel: '[confirm: clear cookies]',
      ariaLabel: 'Delete all cookies',
    }));
    clearActions.appendChild(actionButton('[clear cache]', 'clear-data', {
      data: { category: 'cache' },
      ariaLabel: 'Clear the web cache',
    }));
    clearActions.appendChild(actionButton('[clear website storage]', 'clear-data', {
      data: { category: 'website_storage' },
      confirmKey: 'clear-website-storage',
      confirmLabel: '[confirm: clear storage]',
      ariaLabel: 'Delete local storage, session storage, IndexedDB and service workers',
    }));
    clearActions.appendChild(actionButton('[refresh site list]', 'refresh-site-data', {
      ariaLabel: 'Refresh the list of sites with stored data',
    }));
    fragment.appendChild(clearActions);

    const sites = Array.isArray(snap.websiteData) ? snap.websiteData : [];
    const list = el('div', 'dash-list');
    if (snap.websiteDataPending) {
      list.appendChild(el('div', 'dash-empty', 'reading stored website data from WebKitGTK…'));
    } else if (sites.length === 0) {
      list.appendChild(el('div', 'dash-empty', 'no stored website data is listed for this profile'));
    } else {
      for (const site of sites) {
        const row = el('div', 'dash-row');
        const main = el('div', 'dash-main');
        main.appendChild(el('div', 'dash-name', site.name));
        const kinds = Array.isArray(site.kinds) && site.kinds.length ? ` · ${site.kinds.join(', ')}` : '';
        main.appendChild(el('div', 'dash-meta', `${formatBytes(site.size)}${kinds}`));
        row.appendChild(main);
        const rowActions = el('div', 'dash-actions');
        rowActions.appendChild(actionButton('[delete]', 'delete-site-data', {
          data: { site: site.name },
          confirmKey: `delete-site:${site.name}`,
          confirmLabel: '[confirm: delete]',
          ariaLabel: `Delete stored data for ${site.name}`,
        }));
        row.appendChild(rowActions);
        list.appendChild(row);
      }
    }
    list.appendChild(el('div', 'dash-meta',
      'Download history is separate from downloaded files: clearing history never deletes files from disk.'));
    fragment.appendChild(list);
  }

  function buildBlockingSection(fragment, snap) {
    const blocking = snap.blocking || {};
    const cats = Array.isArray(blocking.categories) ? blocking.categories : [];
    fragment.appendChild(el('div', 'dash-title', 'blocking status'));
    let state = 'off — no filter is applied';
    if (blocking.enabled) {
      state = blocking.active
        ? `active · ${blocking.ruleCount} local ${blocking.ruleCount === 1 ? 'rule' : 'rules'} compiled`
        : 'selected but not compiled — no rules are being applied';
    }
    fragment.appendChild(el('div', 'dash-sub', `status: ${state} · preset: ${blocking.preset || 'standard'}`));
    if (blocking.note) fragment.appendChild(el('div', 'dash-note', blocking.note));
    fragment.appendChild(el('div', 'dash-meta',
      'Curated local host lists ship with Bowser: they name well-known analytics, ad, telemetry and social-widget hosts, are not a comprehensive filter list, and are never downloaded or updated from the network. WebKitGTK does not expose per-site blocked counts, so none are shown.'));
    const list = el('div', 'dash-list');
    for (const cat of cats) {
      const row = el('div', 'dash-row');
      const main = el('div', 'dash-main');
      const head = el('label', 'consent-head');
      const check = el('input', 'set-check');
      check.type = 'checkbox';
      check.checked = Boolean(cat.enabled);
      check.dataset.blocking = cat.id;
      check.setAttribute('aria-label', `Block ${cat.label}`);
      head.appendChild(check);
      head.appendChild(el('span', 'dash-name', cat.label));
      head.appendChild(el('span', cat.active ? 'consent-state' : 'consent-state is-off', cat.active ? '[blocked]' : '[not active]'));
      main.appendChild(head);
      if (cat.description) main.appendChild(el('div', 'dash-sub', cat.description));
      main.appendChild(el('div', 'dash-meta', `${cat.rules} local ${cat.rules === 1 ? 'rule' : 'rules'} · ${blocking.preset === 'custom' ? 'controlled by this switch' : `preset “${blocking.preset}” decides this category; changing a switch switches the preset to custom`}`));
      row.appendChild(main);
      list.appendChild(row);
    }
    fragment.appendChild(list);

    fragment.appendChild(el('div', 'dash-title', 'per-site exceptions'));
    fragment.appendChild(el('div', 'dash-note',
      'Pages on these hosts are exempt from content blocking. Enter a host name or an http(s) address.'));
    const inline = el('div', 'dash-inline');
    const input = el('input', 'set-input');
    input.type = 'text';
    input.id = 'blocking-exception-input';
    input.dataset.dashInput = 'blocking-exception';
    input.placeholder = 'example.com';
    input.maxLength = 253;
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.setAttribute('aria-label', 'Host to exempt from content blocking');
    inline.appendChild(input);
    inline.appendChild(actionButton('[add exception]', 'blocking-add-exception', {
      ariaLabel: 'Add a content blocking exception',
    }));
    fragment.appendChild(inline);
    const exceptions = Array.isArray(blocking.exceptions) ? blocking.exceptions : [];
    const exList = el('div', 'dash-list');
    if (exceptions.length === 0) {
      exList.appendChild(el('div', 'dash-empty', 'no exceptions — blocking applies to every site'));
    } else {
      for (const site of exceptions) {
        const row = el('div', 'dash-row');
        const main = el('div', 'dash-main');
        main.appendChild(el('div', 'dash-name', site));
        row.appendChild(main);
        const rowActions = el('div', 'dash-actions');
        rowActions.appendChild(actionButton('[remove]', 'blocking-remove-exception', {
          data: { site },
          ariaLabel: `Stop exempting ${site} from content blocking`,
        }));
        row.appendChild(rowActions);
        exList.appendChild(row);
      }
    }
    fragment.appendChild(exList);
  }

  function buildDownloadsSection(fragment, snap) {
    const rows = Array.isArray(snap.downloads) ? snap.downloads : [];
    const active = rows.filter((entry) => entry.active).length;
    const finished = rows.length - active;
    const ephemeral = rows.filter((entry) => entry.ephemeral).length;
    fragment.appendChild(el('div', 'dash-title', 'download history and private downloads'));
    fragment.appendChild(el('div', 'dash-note',
      snap.private
        ? 'This is a private window: download records are kept in memory only, never enter persistent history, and disappear when the window closes. Downloaded files themselves stay on disk where you saved them.'
        : 'Downloads made in private windows or while storage is unavailable are listed as “not saved to history” and are never written to the database. Downloaded files stay on disk until you delete them yourself; clearing history never removes files.'));
    const actions = el('div', 'dash-actions');
    actions.appendChild(actionButton('[clear finished download history]', 'clear-finished', {
      confirmKey: 'clear-finished',
      confirmLabel: '[confirm: clear finished]',
      ariaLabel: 'Clear finished downloads from history (downloaded files are kept)',
      disabled: finished === 0,
    }));
    actions.appendChild(el('span', 'dash-meta', `${active} active · ${finished} finished${ephemeral > 0 ? ` · ${ephemeral} not saved to history` : ''}`));
    fragment.appendChild(actions);
    fragment.appendChild(el('div', 'dash-meta',
      'Opening a download with [open] or revealing it with [folder] happens only when you press the button. Pausing and resuming are not supported by WebKitGTK.'));
  }

  function buildAdvancedSection(fragment, snap) {
    const counts = snap.dataCounts || {};
    fragment.appendChild(el('div', 'dash-title', 'export local data'));
    fragment.appendChild(el('div', 'dash-note',
      `Writes readable files under ${snap.exportsDir || '(unknown)'}. Exports contain only the chosen category; they never include cookies, passwords, tokens or private-window activity. Deleting local data does not remove copies you already exported or anything a remote site holds, and exports are never transmitted automatically.`));
    const exportActions = el('div', 'dash-actions');
    const addExport = (label, kind, enabled, tip, extra = {}) => {
      exportActions.appendChild(actionButton(label, 'export-data', {
        data: { exportKind: kind },
        ariaLabel: 'Export ' + label.replace(/[\[\]]/g, '') + ' to a readable local file',
        disabled: !enabled,
        title: tip,
        ...extra,
      }));
    };
    addExport('[history]', 'history', !snap.private && storeReady(snap), snap.private ? 'history is never recorded or exported from a private window' : '');
    addExport('[bookmarks]', 'bookmarks', storeReady(snap), '');
    addExport('[settings]', 'settings', true, '');
    if (snap.private) {
      // Private-window permission decisions live in memory only. Exporting them
      // creates a persistent file, so the button names that file and asks for
      // a second, explicit confirmation first.
      addExport('[permission decisions]', 'permissions', true,
        'writes a persistent file listing the sites you chose to remember in this private window', {
          confirmKey: 'export-private-permissions',
          confirmLabel: '[confirm: write private permission decisions to a persistent file]',
        });
    } else {
      addExport('[permission decisions]', 'permissions', true, '');
    }
    addExport('[diagnostic reports]', 'diagnostics', true, '');
    fragment.appendChild(exportActions);
    if (snap.private) {
      fragment.appendChild(el('div', 'dash-note export-private-warning',
        'Private window: the permission decisions listed here exist only in memory until this window closes. Confirming [permission decisions] writes a persistent JSON file named permissions-<timestamp>.json inside ' + (snap.exportsDir || '(the exports folder)') + '. It lists every site you chose to remember a permission for while browsing privately and stays on disk until you delete it. History is never recorded and cannot be exported.'));
    }
    fragment.appendChild(el('div', 'dash-meta',
      `stored here: ${counts.history || 0} history ${counts.history === 1 ? 'entry' : 'entries'} · ${counts.bookmarks || 0} bookmarks · ${counts.downloads || 0} download records · ${counts.permissions || 0} permission decisions · ${counts.diagnostics || 0} diagnostic reports`));

    fragment.appendChild(el('div', 'dash-title', 'clear local data by category'));
    fragment.appendChild(el('div', 'dash-note',
      'Each action clears only the chosen category and asks for confirmation first (press twice). Bookmarks and downloaded files are never deleted automatically.'));
    const clearActions = el('div', 'dash-actions');
    clearActions.appendChild(actionButton('[clear history]', 'clear-data', {
      data: { category: 'history' },
      confirmKey: 'clear-history-data',
      confirmLabel: '[confirm: clear history]',
      ariaLabel: 'Clear browsing history',
      disabled: snap.private || !storeReady(snap),
    }));
    clearActions.appendChild(actionButton('[clear download history]', 'clear-data', {
      data: { category: 'download_history' },
      confirmKey: 'clear-download-history',
      confirmLabel: '[confirm: clear download history]',
      ariaLabel: 'Clear download history (downloaded files are kept)',
    }));
    clearActions.appendChild(actionButton('[clear permission decisions]', 'clear-data', {
      data: { category: 'permissions' },
      confirmKey: 'clear-permission-decisions',
      confirmLabel: '[confirm: clear decisions]',
      ariaLabel: 'Clear all stored permission decisions',
    }));
    clearActions.appendChild(actionButton('[clear diagnostic reports]', 'clear-data', {
      data: { category: 'diagnostics' },
      confirmKey: 'clear-diagnostic-reports',
      confirmLabel: '[confirm: clear reports]',
      ariaLabel: 'Delete all locally stored diagnostic reports',
    }));
    fragment.appendChild(clearActions);
    fragment.appendChild(el('div', 'dash-meta',
      'Cookies, cache and website storage are cleared in the “cookies and storage” section above. Clearing history also never deletes bookmarks.'));

    fragment.appendChild(el('div', 'dash-title', 'reset settings'));
    const resetActions = el('div', 'dash-actions');
    resetActions.appendChild(actionButton('[restore all settings]', 'settings-reset', {
      confirmKey: 'settings-reset',
      confirmLabel: '[confirm: restore all settings]',
      ariaLabel: 'Restore all settings to defaults',
    }));
    resetActions.appendChild(el('span', 'dash-meta', 'restores every setting to its built-in default and keeps your keybindings; exported files and browsing data are untouched'));
    fragment.appendChild(resetActions);

    fragment.appendChild(el('div', 'dash-title', 'files'));
    fragment.appendChild(el('div', 'dash-meta', `config file: ${snap.configPath || '(unknown)'} · saved atomically with owner-only permissions`));
    fragment.appendChild(el('div', 'dash-meta', `database: ${(snap.storage && snap.storage.dbPath) || '(none)'} · status: ${(snap.storage && snap.storage.status) || 'unknown'}`));
    fragment.appendChild(el('div', 'dash-meta', `exports: ${snap.exportsDir || '(unknown)'} · diagnostics: ${snap.diagnosticsDir || '(unknown)'}`));
  }

  function customSectionKey(id, snap) {
    switch (id) {
      case 'artwork.picker': {
        const art = snap.config.artwork;
        const theme = snap.config.theme || {};
        return JSON.stringify([art.enabled, art.mode, art.speed, art.fps, art.glyphs, art.accent, art.accentColor, art.intensity, art.reducedMotion, art.density, art.amplitudePct, art.horizonPct, art.params || {}, Boolean(snap.private), theme.name, theme.accent, theme.bg, theme.text, theme.dim, theme.muted]);
      }
      case 'artwork.params': {
        const art = snap.config.artwork;
        return JSON.stringify([art.mode, art.params || {}, (snap.artworkModes || []).map((m) => m.id + ':' + m.params.map((p) => p.key + ':' + p.default + ':' + (p.step || '')).join(','))]);
      }
      case 'privacy.engineLimits':
        return 'WebKitGTK limits: hyperlink auditing always enabled; DNS prefetching setting ignored; deprecated no-op engine settings; no switches';
      case 'privacy.network':
        return JSON.stringify([snap.networkLog || [], snap.networkNotes || []]);
      case 'consent.controls':
        return JSON.stringify(snap.consent || []);
      case 'diagnostics.reports':
        return JSON.stringify([snap.diagnostics || [], snap.diagnosticsDir || '']);
      case 'permissions.stored':
        return JSON.stringify(snap.permissions || []);
      case 'cookies.storage':
        return JSON.stringify([snap.websiteData || [], Boolean(snap.websiteDataPending), snap.config.privacy || {}]);
      case 'blocking.panel':
        return JSON.stringify(snap.blocking || null);
      case 'downloads.panel':
        return JSON.stringify([(snap.downloads || []).map((d) => [d.id, d.active, d.ephemeral]), Boolean(snap.private)]);
      case 'advanced.export':
        return JSON.stringify([snap.exportsDir || '', snap.diagnosticsDir || '', Boolean(snap.private), storeReady(snap), snap.configPath || '', snap.storage || {}, snap.dataCounts || {}]);
      default:
        return null;
    }
  }

  function syncSettingsExtras(snap) {
    let rebuilt = false;
    for (const group of SETTINGS_GROUPS) {
      for (const row of group.rows) {
        if (row.kind !== 'custom') continue;
        // IDs contain a dot (for example dash-artwork.picker), so look them up by id, not as a selector.
        const holder = document.getElementById(`dash-${row.id}`);
        if (!holder) continue;
        const key = customSectionKey(row.id, snap);
        if (key === null || state.sectionKeys[row.id] === key) continue;
        // Keep the caret and draft of an input inside the section while typing.
        let draft = null;
        const active = document.activeElement;
        if (active && holder.contains(active) && active.dataset && active.dataset.dashInput) {
          draft = { id: active.dataset.dashInput, value: active.value };
        }
        state.sectionKeys[row.id] = key;
        holder.replaceChildren(buildCustomSection(row.id, snap));
        if (draft) {
          const restored = holder.querySelector(`[data-dash-input="${draft.id}"]`);
          if (restored) {
            restored.value = draft.value;
            restored.focus();
            try { restored.setSelectionRange(draft.value.length, draft.value.length); } catch (_) { /* not a text input */ }
          }
        }
        rebuilt = true;
      }
    }
    // The advanced panel lives after the keybindings rather than inside a
    // settings group, so it is rebuilt here alongside the other custom panels.
    const advanced = document.getElementById('dash-advanced');
    if (advanced) {
      const advancedKey = customSectionKey('advanced.export', snap);
      if (advancedKey !== null && state.sectionKeys['advanced.export'] !== advancedKey) {
        state.sectionKeys['advanced.export'] = advancedKey;
        advanced.replaceChildren(buildCustomSection('advanced.export', snap));
        rebuilt = true;
      }
    }
    if (rebuilt || state.internalKind === 'settings') syncArtPreview(snap);
  }

  function renderSettingsPage(snap) {
    const list = dom.internalBody.querySelector('#keybind-list');
    if (!state.settingsBuilt || !list) {
      buildSettingsPage(snap);
    }
    syncSettings(snap, false);
    syncKeybindings(snap);
    syncSettingsExtras(snap);
    // Rebuilt keybinding rows and custom panels lose their hidden state, so
    // re-apply an active settings search after every snapshot sync.
    const searchInput = document.getElementById('settings-search');
    if (searchInput && searchInput.value) filterSettingsPage(searchInput.value);
    const foot = document.createDocumentFragment();
    foot.appendChild(el('span', 'panel-note', `config file: ${snap.configPath} · saved atomically, owner-only permissions`));
    dom.internalFoot.replaceChildren(foot);
  }

  function applySettingControl(input) {
    const snap = state.snapshot;
    if (!snap) return;
    const id = input.dataset.setting;
    const descriptor = settingDescriptor(id);
    if (!descriptor) return;
    const value = readControlValue(descriptor, input);
    if (typeof value === 'number' && !Number.isFinite(value)) {
      // Not a number: nothing is sent, the field is restored from native.
      syncSettings(snap, true);
      return;
    }
    const patch = patchForSetting(id, value);
    if (patch) send({ cmd: 'update_settings', patch });
  }

  // --- About page -------------------------------------------------------------

  function storageSummary(snap) {
    const storage = snap.storage || {};
    switch (storage.status) {
      case 'created':
        return 'new database created (SQLite, rollback journal)';
      case 'opened':
        return 'existing database opened and checked';
      case 'recovered':
        return 'a damaged database was set aside and a fresh one was created';
      case 'incompatible':
        return 'database is from a newer Bowser — left untouched, nothing is saved this session';
      case 'unavailable':
        return 'storage is unavailable this session — nothing is saved';
      default:
        return storage.status || 'unknown';
    }
  }

  function addInfo(grid, label, value) {
    grid.appendChild(el('dt', '', label));
    grid.appendChild(el('dd', '', value));
  }

  function renderAboutPage(snap) {
    const fragment = document.createDocumentFragment();
    fragment.appendChild(el('div', 'about-lead',
      `Bowser ${snap.version} — a terminal-inspired, keyboard-first browser for Linux. ` +
      'The browser chrome is a fixed local document; every web page runs in its own separate view that cannot reach browser data, internal pages or the browser command interface.'));

    const grid = el('dl', 'about-grid');
    const c = snap.config;
    addInfo(grid, 'version', `Bowser ${snap.version}`);
    addInfo(grid, 'engine', `${snap.engine.name} · ${snap.engine.backend}`);
    addInfo(grid, 'appearance', `theme ${c.theme.name} · font ${c.fontFamily} ${c.fontSize}px · density ${c.density}`);
    addInfo(grid, 'search', `${c.search.defaultEngine} · local suggestions only`);
    addInfo(grid, 'config file', snap.configPath || '(unknown)');
    addInfo(grid, 'database', `${(snap.storage && snap.storage.dbPath) || '(none)'} — ${storageSummary(snap)}`);
    addInfo(grid, 'bookmark export', (snap.storage && snap.storage.exportPath) || '(none)');
    addInfo(grid, 'history', `${c.history.enabled ? 'recording on' : 'recording off'} · ${c.history.retentionDays === 0 ? 'kept forever' : `kept ${c.history.retentionDays} days`}`);
    addInfo(grid, 'downloads', c.downloads.ask
      ? 'asks where to save each file'
      : `saves to ${String(c.downloads.dir || '').trim() || '~/Downloads (default)'}`);
    addInfo(grid, 'storage status', (snap.storage && snap.storage.status) || 'unknown');
    fragment.appendChild(grid);

    const notes = el('div', 'about-notes');
    const lines = [
      'History, bookmarks, downloads, permissions and settings stay on this machine. There is no built-in telemetry, no advertising, no tracking, no account and no cloud sync. Every optional data-sharing and diagnostic category is off by default; Bowser has no transmission endpoint, so even enabled categories show “transmission unavailable” and nothing is sent. Local diagnostic reports stay on this machine until you export or delete them.',
      'Internal pages (new tab, history, bookmarks, downloads, settings, about) are drawn by the privileged chrome document. Web pages never receive access to browser data, internal pages or the browser command interface. Camera, microphone, geolocation, notification and other site permission requests are denied by default and only reach a page after you explicitly allow them for that origin.',
      'Downloads are saved to the destination you choose under sanitized, collision-free names. A completed download is opened only when you press [open]; nothing is executed automatically. WebKitGTK does not support pausing or resuming a download, so those controls are not offered.',
      'Browser data lives under $XDG_CONFIG_HOME/bowser and $XDG_DATA_HOME/bowser; WebKit keeps its own cache and site storage separately.',
    ];
    for (const line of lines) notes.appendChild(el('p', '', line));
    fragment.appendChild(notes);

    dom.internalBody.replaceChildren(fragment);
    dom.internalFoot.replaceChildren(el('span', 'panel-note', 'local only · no telemetry · no accounts · no cloud sync'));
  }

  // --- Internal page actions -------------------------------------------------

  let confirmTimer = 0;

  function clearConfirm() {
    if (confirmTimer) {
      window.clearTimeout(confirmTimer);
      confirmTimer = 0;
    }
    state.confirm = null;
    // Refresh right away: actions that do not change what the panel shows
    // (exports, for example) are not followed by a rebuild, so without this
    // the button would keep its armed confirm label after it was answered.
    refreshConfirmLabels();
  }

  function refreshConfirmLabels() {
    dom.internal.querySelectorAll('[data-confirm-key]').forEach((node) => {
      const armed = state.confirm === node.dataset.confirmKey;
      node.classList.toggle('irow-confirm', armed);
      const label = armed ? node.dataset.confirmLabel : node.dataset.label;
      if (label) {
        node.textContent = label;
        node.setAttribute('aria-label', armed ? label : (node.dataset.baseAria || label));
      }
    });
  }

  function armConfirm(key) {
    if (state.confirm === key) {
      clearConfirm();
      return true;
    }
    state.confirm = key;
    if (confirmTimer) window.clearTimeout(confirmTimer);
    confirmTimer = window.setTimeout(() => {
      confirmTimer = 0;
      state.confirm = null;
      refreshConfirmLabels();
    }, 3500);
    refreshConfirmLabels();
    return false;
  }

  function runInternalAction(button) {
    const action = button.dataset.action;
    const id = button.dataset.id !== undefined ? Number(button.dataset.id) : null;
    const confirmKey = button.dataset.confirmKey || '';

    // Destructive actions need a second click within a few seconds.
    if (confirmKey) {
      if (state.confirm !== confirmKey) {
        armConfirm(confirmKey);
        return;
      }
      clearConfirm();
    }

    switch (action) {
      case 'open-url': {
        const url = button.dataset.url || '';
        if (url) send({ cmd: 'set_url', input: url });
        break;
      }
      case 'delete-history':
        if (id !== null && Number.isFinite(id)) send({ cmd: 'delete_history', id });
        break;
      case 'clear-history':
        send({ cmd: 'clear_history' });
        break;
      case 'edit-bookmark':
        if (id !== null && Number.isFinite(id)) send({ cmd: 'edit_bookmark', id });
        break;
      case 'delete-bookmark':
        if (id !== null && Number.isFinite(id)) send({ cmd: 'delete_bookmark', id });
        break;
      case 'import-bookmarks':
        send({ cmd: 'import_bookmarks' });
        break;
      case 'export-bookmarks':
        send({ cmd: 'export_bookmarks' });
        break;
      case 'bookmark-current':
        send({ cmd: 'bookmark_current' });
        break;
      case 'cancel-download':
        if (id !== null && Number.isFinite(id)) send({ cmd: 'cancel_download', id });
        break;
      case 'open-download':
        if (id !== null && Number.isFinite(id)) send({ cmd: 'open_download', id });
        break;
      case 'reveal-download':
        if (id !== null && Number.isFinite(id)) send({ cmd: 'reveal_download', id });
        break;
      case 'clear-finished':
        send({ cmd: 'clear_finished_downloads' });
        break;
      case 'settings-reset':
        send({ cmd: 'reset_settings' });
        break;
      case 'keybindings-reset':
        send({ cmd: 'reset_keybindings' });
        break;
      case 'set-shortcut': {
        const target = button.dataset.target || '';
        if (target) submitShortcut(target);
        break;
      }
      case 'reset-shortcut': {
        const target = button.dataset.target || '';
        const snap = state.snapshot;
        const entry = snap ? keymapEntry(snap, target) : null;
        if (entry) {
          const defaults = Array.isArray(entry.defaults) ? entry.defaults.slice(0, 8) : [];
          send({ cmd: 'set_shortcut', action: target, bindings: defaults });
        }
        break;
      }
      case 'reset-setting': {
        const settingId = button.dataset.setting || '';
        const descriptor = settingDescriptor(settingId);
        const snap = state.snapshot;
        if (descriptor && snap) {
          const fallback = configValue(snap.defaults, descriptor.path);
          const patch = patchForSetting(settingId, fallback);
          if (patch) send({ cmd: 'update_settings', patch });
        }
        break;
      }
      case 'revoke-permission': {
        const origin = button.dataset.origin || '';
        const kind = button.dataset.kind || '';
        if (origin && kind) send({ cmd: 'revoke_permission', origin, kind });
        break;
      }
      case 'clear-permissions':
        send({ cmd: 'clear_permissions' });
        break;
      case 'clear-data': {
        const category = button.dataset.category || '';
        if (category) send({ cmd: 'clear_data', category });
        break;
      }
      case 'delete-site-data': {
        const site = button.dataset.site || '';
        if (site) send({ cmd: 'delete_site_data', site });
        break;
      }
      case 'refresh-site-data':
        send({ cmd: 'refresh_site_data' });
        break;
      case 'export-data': {
        const exportKind = button.dataset.exportKind || '';
        const privateWindow = Boolean(state.snapshot && state.snapshot.private);
        // Only a confirmed export of private-window permission decisions in a
        // private window sends confirm_persistent; the backend refuses it otherwise.
        if (exportKind) send({ cmd: 'export_data', kind: exportKind, confirm_persistent: exportKind === 'permissions' && privateWindow });
        break;
      }
      case 'generate-diagnostic':
        send({ cmd: 'generate_diagnostic' });
        break;
      case 'delete-diagnostic': {
        const name = button.dataset.name || '';
        if (name) send({ cmd: 'delete_diagnostic', name });
        break;
      }
      case 'clear-network-log':
        send({ cmd: 'clear_network_log' });
        break;
      case 'disable-all-consent':
        send({ cmd: 'disable_all_consent' });
        break;
      case 'artwork-random':
        send({ cmd: 'artwork_random' });
        break;
      case 'artwork-mode': {
        const mode = button.dataset.mode || '';
        if (mode) send({ cmd: 'update_settings', patch: { artwork: { mode, enabled: true } } });
        break;
      }
      case 'artwork-preset': {
        const preset = button.dataset.preset || '';
        if (preset) send({ cmd: 'update_settings', patch: { artworkPreset: preset, artwork: { enabled: true } } });
        break;
      }
      case 'artwork-mode-reset': {
        const snap = state.snapshot;
        if (!snap || !snap.artworkModes) break;
        const current = snap.artworkModes.find((m) => m.id === snap.config.artwork.mode);
        if (!current || !Array.isArray(current.params) || current.params.length === 0) break;
        const params = {};
        for (const param of current.params) params[param.key] = Number(param.default);
        send({ cmd: 'update_settings', patch: { artwork: { params } } });
        break;
      }
      case 'artwork-reset': {
        const snap = state.snapshot;
        if (!snap || !snap.defaults || !snap.defaults.artwork) break;
        const def = snap.defaults.artwork;
        const patch = {
          enabled: Boolean(def.enabled),
          mode: String(def.mode || 'horizon'),
          speed: Number(def.speed),
          density: Number(def.density),
          glyphs: String(def.glyphs),
          accent: Boolean(def.accent),
          fps: Number(def.fps),
          performance: String(def.performance || 'balanced'),
          renderScale: Number(def.renderScale || 1),
          amplitudePct: Number(def.amplitudePct),
          horizonPct: Number(def.horizonPct),
          shuffleOnLaunch: Boolean(def.shuffleOnLaunch),
          intensity: Number(def.intensity),
          accentColor: String(def.accentColor || ''),
          reducedMotion: String(def.reducedMotion || 'pause'),
        };
        // Return every mode-specific parameter to its built-in default.
        const params = {};
        for (const mode of (snap.artworkModes || [])) {
          for (const param of (mode.params || [])) params[param.key] = Number(param.default);
        }
        const keys = Object.keys(params);
        if (keys.length > 0 && keys.length <= 64) patch.params = params;
        send({ cmd: 'update_settings', patch: { artwork: patch } });
        break;
      }
      case 'blocking-add-exception': {
        const input = dom.internalBody.querySelector('#blocking-exception-input');
        const value = input ? input.value.trim() : '';
        const snap = state.snapshot;
        if (!value || !snap) break;
        const current = snap.blocking && Array.isArray(snap.blocking.exceptions) ? snap.blocking.exceptions : [];
        if (current.length >= 256) break;
        if (input) input.value = '';
        send({ cmd: 'update_settings', patch: { blocking: { exceptions: current.concat([value]) } } });
        break;
      }
      case 'blocking-remove-exception': {
        const site = button.dataset.site || '';
        const snap = state.snapshot;
        if (!snap) break;
        const current = snap.blocking && Array.isArray(snap.blocking.exceptions) ? snap.blocking.exceptions : [];
        send({ cmd: 'update_settings', patch: { blocking: { exceptions: current.filter((entry) => entry !== site) } } });
        break;
      }
      default:
        break;
    }
  }

  dom.internal.addEventListener('click', (event) => {
    const button = event.target.closest('[data-action]');
    if (!button || button.disabled) return;
    runInternalAction(button);
  });

  dom.internalBody.addEventListener('change', (event) => {
    const input = event.target;
    if (!input || !input.dataset) return;
    if (input.dataset.setting) {
      applySettingControl(input);
      return;
    }
    if (input.dataset.consent) {
      // Category ids are snake_case (usage_stats); the settings patch uses camelCase.
      const field = input.dataset.consent.replace(/_([a-z])/g, (_m, ch) => ch.toUpperCase());
      send({ cmd: 'update_settings', patch: { consent: { [field]: Boolean(input.checked) } } });
      return;
    }
    if (input.dataset.blocking) {
      const snap = state.snapshot;
      if (!snap || !snap.blocking) return;
      const flags = {};
      for (const cat of (snap.blocking.categories || [])) {
        flags[cat.id] = cat.id === input.dataset.blocking ? Boolean(input.checked) : Boolean(cat.enabled);
      }
      // Only the "custom" preset reads the four switches, so send all of
      // them together with the preset change.
      send({ cmd: 'update_settings', patch: { blocking: {
        preset: 'custom',
        blockTrackers: Boolean(flags.trackers),
        blockAds: Boolean(flags.ads),
        blockTelemetry: Boolean(flags.telemetry),
        blockSocial: Boolean(flags.social),
      } } });
      return;
    }
    if (input.dataset.artParam) {
      const key = input.dataset.artParam;
      const value = Number(input.value);
      if (key && Number.isFinite(value)) {
        send({ cmd: 'update_settings', patch: { artwork: { params: { [key]: value } } } });
      }
    }
  });

  dom.internalBody.addEventListener('focusout', (event) => {
    const input = event.target;
    if (!input || !input.dataset || !input.dataset.setting) return;
    const descriptor = settingDescriptor(input.dataset.setting);
    if (!descriptor) return;
    if (descriptor.kind === 'bool' || descriptor.kind === 'select') return;
    // A rejected or rounded value snaps back to what native accepted; wait
    // briefly so a valid change's snapshot arrives first.
    window.setTimeout(() => {
      if (state.snapshot && state.internalKind === 'settings') syncSettings(state.snapshot, true);
    }, 250);
  });

  dom.internalBody.addEventListener('keydown', (event) => {
    const target = event.target;
    if (!target || !target.dataset || !target.dataset.keybindInput) return;
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault();
      submitShortcut(target.dataset.keybindInput);
    }
  });

  // ---------------------------------------------------------------------
  // ASCII artwork on the new-tab page
  //
  // Everything below is local, generated at runtime and painted into a
  // canvas. Modes write into a small character framebuffer (luminance,
  // optional literal glyph or ramp index, optional colour tier). A single
  // painter turns that framebuffer into a few fillText calls per frame.
  // See docs/ARTWORK-REFERENCES.md for the techniques and sources that
  // influenced this renderer; the code here is an independent implementation.
  // ---------------------------------------------------------------------

  const reducedMotionQuery = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;

  function prefersReducedMotion() {
    return Boolean(reducedMotionQuery && reducedMotionQuery.matches);
  }

  const ART_DEFAULT_RAMP = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
  const ART_TAU = Math.PI * 2;
  const ART_MAX_COLS = 200;
  const ART_MAX_ROWS = 64;
  const ART_FB_CAP = 20480;

  const artState = {
    cols: 0,
    rows: 0,
    cellW: 8,
    cellH: 16,
    timer: null,
    raf: 0,
    lastTickAt: 0,
    lastElapsed: 0,
    resizeScheduled: false,
    pausedByVisibility: false,
    rendered: false,
    visibleKey: '',
    canvas: null,
    ctx: null,
    geom: null,
    paletteKey: '',
    palette: null,
    paletteStamp: null,
    paletteAccent: false,
    paletteOverride: '',
    accentClass: null,
    stageW: 0,
    stageH: 0,
    readoutText: null,
    perfKey: '',
    perfWork: 0,
    perfSamples: 0,
    perfStep: 0,
    perfCalm: 0,
  };

  const artPreview = { canvas: null, ctx: null, timer: null, elapsed: 0, lastAt: 0 };
  const ART_STATES = new Map();
  const artPickerFilter = { query: '', category: 'all' };

  // --- persistent framebuffer -------------------------------------------------

  const artFB = {
    cols: 0,
    rows: 0,
    size: 0,
    pixAspect: 1.6,
    ramp: [],
    levels: 10,
    intensity: 1,
    glyph: new Uint16Array(ART_FB_CAP),
    rampIndex: new Uint8Array(ART_FB_CAP),
    lum: new Float32Array(ART_FB_CAP),
    tier: new Int8Array(ART_FB_CAP),
  };

  // Fast vector lengths for the per-cell paths: Math.hypot is variadic and
  // several times slower than a square root of the sum of squares, and these
  // run thousands of times per frame.
  function artLen2(x, y) {
    return Math.sqrt(x * x + y * y);
  }
  function artLen3(x, y, z) {
    return Math.sqrt(x * x + y * y + z * z);
  }

  function artRamp(glyphs) {
    const source = String(glyphs || ' .:-=+*#%@');
    if (artRamp.source === source) return artRamp.list;
    let list = Array.from(source);
    if (list.length < 2) list = ART_DEFAULT_RAMP.slice();
    artRamp.source = source;
    artRamp.list = list;
    return list;
  }

  function artIntensity(art) {
    const value = Number(art && art.intensity);
    return Number.isFinite(value) ? clamp(value, 0.4, 1.6) : 1;
  }

  function artLum(value, intensity) {
    const v = clamp(Number.isFinite(value) ? value : 0, 0, 1);
    return Math.pow(v, 1 / Math.max(0.4, intensity));
  }

  function artTierFor(v, intensity) {
    let tier = v < 0.24 ? 0 : (v < 0.48 ? 1 : (v < 0.74 ? 2 : 3));
    if (intensity >= 1.3) tier = Math.min(3, tier + 1);
    else if (intensity <= 0.7) tier = Math.max(0, tier - 1);
    return tier;
  }

  function fbPrepare(cols, rows, cellW, cellH, ramp, intensity) {
    const fb = artFB;
    const size = cols * rows;
    fb.cols = cols;
    fb.rows = rows;
    fb.size = size;
    fb.pixAspect = (cols * cellW) / Math.max(1, rows * cellH);
    fb.ramp = ramp;
    fb.levels = ramp.length;
    fb.intensity = intensity;
    fb.glyph.fill(0, 0, size);
    fb.rampIndex.fill(0, 0, size);
    fb.lum.fill(0, 0, size);
    fb.tier.fill(-1, 0, size);
    return fb;
  }

  function fbClear(fb) {
    fb.glyph.fill(0, 0, fb.size);
    fb.rampIndex.fill(0, 0, fb.size);
    fb.lum.fill(0, 0, fb.size);
    fb.tier.fill(-1, 0, fb.size);
  }

  // Write one cell. tier < 0 lets the painter choose a tier from brightness;
  // ch is an optional literal character (ASCII or BMP).
  function fbPut(fb, col, row, lum, tier, ch) {
    if (col < 0 || row < 0 || col >= fb.cols || row >= fb.rows) return;
    const i = row * fb.cols + col;
    fb.glyph[i] = ch || 0;
    fb.rampIndex[i] = 0;
    fb.lum[i] = clamp(lum, 0, 1);
    fb.tier[i] = tier === undefined ? -1 : tier;
  }

  // Explicit ramp index (used where a mode needs varied glyphs, not brightness).
  function fbPutRamp(fb, col, row, lum, tier, rampIndex) {
    if (col < 0 || row < 0 || col >= fb.cols || row >= fb.rows) return;
    const i = row * fb.cols + col;
    fb.glyph[i] = 0;
    fb.rampIndex[i] = Math.max(1, Math.min(255, rampIndex | 0));
    fb.lum[i] = clamp(lum, 0, 1);
    fb.tier[i] = tier === undefined ? -1 : tier;
  }

  // Additive plot: keeps the brighter of the existing cell and this sample.
  function fbAdd(fb, col, row, lum, tier, ch) {
    if (col < 0 || row < 0 || col >= fb.cols || row >= fb.rows) return;
    const i = row * fb.cols + col;
    const v = clamp(lum, 0, 1);
    if (ch) {
      if (fb.glyph[i] && fb.lum[i] >= v) return;
      fb.glyph[i] = ch;
      fb.rampIndex[i] = 0;
      fb.lum[i] = Math.max(fb.lum[i], v);
      if (tier !== undefined && tier >= 0) fb.tier[i] = tier;
      return;
    }
    if (v >= fb.lum[i]) {
      fb.lum[i] = v;
      if (!fb.glyph[i]) {
        fb.tier[i] = tier === undefined ? -1 : tier;
      }
    }
  }

  function fbPutMax(fb, col, row, lum, tier) {
    if (col < 0 || row < 0 || col >= fb.cols || row >= fb.rows) return;
    const i = row * fb.cols + col;
    const v = clamp(lum, 0, 1);
    if (v >= fb.lum[i]) {
      fb.lum[i] = v;
      if (!fb.glyph[i]) fb.tier[i] = tier === undefined ? -1 : tier;
    }
  }

  // --- small deterministic maths helpers ---------------------------------------

  function hash2(x, y) {
    let h = Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263);
    h = Math.imul(h ^ (h >>> 13), 1274126177);
    h ^= h >>> 16;
    return (h >>> 0) / 4294967295;
  }

  function hash3(x, y, z) {
    let h = Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263) + Math.imul(z | 0, 2147483647);
    h = Math.imul(h ^ (h >>> 13), 1274126177);
    h ^= h >>> 16;
    return (h >>> 0) / 4294967295;
  }

  function seededRandom(seed) {
    let state = seed >>> 0;
    return () => {
      state = (state + 0x6d2b79f5) >>> 0;
      let t = state;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  // Smooth value noise and two fractal variants (deterministic, local).
  function vnoise(x, y) {
    const xi = Math.floor(x);
    const yi = Math.floor(y);
    const fx = x - xi;
    const fy = y - yi;
    const u = fx * fx * (3 - 2 * fx);
    const v = fy * fy * (3 - 2 * fy);
    const a = hash2(xi, yi);
    const b = hash2(xi + 1, yi);
    const c = hash2(xi, yi + 1);
    const d = hash2(xi + 1, yi + 1);
    return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
  }

  function fbm2(x, y, octaves, gain) {
    let sum = 0;
    let amp = 0.5;
    let norm = 0;
    let fx = x;
    let fy = y;
    const g = gain === undefined ? 0.5 : gain;
    for (let o = 0; o < octaves; o += 1) {
      sum += amp * vnoise(fx, fy);
      norm += amp;
      fx = fx * 2.03 + 17.3;
      fy = fy * 2.03 + 9.1;
      amp *= g;
    }
    return sum / norm;
  }

  function ridged2(x, y, octaves) {
    let sum = 0;
    let amp = 0.55;
    let norm = 0;
    let fx = x;
    let fy = y;
    for (let o = 0; o < octaves; o += 1) {
      const n = 1 - Math.abs(2 * vnoise(fx, fy) - 1);
      sum += amp * n * n;
      norm += amp;
      fx = fx * 2.07 + 13.7;
      fy = fy * 2.07 + 5.9;
      amp *= 0.5;
    }
    return sum / norm;
  }

  function fract(x) {
    return x - Math.floor(x);
  }

  function smoothstep(a, b, x) {
    const t = clamp((x - a) / (b - a), 0, 1);
    return t * t * (3 - 2 * t);
  }

  function modeParam(art, mode, key, fallback) {
    const params = art && art.params ? art.params : null;
    if (!params) return fallback;
    const raw = Number(params[mode + '.' + key]);
    return Number.isFinite(raw) ? raw : fallback;
  }

  function stateFor(mode, key, t, make) {
    let st = ART_STATES.get(mode);
    if (!st || st.key !== key) {
      st = make();
      st.key = key;
      st.lastT = 0;
      ART_STATES.set(mode, st);
    }
    if (t + 1e-6 < st.lastT) {
      // The animation clock restarted (reduced motion toggled, preview
      // reopened, mode re-selected): rebuild the simulation from its seed.
      st = make();
      st.key = key;
      st.lastT = 0;
      ART_STATES.set(mode, st);
    }
    return st;
  }

  function artResetStates() {
    ART_STATES.clear();
  }

  // --- line helpers in pixel-proportionate screen coordinates ------------------
  // x is in [-pixAspect, pixAspect], y in [-1, 1]. A circle x^2+y^2=r^2 is
  // round in pixels regardless of how tall the character cells are.

  function artCol(fb, x) {
    return Math.round((x / fb.pixAspect + 1) * 0.5 * (fb.cols - 1));
  }

  function artRow(fb, y) {
    return Math.round((1 - y) * 0.5 * (fb.rows - 1));
  }

  function artLine(fb, x0, y0, x1, y1, lum0, lum1, tier, ch, additive) {
    const sx = (x1 - x0) / (2 * fb.pixAspect / Math.max(1, fb.cols));
    const sy = (y1 - y0) / (2 / Math.max(1, fb.rows));
    const steps = Math.max(1, Math.ceil(Math.max(Math.abs(sx), Math.abs(sy))));
    for (let i = 0; i <= steps; i += 1) {
      const f = steps === 0 ? 0 : i / steps;
      const col = artCol(fb, x0 + (x1 - x0) * f);
      const row = artRow(fb, y0 + (y1 - y0) * f);
      const lum = lum0 + (lum1 - lum0) * f;
      if (additive) fbAdd(fb, col, row, lum, tier, ch);
      else fbPut(fb, col, row, lum, tier, ch);
    }
  }

  function artPolyline(fb, pts, lum, tier) {
    for (let i = 0; i + 1 < pts.length; i += 1) {
      artLine(fb, pts[i][0], pts[i][1], pts[i + 1][0], pts[i + 1][1], lum, lum, tier, 0, true);
    }
  }

  // A round badge label at top-left of a composed landscape, drawn on the
  // terminal grid. Returns nothing; out-of-range cells are ignored.
  function artDisc(fb, cx, cy, radius, lum0, lum1, tier) {
    const x0 = Math.floor(artCol(fb, cx - radius));
    const x1 = Math.ceil(artCol(fb, cx + radius));
    const y0 = Math.floor(artRow(fb, cy + radius));
    const y1 = Math.ceil(artRow(fb, cy - radius));
    for (let row = Math.max(0, y0); row <= Math.min(fb.rows - 1, y1); row += 1) {
      for (let col = Math.max(0, x0); col <= Math.min(fb.cols - 1, x1); col += 1) {
        const x = ((col + 0.5) / fb.cols * 2 - 1) * fb.pixAspect;
        const y = 1 - (row + 0.5) / fb.rows * 2;
        const d = Math.sqrt((x - cx) * (x - cx) + (y - cy) * (y - cy));
        if (d <= radius) {
          const edge = 1 - smoothstep(radius * 0.35, radius, d);
          fbPut(fb, col, row, (lum0 + (lum1 - lum0) * edge) * (1 - 0.22 * (d / radius) * (d / radius)), tier);
        }
      }
    }
  }

  // Rotate helpers for 3D modes (arrays are [x,y,z]).
  function rotXY(p, a) {
    const c = Math.cos(a);
    const s = Math.sin(a);
    return [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]];
  }

  function rotXZ(p, a) {
    const c = Math.cos(a);
    const s = Math.sin(a);
    return [p[0] * c - p[2] * s, p[1], p[0] * s + p[2] * c];
  }

  function rotYZ(p, a) {
    const c = Math.cos(a);
    const s = Math.sin(a);
    return [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c];
  }

  function norm3(v) {
    const len = Math.hypot(v[0], v[1], v[2]) || 1;
    return [v[0] / len, v[1] / len, v[2] / len];
  }

  function dot3(a, b) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  }
  // --- shared cell-coordinate helpers for the mode painters -------------------

  function cellX(fb, col) {
    return ((col + 0.5) / fb.cols * 2 - 1) * fb.pixAspect;
  }

  function cellY(fb, row) {
    return 1 - (row + 0.5) / fb.rows * 2;
  }

  const ART_DRAW = {};

  // --- horizon: layered ridged-fbm mountain ranges with a low sun -------------

  ART_DRAW.horizon = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const amp = clamp(Number(art.amplitudePct) / 100, 0.1, 0.6) * 2.3;
    const hPct = clamp((Number(art.horizonPct) || 55) / 100, 0.2, 0.8);
    const hy = 1 - hPct * 2;
    const mist = clamp(modeParam(art, 'horizon', 'mist', 1), 0, 2);
    const sunX = A * 0.26;
    const sunY = hy + 0.36;
    const sunR = 0.165;
    const tops = new Array(4);
    for (let col = 0; col < cols; col += 1) {
      const u = (col + 0.5) / cols * 2 - 1;
      const a = u * A;
      const y0 = hy + amp * (0.16 + 0.46 * ridged2(a * 0.75 + t * 0.018 + 11.3, 3.7, 4));
      const y1 = hy + amp * (-0.04 + 0.42 * ridged2(a * 1.15 + t * 0.042 + 29.1, 8.3, 4));
      const y2 = hy + amp * (-0.24 + 0.38 * ridged2(a * 1.7 + t * 0.075 + 51.4, 2.2, 4));
      const y3 = hy + amp * (-0.44 + 0.32 * ridged2(a * 2.4 + t * 0.125 + 74.9, 5.5, 3));
      let r0 = clamp(artRow(fb, y0), -6, rows + 6);
      let r1 = clamp(artRow(fb, y1), -6, rows + 6);
      let r2 = clamp(artRow(fb, y2), -6, rows + 6);
      let r3 = clamp(artRow(fb, y3), -6, rows + 6);
      r1 = Math.max(r1, r0 + 1);
      r2 = Math.max(r2, r1 + 1);
      r3 = Math.max(r3, r2 + 1);
      tops[0] = r0; tops[1] = r1; tops[2] = r2; tops[3] = r3;
      for (let row = 0; row < rows; row += 1) {
        const x = cellX(fb, col);
        const y = cellY(fb, row);
        let lum = 0, tier = -1;
        if (row < r0) {
          // Sky: dusk gradient, high haze, sun disc and glow.
          lum = 0.045 + 0.13 * clamp((y - hy) / Math.max(0.2, 1 - hy), 0, 1);
          const dx = x - sunX, dy = y - sunY;
          const d = Math.sqrt(dx * dx + dy * dy);
          const cloud = fbm2(a * 0.9 + t * 0.012, y * 3.1 + 4.0, 2);
          lum += 0.10 * smoothstep(0.45, 0.75, cloud) * smoothstep(hy + 0.05, hy + 0.5, y);
          if (d <= sunR) {
            const core = 1 - d / sunR;
            lum = 0.86 + 0.14 * core;
            tier = 3;
          } else if (d < sunR * 5.2) {
            const g = Math.exp(-(d - sunR) * 4.6) * smoothstep(sunR * 5.2, sunR * 1.2, d);
            lum += 0.30 * g * (0.75 + 0.25 * cloud);
            if (g > 0.32) tier = 2;
          }
        } else if (row < r1) {
          const depth = row - r0;
          lum = 0.34 + 0.34 * Math.exp(-depth * 0.42) + 0.07 * (vnoise(col * 0.42 + 3.1, row * 0.7) - 0.5);
          if (row === r0) { lum = 0.84; tier = 2; }
        } else if (row < r2) {
          const depth = row - r1;
          lum = 0.25 + 0.30 * Math.exp(-depth * 0.5) + 0.06 * (vnoise(col * 0.5 + 17.2, row * 0.8) - 0.5);
          if (row === r1) { lum = 0.76; tier = 2; }
        } else if (row < r3) {
          const depth = row - r2;
          lum = 0.15 + 0.25 * Math.exp(-depth * 0.55) + 0.05 * (vnoise(col * 0.62 + 31.7, row * 0.9) - 0.5);
          if (row === r2) { lum = 0.58; tier = 1; }
        } else {
          const depth = row - r3;
          lum = 0.055 + 0.13 * Math.exp(-depth * 0.32) + 0.04 * (vnoise(col * 0.8 + 51.3, row * 1.1) - 0.5);
          if (row === r3) { lum = 0.44; tier = 1; }
        }
        if (row >= r0 && mist > 0) {
          const m = mist * 0.15 * Math.exp(-Math.abs(y - hy) * 6.5);
          lum += m;
          if (tier < 0 && lum > 0.52) tier = 1;
        }
        if (lum > 0.035) fbPut(fb, col, row, lum, tier);
      }
    }
  };

  // --- radar: a pixel-round scope with rotating sweep and fading blips --------

  const RADAR_BLIPS = (() => {
    const rnd = seededRandom(90210);
    const list = [];
    for (let i = 0; i < 9; i += 1) {
      const r = 0.16 + 0.68 * rnd();
      list.push({ r, a: rnd() * ART_TAU, drift: (rnd() - 0.5) * 0.07, size: 0.038 + 0.025 * rnd() });
    }
    return list;
  })();

  ART_DRAW.radar = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const speed = clamp(modeParam(art, 'radar', 'sweep', 1), 0.3, 2.5);
    const sweep = (t * 0.55 * speed) % ART_TAU;
    const R = 0.94;
    const blips = [];
    for (let i = 0; i < RADAR_BLIPS.length; i += 1) {
      const b = RADAR_BLIPS[i];
      const ang = b.a + t * b.drift;
      const bx = Math.cos(ang) * b.r;
      const by = Math.sin(ang) * b.r;
      let diff = (sweep - ang) % ART_TAU;
      if (diff < 0) diff += ART_TAU;
      // A blip flashes when the beam passes and fades over the next turn.
      blips.push({ x: bx, y: by, size: b.size, life: Math.exp(-diff * 1.35), diff });
    }
    const ringW = 0.030;
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const d = Math.sqrt(x * x + y * y);
        if (d > R + 0.02) continue;
        const theta = Math.atan2(y, x);
        let diff = (sweep - theta) % ART_TAU;
        if (diff < 0) diff += ART_TAU;
        const trail = Math.exp(-diff * 2.0);
        let lum = 0.035 + 0.56 * trail;
        let tier = -1;
        let ch = 0;
        // Range rings, outer rim and crosshair.
        if (Math.abs(d - 0.31) < ringW || Math.abs(d - 0.63) < ringW) { lum = Math.max(lum, 0.56); tier = 1; }
        if (Math.abs(d - R) < ringW * 1.3) { lum = Math.max(lum, 0.72); tier = 2; }
        if (Math.abs(x) < 0.022 && d < R) { lum = Math.max(lum, 0.22); tier = 1; }
        if (Math.abs(y) < 0.022 && d < R) { lum = Math.max(lum, 0.22); tier = 1; }
        // Spokes every 45 degrees pick up brightness under the trail.
        const spoke = Math.abs(((theta / (Math.PI / 4)) % 1 + 1) % 1 - 0.5);
        if (spoke < 0.035 && d > 0.05 && d < R) lum = Math.max(lum, 0.16 + 0.38 * trail);
        // Leading edge of the sweep.
        if (diff < 0.045 && d > 0.04) { lum = 1.0; tier = 3; }
        for (let i = 0; i < blips.length; i += 1) {
          const b = blips[i];
          const db = Math.sqrt((x - b.x) * (x - b.x) + (y - b.y) * (y - b.y));
          if (db < b.size) {
            const v = 0.28 + 0.72 * b.life;
            if (v >= lum) {
              lum = v;
              tier = b.life > 0.16 ? 3 : 1;
              ch = 43; // '+'
            }
          }
        }
        if (d < 0.045) { lum = 0.95; tier = 3; ch = 43; }
        fbPut(fb, col, row, lum, tier, ch);
      }
    }
  };

  // --- stars: Milky Way haze, drifting depth layers and twinkle ---------------

  const STAR_SEEDS = (() => {
    const rnd = seededRandom(1337);
    const list = [];
    for (let i = 0; i < 150; i += 1) {
      list.push({ x: rnd() * 2 - 1, y: rnd() * 2 - 1, z: 0.12 + 0.88 * rnd(), ph: rnd() * 10, tw: 0.5 + rnd() * 1.5 });
    }
    return list;
  })();

  ART_DRAW.stars = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const twinkle = clamp(modeParam(art, 'stars', 'twinkle', 1), 0.2, 2.0);
    const span = 2 * A + 0.3;
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        // Milky Way: a tilted band of fbm haze with dark dust lanes.
        const xn = x / Math.max(1, A);
        const bandY = 0.16 + xn * 0.42;
        const n = fbm2(x * 0.85 + 2.0, y * 1.45 + 7.0 + xn * 0.6, 3);
        const lane = smoothstep(0.42, 0.62, fbm2(x * 1.4 + 9.0, y * 2.0 + t * 0.008, 2));
        const band = Math.exp(-((y - bandY + 0.22 * (n - 0.5)) * (y - bandY + 0.22 * (n - 0.5))) / 0.085);
        let lum = 0.03 + 0.32 * band * (0.3 + 0.7 * n) * (1 - 0.55 * lane);
        lum += 0.035 * vnoise(x * 4.2 + t * 0.02, y * 4.2);
        if (band > 0.25 && lum > 0.10) fbPut(fb, col, row, lum, -1);
        else if (lum > 0.055) fbPut(fb, col, row, lum, -1);
      }
    }
    for (let i = 0; i < STAR_SEEDS.length; i += 1) {
      const s = STAR_SEEDS[i];
      let sx = (s.x - t * (0.006 + 0.022 * s.z)) % 2;
      if (sx < -1) sx += 2;
      const x = sx * A;
      const yy = s.y + Math.sin(t * 0.11 + s.ph) * 0.015;
      const col = artCol(fb, x);
      const row = artRow(fb, yy);
      const flick = 0.62 + 0.38 * Math.sin(t * (1.2 + 2.4 * s.tw) * twinkle + s.ph * 3);
      const lum = clamp((0.30 + 0.70 * s.z) * flick, 0, 1);
      if (s.z > 0.84 && lum > 0.62) fbAdd(fb, col, row, lum, 3, 43);
      else fbAdd(fb, col, row, lum, lum > 0.72 ? 3 : (lum > 0.45 ? 2 : 1), 0);
    }
  };

  // --- static: a fixed zone-plate and grid test card (never animates) ---------

  ART_DRAW.static = function (fb) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col) / Math.max(0.1, A);
        const r = Math.sqrt(x * x + y * y) / 1.02;
        const theta = Math.atan2(y, x);
        // Radial zone plate: rings tighten toward the edge, with spokes.
        const plate = 0.5 + 0.5 * Math.cos(r * r * 34 * Math.PI * 0.5 + Math.cos(theta * 8) * 0.9);
        let lum = 0.08 + 0.66 * Math.pow(plate, 1.35) * smoothstep(1.12, 0.35, r);
        let tier = -1;
        if (Math.abs(r - Math.round(r * 4) / 4) < 0.012 && r < 1) { lum = 0.36; tier = 1; }
        if (Math.abs(x) < 0.018 || Math.abs(y) < 0.018) { lum = 0.5; tier = 2; }
        if (r < 0.045) { lum = 0.95; tier = 3; }
        if (r > 1.02) lum = 0.045 + 0.03 * ((row & 1) === (col & 1) ? 1 : 0);
        fbPut(fb, col, row, lum, tier);
      }
    }
  };

  // --- matrix: cascading columns with flickering ramp glyphs and bright heads -

  ART_DRAW.matrix = function (fb, t, art) {
    const fall = clamp(modeParam(art, 'matrix', 'fall', 1), 0.2, 3);
    const cols = fb.cols, rows = fb.rows, levels = fb.levels;
    const headCh = fb.ramp[levels - 1].codePointAt(0) || 64;
    for (let c = 0; c < cols; c += 1) {
      const r1 = hash2(c, 17), r2 = hash2(c, 91), r3 = hash2(c, 211);
      if (r2 < 0.13) continue; // leave gaps so the pattern breathes
      const len = Math.max(4, Math.floor(rows * (0.30 + 0.52 * r3)));
      const speed = (0.55 + 0.85 * r1) * fall;
      const span = rows + len + 10;
      const pos = ((t * rows * 0.17 * speed + r2 * span * 7.0) % span) - len - 5;
      const headRow = Math.floor(pos);
      const tailRow = headRow - len;
      const top = Math.max(0, tailRow + 1);
      const bottom = Math.min(rows - 1, headRow);
      for (let row = top; row <= bottom; row += 1) {
        if (row === headRow) {
          fbPut(fb, c, row, 1, 3, headCh);
          continue;
        }
        const d = (headRow - row) / len;
        const step = Math.floor(t * 6 + r3 * 13);
        const flick = hash3(c, row, step);
        const lum = Math.pow(1 - d, 1.3) * (0.72 + 0.28 * flick);
        let idx = 1 + Math.floor(hash3(c + row * 3, step >> 1, r1 * 1000) * (levels - 1) * 0.999);
        if (idx >= levels) idx = levels - 1;
        const tier = d < 0.14 ? 2 : -1;
        fbPutRamp(fb, c, row, Math.max(0.12, lum), tier, idx);
      }
    }
  };

  // --- hyperspace: perspective star streaks accelerating from the centre ------

  const HYPER_SEEDS = (() => {
    const rnd = seededRandom(5150);
    const list = [];
    for (let i = 0; i < 210; i += 1) {
      list.push({ a: rnd() * ART_TAU, z: rnd(), sp: 0.55 + 0.75 * rnd() });
    }
    return list;
  })();

  ART_DRAW.hyperspace = function (fb, t, art) {
    const stretch = clamp(modeParam(art, 'hyperspace', 'stretch', 1), 0.4, 3.0);
    const R = Math.max(fb.pixAspect, 1) * 1.02;
    const c0 = artCol(fb, 0), r0 = artRow(fb, 0);
    for (let i = 0; i < HYPER_SEEDS.length; i += 1) {
      const s = HYPER_SEEDS[i];
      const z = (s.z + t * 0.11 * s.sp) % 1;
      const zPrev = Math.max(0, z - (0.028 + 0.05 * z) * stretch * s.sp);
      const rad = Math.pow(z, 1.9) * R;
      const radPrev = Math.pow(zPrev, 1.9) * R;
      const ca = Math.cos(s.a), sa = Math.sin(s.a);
      const lum = 0.24 + 0.76 * z;
      const tier = z > 0.62 ? 3 : (z > 0.3 ? 2 : 1);
      if (z < 0.045) {
        fbAdd(fb, c0 + Math.round((hash2(i, 3) - 0.5) * 2), r0, 0.5 + 0.4 * z, 2, 0);
        continue;
      }
      artLine(fb, ca * radPrev, sa * radPrev, ca * rad, sa * rad, lum * 0.55, lum, tier, 0, true);
    }
    fbPut(fb, c0, r0, 0.55, 2, 43);
  };

  // --- torus: SDF ray-marched torus with diffuse, specular and rim lighting ---

  ART_DRAW.torus = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const twist = clamp(modeParam(art, 'torus', 'twist', 1), 0.3, 2.5);
    const ay = t * 0.52 * twist;
    const ax = 0.62 + 0.32 * Math.sin(t * 0.27 * twist);
    const cy = Math.cos(ay), sy = Math.sin(ay);
    const cx = Math.cos(ax), sx = Math.sin(ax);
    // k sets the field of view: at the torus depth the frame is about 3.4
    // world units wide, so the R+r ring system fills most of the stage.
    const R = 1.0, r = 0.43, camZ = 4.3, k = 0.205;
    const lx = -0.48, ly = 0.66, lz = -0.58;
    const ll = artLen3(lx, ly, lz);
    const Lx = lx / ll, Ly = ly / ll, Lz = lz / ll;
    // Signed distance to the rotated, translated torus. Defined once per
    // frame (not per cell) so the ray loop allocates nothing; sqrt of the
    // sum of squares instead of Math.hypot, which is variadic and slow.
    const sdf = (x, y, z) => {
      const x1 = x * cy - z * sy;
      const z1 = x * sy + z * cy;
      const y2 = y * cx + z1 * sx;
      const z2 = -y * sx + z1 * cx;
      const a = Math.sqrt(x1 * x1 + z2 * z2) - R;
      return Math.sqrt(a * a + y2 * y2) - r;
    };
    // The torus is centred on the origin and, whatever its rotation, every
    // point of it (and every hit sample, which is within 0.008 of the
    // surface) lies inside the sphere of radius R + r around the origin. A
    // ray that has travelled past its exit point from the slightly larger
    // sphere of radius R + r + 0.06 is receding from that sphere, so none of
    // its later samples can be a hit: the march stops there. Rays that never
    // reach the sphere are skipped. This is only an early exit; every sample
    // that is still evaluated uses the identical arithmetic and the picture
    // is bit-for-bit the same.
    const boundR = R + r + 0.06;
    const bound2 = boundR * boundR;
    for (let row = 0; row < rows; row += 1) {
      const v = 1 - (row + 0.5) / rows * 2;
      const dyRow = v * k;
      for (let col = 0; col < cols; col += 1) {
        const u = ((col + 0.5) / cols * 2 - 1) * A;
        let dx = u * k, dy = dyRow, dz = 1.0;
        const dl = artLen3(dx, dy, dz);
        dx /= dl; dy /= dl; dz /= dl;
        let px = dx * 1.4, py = dy * 1.4, pz = -camZ + dz * 1.4;
        // Where the ray p + s*d leaves the bounding sphere (sExit), from its
        // closest approach tca to the origin.
        const tca = -(px * dx + py * dy + pz * dz);
        const disc = bound2 - (px * px + py * py + pz * pz - tca * tca);
        const sExit = tca > 0 ? tca + Math.sqrt(disc) : -1;
        if (disc < 0 || sExit < 0.045) continue;
        let hit = false;
        let travel = 0;
        let gone = 0;
        for (let i = 0; i < 64; i += 1) {
          px += dx * travel; py += dy * travel; pz += dz * travel;
          gone += travel;
          if (gone > sExit) break;
          // World -> local: inverse of Y rotation then X rotation.
          const x1 = px * cy - pz * sy;
          const z1 = px * sy + pz * cy;
          const y2 = py * cx + z1 * sx;
          const z2 = -py * sx + z1 * cx;
          const qa = Math.sqrt(x1 * x1 + z2 * z2) - R;
          const q = Math.sqrt(qa * qa + y2 * y2) - r;
          if (q < 0.008) { hit = true; break; }
          travel = Math.max(0.045, q * 0.55);
        }
        if (!hit) continue;
        // Normal from the local SDF gradient.
        const e = 0.02;
        let nx = sdf(px + e, py, pz) - sdf(px - e, py, pz);
        let ny = sdf(px, py + e, pz) - sdf(px, py - e, pz);
        let nz = sdf(px, py, pz + e) - sdf(px, py, pz - e);
        const nl = artLen3(nx, ny, nz) || 1;
        nx /= nl; ny /= nl; nz /= nl;
        // Point the normal toward the camera side for correct shading.
        if (nx * dx + ny * dy + nz * dz > 0) { nx = -nx; ny = -ny; nz = -nz; }
        const diff = Math.max(0, nx * Lx + ny * Ly + nz * Lz);
        // Blinn-Phong half vector with the camera along +z looking at -z.
        let hx = Lx - dx, hy = Ly - dy, hz = Lz - dz;
        const hl = artLen3(hx, hy, hz) || 1;
        hx /= hl; hy /= hl; hz /= hl;
        const spec = Math.pow(Math.max(0, nx * hx + ny * hy + nz * hz), 28);
        const rim = Math.pow(1 - Math.min(1, Math.max(0, -(nx * dx + ny * dy + nz * dz))), 2.4);
        const depth = 1 - Math.min(0.28, travel * 0.026);
        const lum = clamp((0.13 + 0.62 * diff + 0.62 * spec + 0.30 * rim) * depth, 0, 1);
        const tier = spec > 0.42 ? 3 : (spec > 0.12 ? 2 : -1);
        fbPut(fb, col, row, lum, tier);
      }
    }
  };

  // --- waves: layered swells with foam crests ---------------------------------

  ART_DRAW.waves = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const freq = clamp(modeParam(art, 'waves', 'frequency', 1), 0.3, 3.0);
    const layers = 7;
    const tops = Array.from({ length: layers }, () => new Int32Array(cols));
    for (let l = 0; l < layers; l += 1) {
      // Back layers sit higher and roll gently; front layers are lower,
      // larger and faster, so each swell peeks over the one behind it.
      const base = 0.58 - l * 0.245;
      const amp = 0.085 + 0.030 * l;
      const k1 = (1.55 + 0.30 * l) * freq;
      const k2 = (3.1 + 0.42 * l) * freq;
      const dir = l % 2 === 0 ? 1 : -1;
      for (let col = 0; col < cols; col += 1) {
        const u = cellX(fb, col) / Math.max(0.5, A);
        const w = amp * Math.sin(u * k1 + t * (0.62 + l * 0.075) * dir + l * 1.35)
          + amp * 0.38 * Math.sin(u * k2 - t * (0.95 + l * 0.09) * dir + l * 2.6)
          + amp * 0.22 * Math.sin(u * k1 * 0.5 + t * 0.33 + l * 0.8);
        tops[l][col] = Math.round(artRow(fb, base + w));
      }
    }
    // Paint from the back layer forward. Each layer fills downwards and the
    // next layer overwrites its lower part, leaving rolling bands whose shape
    // comes from the crest lines themselves.
    for (let l = 0; l < layers; l += 1) {
      const near = l / (layers - 1);
      const top = tops[l];
      for (let col = 0; col < cols; col += 1) {
        const r0 = top[col];
        if (r0 >= rows) continue;
        for (let row = Math.max(0, r0); row < rows; row += 1) {
          const depth = row - r0;
          const base = 0.20 - 0.10 * near;
          let lum = base + 0.36 * Math.exp(-depth * (0.42 + 0.10 * near));
          // A little foam grain on the face of the swell.
          lum += 0.10 * (vnoise(col * 0.45 + l * 13.0, row * 0.9 + l * 5.0 + t * 0.3) - 0.5);
          let tier = -1;
          if (depth === 0) {
            // Bright foam crest, with broken highlights where the crest is
            // steepest (a cheap stand-in for breaking surf).
            const steep = Math.abs(top[Math.min(cols - 1, col + 1)] - top[Math.max(0, col - 1)]);
            const foam = steep >= 2 || (col + l) % 5 !== 0;
            lum = foam ? (0.90 - 0.18 * near) : (0.58 - 0.10 * near);
            tier = foam ? (l >= layers - 3 ? 3 : 2) : 1;
          } else if (depth === 1 && l >= layers - 4) {
            lum = Math.max(lum, 0.60 - 0.08 * near);
            tier = 2;
          }
          fbPut(fb, col, row, clamp(lum, 0.04, 1), tier);
        }
      }
    }
  };

  // --- terrain: perspective flyover of a procedural heightfield ---------------

  ART_DRAW.terrain = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const rough = clamp(modeParam(art, 'terrain', 'roughness', 1), 0.2, 2.5);
    // Parallax mountain range: five ridgelines, far to near. Each skyline is
    // ridged noise sampled across the width at its own frequency, and its
    // local slope decides whether a face is lit (facing the light from the
    // upper left) or in shadow. Shading fades with distance below the crest,
    // snow caps on the highest peaks take the accent, and layers pan at
    // different speeds so the range travels past like a low flyover.
    const L = 5;
    const BASE = [0.42, 0.27, 0.11, -0.07, -0.28];
    const AMP = [0.30, 0.34, 0.38, 0.40, 0.36];
    const FREQ = [1.05, 1.45, 1.95, 2.55, 3.30];
    const PAN = [0.016, 0.030, 0.050, 0.078, 0.115];
    const FALL = [1.05, 0.85, 0.68, 0.55, 0.46];
    const GAIN = [0.44, 0.58, 0.74, 0.88, 1.00];
    const BODY = [0.10, 0.13, 0.16, 0.19, 0.225];
    const tops = Array.from({ length: L }, () => new Float32Array(cols));
    const lits = Array.from({ length: L }, () => new Float32Array(cols));
    const ar = Math.max(0.5, A);
    const K = 24 / (0.7 + 0.3 * rough);
    for (let l = 0; l < L; l += 1) {
      const f = FREQ[l] * (0.72 + 0.28 * rough);
      const amp = AMP[l] * (0.72 + 0.28 * rough);
      const dir = l % 2 === 0 ? 1 : -1;
      const off = l * 17.3 + 5.1;
      const top = tops[l];
      for (let col = 0; col < cols; col += 1) {
        const u = (col + 0.5) / cols * 2 - 1;
        const a = u * ar;
        const n = ridged2(a * f + t * PAN[l] * dir + off, off * 0.37 + t * 0.035, 4);
        top[col] = BASE[l] + amp * (0.10 + 0.90 * Math.pow(n, 1.15));
      }
      const lit = lits[l];
      for (let col = 0; col < cols; col += 1) {
        const c0 = Math.max(0, col - 2), c1 = Math.min(cols - 1, col + 2);
        const slope = (top[c1] - top[c0]) / Math.max(1, c1 - c0);
        lit[col] = clamp(0.5 + slope * K, 0, 1);
      }
    }
    // Moon and sky, drawn first so the peaks overlap the glow.
    const moonX = A * 0.58, moonY = 0.72, moonR = 0.135;
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const md = artLen2(x - moonX, y - moonY);
        if (md < moonR) { fbPut(fb, col, row, 0.86 + 0.14 * (1 - md / moonR), 2); continue; }
        if (md < moonR * 3.6) {
          const halo = 0.20 * Math.exp(-(md - moonR) * 7.0);
          if (halo > 0.035) { fbPut(fb, col, row, halo, 1); continue; }
        }
        if (hash3(col, row, 61) > 0.9965 && y > 0.35) { fbPut(fb, col, row, 0.45, 1, 43); continue; }
        const cloud = fbm2(x * 0.55 + t * 0.015, y * 3.4 + 9.0, 2);
        if (cloud > 0.70 && y > 0.30) fbPut(fb, col, row, 0.09 + 0.24 * (cloud - 0.70), 1);
      }
    }
    // Boundaries in rows for every layer and column.
    const rb = Array.from({ length: L }, () => new Int32Array(cols));
    const snowRows = Array.from({ length: L }, () => new Int32Array(cols));
    for (let col = 0; col < cols; col += 1) {
      let prev = -8;
      for (let l = 0; l < L; l += 1) {
        let r = Math.round(artRow(fb, clamp(tops[l][col], -1.2, 1.2)));
        if (r < prev + 1) r = prev + 1;
        prev = r;
        rb[l][col] = r;
        // Snow on the highest, sunlit stretches of each crest.
        const amp = AMP[l] * (0.72 + 0.28 * rough);
        const peak = (tops[l][col] - (BASE[l] + amp * 0.52)) / Math.max(0.05, amp * 0.48);
        snowRows[l][col] = (peak > 0.55 && lits[l][col] > 0.42) ? 1 + Math.floor((peak - 0.55) * 4.5) : 0;
      }
    }
    for (let col = 0; col < cols; col += 1) {
      // Which layer owns each row in this column; fill downward from its crest.
      for (let l = 0; l < L; l += 1) {
        const rTop = rb[l][col];
        const rEnd = l + 1 < L ? Math.min(rows, rb[l + 1][col]) : rows;
        const lit = lits[l][col];
        const snow = snowRows[l][col];
        const gain = GAIN[l];
        for (let row = Math.max(0, rTop); row < rEnd; row += 1) {
          const d = row - rTop;
          let lum, tier;
          if (row === rTop) {
            lum = 0.58 + 0.34 * lit;
            tier = lit > 0.35 ? 2 : 1;
          } else if (d <= snow) {
            // Snow cap: bright, accent-coloured, thinning to the shaded side.
            lum = 0.84 + 0.14 * lit - 0.05 * (d - 1);
            tier = 3;
          } else {
            // Facet light falling off below the crest, over a flat body tone.
            const shade = (0.10 + 0.50 * Math.pow(lit, 1.4)) * gain * Math.exp(-d * FALL[l]);
            const grain = 0.055 * (vnoise(col * 0.55 + l * 9.1, row * 0.85 + t * 0.15) - 0.5);
            lum = BODY[l] + shade + grain;
            tier = lum > 0.46 ? 2 : (lum > 0.24 ? 1 : 0);
          }
          fbPut(fb, col, row, clamp(lum, 0.03, 1), tier);
        }
      }
    }
  };

  // --- vortex: orbiting particles spiral into a glowing accretion ring --------

  ART_DRAW.vortex = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const twist = clamp(modeParam(art, 'vortex', 'twist', 1), 0.3, 2.5);
    const rmax = Math.min(A * 0.88, 1.92);
    const tiltY = 0.40 + 0.06 * Math.sin(t * 0.21);
    const roll = 0.20 * Math.sin(t * 0.13);
    const cr = Math.cos(roll), sr = Math.sin(roll);
    const mapPoint = (rn, th) => {
      const ex = rn * Math.cos(th) * rmax;
      const ey = rn * Math.sin(th) * rmax * tiltY;
      return [ex * cr - ey * sr, ex * sr + ey * cr];
    };
    // Spiral density arms: two broad logarithmic arms in the disk plane,
    // faded toward the rim so the galaxy blends into the dark stage.
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const ux = x * cr + y * sr;
        const uy = (-x * sr + y * cr) / tiltY;
        const rn = artLen2(ux, uy) / rmax;
        if (rn > 1.02 || rn < 0.055) continue;
        const th = Math.atan2(uy, ux);
        const arm = 0.5 + 0.5 * Math.cos(2 * (th - twist * 2.6 * Math.log(rn + 0.06)) + t * 0.35);
        const lum = 0.05 + 0.34 * Math.pow(arm, 2.0) * Math.exp(-rn * 1.05) * smoothstep(0.055, 0.14, rn);
        if (lum > 0.04) fbPut(fb, col, row, lum, arm > 0.82 ? 1 : -1);
      }
    }
    // Accretion flow: particles spiral inward, leaving short fading trails.
    const wrapR = 0.92;
    for (let i = 0; i < 620; i += 1) {
      const r0 = hash2(i, 7), a0 = hash2(i, 31) * ART_TAU, sp = 0.55 + 0.6 * hash2(i, 53);
      for (let k = 0; k < 4; k += 1) {
        const phase = r0 + t * 0.060 * sp - k * 0.0048;
        let rr = phase % wrapR;
        if (rr < 0.075) continue;
        const life = rr / wrapR;
        const th = a0 + twist * 2.3 * Math.log(rr * 5 + 1) + t * (1.0 / (0.22 + rr)) * 0.34 + k * 0.022;
        const p = mapPoint(rr, th);
        const lum = (0.40 + 0.55 * (1 - life)) * (1 - k * 0.18) * (1 - rr * 0.22);
        const tier = k === 0 ? (rr < 0.20 ? 3 : (rr < 0.46 ? 2 : 1)) : (rr < 0.28 && k === 1 ? 2 : 1);
        fbAdd(fb, artCol(fb, p[0]), artRow(fb, p[1]), lum, tier, 0);
      }
    }
    // Glowing accretion ring around a dark core.
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const ux = x * cr + y * sr;
        const uy = (-x * sr + y * cr) / tiltY;
        const rn = artLen2(ux, uy) / rmax;
        if (rn > 0.22) continue;
        if (rn < 0.052) { fbPut(fb, col, row, 0, -1); continue; }
        if (Math.abs(rn - 0.10) < 0.024) {
          fbAdd(fb, col, row, 0.94 + 0.06 * Math.sin(Math.atan2(uy, ux) * 6 + t * 2), 3, 0);
        } else if (rn < 0.185) {
          fbAdd(fb, col, row, 0.50 * (1 - (rn - 0.10) / 0.085), 2, 0);
        }
      }
    }
  };

  // --- rain: slanted depth streaks over a rooftop skyline and puddle ----------

  ART_DRAW.rain = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const slant = clamp(modeParam(art, 'rain', 'slant', 0.5), 0, 2);
    const yg = -0.66;
    const fk = fb.cols + 'x' + fb.rows + ':slant' + slant.toFixed(2);
    const st = stateFor('rain', fk, t, () => {
      const rnd = seededRandom(4242);
      const drops = [];
      const n = Math.round(cols * 1.6 + 24);
      for (let i = 0; i < n; i += 1) {
        const z = 0.25 + 0.75 * rnd();
        drops.push({ x: (rnd() * 2 - 1) * A * 1.08, y: rnd() * 2.2 - 1.05, z, len: 0.10 + 0.20 * rnd(), vy: 1.1 + 1.5 * z });
      }
      return { drops, rnd, ripples: [] };
    });
    const dt = clamp(t - st.lastT, 0, 0.12);
    st.lastT = t;
    const groundY = yg + 0.03;
    for (let i = 0; i < st.drops.length; i += 1) {
      const d = st.drops[i];
      d.x += (-0.10 - slant * 0.95 * d.z) * dt;
      d.y -= d.vy * dt * 0.85;
      if (d.y < groundY) {
        if (st.ripples.length < 26) st.ripples.push({ x: d.x, y: groundY - 0.02 - d.z * 0.16, age: 0, maxR: 0.14 + 0.22 * d.z });
        d.y = 1.02 + 0.10 * st.rnd();
        d.x = (st.rnd() * 2 - 1) * A * 1.05 + slant * 0.9;
        d.z = 0.25 + 0.75 * st.rnd();
        d.vy = 1.1 + 1.5 * d.z;
      }
    }
    for (let i = st.ripples.length - 1; i >= 0; i -= 1) {
      const rp = st.ripples[i];
      rp.age += dt;
      if (rp.age > 0.95) st.ripples.splice(i, 1);
    }
    // Skyline silhouette, then puddle and ripples.
    for (let col = 0; col < cols; col += 1) {
      const x = cellX(fb, col);
      const bn = Math.floor((x + A) / Math.max(0.3, A) * 5.0);
      const br = hash2(bn, 91);
      const insideBlock = Math.abs(((x + A) / Math.max(0.3, A) * 5.0) - bn - 0.5) < 0.36;
      let topY = yg + 0.10 + 0.20 * ridged2(x * 1.1 + 4.0, 2.0, 3);
      if (br > 0.35 && insideBlock) topY = yg + 0.09 + 0.44 * br;
      for (let row = 0; row < rows; row += 1) {
        const y = cellY(fb, row);
        if (y > yg) {
          if (y <= topY && y > yg) {
            let lum = 0.145 + 0.035 * (vnoise(col * 0.5 + 5.0, row * 0.9) - 0.5);
            let tier = 1;
            if (Math.abs(y - topY) < 0.045) { lum = 0.34; tier = 2; }
            // Lit windows on the blocky buildings.
            if (br > 0.35 && insideBlock && y < topY - 0.05) {
              const wx = Math.floor(((x + A) / Math.max(0.3, A) * 5.0 - bn) * 7);
              const wy = Math.floor((y - yg) / 0.075);
              if (hash2(bn * 31 + wx, wy) > 0.86) { lum = 0.66; tier = 2; }
            }
            fbPut(fb, col, row, lum, tier);
            continue;
          }
          // Faint stars / night sky gradient above the rooftops.
          if (y > 0.35) {
            let lum = 0.035 + 0.06 * smoothstep(0.35, 1.0, y);
            if (hash2(col, row + 99) > 0.985) { lum = 0.34; fbPut(fb, col, row, lum, 1, 43); } else fbPut(fb, col, row, lum, -1);
          }
        } else {
          // Wet ground: vertical reflections, sheen and ripple rings.
          let lum = 0.055 + 0.05 * vnoise(x * 2.2 + 7.0, y * 5.0 + t * 0.6) + 0.035 * smoothstep(yg, -1, y);
          let tier = -1, ch = 0;
          for (let i = 0; i < st.ripples.length; i += 1) {
            const rp = st.ripples[i];
            const dxr = x - rp.x;
            const dyr = (y - rp.y) / 0.55;
            const dist = Math.sqrt(dxr * dxr + dyr * dyr);
            const rad = 0.02 + (rp.maxR * rp.age) / 0.95;
            const fade = 1 - rp.age / 0.95;
            if (Math.abs(dist - rad) < 0.032) {
              lum = Math.max(lum, (0.38 + 0.32 * fade) * fade);
              tier = 2;
            } else if (dist < rad - 0.032 && rad - dist < 0.05) {
              lum = Math.max(lum, 0.16 * fade);
            }
          }
          fbPut(fb, col, row, lum, tier, ch);
        }
      }
    }
    // Rain streaks, front layers brighter.
    for (let i = 0; i < st.drops.length; i += 1) {
      const d = st.drops[i];
      const vx = -0.10 - slant * 0.95 * d.z;
      const len = d.len * 0.45;
      const lum = 0.22 + 0.62 * d.z;
      const tier = d.z > 0.8 ? 2 : 1;
      artLine(fb, d.x, d.y, d.x + vx * len, d.y + d.vy * 0.85 * len, lum * 0.4, lum, tier, 0, true);
    }
  };

  // --- fire: stateful heat diffusion, flame tongues and glowing core ----------

  ART_DRAW.fire = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const heat = clamp(modeParam(art, 'fire', 'heat', 1), 0.3, 2.0);
    const fk = cols + 'x' + rows + ':heat' + heat.toFixed(2);
    const st = stateFor('fire', fk, t, () => {
      const w = cols, h = rows;
      return { w, h, field: new Float32Array(w * h), acc: 0, tick: 0 };
    });
    const dt = clamp(t - st.lastT, 0, 0.12);
    st.lastT = t;
    st.acc += dt;
    const stepDt = 1 / 26;
    const w = st.w, h = st.h, F = st.field;
    let steps = 0;
    while (st.acc >= stepDt && steps < 3) {
      st.acc -= stepDt;
      steps += 1;
      st.tick += 1;
      // Hot bottom row: a broad bed with two travelling turbulence waves so
      // separate tongues lean and flicker as they rise.
      for (let x = 0; x < w; x += 1) {
        const u = (x + 0.5) / w * 2 - 1;
        const env = 0.42 + 0.58 * Math.pow(1 - Math.min(1, Math.abs(u)), 0.5);
        const lick = 0.66 + 0.34 * Math.sin(u * 11 + st.tick * 0.17) * Math.sin(u * 26 - st.tick * 0.10 + 1.3);
        const gust = 0.72 + 0.28 * hash3(x, st.tick, 3);
        F[(h - 1) * w + x] = clamp(env * lick * gust * (0.82 + 0.18 * heat), 0.15, 1);
      }
      const cool = 0.070 / (0.55 + 0.45 * heat);
      // Row-to-row transport strictly loses energy (weights sum below 1), so
      // the top of the field always falls to black and flames stay tongues.
      for (let y = h - 2; y >= 0; y -= 1) {
        for (let x = 0; x < w; x += 1) {
          const xl = x > 0 ? x - 1 : x;
          const xr = x < w - 1 ? x + 1 : x;
          const rowBelow = (y + 1) * w;
          const a = F[rowBelow + xl], b = F[rowBelow + x], c = F[rowBelow + xr];
          const d = y + 2 < h ? F[(y + 2) * w + x] : b;
          // More horizontal mixing than vertical carry keeps narrow tongues.
          const mixed = (a + c) * 0.26 + b * 0.38 + d * 0.10;
          const turb = 0.35 + 0.65 * hash3(x, y, st.tick);
          const v = mixed * (0.975 + 0.015 * Math.min(heat, 2)) - cool * turb;
          F[y * w + x] = v > 0 ? Math.min(1.1, v) : 0;
        }
      }
    }
    for (let y = 0; y < rows; y += 1) {
      for (let x = 0; x < w; x += 1) {
        const v = F[y * w + x];
        if (v < 0.03) continue;
        const lum = clamp(Math.pow(v, 0.9) * 1.05, 0, 1);
        const tier = v > 0.74 ? 3 : (v > 0.52 ? 2 : -1);
        fbPut(fb, x, y, lum, tier);
      }
    }
  };

  // --- plasma: smooth interference field with contour bands -------------------

  ART_DRAW.plasma = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const scale = clamp(modeParam(art, 'plasma', 'scale', 1), 0.3, 3.0);
    for (let row = 0; row < rows; row += 1) {
      const y = 1 - (row + 0.5) / rows * 2;
      for (let col = 0; col < cols; col += 1) {
        const x = (col + 0.5) / cols * 2 - 1;
        const r = Math.sqrt(x * x + y * y);
        const v = Math.sin(x * 3.1 * scale + t * 0.7)
          + Math.sin(y * 3.6 * scale - t * 0.9 + 1.3)
          + Math.sin((x + y) * 2.3 * scale + t * 0.5 + 2.1)
          + Math.sin(r * 6.2 * scale - t * 1.2 + 0.7)
          + 0.6 * Math.sin((x - y) * 4.1 * scale + t * 0.35);
        const val = clamp((v + 4.6) / 9.2, 0, 1);
        const band = Math.abs(fract(val * 7 + t * 0.06) - 0.5) * 2;
        let lum = 0.16 + 0.58 * val;
        let tier = -1;
        if (band > 0.86) {
          lum = Math.max(lum, 0.60 + 0.36 * val);
          tier = val > 0.62 ? 3 : 2;
        } else if (band > 0.72) {
          lum *= 0.72;
        }
        fbPut(fb, col, row, lum, tier);
      }
    }
  };
  // --- life: Conway's Game of Life with fading trails and reseeding -----------

  ART_DRAW.life = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const density = clamp(modeParam(art, 'life', 'density', 0.3), 0.1, 0.9);
    const fk = cols + 'x' + rows + ':d' + density.toFixed(2);
    const st = stateFor('life', fk, t, () => {
      const n = cols * rows;
      const cells = new Uint8Array(n);
      const next = new Uint8Array(n);
      const age = new Int16Array(n);
      const rnd = seededRandom(20260311);
      const s = { w: cols, h: rows, cells, next, age, rnd, acc: 0, gens: 0, stagnant: 0 };
      ART_LIFE_SEED(s, density);
      return s;
    });
    const dt = clamp(t - st.lastT, 0, 0.12);
    st.lastT = t;
    st.acc += dt;
    const stepDt = 0.16;
    let steps = 0;
    while (st.acc >= stepDt && steps < 3) {
      st.acc -= stepDt;
      steps += 1;
      const w = st.w, h = st.h, cells = st.cells, next = st.next, age = st.age;
      let pop = 0;
      let changed = 0;
      let hash = 0;
      for (let y = 0; y < h; y += 1) {
        const ym = y > 0 ? y - 1 : h - 1, yp = y < h - 1 ? y + 1 : 0;
        for (let x = 0; x < w; x += 1) {
          const xm = x > 0 ? x - 1 : w - 1, xp = x < w - 1 ? x + 1 : 0;
          const n = cells[ym * w + xm] + cells[ym * w + x] + cells[ym * w + xp]
            + cells[y * w + xm] + cells[y * w + xp]
            + cells[yp * w + xm] + cells[yp * w + x] + cells[yp * w + xp];
          const alive = cells[y * w + x] === 1;
          const born = alive ? (n === 2 || n === 3) : n === 3;
          next[y * w + x] = born ? 1 : 0;
          if (born) { pop += 1; hash = (hash * 31 + x * 7 + y * 13) | 0; }
          if (born !== alive) changed += 1;
        }
      }
      for (let i = 0; i < cells.length; i += 1) {
        if (next[i]) {
          age[i] = age[i] > 0 ? Math.min(80, age[i] + 1) : 1;
        } else if (age[i] > 0) {
          age[i] = -4;
        } else if (age[i] < 0) {
          age[i] += 1;
        }
      }
      st.cells = next;
      st.next = cells;
      st.gens += 1;
      if (changed < 6 || pop < 3) st.stagnant += 1; else st.stagnant = 0;
      if (st.stagnant > 10 || st.gens > 420 || pop === 0) {
        ART_LIFE_SEED(st, density);
        st.gens = 0;
        st.stagnant = 0;
      }
    }
    const w = st.w, h = st.h, cells = st.cells, age = st.age;
    for (let y = 0; y < h; y += 1) {
      for (let x = 0; x < w; x += 1) {
        const i = y * w + x;
        const a = age[i];
        if (cells[i]) {
          const lum = 0.72 + 0.28 * Math.min(1, a / 5);
          fbPut(fb, x, y, lum, a <= 2 ? 3 : 2);
        } else if (a < 0) {
          fbPut(fb, x, y, 0.42 * (-a / 4), 1);
        }
      }
    }
  };

  function ART_LIFE_SEED(st, density) {
    const n = st.w * st.h;
    const p = 0.055 + density * 0.36;
    for (let i = 0; i < n; i += 1) {
      st.cells[i] = st.rnd() < p ? 1 : 0;
      st.age[i] = st.cells[i] ? 1 : 0;
    }
    // A few classic seeds (a glider and a blinker block) keep the first
    // seconds recognisable even at low densities.
    const gy = Math.floor(st.h * 0.3), gx = Math.floor(st.w * 0.22);
    const glider = [[1, 0], [2, 1], [0, 2], [1, 2], [2, 2]];
    for (const g of glider) {
      const x = gx + g[0], y = gy + g[1];
      if (x < st.w && y < st.h) { st.cells[y * st.w + x] = 1; st.age[y * st.w + x] = 1; }
    }
  }

  // --- glitch: slice displacement, datamosh bands and signal noise ------------

  ART_DRAW.glitch = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const chaos = clamp(modeParam(art, 'glitch', 'chaos', 1), 0.2, 2.0);
    const tick = Math.floor(t * (2.4 + 1.4 * chaos));
    const frac = fract(t * (2.4 + 1.4 * chaos));
    // Base "broadcast" image: bars, blocks, diagonal tone and a horizon band.
    const base = (c, r) => {
      const u = (c + 0.5) / cols;
      const v = (r + 0.5) / rows;
      let b = 0.16 + 0.30 * (1 - v) + 0.12 * Math.sin(u * 13 + v * 5);
      const block = hash2(Math.floor(c / 5), Math.floor(r / 2) + 17);
      if (block > 0.56) b += 0.26 * (block - 0.56) / 0.44;
      const bar = Math.floor(u * 9);
      if (bar === 2 || bar === 5) b += 0.16;
      if (v > 0.70 && v < 0.78) b += 0.24;
      if (v > 0.82 && v < 0.86) b -= 0.18;
      const dial = Math.abs(c - cols * 0.5) < cols * 0.045;
      if (dial) b = Math.max(b, 0.78);
      if (Math.abs(r - Math.floor(rows * 0.5)) < 1 && u > 0.15 && u < 0.6) b = 0.86;
      return b;
    };
    for (let row = 0; row < rows; row += 1) {
      const bandH = 2 + (Math.floor(hash2(Math.floor(row / 2), 5) * 2) | 0);
      const band = Math.floor(row / bandH);
      const rnd = hash2(band, tick * 3 + 1);
      const active = rnd > 0.70 - 0.16 * chaos;
      let shift = 0;
      let drop = false;
      let invert = false;
      if (active) {
        const rnd2 = hash2(band, tick * 7 + 5);
        shift = Math.round((rnd2 - 0.5) * 2 * cols * 0.26 * Math.min(1.4, 0.55 + chaos * 0.45));
        drop = hash2(band, tick * 11 + 3) > 0.86;
        invert = hash2(band, tick * 13 + 9) > 0.80;
      }
      // A slow vertical tear travels down the stage.
      const tearRow = Math.floor(fract(t * (0.11 + 0.05 * chaos)) * (rows + 8)) - 4;
      const tear = Math.abs(row - tearRow) <= 1;
      if (tear) shift = Math.round(cols * 0.12 * Math.sin(t * 3.1 + row));
      const scan = (row & 1) === 0 ? 1.0 : 0.86;
      for (let col = 0; col < cols; col += 1) {
        let sc = ((col + shift) % cols + cols) % cols;
        let b = base(sc, row) * scan;
        let tier = -1, ch = 0;
        if (tear && hash2(col, tick) > 0.55) { b = 0.92; tier = 2; }
        if (drop) b = 0.04 + 0.05 * hash2(col, row + tick);
        else if (invert) { b = 1 - b; tier = -1; }
        const speck = hash3(sc, row, tick);
        if (!drop && speck > 0.972 - 0.035 * (chaos - 1)) {
          b = speck > 0.988 ? 0.98 : 0.08;
          tier = speck > 0.993 ? 3 : 2;
        }
        fbPut(fb, col, row, clamp(b, 0, 1), tier, ch);
      }
    }
  };

  // --- orbit: a glowing sun, tilted elliptical orbits, planets and moons -------

  const ORBIT_PLANETS = [
    { a: 0.17, r: 0.046, ph: 0.4, tone: 2, moon: false },
    { a: 0.27, r: 0.056, ph: 2.1, tone: 2, moon: false },
    { a: 0.40, r: 0.068, ph: 4.0, tone: 3, moon: true },
    { a: 0.58, r: 0.080, ph: 1.2, tone: 2, moon: true },
    { a: 0.78, r: 0.094, ph: 5.1, tone: 3, moon: false },
  ];

  ART_DRAW.orbit = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const tilt = clamp(modeParam(art, 'orbit', 'tilt', 1), 0.2, 2.0);
    const squash = clamp(0.34 * tilt, 0.08, 0.95);
    const roll = 0.16;
    const cr = Math.cos(roll), sr = Math.sin(roll);
    // The system fills most of the stage: the outermost orbit reaches about
    // 70% of the half-width and, at the default tilt, half of the half-height.
    const spanX = Math.min(A * 0.92, 1.88);
    const map = (a, th) => {
      const ex = Math.cos(th) * a * spanX;
      const ey = Math.sin(th) * a * spanX * squash;
      return [ex * cr - ey * sr, ex * sr + ey * cr];
    };
    // Background stars.
    for (let i = 0; i < 110; i += 1) {
      const sx = (hash2(i, 5) * 2 - 1) * A, sy = hash2(i, 9) * 2 - 1;
      const tw = 0.22 + 0.30 * (0.5 + 0.5 * Math.sin(t * (0.7 + hash2(i, 13)) + i));
      fbAdd(fb, artCol(fb, sx), artRow(fb, sy), tw, 1, 0);
    }
    for (let k = 0; k < ORBIT_PLANETS.length; k += 1) {
      const p = ORBIT_PLANETS[k];
      // Orbit path, drawn as a faint dotted ellipse.
      const steps = 220;
      for (let i = 0; i < steps; i += 1) {
        if (i % 2 === 0) continue;
        const q = map(p.a, (i / steps) * ART_TAU);
        fbAdd(fb, artCol(fb, q[0]), artRow(fb, q[1]), 0.24, 1, 0);
      }
      const speed = 1.15 / Math.pow(p.a / 0.2, 1.5);
      const th = p.ph + t * speed * 0.42;
      // Trail: previous positions fade behind the planet.
      for (let j = 12; j >= 1; j -= 1) {
        const q = map(p.a, th - j * 0.042);
        fbAdd(fb, artCol(fb, q[0]), artRow(fb, q[1]), 0.50 * (1 - j / 13), 2, 0);
      }
      const pos = map(p.a, th);
      const depth = (Math.sin(th) + 1) * 0.5;
      artDisc(fb, pos[0], pos[1], p.r * (0.85 + 0.25 * depth), 0.38, 0.96, p.tone);
      if (p.moon) {
        const mth = t * (1.6 / (0.4 + p.a)) + k * 2.1;
        const mx = pos[0] + Math.cos(mth) * (p.r + 0.085);
        const my = pos[1] + Math.sin(mth) * (p.r + 0.070) * 0.75;
        fbAdd(fb, artCol(fb, mx), artRow(fb, my), 0.86, 2, 0);
      }
    }
    // Sun: soft halo, bright disc and a few slow corona rays.
    const haloR = 0.44;
    const x0 = Math.floor(artCol(fb, -haloR)), x1 = Math.ceil(artCol(fb, haloR));
    const y0 = Math.floor(artRow(fb, haloR)), y1 = Math.ceil(artRow(fb, -haloR));
    for (let row = Math.max(0, y0); row <= Math.min(rows - 1, y1); row += 1) {
      for (let col = Math.max(0, x0); col <= Math.min(cols - 1, x1); col += 1) {
        const x = cellX(fb, col), y = cellY(fb, row);
        const d = artLen2(x, y);
        const th = Math.atan2(y, x);
        if (d < 0.145) {
          fbPut(fb, col, row, 0.9 + 0.1 * (1 - d / 0.145), 3);
        } else if (d < haloR) {
          const ray = 0.72 + 0.28 * Math.pow(Math.abs(Math.cos(th * 6 + t * 0.25)), 6);
          const v = 0.68 * Math.exp(-(d - 0.145) * 8.5) * ray;
          if (v > 0.035) fbAdd(fb, col, row, v, d < 0.24 ? 2 : -1, 0);
        }
      }
    }
  };

  // --- fractal: drifting, breathing Mandelbrot set with contour bands ---------

  ART_DRAW.fractal = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const zoom = clamp(modeParam(art, 'fractal', 'zoom', 1), 0.4, 2.0);
    // A half-height of roughly 0.9 keeps the whole set about 70% of the
    // frame width; zooming in shrinks that window and dives toward the
    // boundary. A slow breath keeps the silhouette alive.
    const span = 1.06 / (0.72 + 0.44 * zoom) * (1 + 0.07 * Math.sin(t * 0.11));
    const cx = -0.62 + 0.07 * Math.cos(t * 0.043) + 0.02 * Math.sin(t * 0.11);
    const cy = 0.02 + 0.06 * Math.sin(t * 0.057);
    const maxIter = Math.round(40 + zoom * 22);
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const cr = cx + x * span;
        const ci = cy + y * span;
        let zr = 0, zi = 0, i = 0;
        let zr2 = 0, zi2 = 0;
        while (i < maxIter && zr2 + zi2 <= 16) {
          zi = 2 * zr * zi + ci;
          zr = zr2 - zi2 + cr;
          zr2 = zr * zr;
          zi2 = zi * zi;
          i += 1;
        }
        if (i >= maxIter) {
          // Inside the set: nearly black, so the silhouette reads clearly.
          fbPut(fb, col, row, 0.03, 0);
          continue;
        }
        const mag = Math.sqrt(zr2 + zi2);
        const smooth = i + 1 - Math.log(Math.max(1e-9, Math.log(mag))) / Math.LN2;
        const f = smooth / maxIter;
        // Exterior is dim by default. Points that escape quickly (near the
        // bright outer region) get a soft glow, while slow-escaping contours
        // close to the boundary carry drifting accent bands.
        const glow = Math.exp(-i * 0.085);
        let lum = 0.055 + 0.24 * Math.pow(clamp(f * 1.7, 0, 1), 1.4) + 0.30 * glow;
        let tier = -1;
        const band = fract(smooth * 0.16 - t * 0.045);
        if (band < 0.16 && f < 0.55) {
          lum += 0.16 + 0.10 * glow;
          tier = 2;
        }
        if (i < 5) { lum = 0.95; tier = 3; }
        else if (glow > 0.55) { tier = 2; }
        fbPut(fb, col, row, clamp(lum, 0.03, 1), tier);
      }
    }
  };

  // --- tunnel: perspective rings and spokes rushing past ----------------------

  ART_DRAW.tunnel = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const depth = clamp(modeParam(art, 'tunnel', 'depth', 1), 0.3, 2.5);
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const r = Math.sqrt(x * x + y * y);
        if (r < 0.035) {
          fbPut(fb, col, row, 1, 3, 64);
          continue;
        }
        if (r > 1.08) continue;
        const th = Math.atan2(y, x);
        const z = 0.42 / (r + 0.055);
        const ringU = z * 1.55 * depth - t * (1.35 * Math.sqrt(depth));
        const ringF = fract(ringU);
        const ringId = Math.floor(ringU);
        const ringLine = ringF < 0.12;
        const spokeU = th / ART_TAU * 16 + z * 0.55 * depth + t * 0.22;
        const spokeF = fract(spokeU);
        const spokeLine = Math.min(spokeF, 1 - spokeF) < 0.075;
        const core = Math.exp(-r * 4.2);
        let lum = 0.06 + 0.26 * core + 0.08 * (1 - r);
        let tier = -1;
        const fade = clamp(1.25 - r * 0.85, 0.25, 1);
        if (ringLine) {
          lum = Math.max(lum, (0.52 + 0.30 * fade) * fade);
          tier = (ringId & 1) === 0 ? 3 : 2;
        }
        if (spokeLine && r > 0.09) {
          lum = Math.max(lum, (0.26 + 0.22 * fade) * fade);
          if (!ringLine) tier = 1;
        }
        if (ringLine && spokeLine) { lum = 0.98; tier = 3; }
        if (r < 0.17) { lum = Math.max(lum, 0.55 * (1 - r / 0.17) + 0.3); tier = 2; }
        fbPut(fb, col, row, clamp(lum, 0, 1), tier);
      }
    }
  };

  // --- aurora: raymarched-looking curtains built from vertical ray noise ------

  ART_DRAW.aurora = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const curtain = clamp(modeParam(art, 'aurora', 'curtain', 1), 0.3, 2.0);
    const groundY = -0.64;
    // Same picture, same expressions, fewer evaluations. Each curtain's
    // base position, hem and height depend only on x (or nothing), and the
    // bend and streak terms split into a y-only part and an x-only part.
    // Those parts are computed once per frame, row or column instead of once
    // per cell: the per-cell loop keeps only the terms that mix x and y.
    const baseX = [0, 0, 0];
    const hemCol = [new Float64Array(cols), new Float64Array(cols), new Float64Array(cols)];
    const heightCol = [new Float64Array(cols), new Float64Array(cols), new Float64Array(cols)];
    const bendRow1 = [0, 0, 0], bendRow2 = [0, 0, 0], streakRow = [0, 0, 0], halfRow = [0, 0, 0];
    for (let k = 0; k < 3; k += 1) {
      baseX[k] = (-0.64 + k * 0.64) * A + 0.10 * A * Math.sin(t * 0.07 + k * 2.0);
      const hem = hemCol[k], height = heightCol[k];
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        hem[col] = 0.02 + 0.17 * Math.sin(x * 1.45 + t * 0.27 + k * 2.2)
          + 0.07 * Math.sin(x * 3.3 - t * 0.19 + k * 0.9) - k * 0.05;
        height[col] = (0.92 + 0.10 * k)
          * (0.76 + 0.36 * fbm2(x * 1.1 + k * 5.0, t * 0.07 + k * 2.0, 2));
      }
    }
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      const skyLum = 0.03 + 0.055 * smoothstep(-0.6, 1, y);
      for (let k = 0; k < 3; k += 1) {
        halfRow[k] = (0.48 - 0.05 * k) * curtain
          * (0.72 + 0.46 * fbm2(y * 1.3 + k * 3.1, t * 0.10 + k, 2));
        bendRow1[k] = 0.34 * Math.sin(y * 1.9 + t * 0.22 + k * 1.9);
        bendRow2[k] = 0.13 * Math.sin(y * 4.1 - t * 0.31 + k * 2.3);
        streakRow[k] = 3.2 * Math.sin(y * 2.4 + t * 0.3 + k);
      }
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        // Night sky with a sky-glow gradient and a few hard stars.
        let lum = skyLum;
        let tier = -1, ch = 0;
        if (y > groundY + 0.12 && hash3(col, row, 77) > 0.988) {
          lum = 0.40 + 0.30 * hash2(col, row);
          tier = 1;
          ch = 43; // '+'
        }
        let best = 0, bestTier = -1;
        // Three hanging curtains. Each is a vertical sheet: its wall drifts
        // sideways as it rises, it hangs from an undulating lower hem, and
        // fine vertical streaks run through it.
        for (let k = 0; k < 3; k += 1) {
          const bendX = baseX[k] + bendRow1[k] + bendRow2[k];
          const dx = (x - bendX) / Math.max(0.08, halfRow[k]);
          if (Math.abs(dx) > 1.9) continue;
          const hem = hemCol[k][col];
          const height = heightCol[k][col];
          const v = (y - hem) / height;
          if (v <= 0 || v >= 1) continue;
          const env = Math.exp(-dx * dx * 2.0);
          const streak = 0.5 + 0.5 * Math.sin(x * (24 + k * 5)
            + streakRow[k] + t * 0.35 + k * 4.0);
          const fold = fbm2(x * 1.8 + t * 0.05 + k * 4.0, y * 1.2 + k * 2.0, 2);
          // Bright lower hem, fading upward into the dark sky.
          const fade = smoothstep(0, 0.07, v) * Math.pow(1 - v, 1.35);
          const val = env * fade * (0.30 + 0.70 * Math.pow(streak, 1.8)) * (0.55 + 0.65 * fold);
          if (val > best) {
            best = val;
            bestTier = (v < 0.30 && val > 0.34) ? 3 : (val > 0.18 ? 2 : 1);
          }
        }
        if (best > 0.025) {
          const aur = clamp(best * 1.9, 0, 1);
          if (aur > lum - 0.02) { lum = Math.max(lum, aur); tier = bestTier; ch = 0; }
        }
        fbPut(fb, col, row, lum, tier, ch);
      }
    }
    // Cold ridge silhouette across the bottom.
    for (let col = 0; col < cols; col += 1) {
      const x = cellX(fb, col);
      const topY = groundY + 0.11 * ridged2(x * 1.2 + 3.0, 6.0, 3) + 0.05 * ridged2(x * 3.1 + 8.0, 2.0, 2);
      const topRow = artRow(fb, topY);
      for (let row = Math.max(0, topRow); row < rows; row += 1) {
        const grain = vnoise(col * 0.5 + 1.0, row * 0.8) - 0.5;
        let lum = 0.045 + 0.05 * grain;
        let tier = 1;
        if (row === topRow) { lum = 0.32; tier = 2; }
        fbPut(fb, col, row, clamp(lum, 0.02, 1), tier);
      }
    }
  };

  // --- moire: two drifting ring gratings and a rotating line grating ----------

  ART_DRAW.moire = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const k = clamp(modeParam(art, 'moire', 'interference', 1), 0.3, 2.0);
    const freq = 30 * k;
    const c1x = A * 0.30 * Math.cos(t * 0.23), c1y = 0.28 * Math.sin(t * 0.31);
    const c2x = -A * 0.30 * Math.cos(t * 0.19 + 0.8), c2y = -0.28 * Math.sin(t * 0.27 + 1.3);
    const ga = t * 0.11 + 0.5;
    const gx = Math.cos(ga) * 22 * k, gy = Math.sin(ga) * 22 * k;
    const r0 = Math.sqrt(A * A + 1) * 1.1;
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const d1 = artLen2(x - c1x, y - c1y);
        const d2 = artLen2(x - c2x, y - c2y);
        // Soft radial envelope keeps the corners quiet.
        const env = smoothstep(r0, 0.35, artLen2(x, y));
        const g1 = Math.cos(d1 * freq + t * 0.4);
        const g2 = Math.cos(d2 * freq - t * 0.3);
        const g3 = Math.cos(x * gx + y * gy + t * 0.5);
        const v = (g1 * 0.44 + g2 * 0.44 + g3 * 0.24);
        let lum = smoothstep(-0.55, 0.75, v) * (0.35 + 0.65 * env);
        let tier = -1;
        const node = Math.abs(g1 + g2);
        if (node > 1.72 && env > 0.25) { lum = Math.min(1, lum + 0.28); tier = 2; }
        if (lum > 0.80 && env > 0.4) tier = 3;
        fbPut(fb, col, row, lum * 0.94, tier);
      }
    }
  };

  // --- wireframe: rotating nested solids with depth-shaded edges --------------

  const WIRE_SOLIDS = (() => {
    const phi = (1 + Math.sqrt(5)) / 2;
    const ico = [];
    for (const s1 of [-1, 1]) for (const s2 of [-1, 1]) {
      ico.push([0, s1, s2 * phi], [s1, s2 * phi, 0], [s2 * phi, 0, s1]);
    }
    const build = (verts, radius) => {
      const n = Math.hypot(verts[0][0], verts[0][1], verts[0][2]) || 1;
      const v = verts.map((p) => [p[0] / n * radius, p[1] / n * radius, p[2] / n * radius]);
      let min = Infinity;
      for (let i = 0; i < v.length; i += 1) for (let j = i + 1; j < v.length; j += 1) {
        const d = Math.hypot(v[i][0] - v[j][0], v[i][1] - v[j][1], v[i][2] - v[j][2]);
        if (d < min) min = d;
      }
      const edges = [];
      for (let i = 0; i < v.length; i += 1) for (let j = i + 1; j < v.length; j += 1) {
        const d = Math.hypot(v[i][0] - v[j][0], v[i][1] - v[j][1], v[i][2] - v[j][2]);
        if (d < min * 1.08) edges.push([i, j]);
      }
      return { r: radius, verts: v, edges };
    };
    return [
      build(ico, 1.22),
      build([[1, 1, 1], [1, 1, -1], [1, -1, 1], [1, -1, -1], [-1, 1, 1], [-1, 1, -1], [-1, -1, 1], [-1, -1, -1]], 0.86),
      build([[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]], 0.52),
    ];
  })();

  ART_DRAW.wireframe = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const count = clamp(Math.round(modeParam(art, 'wireframe', 'solids', 2)), 1, 3);
    const camF = 3.4, scale = Math.min(0.78, 0.84 / Math.max(1, A * 0.9));
    const allEdges = [];
    const allVerts = [];
    for (let s = 0; s < count; s += 1) {
      const solid = WIRE_SOLIDS[s];
      const ax = t * (0.42 + s * 0.17) + s * 0.9;
      const ay = t * (0.55 - s * 0.11) + s * 1.7;
      const az = t * (0.21 + s * 0.07);
      const cx = Math.cos(ax), sx = Math.sin(ax), cy = Math.cos(ay), sy = Math.sin(ay), cz = Math.cos(az), sz = Math.sin(az);
      const proj = solid.verts.map((p) => {
        // Rotate X, then Y, then Z.
        let y1 = p[1] * cx - p[2] * sx, z1 = p[1] * sx + p[2] * cx;
        let x2 = p[0] * cy + z1 * sy, z2 = -p[0] * sy + z1 * cy;
        let x3 = x2 * cz - y1 * sz, y3 = x2 * sz + y1 * cz;
        const z = z2;
        const pf = camF / (camF - z);
        return [x3 * pf * scale * 1.28, y3 * pf * scale * 1.2, z];
      });
      for (const e of solid.edges) {
        const a = proj[e[0]], b = proj[e[1]];
        allEdges.push({ a, b, z: (a[2] + b[2]) / 2, s });
      }
      for (let i = 0; i < proj.length; i += 1) allVerts.push({ p: proj[i], s });
    }
    allEdges.sort((e1, e2) => e1.z - e2.z);
    for (const e of allEdges) {
      const depth = clamp((e.z + 1.25) / 2.5, 0, 1);
      const lum = 0.17 + 0.62 * depth;
      const tier = depth > 0.62 ? 3 : (depth > 0.32 ? 2 : 1);
      // Back edges (far from the camera) are dimmer and dashed.
      if (depth < 0.28) {
        const segs = 7;
        for (let i = 0; i < segs; i += 2) {
          const f0 = i / segs, f1 = (i + 1) / segs;
          artLine(fb, e.a[0] + (e.b[0] - e.a[0]) * f0, e.a[1] + (e.b[1] - e.a[1]) * f0,
            e.a[0] + (e.b[0] - e.a[0]) * f1, e.a[1] + (e.b[1] - e.a[1]) * f1, lum, lum, tier, 0, true);
        }
      } else {
        artLine(fb, e.a[0], e.a[1], e.b[0], e.b[1], lum, lum, tier, 0, true);
      }
    }
    for (const v of allVerts) {
      const depth = clamp((v.p[2] + 1.25) / 2.5, 0, 1);
      fbAdd(fb, artCol(fb, v.p[0]), artRow(fb, v.p[1]), 0.42 + 0.58 * depth, depth > 0.4 ? 3 : 2, 43);
    }
  };

  // --- sphere: ray-traced glossy spheres floating over a perspective grid -----

  // Rest positions chosen in projected screen space for count = 4; the two
  // extra seeds fill gaps when the count is raised.
  const SPHERE_SEEDS = [
    { r: 0.50, ox: -1.45, oy: 0.14, oz: 2.5, ph: 0.3, sp: 0.70 },
    { r: 0.36, ox: -0.42, oy: 1.21, oz: 3.6, ph: 1.9, sp: 0.90 },
    { r: 0.56, ox: 0.36, oy: -0.02, oz: 2.2, ph: 3.4, sp: 0.62 },
    { r: 0.42, ox: 1.84, oy: 0.33, oz: 3.0, ph: 4.6, sp: 1.00 },
    { r: 0.36, ox: 1.77, oy: 0.58, oz: 4.0, ph: 5.5, sp: 0.80 },
    { r: 0.38, ox: -1.24, oy: 0.58, oz: 2.8, ph: 2.7, sp: 1.10 },
  ];

  ART_DRAW.sphere = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const count = clamp(Math.round(modeParam(art, 'sphere', 'count', 4)), 2, 6);
    const horizonY = 0.02;
    // Perspective floor: bright rails converging on a vanishing point, with
    // receding cross lines that scroll toward the viewer. Empty cells stay
    // black so the spheres are not competing with a field of dots.
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      if (y > horizonY) continue;
      const dy = horizonY - y;
      const wz = 1.1 / (dy + 0.06);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const wx = x * wz;
        const zfrac = fract(wz * 0.6 - t * 0.65);
        const xfrac = fract(wx * 0.7);
        const zline = Math.abs(zfrac - 0.5);
        const xline = Math.abs(xfrac - 0.5);
        const fade = clamp(dy * 3.2, 0, 1) * clamp(wz * 0.4, 0.25, 1);
        if (zline > 0.44 || xline > 0.45) {
          let lum = (0.26 + 0.20 * fade) * fade;
          let tier = 1;
          if (zline > 0.474 && xline > 0.474) { lum = 0.62 * fade; tier = 2; }
          fbPut(fb, col, row, clamp(lum, 0, 1), tier);
        } else if (xfrac < 0.02 || xfrac > 0.98) {
          fbPut(fb, col, row, 0.05, 0);
        }
      }
    }
    // Horizon glow separating floor from sky.
    const hr = Math.floor(artRow(fb, horizonY));
    for (let col = 0; col < cols; col += 1) fbAdd(fb, col, hr, 0.20, 1, 0);
    // Glossy spheres: analytic perspective projection of each centre and a
    // round disc in pixel-proportionate screen space (x in [-A, A], y in
    // [-1, 1]), shaded with diffuse, wrap, specular, rim and bounce terms.
    const F = 2.15;
    const spheres = [];
    for (let i = 0; i < count; i += 1) {
      const seed = SPHERE_SEEDS[i];
      const wx = seed.ox + 0.42 * Math.sin(t * 0.23 * seed.sp + seed.ph);
      const wy = seed.oy + 0.20 * Math.sin(t * 0.31 * seed.sp + seed.ph * 1.7);
      const wz = seed.oz + 0.45 * Math.sin(t * 0.19 * seed.sp + seed.ph * 0.6);
      spheres.push({
        x: wx * F / wz,
        y: wy * F / wz,
        R: seed.r * F / wz,
        z: wz,
        ph: seed.ph,
      });
    }
    spheres.sort((p, q) => q.z - p.z);
    const L = norm3([-0.50, 0.64, 0.58]);
    const Hv = norm3([L[0], L[1], L[2] + 1]);
    for (let si = 0; si < spheres.length; si += 1) {
      const sp = spheres[si];
      const c0 = Math.max(0, Math.floor(artCol(fb, sp.x - sp.R)));
      const c1 = Math.min(cols - 1, Math.ceil(artCol(fb, sp.x + sp.R)));
      const r0 = Math.max(0, Math.floor(artRow(fb, sp.y + sp.R)));
      const r1 = Math.min(rows - 1, Math.ceil(artRow(fb, sp.y - sp.R)));
      for (let row = r0; row <= r1; row += 1) {
        const y = cellY(fb, row);
        for (let col = c0; col <= c1; col += 1) {
          const x = cellX(fb, col);
          const nx = (x - sp.x) / sp.R;
          const ny = (y - sp.y) / sp.R;
          const d2 = nx * nx + ny * ny;
          if (d2 > 1) continue;
          const nz = Math.sqrt(1 - d2);
          const nl = nx * L[0] + ny * L[1] + nz * L[2];
          const diff = Math.max(0, nl);
          const wrap = clamp((nl + 0.22) / 1.22, 0, 1);
          const nh = Math.max(0, nx * Hv[0] + ny * Hv[1] + nz * Hv[2]);
          const sharp = Math.pow(nh, 44);
          const soft = Math.pow(nh, 7);
          const rim = Math.pow(1 - nz, 2.2);
          const bounce = Math.max(0, -ny) * 0.14 * smoothstep(0.0, 0.45, sp.y);
          const band = 0.5 + 0.5 * Math.sin(ny * 4.5 + nx * 2.0 + t * 0.7 + sp.ph);
          const lum = clamp(
            0.085 + 0.50 * diff + 0.16 * wrap * (0.55 + 0.45 * band)
            + 0.68 * sharp + 0.20 * soft + 0.30 * rim + bounce, 0, 1);
          const tier = sharp > 0.34 ? 3 : (sharp > 0.07 || rim > 0.62 ? 2 : -1);
          fbPut(fb, col, row, lum, tier);
        }
      }
    }
  };

  // --- ocean: perspective swell field with a low sun and a shimmering path ----

  ART_DRAW.ocean = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const swell = clamp(modeParam(art, 'ocean', 'swell', 1), 0.3, 2.0);
    const horizonY = 0.08;
    const sunX = 0, sunY = horizonY + 0.22, sunR = 0.135;
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        if (y > horizonY) {
          // Sky: dusk gradient, thin cloud streaks, sun disc with halo.
          let lum = 0.055 + 0.16 * smoothstep(horizonY, 1, y);
          const cloud = fbm2(x * 0.8 + t * 0.012, y * 4.0 + 2.0, 2);
          lum += 0.14 * smoothstep(0.52, 0.8, cloud) * smoothstep(horizonY + 0.1, horizonY + 0.65, y);
          const dx = x - sunX, dy = y - sunY;
          const d = artLen2(dx, dy);
          let tier = -1;
          if (d < sunR) { lum = 0.94 + 0.06 * (1 - d / sunR); tier = 3; }
          else if (d < sunR * 5) { lum += 0.34 * Math.exp(-(d - sunR) * 4.2); if (lum > 0.5) tier = 2; }
          fbPut(fb, col, row, clamp(lum, 0, 1), tier);
          continue;
        }
        // Sea: map the screen back onto a moving plane of swells.
        const dy = horizonY - y;
        const dist = 0.95 / (dy + 0.055);
        const wx = x * dist * 0.9;
        const wz = dist * 0.82 + t * 1.5 * swell;
        const h = 0.5
          + 0.30 * Math.sin(wx * 1.25 * swell + wz * 0.62 + t * 0.6)
          + 0.21 * Math.sin(wx * 0.64 * swell - wz * 1.25 - t * 0.85)
          + 0.38 * (fbm2(wx * 0.55 + 4.0, wz * 0.52, 2) - 0.5);
        const far = Math.exp(-dist * 0.085);
        let lum = (0.075 + 0.44 * h) * (0.66 + 0.42 * far);
        let tier = -1;
        // Foam on swell crests: bright, and accented on the tallest peaks.
        if (h > 0.72) {
          lum = Math.max(lum, 0.68 + 0.32 * (h - 0.72) / 0.28);
          tier = h > 0.86 ? 3 : 2;
        }
        // Glitter path below the sun.
        const glintBand = Math.exp(-((x - sunX) * (x - sunX)) / (0.028 + 0.060 * dist * 0.2));
        const spark = Math.pow(Math.max(0, Math.sin(wz * 3.1 + h * 9.0 + t * 2.2)), 5);
        if (glintBand > 0.12 && spark > 0.10) {
          const g = glintBand * spark * (0.35 + 0.65 * far);
          if (g > 0.05) {
            lum = Math.max(lum, 0.58 + 0.42 * clamp(g * 1.5, 0, 1));
            tier = g > 0.34 ? 3 : 2;
          }
        }
        fbPut(fb, col, row, clamp(lum, 0, 1), tier);
      }
    }
  };

  // --- city: layered skyline with lit windows and a harbour reflection --------

  ART_DRAW.city = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const hscale = clamp(modeParam(art, 'city', 'height', 1), 0.4, 1.8);
    const waterY = -0.62;
    const BW = [4.6, 7.4, 11.0];              // block width in grid columns
    const BASE = [waterY + 0.10, waterY, waterY - 0.10];
    const HGT = [0.68, 0.88, 1.08];          // far-to-near height scale
    const FLOOR = [0.058, 0.072, 0.092];     // floor height (world units)
    const SPLIT = [4, 5, 6];                 // window bays per block
    // Precompute the roof height of every block in each of the three layers.
    const stacks = [];
    for (let l = 0; l < 3; l += 1) {
      const n = Math.ceil(cols / BW[l]) + 6;
      const tops = new Float32Array(n);
      for (let b = 0; b < n; b += 1) {
        const rnd = hash2(b, 41 + l * 17);
        tops[b] = rnd < 0.10 ? -9 : BASE[l] + (0.16 + 0.82 * Math.pow(rnd, 1.25)) * hscale * HGT[l];
      }
      stacks.push(tops);
    }
    // Sample the skyline at (u, y). Returns null when no building covers it;
    // otherwise { lum, tier, lit, l } for the nearest layer that does.
    const sample = (u, y) => {
      for (let l = 2; l >= 0; l -= 1) {
        const s = u / BW[l] + l * 13.0;
        const bi = Math.floor(s);
        const fr = s - bi;
        const tops = stacks[l];
        const top = tops[((bi % tops.length) + tops.length) % tops.length];
        if (fr < 0.10 || fr > 0.96 || top < BASE[l] || y > top || y <= BASE[l]) continue;
        const fy = (y - BASE[l]) / FLOOR[l];
        const floorI = Math.floor(fy);
        const fpart = fy - floorI;
        const fx = Math.floor(fr * SPLIT[l]);
        const litRoll = hash2(bi * 131 + l * 7 + fx, floorI * 17 + l * 3);
        // Window panes sit in the upper part of each floor, inset from the
        // block edges so a wall margin frames them.
        const pane = fx >= 1 && fx < SPLIT[l] - 1 && fpart > 0.30 && fpart < 0.86;
        const lit = pane && litRoll > 0.42;
        if (y > top - 0.032) return { lum: [0.46, 0.58, 0.72][l], tier: l === 2 ? 2 : 1, lit: false, l };
        if (lit) {
          return {
            lum: [0.84, 0.90, 0.96][l],
            tier: (l === 2 || (l === 1 && litRoll > 0.76)) ? 3 : 2,
            lit: true,
            l,
          };
        }
        return { lum: [0.17, 0.23, 0.31][l], tier: l === 2 ? 1 : 0, lit: false, l };
      }
      return null;
    };
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const u = (x + A) / (2 * A) * cols;
        if (y > waterY) {
          // Night sky: left dark except for stars, the moon and its halo.
          const skyT = clamp((y - waterY) / (1 - waterY), 0, 1);
          let lum = 0, tier = -1, ch = 0, drawn = false;
          const mx = -A * 0.55, my = 0.70, mr = 0.115;
          const md = artLen2(x - mx, y - my);
          if (md < mr) { lum = 0.9 + 0.1 * (1 - md / mr); tier = 3; drawn = true; }
          else if (md < mr * 3.2) {
            const halo = 0.17 * Math.exp(-(md - mr) * 7.5);
            if (halo > 0.035) { lum = halo; tier = 1; drawn = true; }
          }
          if (!drawn && hash3(col, row, 51) > 0.9935 && skyT > 0.30) { lum = 0.5; tier = 1; ch = 43; drawn = true; }
          if (!drawn) {
            const s = sample(u, y);
            if (s) { lum = s.lum; tier = s.tier; drawn = true; }
          }
          if (drawn) fbPut(fb, col, row, clamp(lum, 0, 1), tier, ch);
          continue;
        }
        // Harbour water: dark ripples plus a shimmering mirrored skyline.
        const wy = waterY - y;
        const wob = Math.sin(wy * 34 - t * 2.4 + Math.sin(x * 3.6 + t * 0.6) * 2.2) * 0.020;
        let lum = 0.022 + 0.028 * (0.5 + 0.5 * Math.sin(wy * 52 + t * 1.8 + x * 2.2));
        let tier = -1;
        if (wy < 0.022) lum += 0.10; // bright waterline
        const yy = waterY + wy * 0.92 + 0.02 + wob;
        const s = sample(u + wob * 0.6, yy);
        if (s) {
          const shimmer = 0.62 + 0.38 * Math.sin(wy * 60 - t * 3.0 + x * 4.0);
          if (s.lit) {
            lum = Math.max(lum, (0.38 + 0.52 * shimmer) * (1 - wy * 0.55));
            tier = shimmer > 0.25 ? (s.l === 2 ? 3 : 2) : 1;
          } else {
            lum = Math.max(lum, (0.055 + 0.05 * shimmer) * (1 - wy * 0.5));
            tier = 1;
          }
        }
        if (lum > 0.012) fbPut(fb, col, row, clamp(lum, 0, 1), tier);
      }
    }
  };

  // --- pipes: stateful box-drawing pipes that turn, wrap and multiply ---------

  const PIPE_CHARS = { h: 0x2500, v: 0x2502, r: 0x250c, l: 0x2510, br: 0x2514, bl: 0x2518, vr: 0x251c, vl: 0x2524, hd: 0x252c, hu: 0x2534, x: 0x253c, e: 0x2500 };
  const PIPE_ASCII = { h: 45, v: 124, r: 43, l: 43, br: 43, bl: 43, vr: 43, vl: 43, hd: 43, hu: 43, x: 43, e: 45 };

  ART_DRAW.pipes = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows;
    const count = clamp(Math.round(modeParam(art, 'pipes', 'count', 3)), 1, 6);
    const turns = clamp(modeParam(art, 'pipes', 'turns', 0.28), 0.05, 0.55);
    const fk = cols + 'x' + rows + ':n' + count + ':t' + turns.toFixed(2);
    const st = stateFor('pipes', fk, t, () => {
      const rnd = seededRandom(7107);
      const pipes = [];
      for (let i = 0; i < count; i += 1) {
        pipes.push({
          x: Math.floor(rnd() * cols), y: Math.floor(rnd() * rows),
          dx: rnd() < 0.5 ? -1 : 1, dy: 0,
          color: i % 4, // 0 dim, 1 mid, 2 bright, 3 accent
          wait: i * 2,
          hist: [],
        });
      }
      return { pipes, rnd, grid: new Uint16Array(cols * rows), color: new Int8Array(cols * rows).fill(-1), queue: [], acc: 0, cw: cols, ch: rows };
    });
    const dt = clamp(t - st.lastT, 0, 0.12);
    st.lastT = t;
    st.acc += dt;
    const stepDt = 0.055;
    const dirs = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    let steps = 0;
    while (st.acc >= stepDt && steps < 4) {
      st.acc -= stepDt;
      steps += 1;
      // Split any pipe that has painted a long enough run, up to the cap.
      for (let i = st.pipes.length - 1; i >= 0; i -= 1) {
        const p = st.pipes[i];
        if (p.hist.length > 8 && st.pipes.length < count && st.rnd() < 0.07) {
          // Spawn a new pipe at a perpendicular heading from the current cell.
          const nd = st.rnd() < 0.5 ? [p.dy, p.dx] : [-p.dy, -p.dx];
          st.pipes.push({ x: p.x, y: p.y, dx: nd[0], dy: nd[1], color: Math.floor(st.rnd() * 4), wait: 1, hist: [] });
        }
      }
      for (let i = 0; i < st.pipes.length; i += 1) {
        const p = st.pipes[i];
        if (p.wait > 0) { p.wait -= 1; continue; }
        // Random U-turn avoidance: turning to the opposite heading would
        // overlap the previous cell, so choose among forward / left / right.
        let ndx = p.dx, ndy = p.dy;
        if (st.rnd() < turns) {
          const left = [p.dy, p.dx];
          const right = [-p.dy, -p.dx];
          if (st.rnd() < 0.5) { ndx = left[0]; ndy = left[1]; } else { ndx = right[0]; ndy = right[1]; }
          // Record the corner glyph at the current cell.
          let corner = 'x';
          if (p.dx === 1 && ndy === 1) corner = 'r';
          else if (p.dx === 1 && ndy === -1) corner = 'bl';
          else if (p.dx === -1 && ndy === 1) corner = 'l';
          else if (p.dx === -1 && ndy === -1) corner = 'br';
          else if (p.dy === 1 && ndx === 1) corner = 'br';
          else if (p.dy === 1 && ndx === -1) corner = 'bl';
          else if (p.dy === -1 && ndx === 1) corner = 'r';
          else if (p.dy === -1 && ndx === -1) corner = 'l';
          st.grid[p.y * st.cw + p.x] = PIPE_CHARS[corner];
          st.color[p.y * st.cw + p.x] = p.color;
          p.dx = ndx; p.dy = ndy;
        }
        p.x += p.dx; p.y += p.dy;
        if (p.x < 0 || p.y < 0 || p.x >= st.cw || p.y >= st.ch) {
          // Wrap around to the opposite edge in the current direction of travel.
          if (p.x < 0) p.x = st.cw - 1; else if (p.x >= st.cw) p.x = 0;
          if (p.y < 0) p.y = st.ch - 1; else if (p.y >= st.ch) p.y = 0;
        }
        p.hist.push([p.x, p.y]);
        if (p.hist.length > 14) p.hist.shift();
        st.grid[p.y * st.cw + p.x] = Math.abs(p.dx) > 0 ? PIPE_CHARS.h : PIPE_CHARS.v;
        st.color[p.y * st.cw + p.x] = p.color;
      }
    }
    // Draw the persistent pipe grid, then the moving heads on top.
    for (let row = 0; row < rows; row += 1) {
      for (let col = 0; col < cols; col += 1) {
        const g = st.grid[row * st.cw + col];
        if (!g) continue;
        const c = st.color[row * st.cw + col];
        const lum = [0.34, 0.5, 0.72, 0.9][c < 0 ? 0 : c];
        const tier = c === 3 ? 3 : (c === 2 ? 2 : (c === 1 ? 1 : -1));
        fbPut(fb, col, row, lum, tier, g);
      }
    }
    for (let i = 0; i < st.pipes.length; i += 1) {
      const p = st.pipes[i];
      const ch = Math.abs(p.dx) > 0 ? PIPE_CHARS.h : PIPE_CHARS.v;
      fbPut(fb, p.x, p.y, 0.96, p.color === 3 ? 3 : 2, ch);
      // A soft glowing nose just ahead of the head.
      const nx = p.x + p.dx, ny = p.y + p.dy;
      fbAdd(fb, nx, ny, 0.38, -1, 0);
    }
  };

  // --- aquarium: fish, seaweed, bubbles, sand and the occasional shark --------

  ART_DRAW.aquarium = function (fb, t, art) {
    const cols = fb.cols, rows = fb.rows, A = fb.pixAspect;
    const count = clamp(Math.round(modeParam(art, 'aquarium', 'fish', 9)), 3, 18);
    const fk = cols + 'x' + rows + ':n' + count;
    const st = stateFor('aquarium', fk, t, () => {
      const rnd = seededRandom(31337);
      const fish = [];
      for (let i = 0; i < count; i += 1) {
        const shark = i === 0 && cols > 44;
        const big = shark || rnd() < 0.28;
        fish.push({
          x: rnd() * 2 * A - A, y: -0.55 + rnd() * 1.25, z: 0.25 + 0.75 * rnd(),
          dir: rnd() < 0.5 ? -1 : 1, speed: (shark ? 0.16 : 0.20 + 0.32 * rnd()) * (big ? 1.25 : 1),
          phase: rnd() * 10, shark, size: shark ? 2.6 : (big ? 1.45 : 1.0), turn: 0, targetY: 0,
        });
      }
      return { fish, rnd, bubbles: [], bubbleAcc: 0, plantSeed: 1 };
    });
    const dt = clamp(t - st.lastT, 0, 0.12);
    st.lastT = t;
    st.yMin = -0.52; st.yMax = 0.78;
    // Backdrop: faint water gradient and distant ripples of light.
    for (let row = 0; row < rows; row += 1) {
      const y = cellY(fb, row);
      const wl = 0.035 + 0.055 * smoothstep(-1, 1, y) + 0.014 * Math.pow(0.5 + 0.5 * Math.sin(y * 9 + t * 0.35), 6);
      for (let col = 0; col < cols; col += 1) {
        const x = cellX(fb, col);
        const ray = Math.pow(0.5 + 0.5 * Math.sin(x * 2.2 + y * 0.8 + t * 0.12), 8) * smoothstep(-0.7, 0.5, y);
        fbPut(fb, col, row, wl + 0.05 * ray, -1);
      }
    }
    // Sand bed with dunes.
    const sandRows = new Array(cols);
    for (let col = 0; col < cols; col += 1) {
      const x = cellX(fb, col);
      const h = 0.07 + 0.055 * Math.sin(x * 2.6 + 0.7) + 0.04 * fbm2(x * 1.7 + 9.0, 0.5, 2);
      const top = artRow(fb, -0.86 + h);
      sandRows[col] = top;
      for (let row = Math.max(0, top); row < rows; row += 1) {
        const depth = row - top;
        const grain = hash2(col * 5 + 1, row * 3 + 7);
        let lum = 0.16 + 0.10 * (grain - 0.5) + 0.05 * Math.exp(-depth * 0.6);
        let tier = 1;
        if (row === top && grain > 0.45) { lum = 0.34 + 0.10 * grain; tier = 2; }
        if (grain > 0.92) { lum += 0.12; tier = 2; }
        fbPut(fb, col, row, lum, tier);
      }
    }
    // Seaweed: anchored in the sand, swaying with a travelling sine.
    const plants = [];
    for (let i = 0; i < Math.max(5, Math.floor(cols / 11)); i += 1) {
      const x = -A * 0.92 + (i + 0.25 + 0.4 * hash2(i, 71)) * (2 * A * 0.92 / Math.max(5, Math.floor(cols / 11)));
      plants.push({ x, h: 0.30 + 0.48 * hash2(i, 17), ph: hash2(i, 23) * 6, tone: hash2(i, 41) > 0.5 ? 2 : 1 });
    }
    for (const pl of plants) {
      const col = artCol(fb, pl.x);
      const baseRow = sandRows[Math.max(0, Math.min(cols - 1, col))];
      const n = Math.max(4, Math.round(pl.h * rows * 0.5));
      for (let j = 0; j < n; j += 1) {
        const f = j / n;
        const sway = 0.16 * f * Math.sin(t * 0.9 + pl.ph + f * 3.2 + pl.x) + 0.05 * f * Math.sin(t * 0.45 + pl.ph);
        const colp = artCol(fb, pl.x + sway);
        const row = baseRow - j;
        fbAdd(fb, colp, row, 0.30 + 0.30 * (1 - f), pl.tone, 0);
        if (j % 3 === 2 && j > 1) fbAdd(fb, colp + 1, row, 0.30, 1, 0);
      }
    }
    // Bubbles rise from the sand.
    st.bubbleAcc += dt * 3.2;
    while (st.bubbleAcc > 1) {
      st.bubbleAcc -= 1;
      if (st.bubbles.length < 34) {
        const col = Math.floor(st.rnd() * cols);
        st.bubbles.push({ x: cellX(fb, col) + (st.rnd() - 0.5) * 0.12, y: -0.84, v: 0.10 + 0.16 * st.rnd(), ph: st.rnd() * 6, ch: st.rnd() < 0.5 ? 111 : 46 });
      }
    }
    for (let i = st.bubbles.length - 1; i >= 0; i -= 1) {
      const b = st.bubbles[i];
      b.y += b.v * dt;
      if (b.y > 0.98) { st.bubbles.splice(i, 1); continue; }
      const bx = b.x + 0.035 * Math.sin(t * 2.2 + b.ph);
      fbAdd(fb, artCol(fb, bx), artRow(fb, b.y), 0.48, 1, b.ch);
    }
    // Fish: stateful swimmers that bounce off the glass and occasionally turn.
    for (let i = 0; i < st.fish.length; i += 1) {
      const f = st.fish[i];
      if (st.rnd() < dt * 0.35) f.dir *= -1;
      if (f.turn <= 0) {
        f.targetY = -0.42 + st.rnd() * 1.0;
        f.turn = 80 + st.rnd() * 160;
      } else { f.turn -= 1; }
      f.x += f.dir * f.speed * dt;
      f.y += clamp((f.targetY - f.y) * 0.8, -0.3, 0.3) * dt;
      f.y = clamp(f.y, -0.50, 0.80);
      if (f.x > A * 0.96) { f.x = A * 0.96; f.dir = -1; }
      if (f.x < -A * 0.96) { f.x = -A * 0.96; f.dir = 1; }
      drawAquariumFish(fb, f, t, A);
    }
  };

  function drawAquariumFish(fb, f, t, A) {
    const dir = f.dir;
    const s = f.size;
    const col = artCol(fb, f.x);
    const row = artRow(fb, f.y);
    // Rows per column on this grid, so fish keep round proportions in pixels.
    const k = clamp(fb.pixAspect * fb.rows / Math.max(1, fb.cols), 0.35, 0.85);
    const tailPhase = Math.sin(t * 6.0 + f.phase);
    const lum = 0.60 + 0.32 * f.z;
    const species = hash2(Math.round(f.phase * 100), 7);
    const accent = species > 0.5;
    const tier = f.shark ? 2 : (accent ? 3 : 2);
    const put = (dx, dy, l, ti, ch) => {
      fbAdd(fb, col + Math.round(dx) * dir, row + Math.round(dy), l === undefined ? lum : l, ti === undefined ? tier : ti, ch || 0);
    };
    if (f.shark) {
      const W = 12, H = Math.max(2, Math.round(W * k * 0.44));
      // Forked tail: two swept lobes with a trailing wiggle.
      for (let j = 1; j <= H + 3; j += 1) {
        const bx = -W - Math.round(j * 0.75);
        const wig = tailPhase * (0.5 + j * 0.18);
        put(bx, -j + wig, lum * 0.78, 2);
        put(bx, j + wig, lum * 0.72, 1);
        if (j <= H) put(-W - 1, -j * 0.6 + wig * 0.4, lum * 0.6, 1);
      }
      // Fusiform body, lighter along the back, fading toward the belly.
      for (let dx = -W; dx <= W; dx += 1) {
        const t01 = dx / W;
        const half = H * Math.sqrt(Math.max(0, 1 - t01 * t01 * 0.92));
        const rowsHere = Math.max(0, Math.round(half));
        for (let dy = -rowsHere; dy <= rowsHere; dy += 1) {
          const above = dy < 0 ? -dy / Math.max(1, rowsHere) : 0;
          const below = dy > 0 ? dy / Math.max(1, rowsHere) : 0;
          const l = lum * (0.62 + 0.34 * above - 0.18 * below + 0.06 * t01);
          const ti = (dy <= 0 && t01 > -0.6) ? tier : 2;
          put(dx, dy, l, ti, 0);
        }
      }
      // Dorsal fin and a small second fin.
      put(-1, -H - 2, lum, 2); put(0, -H - 2, lum, 2);
      put(-2, -H - 1, lum * 0.9, 2); put(1, -H - 1, lum * 0.85, 2);
      put(-5, H + 1, lum * 0.7, 1);
      // Eye and gill line.
      put(W - 3, -Math.max(1, H - 2), 1.0, 3, 111); // 'o'
      for (let dy = -Math.max(1, H - 1); dy <= Math.max(1, H - 1); dy += 1) put(W - 6, dy, 0.18, 1);
      put(W, 1, 0.35, 1, 95); // '_' mouth hint
      return;
    }
    const W = Math.max(3, Math.round(4.6 * s));
    const H = Math.max(1, Math.round(W * k * 0.62));
    if (W >= 6) {
      // Large round fish: oval body with a bright back, eye, dorsal fin and a
      // two-lobed tail that wags.
      for (let dx = -W; dx <= W; dx += 1) {
        const t01 = dx / W;
        const rowsHere = Math.round(H * Math.sqrt(Math.max(0, 1 - t01 * t01 * 0.95)));
        for (let dy = -rowsHere; dy <= rowsHere; dy += 1) {
          const v = rowsHere > 0 ? dy / rowsHere : 0;
          let l = lum * (0.92 - 0.20 * v + 0.06 * t01);
          let ti = tier;
          // Two darker stripes break up the body so it reads as a fish.
          if ((dx + W + 100) % 5 === 0) l *= 0.66;
          if (v > 0.55) ti = 2;
          put(dx, dy, l, ti, 0);
        }
      }
      // Tail fin on the left, forked and wagging.
      for (let j = 0; j <= H + 1; j += 1) {
        const bx = -W - 1 - Math.round(j * 0.8);
        const wig = tailPhase * (0.35 + j * 0.2);
        put(bx, -j + wig, lum * 0.82, 2);
        put(bx, j + wig, lum * 0.76, 1);
      }
      put(-W - 1, 0, lum * 0.8, 2);
      // Dorsal fin, eye and mouth.
      put(-1, -H - 1, lum * 0.88, 2);
      put(0, -H - 2, lum * 0.88, 2);
      put(1, -H - 1, lum * 0.82, 1);
      put(W - 2, -Math.max(0, H - 1), 1.0, 3, 111); // 'o'
      put(W + 1, 0, lum * 0.55, 1, 60); // '>' lips
      return;
    }
    // Small fish: a compact ramp body with a wagging tail, dorsal '^' and eye.
    for (let dx = -W + 1; dx <= W - 1; dx += 1) {
      const half = Math.max(0, Math.round(Math.sqrt(Math.max(0, 1 - Math.pow((dx - 0.5) / W, 2))) * (W * k * 0.8)));
      for (let dy = -half; dy <= half; dy += 1) {
        put(dx, dy, lum * (0.95 - 0.16 * dy), dy === 0 ? tier : 2, 0);
      }
    }
    const tx = -W - 1;
    put(tx, tailPhase * 0.6, lum * 0.78, 2);
    put(tx - 1, -1 + tailPhase, lum * 0.72, 1);
    put(tx - 1, 1 + tailPhase, lum * 0.72, 1);
    put(W - 2, -Math.max(1, Math.round(W * k * 0.8) + 1), lum * 0.75, 2, 94); // '^'
    put(W - 3, -1, 1.0, 3, 111);
  }

  // --- artwork runtime: canvas lifecycle, timing, palette and the picker ------

  const ART_FALLBACK_IDS = ['horizon', 'radar', 'stars', 'static', 'matrix', 'hyperspace', 'torus', 'waves', 'terrain', 'vortex', 'rain', 'fire', 'plasma', 'life', 'glitch', 'orbit', 'fractal', 'tunnel', 'aurora', 'moire', 'wireframe', 'sphere', 'ocean', 'city', 'pipes', 'aquarium'];
  const ART_STATEFUL = { rain: 1, fire: 1, life: 1, pipes: 1, aquarium: 1 };
  const ART_THUMB_OPTS = { width: 480, height: 200, cols: 56, rows: 15 };
  const ART_PREVIEW_OPTS = { width: 880, height: 300, cols: 92, rows: 22 };
  const ART_PAUSED = { paused: true, slow: false, speedMul: 0, fps: 0, reason: 'off', policy: 'pause' };

  function artModeId(art) {
    return art && art.mode && ART_DRAW[art.mode] ? art.mode : 'horizon';
  }

  // Performance presets. Each preset caps the frame rate and chooses the
  // resolution of the render buffer; "balanced" and "low_power" may lower
  // the frame rate further when frames take too long on this machine.
  const ART_PERF_NAMES = ['quality', 'balanced', 'low_power', 'custom'];
  const ART_ADAPTIVE_STEPS = [1, 0.75, 0.5, 0.35];

  function artPerfPreset(art) {
    const raw = art && typeof art.performance === 'string' ? art.performance : 'balanced';
    const name = ART_PERF_NAMES.includes(raw) ? raw : 'balanced';
    const customScale = Number(art && art.renderScale);
    const scale = Number.isFinite(customScale) ? clamp(customScale, 0.5, 1) : 1;
    if (name === 'quality') return { name, fpsCap: 30, scale: 1, adaptive: false };
    if (name === 'low_power') return { name, fpsCap: 6, scale: 0.5, adaptive: true };
    if (name === 'custom') return { name, fpsCap: 30, scale, adaptive: false };
    return { name, fpsCap: 30, scale: 1, adaptive: true };
  }

  // Motion policy: global speed/fps limits combined with reduced-motion and
  // the performance preset.
  function artMotion(art) {
    if (!art) return ART_PAUSED;
    const policy = ['pause', 'slow', 'ignore'].includes(art.reducedMotion) ? art.reducedMotion : 'pause';
    const mode = artModeId(art);
    if (mode === 'static') return { paused: true, slow: false, speedMul: 0, fps: 0, reason: 'static', policy };
    let speedMul = 1;
    let fpsCap = 30;
    if (prefersReducedMotion()) {
      if (policy === 'pause') return { paused: true, slow: false, speedMul: 0, fps: 0, reason: 'reduced', policy };
      if (policy === 'slow') { speedMul = 0.35; fpsCap = 6; }
    }
    const speed = Number(art.speed);
    if (!(speed > 0)) return { paused: true, slow: false, speedMul: 0, fps: 0, reason: 'speed', policy };
    const rawFps = Number(art.fps);
    if (!(rawFps > 1)) return { paused: true, slow: false, speedMul: 0, fps: 0, reason: 'fps', policy };
    const perf = artPerfPreset(art);
    const baseFps = Math.max(2, Math.min(fpsCap, perf.fpsCap, rawFps));
    return { paused: false, slow: speedMul < 1, speedMul, fps: baseFps, baseFps, perf: perf.name, scale: perf.scale, adaptive: perf.adaptive, reason: 'run', policy };
  }

  // Effective frame rate after adaptive lowering (never below 2 fps).
  function artEffectiveFps(motion) {
    if (!motion || motion.paused) return 0;
    if (!motion.adaptive) return motion.fps;
    const step = clamp(artState.perfStep | 0, 0, ART_ADAPTIVE_STEPS.length - 1);
    return Math.max(2, Math.round(motion.fps * ART_ADAPTIVE_STEPS[step]));
  }

  // Feed one measured frame into the adaptive controller. The work budget is
  // half the frame interval: when JS work plus painting eats more than that,
  // the controller lowers the frame rate one step (and raises it again after
  // a long calm stretch). Presets without adaptive simply do nothing.
  function artAdaptiveSample(art, motion, workMs) {
    const key = motion.perf + '|' + motion.fps + '|' + motion.scale + '|' + artState.cols + 'x' + artState.rows;
    if (artState.perfKey !== key) {
      artState.perfKey = key;
      artState.perfWork = 0;
      artState.perfSamples = 0;
      artState.perfStep = 0;
      artState.perfCalm = 0;
    }
    if (!motion.adaptive) return;
    artState.perfWork = artState.perfSamples === 0 ? workMs : artState.perfWork * 0.8 + workMs * 0.2;
    artState.perfSamples += 1;
    if (artState.perfSamples < 8) return;
    const budget = 500 / Math.max(2, motion.fps);
    const maxStep = motion.perf === 'low_power' ? 2 : 3;
    if (artState.perfWork > budget && (artState.perfStep | 0) < maxStep) {
      artState.perfStep = (artState.perfStep | 0) + 1;
      artState.perfCalm = 0;
    } else if (artState.perfWork < budget * 0.4 && (artState.perfStep | 0) > 0) {
      artState.perfCalm = (artState.perfCalm | 0) + 1;
      if (artState.perfCalm > 60) {
        artState.perfStep = (artState.perfStep | 0) - 1;
        artState.perfCalm = 0;
      }
    } else {
      artState.perfCalm = 0;
    }
  }

  function ensureArtCanvas() {
    if (artState.canvas) return artState.ctx;
    const canvas = document.createElement('canvas');
    canvas.className = 'art-canvas';
    canvas.setAttribute('aria-hidden', 'true');
    canvas.style.width = '100%';
    canvas.style.height = '100%';
    const ctx = canvas.getContext('2d', { alpha: false });
    if (!ctx) return null;
    dom.artStage.replaceChildren(canvas);
    artState.canvas = canvas;
    artState.ctx = ctx;
    artState.geom = null;
    return ctx;
  }

  function artFontFamily() {
    const style = window.getComputedStyle(dom.artStage);
    return style.fontFamily || '"DejaVu Sans Mono", "Liberation Mono", monospace';
  }

  // Font string and baseline for a canvas cell grid. Glyphs are vertically
  // centred inside the cell using the font's own ascent/descent metrics.
  function artGeometry(fontPx, cellH) {
    const font = fontPx + 'px ' + artFontFamily();
    const key = font + '|' + cellH.toFixed(2);
    if (artState.geom && artState.geom.key === key) return artState.geom;
    const ctx = artState.ctx;
    ctx.font = font;
    const metrics = ctx.measureText('Mg');
    let ascent = metrics.fontBoundingBoxAscent;
    let descent = metrics.fontBoundingBoxDescent;
    if (!Number.isFinite(ascent) || !Number.isFinite(descent) || ascent <= 0) {
      ascent = fontPx * 0.8;
      descent = fontPx * 0.2;
    }
    const baseline = Math.max(0, (cellH - (ascent + descent)) / 2 + ascent);
    artState.geom = { key, font, fontPx, family: artFontFamily(), baseline };
    return artState.geom;
  }

  function sampleGeometry(ctx, fontPx, cellH) {
    const family = artFontFamily();
    const font = fontPx + 'px ' + family;
    ctx.font = font;
    const metrics = ctx.measureText('Mg');
    let ascent = metrics.fontBoundingBoxAscent;
    let descent = metrics.fontBoundingBoxDescent;
    if (!Number.isFinite(ascent) || !Number.isFinite(descent) || ascent <= 0) {
      ascent = fontPx * 0.8;
      descent = fontPx * 0.2;
    }
    return { font, fontPx, family, baseline: Math.max(0, (cellH - (ascent + descent)) / 2 + ascent) };
  }

  // Tier colours come from the theme variables (one source of truth in CSS).
  // accentOverride is a user-chosen #rrggbb colour for the brightest tier.
  // The CSS variables are only read when something that can change them has
  // moved: a new snapshot (theme or settings changed) or a different accent
  // mode. Reading computed style every frame would force a style recalculation
  // sixty times a second for values that almost never change.
  function artPalette(accentOn, accentOverride, stamp) {
    const override = /^#[0-9a-fA-F]{6}$/.test(String(accentOverride || '')) ? String(accentOverride) : '';
    if (artState.palette && artState.paletteStamp === stamp && artState.paletteAccent === accentOn && artState.paletteOverride === override) {
      return artState.palette;
    }
    const style = window.getComputedStyle(root);
    const read = (name, fallback) => style.getPropertyValue(name).trim() || fallback;
    const dim = read('--dim', '#5f5e59');
    const muted = read('--muted', '#8f8d86');
    const text = read('--text', '#e9e7e1');
    const accent = read('--accent', '#e3b05a');
    const bg = read('--bg', '#090909');
    artState.paletteStamp = stamp;
    artState.paletteAccent = accentOn;
    artState.paletteOverride = override;
    artState.palette = {
      bg,
      tiers: [dim, muted, text, accentOn ? (override || accent) : text],
    };
    return artState.palette;
  }

  function measureCell() {
    // Width of 40 Ms and the height of one line, matching .cell-probe.
    const rect = dom.cellProbe.getBoundingClientRect();
    const style = window.getComputedStyle(dom.cellProbe);
    const lineHeight = parseFloat(style.lineHeight);
    const cellW = rect.width > 0 ? rect.width / 40 : 8;
    const cellH = Number.isFinite(lineHeight) && lineHeight > 0 ? lineHeight : (parseFloat(style.fontSize) || 13) * 1.2;
    return { cellW: Math.max(4, cellW), cellH: Math.max(8, cellH) };
  }

  function scheduleArtResize() {
    if (artState.resizeScheduled) return;
    artState.resizeScheduled = true;
    window.requestAnimationFrame(() => {
      artState.resizeScheduled = false;
      resizeArtStage();
    });
  }

  // The canvas fills the whole .art-wrap box. Density chooses the sampling
  // resolution (how many character cells the scene is drawn with); the cells
  // are then stretched to the exact box, so proportions stay right at every
  // window size and in HiDPI.
  function resizeArtStage() {
    const snap = state.snapshot;
    if (!snap) return;
    const rect = dom.artWrap.getBoundingClientRect();
    const base = measureCell();
    artState.stageW = rect.width;
    artState.stageH = rect.height;
    if (rect.width < 40 || rect.height < 20 || dom.artWrap.hidden) {
      artState.cols = 0;
      artState.rows = 0;
      return;
    }
    const art = snap.config.artwork;
    const density = clamp(Number(art.density) || 1, 0.3, 2.5);
    const sx = clamp(0.72 + 0.28 * density, 0.80, 1.42);
    const sy = clamp(0.78 + 0.22 * density, 0.84, 1.33);
    const cols = clamp(Math.floor(rect.width / base.cellW * sx), 24, ART_MAX_COLS);
    const rows = clamp(Math.floor(rect.height / base.cellH * sy), 8, ART_MAX_ROWS);
    artState.cols = cols;
    artState.rows = rows;
    artState.cellW = rect.width / cols;
    artState.cellH = rect.height / rows;
    artState.rendered = false;
    renderArtFrame();
    syncArtTimer();
  }

  // --- glyph-tile renderer ----------------------------------------------------
  //
  // fillText is the dominant cost of the animation on a software-rendered
  // display: run-based painting still re-shapes and rasterises thousands of
  // glyphs every frame. Instead each (glyph, colour tier, tile size)
  // combination is rasterised once into a small tile, and every frame is
  // composed directly in a Uint32Array over an ImageData buffer (background
  // fill plus tile copies) and handed to the canvas with one putImageData.
  // Cell edges are integer buffer pixels, so the tiles tessellate the frame
  // exactly and the cell grid is unchanged.

  function artTileStore() {
    return {
      sig: '', img: null, words: null, tiles: new Map(), canvas: null, tctx: null,
      bg: 0, bgCss: '#000', xe: null, ye: null, baseW: 0, baseH: 0, asc: 0, desc: 0,
      fontFamily: '', fontDevice: 0, small: null, swctx: null,
    };
  }

  const artMainTiles = artTileStore();
  const artSampleStores = new WeakMap();

  // Paint a prepared framebuffer into ctx. opts: { store, scale }. The frame
  // is composed at cssW*dpr*scale by cssH*dpr*scale device pixels. The main
  // stage's canvas is already that size (the browser scales it up on screen),
  // so the buffer goes straight to putImageData; if a caller's canvas has a
  // different size, the buffer is blitted into it without smoothing instead.
  function paintFrame(ctx, fb, geom, palette, cssW, cssH, dpr, opts) {
    const store = (opts && opts.store) || artMainTiles;
    const scale = opts && opts.scale > 0 ? clamp(opts.scale, 0.25, 1) : 1;
    const bw = Math.max(1, Math.round(cssW * dpr * scale));
    const bh = Math.max(1, Math.round(cssH * dpr * scale));
    const cols = fb.cols, rows = fb.rows;
    const ramp = fb.ramp;
    const levels = fb.levels;
    const intensity = fb.intensity;
    const shift = intensity >= 1.3 ? 1 : (intensity <= 0.7 ? -1 : 0);
    const fontPx = geom.fontPx > 0 ? geom.fontPx : 12;
    const family = geom.family || artFontFamily();
    const fontDevice = Math.max(4, fontPx * dpr * scale);
    const sig = family + '|' + geom.font + '|' + palette.bg + '|' + palette.tiers.join(',') + '|' +
      bw + 'x' + bh + '|' + cols + 'x' + rows + '|' + fontDevice.toFixed(2);

    if (store.sig !== sig) {
      if (!store.canvas) {
        store.canvas = document.createElement('canvas');
        store.tctx = store.canvas.getContext('2d', { alpha: false, willReadFrequently: true });
      }
      store.sig = sig;
      store.tiles.clear();
      store.img = store.tctx.createImageData(bw, bh);
      store.words = new Uint32Array(store.img.data.buffer);
      store.bgCss = palette.bg;
      // Read the background back as a pixel word so the byte order follows
      // the platform instead of being assumed.
      store.canvas.width = 1;
      store.canvas.height = 1;
      store.tctx.fillStyle = palette.bg;
      store.tctx.fillRect(0, 0, 1, 1);
      store.bg = new Uint32Array(store.tctx.getImageData(0, 0, 1, 1).data.buffer)[0];
      // Integer cell edges: every cell is baseW or baseW+1 buffer pixels wide
      // (baseH or baseH+1 tall), so there are only four tile sizes.
      const xe = new Int32Array(cols + 1);
      const ye = new Int32Array(rows + 1);
      for (let c = 0; c <= cols; c += 1) xe[c] = Math.round(c * bw / cols);
      for (let rr = 0; rr <= rows; rr += 1) ye[rr] = Math.round(rr * bh / rows);
      store.xe = xe;
      store.ye = ye;
      store.baseW = Math.floor(bw / cols);
      store.baseH = Math.floor(bh / rows);
      store.fontFamily = family;
      store.fontDevice = fontDevice;
      // Font metrics once per geometry: glyphs are vertically centred in the
      // tile the same way the run painter centred them in the cell.
      store.canvas.width = 8;
      store.canvas.height = 24;
      store.tctx.font = fontDevice + 'px ' + family;
      let asc = 0, desc = 0;
      try {
        const metrics = store.tctx.measureText('Mg');
        asc = metrics.fontBoundingBoxAscent;
        desc = metrics.fontBoundingBoxDescent;
      } catch (error) {
        asc = 0;
      }
      if (!Number.isFinite(asc) || !Number.isFinite(desc) || !(asc > 0)) {
        asc = fontDevice * 0.8;
        desc = fontDevice * 0.2;
      }
      store.asc = asc;
      store.desc = desc;
    }

    const words = store.words;
    const bgWord = store.bg;
    words.fill(bgWord);
    const xe = store.xe, ye = store.ye, baseW = store.baseW, baseH = store.baseH;
    const tiles = store.tiles;
    const NBSP = 160, SPACE = 32;
    for (let row = 0; row < rows; row += 1) {
      const y0 = ye[row];
      const th = ye[row + 1] - y0;
      if (th <= 0) continue;
      const hv = th - baseH;
      const rowStart = row * cols;
      for (let col = 0; col < cols; col += 1) {
        const i = rowStart + col;
        const glyph = fb.glyph[i];
        const lum = fb.lum[i];
        let code = 0;
        let value = -1;
        if (glyph) {
          code = glyph;
        } else {
          const rampIdx = fb.rampIndex[i];
          if (lum <= 0.0005 && rampIdx === 0) continue;
          value = artLum(lum, intensity);
          let idx = rampIdx > 0 ? rampIdx : Math.round(value * (levels - 1));
          if (idx < 0) idx = 0;
          if (idx >= levels) idx = levels - 1;
          const g = ramp[idx];
          if (!g) continue;
          code = g.charCodeAt(0);
          if (!code || code === SPACE || code === NBSP) continue;
        }
        if (value < 0) value = artLum(lum, intensity);
        let tier = fb.tier[i];
        if (tier < 0) tier = artTierFor(value, intensity);
        else {
          tier += shift;
          if (tier < 0) tier = 0;
          else if (tier > 3) tier = 3;
        }
        const x0 = xe[col];
        const tw = xe[col + 1] - x0;
        if (tw <= 0) continue;
        const wv = tw - baseW;
        const key = (code * 16) + (tier * 4) + (wv * 2) + hv;
        let tile = tiles.get(key);
        if (tile === undefined) {
          // Rasterise this glyph once: background, glyph, read back as pixels.
          const tc = store.canvas;
          tc.width = tw;
          tc.height = th;
          const t = store.tctx;
          t.fillStyle = store.bgCss;
          t.fillRect(0, 0, tw, th);
          t.font = store.fontDevice + 'px ' + store.fontFamily;
          t.textAlign = 'left';
          t.textBaseline = 'alphabetic';
          t.fillStyle = palette.tiers[tier];
          const baseline = Math.max(0, (th - (store.asc + store.desc)) / 2 + store.asc);
          t.fillText(String.fromCharCode(code), 0, baseline);
          tile = new Uint32Array(t.getImageData(0, 0, tw, th).data.buffer);
          tiles.set(key, tile);
        }
        // Copy the tile into the frame buffer (row by row).
        let s = 0;
        for (let y = 0; y < th; y += 1) {
          let d = (y0 + y) * bw + x0;
          const end = d + tw;
          while (d < end) {
            words[d] = tile[s];
            d += 1;
            s += 1;
          }
        }
      }
    }

    if (bw === ctx.canvas.width && bh === ctx.canvas.height) {
      ctx.putImageData(store.img, 0, 0);
      return;
    }
    // Lower-resolution buffer: blit into a small canvas and scale it up to
    // the real canvas without smoothing (nearest-neighbour, one pass).
    if (!store.small) {
      store.small = document.createElement('canvas');
      store.swctx = store.small.getContext('2d', { alpha: false });
    }
    if (store.small.width !== bw || store.small.height !== bh) {
      store.small.width = bw;
      store.small.height = bh;
    }
    store.swctx.putImageData(store.img, 0, 0);
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(store.small, 0, 0, ctx.canvas.width, ctx.canvas.height);
    ctx.restore();
  }
  function renderArtFrame() {
    const snap = state.snapshot;
    if (!snap) return;
    const art = snap.config.artwork;
    if (!art.enabled) {
      artState.rendered = false;
      return;
    }
    const cols = artState.cols;
    const rows = artState.rows;
    const ctx = ensureArtCanvas();
    if (!ctx) return;
    // The stage size is cached by resizeArtStage (a ResizeObserver keeps it
    // current), so a frame needs no layout query at all.
    const rect = { width: artState.stageW, height: artState.stageH };
    if (cols === 0 || rows === 0 || rect.width < 10 || rect.height < 10) {
      artState.rendered = false;
      return;
    }
    const mode = artModeId(art);
    const motion = artMotion(art);
    const frozen = motion.paused;
    // The low-power preset renders at half resolution and the custom preset
    // at its configured render scale; everything else at full resolution. A
    // paused frame is drawn once at full resolution, since it is not repainted.
    // The backing store itself is smaller: the canvas element keeps filling
    // the stage, and the browser scales it up with hard pixel edges. That
    // avoids compositing a full-resolution image for frames that only carry
    // blunter cells anyway.
    const scale = frozen ? 1 : motion.scale;
    const dpr = Math.max(1, window.devicePixelRatio || 1);
    const pxW = Math.max(1, Math.round(rect.width * dpr * scale));
    const pxH = Math.max(1, Math.round(rect.height * dpr * scale));
    const canvas = artState.canvas;
    if (canvas.width !== pxW || canvas.height !== pxH) {
      canvas.width = pxW;
      canvas.height = pxH;
    }
    const t = mode === 'static' || frozen ? 0 : artState.lastElapsed;
    const accentOn = Boolean(art.accent) && !frozen;
    if (artState.accentClass !== accentOn) {
      artState.accentClass = accentOn;
      dom.artStage.classList.toggle('no-accent', !accentOn);
    }
    const palette = artPalette(accentOn, art.accentColor, snap);
    const fb = fbPrepare(cols, rows, artState.cellW, artState.cellH, artRamp(art.glyphs), artIntensity(art));
    const draw = ART_DRAW[mode] || ART_DRAW.horizon;
    draw(fb, t, art, cols + 'x' + rows);
    // Fit the glyph box to both the cell height and the cell width so glyphs
    // never collide horizontally; the cell grid itself is unchanged.
    const fontPx = Math.max(6, Math.floor(Math.min(artState.cellH * 0.86, artState.cellW / 0.6)));
    const geom = artGeometry(fontPx, artState.cellH);
    paintFrame(ctx, fb, geom, palette, rect.width, rect.height, dpr, { store: artMainTiles, scale });
    artState.rendered = true;
    updateArtReadout(snap, frozen, mode, motion);
  }

  function updateArtReadout(snap, frozen, mode, motion) {
    const art = snap.config.artwork;
    const m = motion || artMotion(art);
    const perf = artPerfPreset(art);
    let state;
    if (mode === 'static') state = 'still test card';
    else if (m.reason === 'speed') state = 'frozen (speed 0)';
    else if (m.reason === 'fps') state = 'still frame (fps 1)';
    else if (m.reason === 'reduced') state = 'paused: reduced-motion preference';
    else if (m.slow) state = 'slow ' + artEffectiveFps(m) + ' fps (reduced motion)';
    else if (artEffectiveFps(m) < m.baseFps) state = 'adaptive ' + artEffectiveFps(m) + ' fps (limit ' + m.baseFps + ')';
    else state = m.baseFps + ' fps';
    const perfText = perf.name === 'low_power'
      ? 'low-power · buffer ' + Math.round(perf.scale * 100) + '%'
      : perf.name + (perf.scale < 1 ? ' · buffer ' + Math.round(perf.scale * 100) + '%' : '');
    const text = 'art ' + mode + ' · ' + artState.cols + '×' + artState.rows + ' · ' + state + ' · ' +
      perfText + ' · ' +
      (art.accent && !frozen ? 'accent on' : 'accent off');
    // Writing textContent replaces a DOM node and schedules layout and paint,
    // so only touch it when the text really changed.
    if (artState.readoutText !== text) {
      artState.readoutText = text;
      dom.artReadout.textContent = text;
    }
  }

  function shouldAnimateArt() {
    const snap = state.snapshot;
    if (!snap) return false;
    if (document.hidden) return false;
    if (snap.overlay !== null && snap.overlay !== undefined) return false;
    if (!isNewtabActive(snap)) return false;
    if (dom.overlay && !dom.overlay.hidden) return false;
    const art = snap.config.artwork;
    if (!art.enabled) return false;
    if (artState.cols === 0 || artState.rows === 0) return false;
    return !artMotion(art).paused;
  }

  function stopArtTimer() {
    if (artState.timer !== null) {
      window.clearTimeout(artState.timer);
      artState.timer = null;
    }
    if (artState.raf) {
      window.cancelAnimationFrame(artState.raf);
      artState.raf = 0;
    }
  }

  // Advance the clock in small increments derived from real elapsed time, so
  // a frame delayed by a hidden tab or a slow paint never teleports the scene.
  function syncArtTimer() {
    if (!shouldAnimateArt()) {
      stopArtTimer();
      artState.pausedByVisibility = false;
      if (state.snapshot && !artState.rendered) renderArtFrame();
      return;
    }
    if (artState.timer !== null || artState.raf) return;
    const art = state.snapshot.config.artwork;
    const motion = artMotion(art);
    const interval = 1000 / Math.max(2, motion.fps);
    artState.lastTickAt = performance.now();
    const tick = () => {
      artState.timer = null;
      artState.raf = 0;
      const current = state.snapshot;
      if (!shouldAnimateArt()) {
        syncArtTimer();
        return;
      }
      const currentArt = current.config.artwork;
      const currentMotion = artMotion(currentArt);
      const now = performance.now();
      const dt = clamp((now - artState.lastTickAt) / 1000, 0, 0.25);
      artState.lastTickAt = now;
      artState.lastElapsed += dt * Math.max(0, Number(currentArt.speed) || 0) * currentMotion.speedMul;
      const t0 = performance.now();
      renderArtFrame();
      // Feed the measured frame work to the adaptive controller, then take
      // the delay from the effective (possibly lowered) frame rate.
      artAdaptiveSample(currentArt, currentMotion, performance.now() - t0);
      const frameMs = 1000 / Math.max(2, artEffectiveFps(currentMotion));
      // Schedule against the end of the work, not the start of the delay, so
      // a slow frame does not push every later frame back; a frame that is
      // already late starts again at once, but never more than one catch-up.
      const spent = performance.now() - now;
      const wait = Math.max(2, frameMs - spent);
      artState.timer = window.setTimeout(tick, wait);
    };
    artState.timer = window.setTimeout(tick, Math.max(16, interval));
  }

  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      artState.pausedByVisibility = true;
      stopArtTimer();
      stopArtPreview();
    } else {
      artState.pausedByVisibility = false;
      artState.lastTickAt = performance.now();
      artPreview.lastAt = performance.now();
      if (state.snapshot) {
        renderStatus(state.snapshot);
        syncArtTimer();
        if (state.internalKind === 'settings') syncArtPreview(state.snapshot);
      }
    }
  });

  if (reducedMotionQuery) {
    const onMotionChange = () => {
      if (state.snapshot) {
        artState.lastElapsed = 0;
        artPreview.elapsed = 0;
        stopArtTimer();
        stopArtPreview();
        scheduleArtResize();
        syncArtTimer();
        if (state.internalKind === 'settings') syncArtPreview(state.snapshot);
        renderStatus(state.snapshot);
      }
    };
    if (typeof reducedMotionQuery.addEventListener === 'function') {
      reducedMotionQuery.addEventListener('change', onMotionChange);
    }
  }

  // --- picker previews --------------------------------------------------------

  function stopArtPreview() {
    if (artPreview.timer !== null) {
      window.clearTimeout(artPreview.timer);
      artPreview.timer = null;
    }
    artPreview.running = false;
  }

  // Paint one frame of a mode into an arbitrary canvas with a fixed grid.
  // Used for picker thumbnails, the large live preview and the frozen
  // fallback of the preview.
  function paintArtSample(canvas, mode, t, art, opts) {
    const ctx = canvas.getContext('2d', { alpha: false });
    if (!ctx) return;
    const dpr = Math.max(1, window.devicePixelRatio || 1);
    const cssW = Math.max(1, Math.round(opts.width));
    const cssH = Math.max(1, Math.round(opts.height));
    const pxW = Math.round(cssW * dpr);
    const pxH = Math.round(cssH * dpr);
    if (canvas.width !== pxW || canvas.height !== pxH) {
      canvas.width = pxW;
      canvas.height = pxH;
    }
    const cols = opts.cols;
    const rows = opts.rows;
    const cellW = cssW / cols;
    const cellH = cssH / rows;
    const id = ART_DRAW[mode] ? mode : 'horizon';
    const fb = fbPrepare(cols, rows, cellW, cellH, artRamp(art.glyphs), artIntensity(art));
    (ART_DRAW[id] || ART_DRAW.horizon)(fb, id === 'static' ? 0 : t, art, cols + 'x' + rows);
    const fontPx = Math.max(6, Math.floor(Math.min(cellH * 0.86, cellW / 0.6)));
    const geom = sampleGeometry(ctx, fontPx, cellH);
    const palette = artPalette(Boolean(art.accent), art.accentColor, state.snapshot);
    // One tile store per canvas: thumbnails, the live preview and the main
    // stage each keep their own glyph tiles (they differ in cell size).
    let store = artSampleStores.get(canvas);
    if (!store) {
      store = artTileStore();
      artSampleStores.set(canvas, store);
    }
    paintFrame(ctx, fb, geom, palette, cssW, cssH, dpr, { store, scale: 1 });
  }

  // Stateful simulations need time to evolve before a still frame is taken:
  // step them through a short warm-up so thumbnails and frozen previews show
  // a lively moment rather than an empty start state.
  function paintArtWarm(canvas, mode, art, opts, end) {
    const target = end === undefined ? 1.72 : end;
    const frames = 20;
    for (let k = 0; k < frames; k += 1) {
      paintArtSample(canvas, mode, 0.03 + (target - 0.06) * (k / (frames - 1)), art, opts);
    }
    paintArtSample(canvas, mode, target, art, opts);
  }

  function shouldAnimateArtPreview(snap) {
    if (!snap || state.internalKind !== 'settings') return false;
    if (document.hidden) return false;
    if (!artPreview.canvas || !artPreview.canvas.isConnected) return false;
    const art = snap.config.artwork;
    if (!art.enabled) return false;
    return !artMotion(art).paused;
  }

  function syncArtPreview(snap) {
    if (!snap) return;
    const art = snap.config.artwork;
    const canvas = artPreview.canvas;
    if (!canvas || !canvas.isConnected || state.internalKind !== 'settings') {
      stopArtPreview();
      return;
    }
    const mode = artModeId(art);
    if (!shouldAnimateArtPreview(snap)) {
      stopArtPreview();
      if (ART_STATEFUL[mode]) paintArtWarm(canvas, mode, art, ART_PREVIEW_OPTS, 1.9);
      else paintArtSample(canvas, mode, mode === 'static' ? 0 : 1.7, art, ART_PREVIEW_OPTS);
      return;
    }
    if (artPreview.running) return;
    artPreview.running = true;
    artPreview.lastAt = performance.now();
    if (ART_STATEFUL[mode] && artPreview.elapsed < 0.05) {
      // Give a freshly opened live preview a running start.
      paintArtWarm(canvas, mode, art, ART_PREVIEW_OPTS, 1.2);
      artPreview.elapsed = 1.2;
    } else {
      paintArtSample(canvas, mode, artPreview.elapsed, art, ART_PREVIEW_OPTS);
    }
    const tick = () => {
      artPreview.timer = null;
      const current = state.snapshot;
      if (!shouldAnimateArtPreview(current)) {
        artPreview.running = false;
        if (current && state.internalKind === 'settings') syncArtPreview(current);
        return;
      }
      const currentArt = current.config.artwork;
      const now = performance.now();
      const dt = clamp((now - artPreview.lastAt) / 1000, 0, 0.25);
      artPreview.lastAt = now;
      const motion = artMotion(currentArt);
      artPreview.elapsed += dt * Math.max(0, Number(currentArt.speed) || 0) * motion.speedMul;
      paintArtSample(artPreview.canvas, artModeId(currentArt), artPreview.elapsed, currentArt, ART_PREVIEW_OPTS);
      const interval = 1000 / Math.max(2, Math.min(12, artEffectiveFps(motion)));
      artPreview.timer = window.setTimeout(tick, interval);
    };
    const motion0 = artMotion(art);
    artPreview.timer = window.setTimeout(tick, 1000 / Math.max(2, Math.min(12, artEffectiveFps(motion0))));
  }

  // --- artwork picker (settings page) -----------------------------------------

  function artChip(label, category) {
    const chip = el('button', 'ctl art-chip' + (artPickerFilter.category === category ? ' active' : ''));
    chip.type = 'button';
    chip.dataset.artCategory = category;
    chip.textContent = label;
    chip.setAttribute('aria-pressed', artPickerFilter.category === category ? 'true' : 'false');
    return chip;
  }

  function applyArtFilter(root) {
    const q = artPickerFilter.query.trim().toLowerCase();
    const cat = artPickerFilter.category;
    const cards = root.querySelectorAll('.art-card');
    let shown = 0;
    for (const card of cards) {
      const hay = card.dataset.search || '';
      const matchQ = !q || hay.indexOf(q) !== -1;
      const matchC = cat === 'all' || card.dataset.category === cat;
      const show = matchQ && matchC;
      card.hidden = !show;
      if (show) shown += 1;
    }
    root.querySelectorAll('.art-chip').forEach((chip) => {
      const active = chip.dataset.artCategory === cat;
      chip.classList.toggle('active', active);
      chip.setAttribute('aria-pressed', active ? 'true' : 'false');
    });
    const count = root.querySelector('.art-count');
    if (count) count.textContent = shown + ' of ' + cards.length + ' modes';
  }

  function buildArtPicker(fragment, snap) {
    const art = snap.config.artwork;
    const modes = Array.isArray(snap.artworkModes) ? snap.artworkModes : [];
    const presets = Array.isArray(snap.artworkPresets) ? snap.artworkPresets : [];
    stopArtPreview();
    artPreview.elapsed = 0;
    const picker = el('div', 'art-picker');
    const current = modes.find((m) => m.id === art.mode) || null;
    const currentLabel = current ? current.label : art.mode;
    const currentDesc = current ? current.description : '';

    // Prominent live preview panel.
    const panel = el('div', 'art-preview-panel');
    const phead = el('div', 'art-preview-head');
    const ptitle = el('div', 'art-preview-title');
    ptitle.appendChild(el('span', 'art-preview-badge', 'live preview'));
    ptitle.appendChild(el('span', 'art-preview-name', currentLabel));
    if (current && current.category) ptitle.appendChild(el('span', 'art-card-cat', current.category));
    phead.appendChild(ptitle);
    const pacts = el('div', 'art-picker-head');
    pacts.appendChild(actionButton('[shuffle random mode]', 'artwork-random', {
      ariaLabel: 'Pick a random artwork mode',
      title: 'choose a random mode other than the current one (Static is never chosen)',
    }));
    pacts.appendChild(actionButton('[reset artwork to defaults]', 'artwork-reset', {
      confirmKey: 'artwork-reset',
      confirmLabel: '[confirm: reset artwork]',
      ariaLabel: 'Reset every artwork setting to its default',
    }));
    phead.appendChild(pacts);
    panel.appendChild(phead);
    if (currentDesc) panel.appendChild(el('div', 'art-preview-desc', currentDesc));
    const previewWrap = el('div', 'art-preview-wrap');
    const preview = el('canvas', 'art-preview');
    preview.width = 880;
    preview.height = 300;
    preview.setAttribute('role', 'img');
    preview.setAttribute('aria-label', 'Live preview of the ' + currentLabel + ' artwork mode');
    previewWrap.appendChild(preview);
    panel.appendChild(previewWrap);
    artPreview.canvas = preview;
    panel.appendChild(el('div', 'art-picker-state',
      art.enabled
        ? 'Only this large preview animates while this settings page is open (at most 12 fps). The cards below are still thumbnails; the new-tab stage ticks only while it is visible and the window is on screen.'
        : 'Artwork is disabled on the new-tab page, so this preview is still. Turn on “show artwork on the new-tab page” below to enable both.'));
    picker.appendChild(panel);

    if (presets.length > 0) {
      picker.appendChild(el('div', 'dash-sub', 'built-in presets — each sets mode, speed, density, glyph ramp, accent colour and frame rate together; mode-specific parameters are kept:'));
      const presetRow = el('div', 'art-presets');
      for (const preset of presets) {
        const button = el('button', 'ctl', '[' + preset.label + ']');
        button.type = 'button';
        button.dataset.action = 'artwork-preset';
        button.dataset.preset = preset.id;
        button.title = preset.description;
        button.setAttribute('aria-label', 'Apply preset ' + preset.label + ': ' + preset.description);
        presetRow.appendChild(button);
      }
      picker.appendChild(presetRow);
    }

    // Search + category filters.
    const filter = el('div', 'art-filter');
    const search = el('input', 'set-input art-search');
    search.type = 'search';
    search.placeholder = 'search modes, categories or descriptions…';
    search.value = artPickerFilter.query;
    search.setAttribute('aria-label', 'Filter artwork modes by name, category or description');
    search.spellcheck = false;
    search.autocomplete = 'off';
    filter.appendChild(search);
    const chips = el('div', 'art-chips');
    const cats = [];
    for (const mode of modes) {
      const cat = mode.category || 'Other';
      if (!cats.includes(cat)) cats.push(cat);
    }
    if (!cats.includes('all')) cats.unshift('all');
    const order = ['all', '3D forms', 'Landscapes', 'Cosmos', 'Systems', 'Patterns', 'Other'];
    cats.sort((a, b) => {
      const ia = order.indexOf(a), ib = order.indexOf(b);
      return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib);
    });
    for (const cat of cats) chips.appendChild(artChip(cat === 'all' ? '[all]' : '[' + cat.toLowerCase() + ']', cat));
    filter.appendChild(chips);
    filter.appendChild(el('span', 'art-count', ''));
    picker.appendChild(filter);
    search.addEventListener('input', () => {
      artPickerFilter.query = search.value;
      applyArtFilter(picker);
    });
    chips.addEventListener('click', (event) => {
      const chip = event.target.closest('.art-chip');
      if (!chip) return;
      artPickerFilter.category = chip.dataset.artCategory || 'all';
      applyArtFilter(picker);
    });

    // Mode cards: a static thumbnail, label, category and one-line purpose.
    const grid = el('div', 'art-grid');
    for (const mode of modes) {
      const cat = mode.category || 'Other';
      const selected = mode.id === art.mode;
      const card = el('button', 'art-card' + (selected ? ' selected' : ''));
      card.type = 'button';
      card.dataset.action = 'artwork-mode';
      card.dataset.mode = mode.id;
      card.dataset.category = cat;
      card.dataset.search = (mode.label + ' ' + mode.description + ' ' + cat + ' ' + mode.id).toLowerCase();
      card.setAttribute('aria-pressed', selected ? 'true' : 'false');
      card.setAttribute('aria-label', (selected ? 'Selected artwork mode ' : 'Select artwork mode ') + mode.label + ': ' + mode.description);
      const top = el('span', 'art-card-top');
      top.appendChild(el('span', 'art-card-check', selected ? '[x]' : '[ ]'));
      top.appendChild(el('span', 'art-card-label', mode.label));
      top.appendChild(el('span', 'art-card-cat', cat));
      card.appendChild(top);
      const thumb = el('canvas', 'art-thumb');
      thumb.width = 480;
      thumb.height = 200;
      thumb.setAttribute('aria-hidden', 'true');
      if (ART_STATEFUL[mode.id]) paintArtWarm(thumb, mode.id, art, ART_THUMB_OPTS, 1.72);
      else paintArtSample(thumb, mode.id, mode.id === 'static' ? 0 : 1.7, art, ART_THUMB_OPTS);
      card.appendChild(thumb);
      card.appendChild(el('span', 'art-card-desc', mode.description));
      grid.appendChild(card);
    }
    picker.appendChild(grid);
    picker.appendChild(el('div', 'art-picker-note',
      modes.length + ' built-in modes, all generated locally in this window. Nothing is downloaded, and every mode honours the speed, frame-rate, glyph, colour-density and reduced-motion controls below.'));
    applyArtFilter(picker);
    fragment.appendChild(picker);
  }

  function currentArtMode(snap) {
    const modes = Array.isArray(snap.artworkModes) ? snap.artworkModes : [];
    return modes.find((m) => m.id === snap.config.artwork.mode) || null;
  }

  function buildArtParams(fragment, snap) {
    const art = snap.config.artwork;
    const current = currentArtMode(snap);
    const params = current && Array.isArray(current.params) ? current.params : [];
    const head = el('div', 'art-param-actions');
    head.appendChild(el('div', 'dash-sub', 'mode-specific parameters for the selected mode' + (current ? ' — ' + current.label : '')));
    if (current && params.length > 0) {
      head.appendChild(actionButton('[reset ' + current.label + ' parameters]', 'artwork-mode-reset', {
        ariaLabel: 'Reset ' + current.label + ' parameters to their defaults',
        title: 'restore only this mode’s parameters; other modes and global artwork settings stay as they are',
      }));
    }
    fragment.appendChild(head);
    if (!current || params.length === 0) {
      fragment.appendChild(el('div', 'dash-note',
        '“' + (current ? current.label : art.mode) + '” has no mode-specific parameters. It uses the global speed, density, glyph ramp, colour controls, frame rate and — where relevant — span and horizon above.'));
      return;
    }
    for (const param of params) {
      const value = modeParam(art, current.id, param.id, param.default);
      const row = el('div', 'art-param-row');
      const label = el('label', 'art-param-head');
      label.setAttribute('for', 'art-param-' + param.key);
      label.appendChild(el('span', '', param.label));
      label.appendChild(el('span', 'art-param-bounds', param.min + '–' + param.max + ' · step ' + (param.step || 0.05) + ' · default ' + param.default));
      row.appendChild(label);
      const input = el('input', 'set-input');
      input.type = 'number';
      input.id = 'art-param-' + param.key;
      input.min = String(param.min);
      input.max = String(param.max);
      input.step = String(param.step || 0.05);
      input.inputMode = 'decimal';
      input.value = String(Math.round(value * 100) / 100);
      input.dataset.artParam = param.key;
      input.spellcheck = false;
      input.autocomplete = 'off';
      input.setAttribute('aria-label', param.label + ' for ' + current.label);
      row.appendChild(input);
      fragment.appendChild(row);
    }
    fragment.appendChild(el('div', 'dash-note',
      'Changes apply to the new-tab artwork and the live preview immediately; out-of-range values are rejected and snap back to what was accepted. The reset button restores only this mode’s parameters.'));
  }

  ensureArtCanvas();
  // ---------------------------------------------------------------------
  // Native entry points
  // ---------------------------------------------------------------------

  window.__bowserReceive = function receive(next) {
    if (!next || typeof next !== 'object') return;
    state.snapshot = next;
    applyConfig(next.config);

    // "Pick a random mode on every launch": the chrome document loads once per
    // window, so the first state is launch. Ask native for a different random
    // animated mode through the same command as the palette entry; it is
    // validated, saved and comes back as a regular state update.
    if (!state.artShuffleDone) {
      state.artShuffleDone = true;
      const startArt = next.config && next.config.artwork;
      if (startArt && startArt.enabled && startArt.shuffleOnLaunch) {
        window.setTimeout(() => send({ cmd: 'artwork_random' }), 0);
      }
    }

    const tab = activeTab(next);
    // Find on a site tab is a strip under the header, not a full-stage
    // overlay: native sizes the chrome view to header + strip. Internal pages
    // are drawn by the chrome document itself, so they always need full height.
    const findStrip = Boolean(isSiteTab(tab) && next.overlay === 'find');
    const internal = Boolean(tab && tab.isInternal);
    const fullChrome = !tab || internal || (next.overlay !== null && !findStrip);
    const chromeMode = fullChrome ? 'full' : (findStrip ? 'find' : 'header');
    root.dataset.chrome = chromeMode;
    root.dataset.mode = chromeMode;

    renderTabs(next);
    renderToolbar(next);
    renderStatus(next);
    renderNewtab(next);
    renderInternal(next);
    renderOverlayShell(next);
    handleOverlayTransitions(next);
    measureFind(false);

    // Artwork may need to (re)start or stop when tabs/overlays change.
    const visibleKey = `${fullChrome ? '1' : '0'}:${tab ? tab.id : 0}:${next.overlay || ''}:${next.config.artwork.mode}`;
    if (visibleKey !== artState.visibleKey) {
      artState.visibleKey = visibleKey;
      if (!fullChrome || next.overlay) {
        // Stage is hidden; skip rendering work while paused.
        if (!shouldAnimateArt()) stopArtTimer();
      } else {
        scheduleArtResize();
      }
    }
    syncArtTimer();
  };

  window.__bowserEvent = function event(ev) {
    if (!ev || typeof ev !== 'object') return;
    switch (ev.type) {
      case 'focus_omnibox':
        if (state.omniOpen) {
          dom.omnibox.focus();
          dom.omnibox.select();
        }
        break;
      case 'focus_find':
        if (state.snapshot && state.snapshot.overlay === 'find') {
          dom.findInput.focus();
          dom.findInput.select();
        }
        break;
      case 'focus_prompt':
        if (state.snapshot && state.snapshot.overlay === null && isNewtabActive(state.snapshot)) {
          dom.prompt.focus();
          dom.prompt.select();
        }
        break;
      case 'blur_chrome':
        if (document.activeElement && typeof document.activeElement.blur === 'function') {
          document.activeElement.blur();
        }
        break;
      default:
        break;
    }
  };

  // ---------------------------------------------------------------------
  // Keyboard shortcuts while the chrome UI has focus
  //
  // Every combo comes from the native keymap in the snapshot (the same
  // registry native site views use); nothing here hard-codes a chord. The
  // resolved action is sent back as `shortcut` and re-validated natively.
  // ---------------------------------------------------------------------

  function overlayKeydown(event) {
    if (event.key === 'Escape') {
      const overlay = state.snapshot ? state.snapshot.overlay : null;
      if (!overlay) return false;
      if (overlay === 'find') {
        send({ cmd: 'find_close' });
      } else if (overlay === 'permission') {
        const prompt = state.snapshot ? state.snapshot.permissionPrompt : null;
        if (prompt) send({ cmd: 'permission_decision', id: prompt.id, decision: 'deny' });
        else send({ cmd: 'overlay', kind: 'permission', open: false });
      } else {
        send({ cmd: 'overlay', kind: overlay, open: false });
      }
      event.preventDefault();
      event.stopPropagation();
      return true;
    }
    return false;
  }

  // Text-editing combinations must reach the focused field untouched even
  // when a user binds the same chord to a browser action.
  const EDITING_KEYS = ['a', 'c', 'v', 'x', 'z', 'y', 'arrowleft', 'arrowright', 'backspace', 'delete', 'home', 'end'];

  function isTextEditingTarget(target) {
    if (!target || typeof target !== 'object') return false;
    if (target instanceof HTMLTextAreaElement) return true;
    if (target instanceof HTMLInputElement) {
      return !['checkbox', 'radio', 'button', 'submit', 'reset', 'range', 'color', 'file'].includes(target.type);
    }
    return Boolean(target.isContentEditable);
  }

  function isEditingShortcut(event) {
    if (!event.ctrlKey && !event.altKey) return false;
    if (!isTextEditingTarget(event.target)) return false;
    const key = typeof event.key === 'string' ? event.key.toLowerCase() : '';
    return EDITING_KEYS.includes(key);
  }

  document.addEventListener('keydown', (event) => {
    if (event.isComposing || event.defaultPrevented || event.metaKey) return;
    const key = event.key;

    // Esc closes whichever overlay is open, including from the omnibox/find
    // inputs (their own handlers stop propagation first).
    if (key === 'Escape' && !event.ctrlKey && !event.altKey) {
      if (state.snapshot && state.snapshot.overlay) {
        const handled = overlayKeydown(event);
        if (handled) return;
      } else if (state.omniOpen) {
        send({ cmd: 'overlay', kind: 'omnibox', open: false });
        event.preventDefault();
        return;
      }
    }

    const snap = state.snapshot;
    if (!snap) return;
    if (isEditingShortcut(event)) return;
    const name = keyNameFromEvent(key) || (key === 'Unidentified' ? keyNameFromCode(event.code) : null);
    if (!name) return;
    const action = matchChord(snap, {
      ctrl: event.ctrlKey,
      shift: event.shiftKey,
      alt: event.altKey,
      key: name,
    });
    if (!action) return;
    event.preventDefault();
    if (action === 'focus_omnibox') {
      if (state.omniOpen) {
        dom.omnibox.focus();
        dom.omnibox.select();
      } else {
        requestOmnibox();
      }
      return;
    }
    send({ cmd: 'shortcut', action });
  }, true);

  // Re-measure when the header changes height (font load, density switch).
  if (typeof ResizeObserver === 'function') {
    const headerObserver = new ResizeObserver(() => measureChrome(false));
    headerObserver.observe(dom.header);
    const artObserver = new ResizeObserver(() => scheduleArtResize());
    artObserver.observe(dom.artStage.parentElement);
    const findObserver = new ResizeObserver(() => measureFind(false));
    findObserver.observe(dom.overlayFind);
  } else {
    window.addEventListener('resize', () => { measureChrome(false); scheduleArtResize(); });
  }

  window.addEventListener('resize', () => scheduleArtResize());

  if (document.fonts && document.fonts.ready && typeof document.fonts.ready.then === 'function') {
    document.fonts.ready.then(() => {
      measureChrome(true);
      scheduleArtResize();
    });
  }

  // Release any stray drag selection from double-clicking controls.
  document.addEventListener('dragstart', (event) => event.preventDefault());

  // Initial measurement happens after every handler and the receive hook are
  // installed, so the native side can immediately push the first snapshot.
  measureChrome(true);
})();
