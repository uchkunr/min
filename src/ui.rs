use std::sync::OnceLock;

/// Embedded variable Outfit font (Latin woff2, weights 300-600) — instant, offline, zero FOUT.
const OUTFIT_WOFF2_B64: &str = include_str!("../assets/outfit.b64");

/// Invisible top-edge window drag + double-click maximize + dynamic theme-color sync.
/// Never intercepts clicks on links, buttons, inputs, or interactive controls.
pub const TOP_DRAG_SCRIPT: &str = r#"(function () {
  if (window.top !== window || window.__minTopDragInstalled) return;
  window.__minTopDragInstalled = true;

  const DRAG_ZONE_PX = 24;
  const INTERACTIVE_SELECTOR = [
    'a', 'button', 'input', 'textarea', 'select', 'label', 'summary',
    '[role="button"]', '[role="link"]', '[role="menuitem"]', '[role="tab"]',
    '[role="checkbox"]', '[role="switch"]', '[contenteditable="true"]',
    '[draggable="true"]'
  ].join(',');

  function isInteractive(target) {
    return target && typeof target.closest === 'function' && !!target.closest(INTERACTIVE_SELECTOR);
  }

  window.addEventListener('mousedown', (e) => {
    if (e.button !== 0 || e.clientY > DRAG_ZONE_PX) return;
    if (isInteractive(e.target)) return;
    if (!window.ipc) return;
    e.preventDefault();
    window.ipc.postMessage(JSON.stringify({ type: 'drag_window' }));
  }, true);

  window.addEventListener('dblclick', (e) => {
    if (e.button !== 0 || e.clientY > DRAG_ZONE_PX) return;
    if (isInteractive(e.target)) return;
    if (!window.ipc) return;
    e.preventDefault();
    window.ipc.postMessage(JSON.stringify({ type: 'toggle_maximize' }));
  }, true);

  // Sync native window border color with the current website's actual color.
  let lastColorKey = '';
  let colorTimer = null;

  function parseCssColor(raw) {
    if (!raw || raw === 'transparent') return null;
    const probe = document.createElement('span');
    probe.style.color = '';
    probe.style.color = raw;
    if (!probe.style.color) return null;
    probe.style.display = 'none';
    (document.documentElement || document.body).appendChild(probe);
    const computed = getComputedStyle(probe).color;
    probe.remove();
    const m = computed.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/);
    if (!m) return null;
    const a = m[4] === undefined ? 1 : parseFloat(m[4]);
    if (a < 0.85) return null;
    return [Number(m[1]), Number(m[2]), Number(m[3])];
  }

  function detectThemeColor() {
    const metas = document.querySelectorAll('meta[name="theme-color"]');
    for (const meta of metas) {
      const media = meta.getAttribute('media');
      if (media && !matchMedia(media).matches) continue;
      const content = meta.getAttribute('content');
      const parsed = parseCssColor(content);
      if (parsed) return parsed;
    }

    const candidates = [document.body, document.documentElement];
    const topEl = document.elementFromPoint(Math.floor(window.innerWidth / 2), 2);
    if (topEl) {
      let cur = topEl;
      for (let i = 0; i < 6 && cur; i++) {
        const bg = parseCssColor(getComputedStyle(cur).backgroundColor);
        if (bg) return bg;
        cur = cur.parentElement;
      }
    }

    for (const el of candidates) {
      if (!el) continue;
      const bg = parseCssColor(getComputedStyle(el).backgroundColor);
      if (bg) return bg;
    }
    return [11, 11, 13];
  }

  function reportThemeColor() {
    if (!window.ipc || !document.documentElement) return;
    const rgb = detectThemeColor();
    const key = rgb.join(',');
    if (key === lastColorKey) return;
    lastColorKey = key;
    window.ipc.postMessage(JSON.stringify({
      type: 'theme_color',
      r: rgb[0],
      g: rgb[1],
      b: rgb[2]
    }));
  }

  function scheduleReport() {
    clearTimeout(colorTimer);
    colorTimer = setTimeout(reportThemeColor, 120);
  }

  window.addEventListener('DOMContentLoaded', () => {
    reportThemeColor();
    const observer = new MutationObserver(scheduleReport);
    if (document.head) {
      observer.observe(document.head, { childList: true, subtree: true, attributes: true, attributeFilter: ['content', 'media'] });
    }
    if (document.documentElement) {
      observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class', 'style', 'data-theme', 'data-color-mode'] });
    }
    if (document.body) {
      observer.observe(document.body, { attributes: true, attributeFilter: ['class', 'style', 'data-theme'] });
    }
  });
  window.addEventListener('load', scheduleReport);
  try {
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', scheduleReport);
  } catch {}
})();
"#;

/// Capture-phase keybinding bridge for macOS/Linux (uses Cmd on macOS or Ctrl elsewhere).
/// Sends virtual key codes matching `keybindings::vk` so Rust stays the single source of truth.
#[cfg(not(windows))]
pub const KEYBINDING_FALLBACK_SCRIPT: &str = r#"(function () {
  if (window.__minKeysInstalled) return;
  window.__minKeysInstalled = true;

  const isMac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || '');

  function mapVk(e) {
    if (e.key === 'Tab') return 0x09;
    if (e.key === 'Escape') return 0x1B;
    if (e.key === 'ArrowLeft') return 0x25;
    if (e.key === 'ArrowRight') return 0x27;
    if (e.key === 'F5') return 0x74;
    if (e.key === 'F11') return 0x7A;
    if (e.code && e.code.startsWith('Digit')) {
      const d = Number(e.code.slice(5));
      if (d >= 1 && d <= 9) return 0x30 + d;
    }
    if (e.code && e.code.startsWith('Key') && e.code.length === 4) {
      return e.code.charCodeAt(3);
    }
    const ch = (e.key || '').toUpperCase();
    if (ch.length === 1 && ch >= 'A' && ch <= 'Z') return ch.charCodeAt(0);
    return 0;
  }

  window.addEventListener('keydown', (e) => {
    if (!window.ipc) return;
    const ctrl = isMac ? (e.metaKey || e.ctrlKey) : e.ctrlKey;
    const shift = e.shiftKey;
    const alt = e.altKey;
    const vk = mapVk(e);
    if (!vk) return;

    const isHandled =
      (ctrl && !alt && [0x09, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x4B, 0x4C, 0x4E, 0x52, 0x54, 0x57].includes(vk)) ||
      (!ctrl && !shift && alt && (vk === 0x25 || vk === 0x27)) ||
      (!ctrl && !shift && !alt && (vk === 0x74 || vk === 0x7A || vk === 0x1B));

    if (!isHandled) return;
    e.preventDefault();
    e.stopPropagation();
    window.ipc.postMessage(JSON.stringify({ type: 'key_action', ctrl, shift, alt, vk }));
  }, true);
})();
"#;

/// Smooth GPU-composited blur applied to the active tab while the Ctrl+L palette is open.
pub const PAGE_BLUR_ON_JS: &str = r#"(function () {
  const id = '__min_blur_style';
  if (!document.getElementById(id)) {
    const s = document.createElement('style');
    s.id = id;
    s.textContent = 'html { transition: filter 200ms cubic-bezier(0.16, 1, 0.3, 1) !important; } html.__min_blurred { filter: blur(14px) brightness(0.76) saturate(110%) !important; pointer-events: none !important; user-select: none !important; }';
    (document.head || document.documentElement).appendChild(s);
  }
  document.documentElement.classList.add('__min_blurred');
})();"#;

pub const PAGE_BLUR_OFF_JS: &str = r#"(function () {
  document.documentElement.classList.remove('__min_blurred');
})();"#;

pub fn start_page_html() -> &'static str {
    static HTML: OnceLock<String> = OnceLock::new();
    HTML.get_or_init(|| build_palette_html(false))
}

pub fn command_bar_html() -> &'static str {
    static HTML: OnceLock<String> = OnceLock::new();
    HTML.get_or_init(|| build_palette_html(true))
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn error_page_html(url: &str, reason: &str) -> String {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| {
            let h = u.host_str()?;
            Some(match u.port() {
                Some(port) => format!("{h}:{port}"),
                None => h.to_string(),
            })
        })
        .unwrap_or_else(|| url.to_string());
    let title = if host.is_empty() {
        "Could not reach this page".to_string()
    } else {
        format!("Could not reach {}", escape_html(&host))
    };

    ERROR_PAGE_TEMPLATE
        .replace("__OUTFIT_B64__", OUTFIT_WOFF2_B64)
        .replace("__TITLE__", &title)
        .replace("__REASON__", &escape_html(reason))
}

const ERROR_PAGE_TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>min</title>
<style>
  @font-face {
    font-family: "Outfit";
    font-style: normal;
    font-weight: 300 600;
    font-display: swap;
    src: url("data:font/woff2;base64,__OUTFIT_B64__") format("woff2");
  }
  *, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: 100%;
    height: 100%;
    overflow: hidden;
    color-scheme: dark;
    background: #0b0b0d;
    color: #f4f4f5;
    font-family: "Outfit", "Segoe UI Variable Display", system-ui, -apple-system, sans-serif;
    -webkit-font-smoothing: antialiased;
    user-select: none;
  }
  body {
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .wrap {
    width: min(440px, 100%);
    transform: translateY(-4vh);
  }
  h1 {
    font-size: 20px;
    font-weight: 500;
    letter-spacing: -0.02em;
    color: #f4f4f5;
    margin-bottom: 8px;
    word-break: break-word;
  }
  p {
    font-size: 14px;
    font-weight: 400;
    color: #71717a;
    margin-bottom: 18px;
  }
  .hint {
    font-size: 12px;
    color: #52525b;
    letter-spacing: 0.01em;
  }
</style>
</head>
<body>
  <div class="wrap">
    <h1>__TITLE__</h1>
    <p>__REASON__</p>
    <div class="hint">Ctrl+R to retry · Ctrl+L to edit</div>
  </div>
<script>
  document.addEventListener('mousedown', (e) => {
    if (e.button === 0 && window.ipc) {
      e.preventDefault();
      window.ipc.postMessage(JSON.stringify({ type: 'drag_window' }));
    }
  });
</script>
</body>
</html>
"#;

fn build_palette_html(is_overlay: bool) -> String {
    let body_class = if is_overlay { "overlay" } else { "start" };
    let logo = if is_overlay {
        ""
    } else {
        concat!(
            r#"<img class="logo" alt="min" draggable="false" src="data:image/png;base64,"#,
            include_str!(concat!(env!("OUT_DIR"), "/logo.b64")),
            r#"" />"#
        )
    };
    PALETTE_TEMPLATE
        .replace("__OUTFIT_B64__", OUTFIT_WOFF2_B64)
        .replace("__LOGO__", logo)
        .replace("__BODY_CLASS__", body_class)
        .replace("__IS_OVERLAY__", if is_overlay { "true" } else { "false" })
}

const PALETTE_TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>min</title>
<style>
  @font-face {
    font-family: "Outfit";
    font-style: normal;
    font-weight: 300 600;
    font-display: swap;
    src: url("data:font/woff2;base64,__OUTFIT_B64__") format("woff2");
  }

  *, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }

  html, body {
    width: 100%;
    height: 100%;
    overflow: hidden;
    color-scheme: dark;
    font-family: "Outfit", "Segoe UI Variable Display", system-ui, -apple-system, sans-serif;
    -webkit-font-smoothing: antialiased;
    user-select: none;
    color: #f4f4f5;
  }

  body.start {
    background: #0b0b0d;
    background-image: radial-gradient(720px 400px at 50% 42%, rgba(255, 255, 255, 0.028), transparent 75%);
  }

  body.overlay {
    background: rgba(7, 7, 10, 0);
    transition: background 190ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  body.overlay.is-open {
    background: rgba(7, 7, 10, 0.62);
  }

  body.overlay.is-closing {
    background: rgba(7, 7, 10, 0);
    pointer-events: none;
  }

  .stage {
    --search-top: 18vh;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: var(--search-top) 16px 20px;
  }

  body.start .stage {
    --search-top: 42vh;
  }

  .logo {
    position: absolute;
    bottom: calc(100% - var(--search-top) + 16px);
    width: 48px;
    height: 48px;
    pointer-events: none;
  }

  .dialog {
    --icon-size: 16px;
    --row-gap: 8px;
    --list-inset: 4px;
    --item-inset: 6px;
    width: min(460px, 100%);
    background: rgba(20, 20, 24, 0.96);
    border: 1px solid rgba(255, 255, 255, 0.09);
    border-radius: 12px;
    box-shadow:
      0 26px 70px rgba(0, 0, 0, 0.62),
      0 6px 18px rgba(0, 0, 0, 0.36),
      inset 0 1px 0 rgba(255, 255, 255, 0.06);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    transform-origin: center top;
    transition:
      opacity 180ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 220ms cubic-bezier(0.16, 1, 0.3, 1),
      border-color 180ms ease;
  }

  body.start .dialog {
    width: min(520px, 100%);
    border-radius: 12px;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.25);
    animation: enter 240ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  body.start input {
    font-size: 15px;
  }

  body.start input::placeholder {
    color: #94949e;
  }

  body.start .list {
    max-height: min(290px, calc(100vh - var(--search-top) - 60px));
  }

  body.start .section-label {
    color: #92929c;
    font-size: 11px;
  }

  .favicon {
    width: var(--icon-size);
    height: var(--icon-size);
    flex: none;
    display: grid;
    place-items: center;
    font-size: 12px;
    font-weight: 500;
    line-height: 1;
  }

  .favicon img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    filter: url(#favicon-contrast);
  }

  body.start .dialog.reopen {
    animation: enter 200ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  body.overlay .dialog {
    opacity: 0;
    transform: translateY(-10px) scale(0.975);
  }

  body.overlay.is-open .dialog {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  body.overlay.is-closing .dialog {
    opacity: 0;
    transform: translateY(-6px) scale(0.985);
    transition:
      opacity 130ms cubic-bezier(0.4, 0, 1, 1),
      transform 140ms cubic-bezier(0.4, 0, 1, 1);
  }

  .dialog:focus-within {
    border-color: rgba(255, 255, 255, 0.14);
  }

  .search-row {
    display: flex;
    align-items: center;
    gap: var(--row-gap);
    height: 42px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
    transition: border-color 160ms ease;
  }

  .search-row.solo {
    border-bottom-color: transparent;
  }

  .search-icon {
    width: var(--icon-size);
    height: var(--icon-size);
    margin-left: calc(var(--list-inset) + var(--item-inset));
    flex-shrink: 0;
    color: #71717a;
    transition: color 160ms ease;
  }

  .search-row:focus-within .search-icon {
    color: #d4d4d8;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    appearance: none;
    padding: 0;
    margin-right: calc(var(--list-inset) + var(--item-inset));
    border: 0;
    outline: none;
    background: transparent;
    color: #f4f4f5;
    font-family: "Outfit", "Segoe UI Variable Display", system-ui, sans-serif;
    font-size: 14.5px;
    font-weight: 400;
    letter-spacing: -0.01em;
    caret-color: #f59e0b;
    user-select: text;
  }

  input::placeholder {
    color: #63636e;
    font-weight: 400;
  }

  input::selection {
    background: rgba(245, 158, 11, 0.28);
    color: #ffffff;
  }

  .list-wrap {
    display: grid;
    grid-template-rows: 1fr;
    transition: grid-template-rows 180ms cubic-bezier(0.16, 1, 0.3, 1), opacity 160ms ease;
  }

  .list-wrap.empty {
    grid-template-rows: 0fr;
    opacity: 0;
  }

  .list {
    overflow-x: hidden;
    overflow-y: auto;
    max-height: 290px;
    padding: var(--list-inset);
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.14) transparent;
  }

  .list-wrap.empty .list {
    padding-top: 0;
    padding-bottom: 0;
  }

  .list::-webkit-scrollbar {
    width: 5px;
    background: transparent;
  }

  .list::-webkit-scrollbar-track {
    background: transparent;
  }

  .list::-webkit-scrollbar-corner {
    background: transparent;
  }

  .list::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 999px;
  }

  .section-label {
    font-size: 10.5px;
    font-weight: 500;
    color: #6b6b76;
    padding: 4px var(--item-inset) 3px;
    letter-spacing: 0.02em;
  }

  .item {
    display: flex;
    align-items: center;
    gap: var(--row-gap);
    height: 34px;
    padding: 0 var(--item-inset);
    border-radius: 8px;
    cursor: default;
    color: #b4b4bd;
    transition:
      background 120ms cubic-bezier(0.16, 1, 0.3, 1),
      color 120ms ease,
      transform 120ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .item .icon {
    width: var(--icon-size);
    height: var(--icon-size);
    flex-shrink: 0;
    color: #6e6e79;
    transition: color 120ms ease;
  }

  .item .label {
    flex: 1;
    min-width: 0;
    font-size: 13.5px;
    font-weight: 400;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item .meta {
    font-size: 11px;
    color: #5c5c66;
    white-space: nowrap;
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item .enter-glyph {
    opacity: 0;
    transform: translateX(-4px);
    font-size: 13px;
    color: #a1a1aa;
    transition: opacity 120ms ease, transform 140ms cubic-bezier(0.16, 1, 0.3, 1);
    flex-shrink: 0;
  }

  .item.active {
    background: rgba(255, 255, 255, 0.08);
    color: #fafafa;
  }

  .item.active .icon {
    color: #e4e4e7;
  }

  .item.active .label {
    font-weight: 500;
  }

  .item.active .meta {
    display: none;
  }

  .item.active .enter-glyph {
    opacity: 1;
    transform: translateX(0);
  }

  @keyframes enter {
    from { opacity: 0; transform: translateY(-8px) scale(0.98); }
    to   { opacity: 1; transform: translateY(0) scale(1); }
  }
</style>
</head>
<body class="__BODY_CLASS__">
  <!-- Lighten only uniformly dark icons. Keep their original alpha and silhouette. -->
  <svg width="0" height="0" style="position:absolute" aria-hidden="true">
    <filter id="favicon-contrast" primitiveUnits="objectBoundingBox" color-interpolation-filters="sRGB">
      <feMorphology operator="dilate" radius="1" />
      <feColorMatrix values="0 0 0 0 0.86
                             0 0 0 0 0.86
                             0 0 0 0 0.90
                            -1 -1 -1 0 1.4" />
      <feComposite in2="SourceGraphic" operator="atop" />
    </filter>
  </svg>
  <div class="stage" id="stage">
    __LOGO__
    <form class="dialog" id="dialog" autocomplete="off">
      <div class="search-row solo" id="searchRow">
        <svg class="search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <circle cx="11" cy="11" r="7.5"></circle>
          <path d="m20 20-3.8-3.8"></path>
        </svg>
        <input
          id="q"
          type="text"
          placeholder="Search Google or enter URL..."
          aria-label="Search Google or enter URL"
          role="combobox"
          aria-autocomplete="list"
          aria-controls="list"
          aria-expanded="false"
          spellcheck="false"
          autocapitalize="off"
          autocomplete="off"
          autofocus
        />
      </div>
      <div class="list-wrap empty" id="listWrap">
        <div class="list" id="list" role="listbox" aria-label="Results"></div>
      </div>
    </form>
  </div>

<script>
  const IS_OVERLAY = __IS_OVERLAY__;
  const input = document.getElementById('q');
  const stage = document.getElementById('stage');
  const dialog = document.getElementById('dialog');
  const searchRow = document.getElementById('searchRow');
  const listWrap = document.getElementById('listWrap');
  const listEl = document.getElementById('list');

  let state = { tabs: [], recent: [], activeTab: 0 };
  let suggestions = [];
  let suggestionsQuery = '';
  let suggestTimer = null;
  let visibleItems = [];
  let selectedIdx = -1;
  let resultsOpen = IS_OVERLAY;
  const favicons = new Map();

  const TAB_ICON = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="3"></rect><path d="M3 9h18"></path></svg>';
  const CLOCK_ICON = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.5"></circle><path d="M12 7.5v4.8l3 1.7"></path></svg>';
  const SEARCH_ICON = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"></circle><path d="m19.5 19.5-3.4-3.4"></path></svg>';
  const ENTER_GLYPH = '<span class="enter-glyph">↵</span>';

  function esc(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function recentSite(url) {
    try {
      const site = new URL(url);
      return site.pathname === '/search' && site.searchParams.has('q') ? null : site;
    } catch {
      return null;
    }
  }

  function compactHost(site) {
    return site ? site.hostname.replace(/^www\./, '') : 'Google';
  }

  function recentIcon(site) {
    if (IS_OVERLAY) return CLOCK_ICON;
    if (!site) return SEARCH_ICON;
    const initial = compactHost(site).charAt(0).toUpperCase();
    const src = site.protocol === 'https:' ? site.origin + '/favicon.ico' : '';
    return `<span class="favicon" aria-hidden="true" data-src="${esc(src)}">${esc(initial)}</span>`;
  }

  // Reuse the icon when keystrokes or new suggestions rebuild the list.
  function showFavicon(slot) {
    const src = slot.dataset.src;
    if (!src) return;
    let img = favicons.get(src);
    if (!img) {
      img = new Image();
      img.alt = '';
      img.referrerPolicy = 'no-referrer';
      img.src = src;
      favicons.set(src, img);
    }
    if (img.naturalWidth) slot.replaceChildren(img);
    else if (!img.complete) img.onload = () => slot.replaceChildren(img);
  }

  function looksLikeUrl(q) {
    return /^https?:\/\//i.test(q) || (!q.includes(' ') && q.includes('.'));
  }

  function requestSuggestions(q) {
    clearTimeout(suggestTimer);
    if (!q || looksLikeUrl(q)) {
      suggestions = [];
      suggestionsQuery = '';
      return;
    }
    suggestTimer = setTimeout(() => {
      if (window.ipc) {
        window.ipc.postMessage(JSON.stringify({ type: 'suggest', query: q }));
      }
    }, 95);
  }

  function render() {
    const qRaw = input.value.trim();
    const q = qRaw.toLowerCase();
    const selected = visibleItems[selectedIdx];
    visibleItems = [];
    if (!resultsOpen) {
      selectedIdx = -1;
      showResults('');
      return;
    }

    const matchingTabs = (state.tabs || [])
      .map((t, idx) => ({ ...t, idx: typeof t.index === 'number' ? t.index : idx }))
      .filter((t) => {
        if (!q) return true;
        return (t.label || '').toLowerCase().includes(q) || (t.url || '').toLowerCase().includes(q);
      });

    const matchingRecent = [];
    const seenLabels = new Set();
    const seenSites = new Set();
    for (const item of state.recent || []) {
      const label = item.label.trim().toLowerCase();
      if (q && !label.includes(q) && !item.url.toLowerCase().includes(q)) continue;
      const site = recentSite(item.url);
      const host = site?.host.replace(/^www\./, '');
      if (seenLabels.has(label) || (!IS_OVERLAY && host && seenSites.has(host))) continue;
      seenLabels.add(label);
      if (host) seenSites.add(host);
      matchingRecent.push({ ...item, site });
      if (matchingRecent.length === (IS_OVERLAY && !q ? 6 : 4)) break;
    }
    const liveSuggestions = (q && suggestionsQuery.toLowerCase() === q)
      ? suggestions.filter((s) => !seenLabels.has(s.toLowerCase()))
      : [];

    let html = '';

    if ((IS_OVERLAY && matchingTabs.length > 1) || (q && matchingTabs.some(t => t.url))) {
      html += '<div class="section-label">Open tabs</div>';
      for (const t of matchingTabs) {
        const i = visibleItems.length;
        visibleItems.push({ kind: 'tab', index: t.idx });
        const meta = t.idx === state.activeTab ? 'Current' : IS_OVERLAY ? compactHost(recentSite(t.url)) : '';
        html += `<div class="item" data-i="${i}">${TAB_ICON}<span class="label">${esc(t.label || 'New tab')}</span><span class="meta">${esc(meta)}</span>${ENTER_GLYPH}</div>`;
      }
    }

    if (liveSuggestions.length > 0) {
      html += '<div class="section-label">Suggestions</div>';
      for (const s of liveSuggestions) {
        const i = visibleItems.length;
        visibleItems.push({ kind: 'url', value: s });
        const meta = IS_OVERLAY ? '<span class="meta">Google</span>' : '';
        html += `<div class="item" data-i="${i}">${SEARCH_ICON}<span class="label">${esc(s)}</span>${meta}${ENTER_GLYPH}</div>`;
      }
    }

    if (matchingRecent.length > 0) {
      html += '<div class="section-label">Recent</div>';
      for (const r of matchingRecent) {
        const i = visibleItems.length;
        visibleItems.push({ kind: 'url', value: r.url });
        const meta = IS_OVERLAY ? `<span class="meta">${esc(compactHost(r.site))}</span>` : '';
        html += `<div class="item" data-i="${i}">${recentIcon(r.site)}<span class="label">${esc(r.label)}</span>${meta}${ENTER_GLYPH}</div>`;
      }
    }

    // Late suggestions can insert rows above a keyboard selection.
    selectedIdx = selected ? visibleItems.findIndex((item) =>
      item.kind === selected.kind && item.index === selected.index && item.value === selected.value
    ) : -1;
    showResults(html);
  }

  function showResults(html) {
    const isEmpty = html === '';
    listEl.innerHTML = html;
    searchRow.classList.toggle('solo', isEmpty);
    listWrap.classList.toggle('empty', isEmpty);
    input.setAttribute('aria-expanded', String(!isEmpty));
    listEl.querySelectorAll('.favicon').forEach(showFavicon);

    listEl.querySelectorAll('.item').forEach((el) => {
      el.id = 'result-' + el.dataset.i;
      el.setAttribute('role', 'option');
      el.addEventListener('mousemove', () => {
        if (selectedIdx === Number(el.dataset.i)) return;
        selectedIdx = Number(el.dataset.i);
        updateActiveClass();
      });
      el.addEventListener('mousedown', (e) => {
        e.preventDefault();
        selectedIdx = Number(el.dataset.i);
        activateSelected();
      });
    });
    updateActiveClass();
  }

  function updateActiveClass() {
    listEl.querySelectorAll('.item').forEach((el) => {
      const i = Number(el.dataset.i);
      el.classList.toggle('active', i === selectedIdx);
      el.setAttribute('aria-selected', String(i === selectedIdx));
    });
    const active = listEl.querySelector('.item.active');
    if (active) {
      input.setAttribute('aria-activedescendant', active.id);
      active.scrollIntoView({ block: 'nearest' });
    } else {
      input.removeAttribute('aria-activedescendant');
      listEl.scrollTop = 0;
    }
  }

  function activateSelected() {
    const item = visibleItems[selectedIdx];
    if (!item || !window.ipc) return false;
    if (item.kind === 'tab') {
      window.ipc.postMessage(JSON.stringify({ type: 'switch_tab', index: item.index }));
    } else {
      window.ipc.postMessage(JSON.stringify({ type: 'navigate', value: item.value }));
    }
    return true;
  }

  window.__minSetData = (payload) => {
    state = payload || { tabs: [], recent: [], activeTab: 0 };
    selectedIdx = -1;
    render();
  };

  window.__minSetSuggestions = (query, items) => {
    if (input.value.trim().toLowerCase() !== String(query || '').toLowerCase()) return;
    suggestionsQuery = query || '';
    suggestions = Array.isArray(items) ? items : [];
    render();
  };

  window.__minResetStartPage = (payload) => {
    state = payload || state;
    resultsOpen = false;
    clearTimeout(suggestTimer);
    input.value = '';
    suggestions = [];
    suggestionsQuery = '';
    selectedIdx = -1;
    render();
    dialog.classList.remove('reopen');
    void dialog.offsetWidth;
    dialog.classList.add('reopen');
    input.focus();
  };

  window.__minOpenCommand = (url, payload) => {
    state = payload || state;
    input.value = url || '';
    suggestions = [];
    suggestionsQuery = '';
    selectedIdx = -1;
    render();

    document.body.classList.remove('is-closing');
    document.body.classList.remove('is-open');
    void document.body.offsetWidth;
    requestAnimationFrame(() => {
      document.body.classList.add('is-open');
      input.focus();
      input.select();
    });
  };

  window.__minCloseCommand = () => {
    clearTimeout(suggestTimer);
    document.body.classList.remove('is-open');
    document.body.classList.add('is-closing');
  };

  window.__minDismissResults = () => {
    if (IS_OVERLAY || !resultsOpen) return;
    clearTimeout(suggestTimer);
    resultsOpen = false;
    render();
  };

  input.addEventListener('input', () => {
    selectedIdx = -1;
    const q = input.value.trim();
    resultsOpen = IS_OVERLAY || !!q;
    requestSuggestions(q);
    render();
  });

  dialog.addEventListener('submit', (e) => {
    e.preventDefault();
    if (selectedIdx >= 0 && activateSelected()) return;
    const value = input.value.trim();
    if (!window.ipc) return;
    if (!value) {
      if (IS_OVERLAY) window.ipc.postMessage(JSON.stringify({ type: 'close_command' }));
      return;
    }
    window.ipc.postMessage(JSON.stringify({ type: 'navigate', value }));
  });

  input.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (e.key === 'ArrowDown') {
      if (!resultsOpen) {
        resultsOpen = true;
        render();
      }
      if (!visibleItems.length) return;
      e.preventDefault();
      selectedIdx = (selectedIdx + 1) % visibleItems.length;
      updateActiveClass();
    } else if (e.key === 'ArrowUp') {
      if (!visibleItems.length) return;
      e.preventDefault();
      selectedIdx = selectedIdx <= 0 ? visibleItems.length - 1 : selectedIdx - 1;
      updateActiveClass();
    } else if (e.key === 'Escape' && IS_OVERLAY && window.ipc) {
      e.preventDefault();
      window.ipc.postMessage(JSON.stringify({ type: 'close_command' }));
    } else if (e.key === 'Escape') {
      window.__minDismissResults();
    }
  });

  if (IS_OVERLAY) {
    stage.addEventListener('mousedown', (e) => {
      if (e.target === stage && window.ipc) {
        window.ipc.postMessage(JSON.stringify({ type: 'close_command' }));
      }
    });
    window.addEventListener('blur', () => {
      if (window.ipc) {
        window.ipc.postMessage(JSON.stringify({ type: 'close_command' }));
      }
    });
  } else {
    window.addEventListener('DOMContentLoaded', () => {
      input.focus();
      if (window.ipc) window.ipc.postMessage(JSON.stringify({ type: 'ready' }));
    });
    window.addEventListener('focus', () => input.focus());
    // Drag window from empty dark background on start page.
    document.addEventListener('mousedown', (e) => {
      if (e.button === 0 && !dialog.contains(e.target) && window.ipc) {
        e.preventDefault();
        window.__minDismissResults();
        window.ipc.postMessage(JSON.stringify({ type: 'drag_window' }));
      }
    });
    document.addEventListener('dblclick', (e) => {
      if (e.button === 0 && !dialog.contains(e.target) && window.ipc) {
        e.preventDefault();
        window.ipc.postMessage(JSON.stringify({ type: 'toggle_maximize' }));
      }
    });
  }
</script>
</body>
</html>
"#;
