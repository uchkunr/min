/// Zero-button, XSS-safe, collapsible dark JSON viewer injected into every tab.
/// Activates only on real JSON responses (`application/json`, `+json`, or bare `<pre>` JSON).
pub const JSON_VIEWER_SCRIPT: &str = r#"(function () {
  if (window.top !== window || window.__minJsonViewerInstalled) return;
  window.__minJsonViewerInstalled = true;

  function extractRawJson() {
    const ct = (document.contentType || '').toLowerCase();
    const isJsonContentType = ct.includes('json');

    const pres = document.querySelectorAll('pre');
    if (pres.length === 1) {
      const body = document.body;
      if (isJsonContentType || (body && body.children.length <= 2 && !body.querySelector('article, main, nav, header, section, table, h1, h2'))) {
        const text = pres[0].textContent || '';
        const trimmed = text.trim();
        if (trimmed && (trimmed[0] === '{' || trimmed[0] === '[')) {
          return trimmed;
        }
      }
    }

    if (isJsonContentType && document.body) {
      const text = (document.body.textContent || '').trim();
      if (text && (text[0] === '{' || text[0] === '[')) {
        return text;
      }
    }

    return null;
  }

  function showToast(label) {
    let toast = document.getElementById('__min_json_toast');
    if (!toast) {
      toast = document.createElement('div');
      toast.id = '__min_json_toast';
      toast.className = 'mj-toast';
      document.body.appendChild(toast);
    }
    toast.textContent = label;
    toast.classList.remove('show');
    void toast.offsetWidth;
    toast.classList.add('show');
    clearTimeout(window.__minJsonToastTimer);
    window.__minJsonToastTimer = setTimeout(() => {
      toast.classList.remove('show');
    }, 1100);
  }

  function copyText(text, label) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(() => showToast(label)).catch(() => fallbackCopy(text, label));
    } else {
      fallbackCopy(text, label);
    }
  }

  function fallbackCopy(text, label) {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand('copy');
      showToast(label);
    } catch {}
    ta.remove();
  }

  function span(cls, text) {
    const el = document.createElement('span');
    if (cls) el.className = cls;
    el.textContent = text;
    return el;
  }

  function init() {
    const raw = extractRawJson();
    if (!raw) return;

    let data;
    try {
      data = JSON.parse(raw);
    } catch {
      return;
    }

    const prettyText = JSON.stringify(data, null, 2);
    const minText = JSON.stringify(data);
    const largePayload = raw.length > 200000;

    // Ensure native border color sync matches #0b0b0d.
    let meta = document.querySelector('meta[name="theme-color"]');
    if (!meta) {
      meta = document.createElement('meta');
      meta.setAttribute('name', 'theme-color');
      document.head.appendChild(meta);
    }
    meta.setAttribute('content', '#0b0b0d');

    const style = document.createElement('style');
    style.textContent = `
      *, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }
      html, body {
        width: 100%;
        min-height: 100%;
        color-scheme: dark;
        background: #0b0b0d;
        color: #e4e4e7;
        font-family: "Cascadia Code", "JetBrains Mono", "SF Mono", Consolas, ui-monospace, monospace;
        font-size: 13.5px;
        line-height: 1.65;
        -webkit-font-smoothing: antialiased;
        tab-size: 2;
      }
      body {
        padding: 26px 28px 40px;
      }
      ::-webkit-scrollbar { width: 8px; height: 8px; background: transparent; }
      ::-webkit-scrollbar-track { background: transparent; }
      ::-webkit-scrollbar-corner { background: transparent; }
      ::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.12); border-radius: 999px; }
      ::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.22); }
      ::selection { background: rgba(245, 158, 11, 0.22); color: #fafafa; }

      .mj-root {
        display: block;
        white-space: pre-wrap;
        word-break: break-word;
      }
      .mj-line {
        position: relative;
        display: block;
        padding-left: 18px;
      }
      .mj-children {
        padding-left: 20px;
        border-left: 1px solid rgba(255, 255, 255, 0.05);
        margin-left: 6px;
      }
      .mj-node.is-collapsed > .mj-children,
      .mj-node.is-collapsed > .mj-close-line {
        display: none;
      }
      .mj-summary {
        display: none;
        color: #52525b;
        font-size: 12px;
        padding: 0 6px;
        cursor: pointer;
      }
      .mj-node.is-collapsed > .mj-open-line .mj-summary {
        display: inline;
      }
      .mj-close-inline {
        display: none;
      }
      .mj-node.is-collapsed > .mj-open-line .mj-close-inline {
        display: inline;
      }
      .mj-toggle {
        position: absolute;
        left: 0;
        top: 0;
        width: 14px;
        color: #52525b;
        cursor: pointer;
        user-select: none;
        text-align: center;
        font-size: 10px;
        line-height: 22px;
        opacity: 0;
        transition: opacity 120ms ease, color 120ms ease, transform 120ms ease;
      }
      .mj-open-line:hover > .mj-toggle,
      .mj-node.is-collapsed > .mj-open-line > .mj-toggle {
        opacity: 1;
      }
      .mj-toggle:hover { color: #e4e4e7; }
      .mj-node.is-collapsed > .mj-open-line > .mj-toggle {
        transform: rotate(-90deg);
      }

      .mj-key { color: #93c5fd; }
      .mj-str { color: #86efac; }
      .mj-num { color: #f59e0b; }
      .mj-bool { color: #c4b5fd; }
      .mj-null { color: #71717a; }
      .mj-p { color: #52525b; }
      .mj-link {
        color: #86efac;
        text-decoration: none;
      }
      .mj-link:hover {
        text-decoration: underline;
        text-underline-offset: 2px;
      }

      .mj-toast {
        position: fixed;
        right: 20px;
        bottom: 20px;
        padding: 6px 12px;
        border-radius: 8px;
        background: rgba(24, 24, 28, 0.94);
        border: 1px solid rgba(255, 255, 255, 0.1);
        color: #e4e4e7;
        font-family: system-ui, -apple-system, sans-serif;
        font-size: 12px;
        letter-spacing: 0.01em;
        opacity: 0;
        transform: translateY(6px);
        pointer-events: none;
        transition: opacity 150ms ease, transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
      }
      .mj-toast.show {
        opacity: 1;
        transform: translateY(0);
      }
    `;

    function buildString(val) {
      const wrap = document.createElement('span');
      wrap.appendChild(span('mj-p', '"'));
      if (/^https?:\/\/\S+$/i.test(val)) {
        const a = document.createElement('a');
        a.className = 'mj-link';
        a.href = val;
        a.textContent = val;
        wrap.appendChild(a);
      } else {
        wrap.appendChild(span('mj-str', JSON.stringify(val).slice(1, -1)));
      }
      wrap.appendChild(span('mj-p', '"'));
      return wrap;
    }

    function buildValue(val, keyName, hasComma, depth) {
      const isObj = val !== null && typeof val === 'object';
      if (!isObj) {
        const line = document.createElement('div');
        line.className = 'mj-line';
        if (keyName !== null) {
          line.appendChild(span('mj-p', '"'));
          line.appendChild(span('mj-key', keyName));
          line.appendChild(span('mj-p', '": '));
        }
        if (typeof val === 'string') {
          line.appendChild(buildString(val));
        } else if (typeof val === 'number') {
          line.appendChild(span('mj-num', String(val)));
        } else if (typeof val === 'boolean') {
          line.appendChild(span('mj-bool', String(val)));
        } else {
          line.appendChild(span('mj-null', 'null'));
        }
        if (hasComma) line.appendChild(span('mj-p', ','));
        return line;
      }

      const isArray = Array.isArray(val);
      const entries = isArray ? val.map((v, i) => [null, v]) : Object.entries(val);
      const openCh = isArray ? '[' : '{';
      const closeCh = isArray ? ']' : '}';

      if (entries.length === 0) {
        const line = document.createElement('div');
        line.className = 'mj-line';
        if (keyName !== null) {
          line.appendChild(span('mj-p', '"'));
          line.appendChild(span('mj-key', keyName));
          line.appendChild(span('mj-p', '": '));
        }
        line.appendChild(span('mj-p', openCh + closeCh + (hasComma ? ',' : '')));
        return line;
      }

      const node = document.createElement('div');
      node.className = 'mj-node';
      if (largePayload && depth >= 2) {
        node.classList.add('is-collapsed');
      }

      const openLine = document.createElement('div');
      openLine.className = 'mj-line mj-open-line';

      const toggle = document.createElement('span');
      toggle.className = 'mj-toggle';
      toggle.textContent = '▾';
      openLine.appendChild(toggle);

      if (keyName !== null) {
        openLine.appendChild(span('mj-p', '"'));
        openLine.appendChild(span('mj-key', keyName));
        openLine.appendChild(span('mj-p', '": '));
      }
      openLine.appendChild(span('mj-p', openCh));

      const countLabel = isArray
        ? `${entries.length} ${entries.length === 1 ? 'item' : 'items'}`
        : `${entries.length} ${entries.length === 1 ? 'key' : 'keys'}`;
      const summary = span('mj-summary', countLabel);
      openLine.appendChild(summary);

      const closeInline = span('mj-p mj-close-inline', closeCh + (hasComma ? ',' : ''));
      openLine.appendChild(closeInline);

      const toggleFn = (e) => {
        if (e.shiftKey) {
          const shouldCollapse = !node.classList.contains('is-collapsed');
          node.querySelectorAll('.mj-node').forEach((child) => {
            child.classList.toggle('is-collapsed', shouldCollapse);
          });
          node.classList.toggle('is-collapsed', shouldCollapse);
        } else {
          node.classList.toggle('is-collapsed');
        }
      };
      toggle.addEventListener('click', toggleFn);
      summary.addEventListener('click', toggleFn);

      const children = document.createElement('div');
      children.className = 'mj-children';
      for (let i = 0; i < entries.length; i++) {
        const [k, v] = entries[i];
        children.appendChild(buildValue(v, k, i < entries.length - 1, depth + 1));
      }

      const closeLine = document.createElement('div');
      closeLine.className = 'mj-line mj-close-line';
      closeLine.appendChild(span('mj-p', closeCh + (hasComma ? ',' : '')));

      node.appendChild(openLine);
      node.appendChild(children);
      node.appendChild(closeLine);
      return node;
    }

    const root = document.createElement('div');
    root.className = 'mj-root';
    root.appendChild(buildValue(data, null, false, 0));

    const charset = document.createElement('meta');
    charset.setAttribute('charset', 'utf-8');
    document.head.replaceChildren(charset, meta, style);
    document.body.replaceChildren(root);

    // Keyboard copy: Ctrl+C copies formatted JSON when nothing is selected;
    // Ctrl+Shift+C copies minified JSON.
    window.addEventListener('keydown', (e) => {
      const isMod = e.ctrlKey || e.metaKey;
      if (!isMod || e.altKey) return;
      if (e.key.toLowerCase() !== 'c') return;

      if (e.shiftKey) {
        e.preventDefault();
        copyText(minText, 'Copied minified');
        return;
      }

      const sel = window.getSelection();
      if (!sel || sel.toString().length === 0) {
        e.preventDefault();
        copyText(prettyText, 'Copied');
      }
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init, { once: true });
  } else {
    init();
  }
})();
"#;
