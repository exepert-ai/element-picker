/*! element-picker picker.js 0.1.0 | MIT | https://github.com/exepert-ai/element-picker */
// Pick an element of a web page the way an inspector does: a highlight with
// the tag name follows the pointer, a click picks (the page never gets that
// click), Esc or a right click cancels. The result is a Pick record (see
// schema/pick.schema.json), the same record the Windows app writes.
//
// One file, no dependencies, three ways in:
//   - a host evaluates this file, then awaits ElementPicker.start({ timeout: 30 })
//     (for example through the DevTools protocol's Runtime.evaluate with
//     awaitPromise and returnByValue); it resolves with the pick's JSON, or
//     null on cancel or timeout;
//   - the extension in extension/ injects it into the active tab;
//   - a bookmarklet made by js/make-bookmarklet.mjs.
//
// Evaluating the file returns the API (and sets globalThis.ElementPicker).
globalThis.ElementPicker = (function () {
  'use strict';

  var VERSION = '0.1.0';
  var FORMAT_VERSION = 1;
  // Values longer than this are cut (in the Markdown, and for text/name in the record).
  var VALUE_LIMIT = 200;
  // outerHTML is cut at this many characters.
  var HTML_LIMIT = 1500;
  // Attribute values in the record are cut at this many characters (data: URLs…).
  var ATTRIBUTE_LIMIT = 1000;
  var UI_ATTR = 'data-element-picker';

  // The computed styles every web pick carries, in this order. Shorthands
  // (margin, padding, border) are written as the browser computes them; when
  // the sides differ and the browser gives no shorthand, the four sides are
  // listed.
  var STYLE_KEYS = [
    'color', 'backgroundColor', 'fontSize', 'fontFamily', 'fontWeight', 'lineHeight',
    'letterSpacing', 'textAlign', 'display', 'position', 'zIndex', 'width', 'height',
    'margin', 'padding', 'border', 'borderRadius', 'boxShadow', 'opacity', 'overflow',
    'gap', 'flexDirection', 'justifyContent', 'alignItems', 'flex',
    'gridTemplateColumns', 'gridTemplateRows', 'transform'
  ];

  var existing = globalThis.ElementPicker;
  if (existing && existing.version === VERSION && typeof existing.start === 'function') {
    return existing;
  }

  // ---------------------------------------------------------------- text

  // Collapses runs of whitespace to one space and trims the ends.
  function collapse(s) {
    return String(s).split(/\s+/).filter(function (w) { return w.length > 0; }).join(' ');
  }

  // Cuts s to at most limit characters (code points), the last being … when cut.
  function cut(s, limit) {
    var chars = Array.from(String(s));
    if (chars.length <= limit) return String(s);
    return chars.slice(0, Math.max(0, limit - 1)).join('') + '\u2026';
  }

  function code(s) {
    return s.indexOf('`') >= 0 ? '`` ' + s + ' ``' : '`' + s + '`';
  }

  function value(s) {
    return code(cut(collapse(s), VALUE_LIMIT));
  }

  function num(v) {
    return String(v);
  }

  function round2(v) {
    var r = Math.round(v * 100) / 100;
    return r === 0 ? 0 : r; // no -0
  }

  // ---------------------------------------------------------- the record

  function makeLabel(source, element, name) {
    if (source === 'web') return '<' + element + '>';
    var n = name == null ? '' : String(name).trim();
    return n ? element + ' "' + cut(collapse(n), 40) + '"' : element;
  }

  // Builds the record with the keys in the order the Rust type writes them,
  // leaving out optional fields that are absent.
  function record(f) {
    var p = {};
    p.version = FORMAT_VERSION;
    p.source = f.source;
    p.element = f.element;
    if (f.name != null) p.name = f.name;
    if (f.role != null) p.role = f.role;
    if (f.text != null) p.text = f.text;
    p.label = makeLabel(f.source, f.element, f.name);
    p.path = f.path || [];
    p.attributes = f.attributes || {};
    p.styles = f.styles || {};
    p.rect = { top: f.rect.top, left: f.rect.left, width: f.rect.width, height: f.rect.height, space: f.rect.space };
    var c = f.context || {};
    var ctx = {};
    ['url', 'title', 'frame_url'].forEach(function (k) { if (c[k] != null) ctx[k] = c[k]; });
    if (c.viewport) ctx.viewport = { width: c.viewport.width, height: c.viewport.height };
    ['device_pixel_ratio', 'window_title', 'process', 'pid', 'framework'].forEach(function (k) { if (c[k] != null) ctx[k] = c[k]; });
    p.context = ctx;
    if (f.component) {
      var comp = { framework: f.component.framework };
      ['name', 'file', 'line', 'column'].forEach(function (k) { if (f.component[k] != null) comp[k] = f.component[k]; });
      p.component = comp;
    }
    if (f.html != null) p.html = f.html;
    p.notes = f.notes || [];
    p.picked_at = f.picked_at || new Date().toISOString();
    return p;
  }

  function toJSON(pick) {
    return JSON.stringify(pick, null, 2);
  }

  // The same Markdown as element-picker-core's Pick::to_markdown.
  function toMarkdown(p) {
    var s = '';
    function line(t) { s += t + '\n'; }
    function pairs(obj) { return Object.keys(obj || {}).map(function (k) { return [k, obj[k]]; }); }
    line('### Picked element: ' + code(p.label));

    s += '\n#### ELEMENT\n';
    line('- ' + (p.source === 'web' ? 'tag' : 'control type') + ': ' + value(p.element));
    if (p.name != null) line('- name: ' + value(p.name));
    if (p.role != null) line('- role: ' + value(p.role));
    if (p.text != null) line('- text: ' + value(p.text));
    line('- source: ' + ({ web: 'web page', windows: 'Windows app (UI Automation)', rune: 'Rune app (UI Automation)' })[p.source]);

    s += '\n#### PATH\n';
    if (!p.path.length) s += '- none\n';
    else line(code(p.path.map(function (step) { return cut(collapse(step), VALUE_LIMIT); }).join(' > ')));

    s += '\n#### ATTRIBUTES\n';
    var attrs = pairs(p.attributes);
    if (!attrs.length) s += '- none\n';
    attrs.forEach(function (kv) { line('- ' + value(kv[0]) + ': ' + value(kv[1])); });

    s += '\n#### COMPUTED STYLES\n';
    var styles = pairs(p.styles);
    if (!styles.length) {
      s += p.source === 'web'
        ? '- none\n'
        : '- none: a native control has no CSS, and UI Automation reports no styles. For page content, use the web picker.\n';
    }
    styles.forEach(function (kv) { line('- ' + value(kv[0]) + ': ' + value(kv[1])); });

    s += '\n#### POSITION & SIZE\n';
    var space = p.rect.space === 'viewport' ? 'CSS px, relative to the viewport' : 'physical px, relative to the screen';
    line('- top: ' + num(p.rect.top) + ', left: ' + num(p.rect.left) + ', width: ' + num(p.rect.width) +
      ', height: ' + num(p.rect.height) + ' (' + space + ')');

    var c = p.component;
    if (c) {
      s += '\n#### COMPONENT\n';
      line('- framework: ' + value(c.framework));
      if (c.name != null) line('- name: ' + value(c.name));
      if (c.file != null) {
        var at = c.file;
        if (c.line != null) {
          at += ':' + c.line;
          if (c.column != null) at += ':' + c.column;
        }
        line('- file: ' + value(at));
      }
    }

    s += '\n#### CONTEXT\n';
    var x = p.context || {};
    if (x.title != null) line('- page title: ' + value(x.title));
    if (x.url != null) line('- url: ' + value(x.url));
    if (x.frame_url != null) line('- frame url: ' + value(x.frame_url));
    if (x.viewport) {
      var vp = '- viewport: ' + num(x.viewport.width) + ' \u00d7 ' + num(x.viewport.height) + ' CSS px';
      if (x.device_pixel_ratio != null) vp += ', device pixel ratio ' + num(x.device_pixel_ratio);
      line(vp);
    }
    if (x.window_title != null) line('- window: ' + value(x.window_title));
    if (x.process != null) line('- process: ' + value(x.process) + (x.pid != null ? ' (pid ' + x.pid + ')' : ''));
    if (x.framework != null) line('- framework: ' + value(x.framework));
    line('- picked at: ' + p.picked_at);

    if (p.html != null) {
      s += '\n#### HTML\n';
      var fence = p.html.indexOf('```') >= 0 ? '~~~~' : '```';
      line(fence + 'html\n' + cut(p.html.trim(), HTML_LIMIT) + '\n' + fence);
    }

    if (p.notes && p.notes.length) {
      s += '\n#### NOTES\n';
      p.notes.forEach(function (n) { line('- ' + collapse(n)); });
    }

    line('\n_Values over ' + VALUE_LIMIT + ' characters are cut and end with \u2026; HTML is cut at ' + HTML_LIMIT + ' characters._');
    return s;
  }

  // ------------------------------------------------------------ capture

  function isUi(el) {
    return !!(el && el.nodeType === 1 && el.hasAttribute && el.hasAttribute(UI_ATTR));
  }

  function cssEscape(s) {
    if (globalThis.CSS && CSS.escape) return CSS.escape(s);
    return String(s).replace(/[^a-zA-Z0-9_\u00a0-\uffff-]/g, function (ch) { return '\\' + ch; });
  }

  // One selector step for el: tag, #id, up to three classes, and
  // :nth-of-type(n) when that is still not unique among its siblings.
  function step(el) {
    var tag = el.localName;
    var root = el.getRootNode ? el.getRootNode() : el.ownerDocument;
    var id = el.getAttribute('id');
    var idPart = id && /^\S+$/.test(id) ? '#' + cssEscape(id) : '';
    var uniqueId = false;
    if (idPart) {
      try { uniqueId = root.querySelectorAll(idPart).length === 1; } catch (e) { uniqueId = false; }
    }
    var classes = [];
    var cls = el.getAttribute('class');
    if (cls) classes = cls.split(/\s+/).filter(Boolean).slice(0, 3);
    var out = tag + idPart + classes.map(function (c) { return '.' + cssEscape(c); }).join('');
    var parent = el.parentNode;
    if (!uniqueId && parent && parent.children) {
      var index = 0;
      var same = 0;
      var alike = 0;
      for (var i = 0; i < parent.children.length; i++) {
        var sib = parent.children[i];
        if (sib.localName !== tag) continue;
        same++;
        if (sib === el) { index = same; continue; }
        if ((sib.getAttribute('id') || '') === (id || '') &&
          classes.every(function (c) { return sib.classList && sib.classList.contains(c); })) alike++;
      }
      if (alike > 0) out += ':nth-of-type(' + index + ')';
    }
    return out;
  }

  // From the top page's root to el, through shadow roots and frames.
  function pathOf(el) {
    var steps = [];
    var node = el;
    var guard = 0;
    while (node && guard++ < 1000) {
      if (node.nodeType === 1) {
        steps.push(step(node));
        var parent = node.parentNode;
        if (parent && parent.nodeType === 11 && parent.host) { // ShadowRoot
          steps.push('#shadow-root');
          node = parent.host;
          continue;
        }
        if (parent && parent.nodeType === 9) { // Document
          var frame = null;
          try { frame = parent.defaultView && parent.defaultView.frameElement; } catch (e) { frame = null; }
          if (frame) {
            steps.push('#document');
            node = frame;
            continue;
          }
          break;
        }
        node = parent;
      } else {
        node = node.parentNode;
      }
    }
    return steps.reverse();
  }

  var IMPLICIT_ROLES = {
    article: 'article', aside: 'complementary', button: 'button', datalist: 'listbox', dd: 'definition',
    details: 'group', dialog: 'dialog', dt: 'term', fieldset: 'group', figure: 'figure', footer: 'contentinfo',
    form: 'form', h1: 'heading', h2: 'heading', h3: 'heading', h4: 'heading', h5: 'heading', h6: 'heading',
    header: 'banner', hr: 'separator', li: 'listitem', main: 'main', math: 'math', menu: 'list', meter: 'meter',
    nav: 'navigation', ol: 'list', optgroup: 'group', option: 'option', output: 'status', progress: 'progressbar',
    search: 'search', section: 'region', summary: 'button', table: 'table', tbody: 'rowgroup', td: 'cell',
    textarea: 'textbox', tfoot: 'rowgroup', th: 'columnheader', thead: 'rowgroup', tr: 'row', ul: 'list'
  };
  var INPUT_ROLES = {
    button: 'button', checkbox: 'checkbox', email: 'textbox', image: 'button', number: 'spinbutton',
    radio: 'radio', range: 'slider', reset: 'button', search: 'searchbox', submit: 'button', tel: 'textbox',
    text: 'textbox', url: 'textbox'
  };
  var NAME_FROM_CONTENT = /^(button|cell|checkbox|columnheader|gridcell|heading|link|menuitem|menuitemcheckbox|menuitemradio|option|radio|row|rowheader|switch|tab|tooltip|treeitem)$/;

  function roleOf(el) {
    var explicit = el.getAttribute('role');
    if (explicit && explicit.trim()) return explicit.trim().split(/\s+/)[0];
    var tag = el.localName;
    if (tag === 'a' || tag === 'area') return el.hasAttribute('href') ? 'link' : null;
    if (tag === 'img') return el.getAttribute('alt') === '' ? 'presentation' : 'img';
    if (tag === 'select') return (el.multiple || el.size > 1) ? 'listbox' : 'combobox';
    if (tag === 'input') {
      var type = (el.getAttribute('type') || 'text').toLowerCase();
      if (el.hasAttribute('list') && /^(text|search|tel|url|email)$/.test(type)) return 'combobox';
      return INPUT_ROLES[type] || null;
    }
    if (tag === 'section' && !(el.hasAttribute('aria-label') || el.hasAttribute('aria-labelledby'))) return null;
    if (tag === 'svg') return 'graphics-document';
    return IMPLICIT_ROLES[tag] || null;
  }

  function textOf(el) {
    var t = '';
    try { t = typeof el.innerText === 'string' ? el.innerText : el.textContent; } catch (e) { t = el.textContent; }
    return collapse(t || '');
  }

  // An approximation of the accessible name (ARIA labelledby, label, the
  // form-control rules, alt, content for roles named from content, title).
  function nameOf(el, role) {
    try {
      var root = el.getRootNode ? el.getRootNode() : el.ownerDocument;
      var by = el.getAttribute('aria-labelledby');
      if (by) {
        var parts = by.split(/\s+/).map(function (id) {
          var ref = root.getElementById ? root.getElementById(id) : el.ownerDocument.getElementById(id);
          return ref ? textOf(ref) : '';
        }).filter(Boolean);
        if (parts.length) return parts.join(' ');
      }
      var aria = el.getAttribute('aria-label');
      if (aria && aria.trim()) return collapse(aria);
      var tag = el.localName;
      if (tag === 'input' || tag === 'select' || tag === 'textarea' || tag === 'meter' || tag === 'progress' || tag === 'output') {
        var type = (el.getAttribute('type') || '').toLowerCase();
        if (tag === 'input' && /^(button|submit|reset)$/.test(type)) {
          return el.value || ({ submit: 'Submit', reset: 'Reset' })[type] || null;
        }
        if (tag === 'input' && type === 'image') return el.getAttribute('alt') || el.getAttribute('value') || 'Submit';
        if (el.labels && el.labels.length) {
          var l = Array.prototype.map.call(el.labels, textOf).filter(Boolean).join(' ');
          if (l) return l;
        }
        var ph = el.getAttribute('placeholder');
        if (ph && ph.trim()) return collapse(ph);
      }
      if (tag === 'img' || tag === 'area') {
        var alt = el.getAttribute('alt');
        if (alt != null && alt.trim()) return collapse(alt);
      }
      if (tag === 'fieldset') { var lg = el.querySelector('legend'); if (lg) return textOf(lg); }
      if (tag === 'figure') { var fc = el.querySelector('figcaption'); if (fc) return textOf(fc); }
      if (tag === 'table') { var cap = el.querySelector('caption'); if (cap) return textOf(cap); }
      if (tag === 'svg') { var st = el.querySelector('title'); if (st) return collapse(st.textContent || ''); }
      if (role && NAME_FROM_CONTENT.test(role)) {
        var content = textOf(el);
        if (content) return content;
      }
      var title = el.getAttribute('title');
      if (title && title.trim()) return collapse(title);
    } catch (e) { /* never throw from a page */ }
    return null;
  }

  function stylesOf(el) {
    var out = {};
    var cs;
    try { cs = el.ownerDocument.defaultView.getComputedStyle(el); } catch (e) { return out; }
    STYLE_KEYS.forEach(function (k) {
      var v = cs[k];
      if ((k === 'margin' || k === 'padding') && !v) {
        v = [cs[k + 'Top'], cs[k + 'Right'], cs[k + 'Bottom'], cs[k + 'Left']].join(' ');
      }
      if (k === 'border' && !v) {
        v = ['Top', 'Right', 'Bottom', 'Left'].map(function (side) {
          return side.toLowerCase() + ': ' + cs['border' + side];
        }).join('; ');
      }
      out[k] = v == null ? '' : String(v);
    });
    return out;
  }

  function attributesOf(el) {
    var out = {};
    for (var i = 0; i < el.attributes.length; i++) {
      var a = el.attributes[i];
      out[a.name] = cut(a.value, ATTRIBUTE_LIMIT);
    }
    return out;
  }

  function basename(file) {
    var b = String(file).split(/[\\/]/).pop() || '';
    return b.replace(/\.[^.]+$/, '');
  }

  function positiveInt(v) {
    return typeof v === 'number' && isFinite(v) && v >= 0 ? Math.floor(v) : null;
  }

  // The component behind el in a development build, or null. Every read is
  // guarded: production builds and odd pages return null, never throw.
  function componentOf(el) {
    try {
      var keys = Object.keys(el);
      // React 16 to 18 (19 drops _debugSource; the name still comes through).
      var fiberKey = null;
      for (var i = 0; i < keys.length; i++) {
        if (keys[i].indexOf('__reactFiber$') === 0 || keys[i].indexOf('__reactInternalInstance$') === 0) { fiberKey = keys[i]; break; }
      }
      if (fiberKey) {
        var host = el[fiberKey];
        var src = host && host._debugSource;
        var f = host;
        var guard = 0;
        var name = null;
        while (f && guard++ < 200) {
          var t = f.type;
          if (typeof t === 'function') { name = t.displayName || t.name || null; break; }
          if (t && typeof t === 'object') {
            var inner = t.render || t.type;
            if (t.displayName) { name = t.displayName; break; }
            if (typeof inner === 'function' && (inner.displayName || inner.name)) { name = inner.displayName || inner.name; break; }
          }
          f = f.return;
        }
        if (!src && f) src = f._debugSource;
        if (name || src) {
          return {
            framework: 'react',
            name: name || null,
            file: src && src.fileName ? String(src.fileName) : null,
            line: src ? positiveInt(src.lineNumber) : null,
            column: src ? positiveInt(src.columnNumber) : null
          };
        }
      }
      // Vue 3: the element knows the component instance that rendered it.
      var inst = el.__vueParentComponent;
      if (inst && inst.type) {
        var vt = inst.type;
        var vfile = typeof vt.__file === 'string' ? vt.__file : null;
        return {
          framework: 'vue',
          name: vt.name || vt.__name || (vfile ? basename(vfile) : null),
          file: vfile,
          line: null,
          column: null
        };
      }
      // Vue 2.
      var vm = el.__vue__;
      if (vm && vm.$options) {
        var o = vm.$options;
        return { framework: 'vue', name: o.name || o._componentTag || (o.__file ? basename(o.__file) : null), file: o.__file || null, line: null, column: null };
      }
      // Svelte (dev builds add __svelte_meta to elements).
      var meta = el.__svelte_meta;
      if (meta && meta.loc) {
        return {
          framework: 'svelte',
          name: meta.loc.file ? basename(meta.loc.file) : null,
          file: meta.loc.file ? String(meta.loc.file) : null,
          // As Svelte reports them (its dev builds count lines from 0 in some versions).
          line: positiveInt(meta.loc.line),
          column: positiveInt(meta.loc.column)
        };
      }
    } catch (e) { /* production builds, proxies that throw, frozen objects */ }
    return null;
  }

  // Walks up el's ancestors (through shadow hosts) for a component.
  function nearestComponent(el) {
    var node = el;
    var guard = 0;
    while (node && guard++ < 50) {
      if (node.nodeType === 1) {
        var c = componentOf(node);
        if (c) return c;
      }
      var parent = node.parentNode;
      node = parent && parent.nodeType === 11 && parent.host ? parent.host : parent;
    }
    return null;
  }

  // Builds the Pick record for el. hit (optional) carries frame offsets and
  // notes from the pointer's hit test.
  function capture(el, hit) {
    hit = hit || {};
    var doc = el.ownerDocument;
    var win = doc.defaultView;
    var top = globalThis.window || win;
    var b = el.getBoundingClientRect();
    var ox = hit.offsetX || 0;
    var oy = hit.offsetY || 0;
    var role = roleOf(el);
    var name = nameOf(el, role);
    var text = textOf(el);
    var notes = (hit.notes || []).slice();
    var root = el.getRootNode ? el.getRootNode() : doc;
    if (root && root.nodeType === 11 && root.host) {
      notes.push('The element is inside an open shadow root of <' + root.host.localName + '>.');
    }
    if (doc !== top.document) {
      notes.push('The element is inside a same-origin frame; its position is given in the top page\'s viewport.');
    }
    var component = nearestComponent(el);
    var html = null;
    try { html = cut(String(el.outerHTML).trim(), HTML_LIMIT); } catch (e) { html = null; }
    var context = {
      url: String(top.location.href),
      title: top.document.title ? collapse(top.document.title) : null,
      frame_url: doc !== top.document ? String(win.location.href) : null,
      viewport: { width: top.innerWidth, height: top.innerHeight },
      device_pixel_ratio: round2(top.devicePixelRatio || 1),
      framework: component ? component.framework : null
    };
    return record({
      source: 'web',
      element: el.localName,
      name: name ? cut(name, VALUE_LIMIT) : null,
      role: role,
      text: text ? cut(text, VALUE_LIMIT) : null,
      path: pathOf(el),
      attributes: attributesOf(el),
      styles: stylesOf(el),
      rect: { top: round2(b.top + oy), left: round2(b.left + ox), width: round2(b.width), height: round2(b.height), space: 'viewport' },
      context: context,
      component: component,
      html: html,
      notes: notes
    });
  }

  // ----------------------------------------------------------- hit test

  function topElementAt(scope, x, y) {
    var list = scope.elementsFromPoint ? scope.elementsFromPoint(x, y) : [];
    for (var i = 0; i < list.length; i++) {
      if (!isUi(list[i])) return list[i];
    }
    return null;
  }

  // The element under (x, y) of the top viewport, through open shadow roots
  // and same-origin frames.
  function hitTest(x, y) {
    var doc = document;
    var ox = 0;
    var oy = 0;
    var notes = [];
    var el = topElementAt(doc, x, y);
    var guard = 0;
    while (el && guard++ < 64) {
      if (el.shadowRoot) {
        var inner = topElementAt(el.shadowRoot, x - ox, y - oy);
        if (inner && inner !== el && el.shadowRoot.contains(inner)) { el = inner; continue; }
      }
      var tag = el.localName;
      if (tag === 'iframe' || tag === 'frame') {
        var fdoc = null;
        try { fdoc = el.contentDocument; } catch (e) { fdoc = null; }
        if (fdoc && fdoc.documentElement) {
          var r = el.getBoundingClientRect();
          var cs = el.ownerDocument.defaultView.getComputedStyle(el);
          var fx = r.left + el.clientLeft + (parseFloat(cs.paddingLeft) || 0);
          var fy = r.top + el.clientTop + (parseFloat(cs.paddingTop) || 0);
          var innerEl = topElementAt(fdoc, x - ox - fx, y - oy - fy);
          if (innerEl) {
            ox += fx;
            oy += fy;
            el = innerEl;
            continue;
          }
        } else {
          var src = el.getAttribute('src') || '';
          notes.push('The pointer is over a cross-origin frame' + (src ? ' (' + cut(src, VALUE_LIMIT) + ')' : '') +
            ' that the picker cannot enter. This pick is the <' + tag + '> element itself; open the frame\'s URL in its own tab to pick inside it.');
          return { el: el, offsetX: ox, offsetY: oy, notes: notes, crossOrigin: true };
        }
      }
      break;
    }
    return el ? { el: el, offsetX: ox, offsetY: oy, notes: notes, crossOrigin: false } : null;
  }

  function pickAt(x, y) {
    var hit = hitTest(x, y);
    return hit ? capture(hit.el, hit) : null;
  }

  // ------------------------------------------------------------- the UI

  var THEME = {
    accent: '#4c8dff',
    fill: 'rgba(76, 141, 255, 0.16)',
    warn: '#ff9f43',
    ink: '#f3f4f6',
    panel: '#16181d',
    line: '#2a2e37',
    muted: '#9aa3b2'
  };

  function el(doc, tag, style, text) {
    var e = doc.createElement(tag);
    if (style) e.setAttribute('style', style);
    if (text != null) e.textContent = text;
    return e;
  }

  // A host element in the top layer (a manual popover where supported) with
  // a shadow root, so page CSS cannot reach the picker's UI.
  function makeHost(doc, fullscreen) {
    var host = doc.createElement('div');
    host.setAttribute(UI_ATTR, '');
    var base = 'all: initial; position: fixed; z-index: 2147483647; margin: 0; padding: 0; border: 0; background: transparent; overflow: visible; display: block;';
    host.setAttribute('style', base + (fullscreen ? ' inset: 0; width: 100vw; height: 100vh; cursor: crosshair;' : ' inset: auto; width: 0; height: 0;'));
    var shadow = host.attachShadow({ mode: 'open' });
    (doc.body || doc.documentElement).appendChild(host);
    try {
      host.setAttribute('popover', 'manual');
      host.showPopover();
    } catch (e) { host.removeAttribute('popover'); }
    return { host: host, shadow: shadow };
  }

  function writeClipboard(text) {
    function fallback() {
      try {
        var ta = document.createElement('textarea');
        ta.setAttribute(UI_ATTR, '');
        ta.value = text;
        ta.setAttribute('style', 'position: fixed; top: -1000px; opacity: 0;');
        (document.body || document.documentElement).appendChild(ta);
        ta.select();
        var ok = document.execCommand('copy');
        ta.remove();
        return ok;
      } catch (e) { return false; }
    }
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        return navigator.clipboard.writeText(text).then(function () { return true; }, function () { return fallback(); });
      }
    } catch (e) { /* fall through */ }
    return Promise.resolve(fallback());
  }

  var session = null;

  function isPicking() {
    return !!session;
  }

  function cancel() {
    if (session) session.finish(null);
  }

  // Starts picking. Options:
  //   timeout  seconds before picking stops by itself (default: none)
  //   format   'json' (default) or 'markdown': what the promise resolves with
  //   copy     'markdown', 'json' or false (default): copy the pick on click
  //   card     true to show the tag and hover card after a pick (default false)
  // Resolves with the pick as a string, or null on cancel or timeout.
  function start(options) {
    options = options || {};
    if (session) session.finish(null);
    var doc = document;
    var win = window;
    var ui = makeHost(doc, true);
    var host = ui.host;
    host.tabIndex = -1;
    var box = el(doc, 'div', 'position: fixed; box-sizing: border-box; border: 2px solid ' + THEME.accent + '; background: ' + THEME.fill +
      '; border-radius: 3px; pointer-events: none; display: none; left: 0; top: 0; width: 0; height: 0;');
    var tag = el(doc, 'div', 'position: fixed; pointer-events: none; display: none; font: 600 11px/16px ui-monospace, "Cascadia Mono", Consolas, monospace; color: #fff; background: ' +
      THEME.accent + '; padding: 1px 6px; border-radius: 4px; white-space: nowrap; box-shadow: 0 2px 6px rgba(0,0,0,.35);');
    var hint = el(doc, 'div', 'position: fixed; right: 12px; bottom: 12px; pointer-events: none; font: 12px/18px system-ui, "Segoe UI", sans-serif; color: ' + THEME.ink +
      '; background: ' + THEME.panel + 'e6; border: 1px solid ' + THEME.line + '; padding: 4px 10px; border-radius: 6px;', 'Click to pick \u00b7 Esc or right click to cancel');
    ui.shadow.appendChild(box);
    ui.shadow.appendChild(tag);
    ui.shadow.appendChild(hint);

    var last = null;
    var lastPoint = null;
    var frame = 0;
    var timer = 0;
    var resolveFn;
    var promise = new Promise(function (resolve) { resolveFn = resolve; });

    function show(x, y) {
      lastPoint = { x: x, y: y };
      var hit = hitTest(x, y);
      last = hit;
      if (!hit) { box.style.display = 'none'; tag.style.display = 'none'; return; }
      var r = hit.el.getBoundingClientRect();
      var left = r.left + hit.offsetX;
      var topY = r.top + hit.offsetY;
      box.style.display = 'block';
      box.style.left = left + 'px';
      box.style.top = topY + 'px';
      box.style.width = r.width + 'px';
      box.style.height = r.height + 'px';
      box.style.borderColor = hit.crossOrigin ? THEME.warn : THEME.accent;
      tag.textContent = hit.el.localName + (hit.crossOrigin ? ' \u00b7 cross-origin, cannot enter' : '');
      tag.style.background = hit.crossOrigin ? THEME.warn : THEME.accent;
      tag.style.display = 'block';
      var ty = topY - 20;
      if (ty < 2) ty = topY + r.height + 4;
      if (ty > win.innerHeight - 18) ty = Math.max(2, win.innerHeight - 20);
      tag.style.left = Math.max(2, Math.min(left, win.innerWidth - 160)) + 'px';
      tag.style.top = ty + 'px';
    }

    // At most one hit test per frame, at the latest pointer position.
    var moves = 0;
    var pending = null;
    function onMove(e) {
      moves++;
      pending = { x: e.clientX, y: e.clientY };
      if (frame) return;
      frame = win.requestAnimationFrame(function () {
        frame = 0;
        var p = pending;
        pending = null;
        if (p) show(p.x, p.y);
      });
    }
    function swallow(e) {
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
    }
    function onDown(e) {
      swallow(e);
      // A right click cancels; the shield stays a moment longer so the
      // context menu that follows the button's release is swallowed too.
      if (e.button === 2) finish(null, 600);
    }
    function onClick(e) {
      swallow(e);
      if (e.button !== 0) return;
      show(e.clientX, e.clientY);
      var pick = last ? capture(last.el, last) : null;
      if (!pick) { finish(null); return; }
      if (options.copy === 'markdown' || options.copy === 'json') {
        // Copy now, while the click still counts as a user gesture.
        writeClipboard(options.copy === 'json' ? toJSON(pick) : toMarkdown(pick));
      }
      finish(pick);
    }
    function onKey(e) {
      if (e.key === 'Escape') { swallow(e); finish(null); }
    }
    function onScroll() {
      if (lastPoint) show(lastPoint.x, lastPoint.y);
    }

    // Pointer events go to the shield. They are caught on window in the
    // capture phase, the first stop of their path, so the page's own
    // listeners (even capture listeners on document) never see them.
    var POINTER_EVENTS = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'dblclick', 'auxclick',
      'contextmenu', 'pointermove', 'mousemove', 'pointerover', 'pointerout', 'mouseover', 'mouseout',
      'touchstart', 'touchmove', 'touchend'];
    function onPointer(e) {
      if (e.target !== host) return;
      if (e.type === 'pointermove' || e.type === 'mousemove') { swallow(e); onMove(e); return; }
      if (e.type === 'pointerdown' || e.type === 'mousedown') { onDown(e); return; }
      if (e.type === 'click') { onClick(e); return; }
      swallow(e);
    }
    POINTER_EVENTS.forEach(function (t) { win.addEventListener(t, onPointer, true); });
    win.addEventListener('keydown', onKey, true);
    win.addEventListener('scroll', onScroll, true);

    function finish(pick, lingerMs) {
      if (!session || session.id !== id) return;
      session = null;
      if (timer) win.clearTimeout(timer);
      if (frame) win.cancelAnimationFrame(frame);
      win.removeEventListener('keydown', onKey, true);
      win.removeEventListener('scroll', onScroll, true);
      // Remove the shield after this event has finished dispatching, so the
      // rest of the click (mouseup, click) cannot land on the page.
      var removed = false;
      function remove() {
        if (removed) return;
        removed = true;
        POINTER_EVENTS.forEach(function (t) { win.removeEventListener(t, onPointer, true); });
        try { if (host.hasAttribute('popover')) host.hidePopover(); } catch (e) { /* already hidden */ }
        host.remove();
      }
      box.style.display = 'none';
      tag.style.display = 'none';
      hint.style.display = 'none';
      if (lingerMs) {
        win.addEventListener('contextmenu', function onMenu(e) {
          if (e.target === host) { swallow(e); win.removeEventListener('contextmenu', onMenu, true); win.setTimeout(remove, 0); }
        }, true);
        win.setTimeout(remove, lingerMs);
      } else {
        win.setTimeout(remove, 0);
      }
      if (pick && options.card) showCard(pick, { copied: options.copy || null });
      if (!pick) { resolveFn(null); return; }
      resolveFn(options.format === 'markdown' ? toMarkdown(pick) : toJSON(pick));
    }

    var id = Math.random();
    session = { id: id, finish: finish, box: box, tag: tag, moves: function () { return moves; } };
    if (options.timeout > 0) timer = win.setTimeout(function () { finish(null); }, options.timeout * 1000);
    try { host.focus({ preventScroll: true }); } catch (e) { /* not focusable */ }
    return promise;
  }

  // What the highlight shows now (for tests and hosts).
  function state() {
    if (!session) return { picking: false };
    var b = session.box;
    return {
      picking: true,
      moves: session.moves(),
      label: session.tag.style.display === 'none' ? null : session.tag.textContent,
      box: b.style.display === 'none' ? null : {
        left: parseFloat(b.style.left), top: parseFloat(b.style.top),
        width: parseFloat(b.style.width), height: parseFloat(b.style.height)
      }
    };
  }

  // ------------------------------------------------------------ the card

  var card = null;

  function closeCard() {
    if (card) {
      card.cleanup();
      card = null;
    }
  }

  // Shows the tag (<button>) by the picked element; hovering it opens a card
  // with ELEMENT, PATH, ATTRIBUTES, COMPUTED STYLES and POSITION & SIZE, and
  // buttons to copy the Markdown or the JSON. Esc or × closes it.
  function showCard(pick, opts) {
    opts = opts || {};
    closeCard();
    var doc = document;
    var win = window;
    var ui = makeHost(doc, false);
    var font = 'font: 12px/17px system-ui, "Segoe UI", sans-serif;';
    var mono = 'font: 11.5px/16px ui-monospace, "Cascadia Mono", Consolas, monospace;';
    var dark = !(win.matchMedia && win.matchMedia('(prefers-color-scheme: light)').matches);
    var bg = dark ? THEME.panel : '#ffffff';
    var ink = dark ? THEME.ink : '#16181d';
    var line = dark ? THEME.line : '#d9dce3';
    var muted = dark ? THEME.muted : '#5b6372';
    var r = pick.rect;
    var x = Math.max(4, Math.min(r.left, win.innerWidth - 120));
    var y = r.top + r.height + 6;
    if (y > win.innerHeight - 30) y = Math.max(4, r.top - 28);

    var chip = el(doc, 'div', 'position: fixed; left: ' + x + 'px; top: ' + y + 'px; display: flex; align-items: center; gap: 6px; ' + mono +
      ' color: #fff; background: ' + THEME.accent + '; border-radius: 6px; padding: 3px 4px 3px 8px; box-shadow: 0 4px 14px rgba(0,0,0,.35); cursor: default;');
    var chipLabel = el(doc, 'span', '', pick.label);
    var copiedText = opts.copied === 'json' ? 'JSON copied' : opts.copied ? 'Markdown copied' : '';
    var chipNote = el(doc, 'span', 'opacity: .85; ' + font + ' font-size: 11px;', copiedText);
    var chipClose = el(doc, 'button', 'all: unset; cursor: pointer; padding: 0 5px; border-radius: 4px; font: 14px/16px system-ui;', '\u00d7');
    chipClose.title = 'Close';
    chip.appendChild(chipLabel);
    chip.appendChild(chipNote);
    chip.appendChild(chipClose);

    var panel = el(doc, 'div', 'position: fixed; display: none; width: 360px; max-height: 70vh; overflow: auto; ' + font + ' color: ' + ink + '; background: ' + bg +
      '; border: 1px solid ' + line + '; border-radius: 8px; padding: 10px 12px; box-shadow: 0 10px 30px rgba(0,0,0,.4); scrollbar-width: thin;');

    function section(title, rows) {
      panel.appendChild(el(doc, 'div', 'font-weight: 600; font-size: 10.5px; letter-spacing: .06em; color: ' + muted + '; margin: 8px 0 3px;', title));
      rows.forEach(function (row) {
        var d = el(doc, 'div', 'display: flex; gap: 8px; ' + mono + ' word-break: break-all;');
        if (row.length === 2) {
          d.appendChild(el(doc, 'span', 'color: ' + muted + '; flex: none;', row[0]));
          d.appendChild(el(doc, 'span', '', cut(row[1], 160)));
        } else {
          d.appendChild(el(doc, 'span', '', cut(row[0], 400)));
        }
        panel.appendChild(d);
      });
    }

    var head = el(doc, 'div', 'display: flex; align-items: center; gap: 6px;');
    head.appendChild(el(doc, 'span', mono + ' font-weight: 600; flex: 1;', pick.label));
    function iconButton(glyph, title, text) {
      var b = el(doc, 'button', 'all: unset; cursor: pointer; ' + font + ' padding: 2px 7px; border: 1px solid ' + line + '; border-radius: 5px; color: ' + ink + ';', glyph);
      b.title = title;
      b.setAttribute('aria-label', title);
      b.addEventListener('click', function (e) {
        e.stopPropagation();
        writeClipboard(text()).then(function (ok) { chipNote.textContent = ok ? title.replace('Copy ', '').replace(/ \(.*/, '') + ' copied' : 'copy failed'; });
      });
      return b;
    }
    head.appendChild(iconButton('\u2398 MD', 'Copy Markdown (for an AI agent)', function () { return toMarkdown(pick); }));
    head.appendChild(iconButton('{ }', 'Copy JSON', function () { return toJSON(pick); }));
    panel.appendChild(head);

    var elementRows = [[pick.element]];
    if (pick.name) elementRows.push(['name', pick.name]);
    if (pick.role) elementRows.push(['role', pick.role]);
    if (pick.component) elementRows.push(['component', (pick.component.name || '?') + (pick.component.file ? ' \u00b7 ' + pick.component.file + (pick.component.line != null ? ':' + pick.component.line : '') : '')]);
    section('ELEMENT', elementRows);
    section('PATH', [[pick.path.join(' > ')]]);
    var attrRows = Object.keys(pick.attributes).map(function (k) { return [k, pick.attributes[k]]; });
    section('ATTRIBUTES', attrRows.length ? attrRows : [['none']]);
    var styleKeys = ['color', 'backgroundColor', 'fontSize', 'fontFamily', 'display', 'position'];
    section('COMPUTED STYLES', styleKeys.filter(function (k) { return k in pick.styles; }).map(function (k) { return [k, pick.styles[k]]; }));
    section('POSITION & SIZE', [['top', r.top + 'px'], ['left', r.left + 'px'], ['width', r.width + 'px'], ['height', r.height + 'px']]);
    if (pick.notes.length) section('NOTES', pick.notes.map(function (n) { return [n]; }));

    ui.shadow.appendChild(chip);
    ui.shadow.appendChild(panel);

    var hideTimer = 0;
    function open() {
      win.clearTimeout(hideTimer);
      panel.style.display = 'block';
      var pw = 360;
      var px = Math.max(4, Math.min(x, win.innerWidth - pw - 8));
      var below = y + 28;
      panel.style.left = px + 'px';
      if (below + 200 < win.innerHeight) { panel.style.top = below + 'px'; panel.style.bottom = 'auto'; } else { panel.style.top = 'auto'; panel.style.bottom = (win.innerHeight - y + 4) + 'px'; }
    }
    function later() {
      win.clearTimeout(hideTimer);
      hideTimer = win.setTimeout(function () { panel.style.display = 'none'; }, 250);
    }
    chip.addEventListener('mouseenter', open);
    chip.addEventListener('mouseleave', later);
    panel.addEventListener('mouseenter', open);
    panel.addEventListener('mouseleave', later);
    chipClose.addEventListener('click', function (e) { e.stopPropagation(); closeCard(); });
    function onKey(e) { if (e.key === 'Escape') closeCard(); }
    win.addEventListener('keydown', onKey, true);
    card = {
      cleanup: function () {
        win.removeEventListener('keydown', onKey, true);
        win.clearTimeout(hideTimer);
        ui.host.remove();
      },
      open: open
    };
    return card;
  }

  return {
    version: VERSION,
    formatVersion: FORMAT_VERSION,
    styleKeys: STYLE_KEYS.slice(),
    VALUE_LIMIT: VALUE_LIMIT,
    HTML_LIMIT: HTML_LIMIT,
    start: start,
    cancel: cancel,
    isPicking: isPicking,
    state: state,
    pickAt: pickAt,
    capture: capture,
    toMarkdown: toMarkdown,
    toJSON: toJSON,
    label: function (pick) { return makeLabel(pick.source, pick.element, pick.name); },
    showCard: showCard,
    closeCard: closeCard,
    copy: writeClipboard
  };
})();
