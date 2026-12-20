/*! element-picker picker.js 0.1.0 | MIT | https://github.com/exepert-ai/element-picker */
// Pick an element of a web page the way an inspector does: a highlight with
// the tag name follows the pointer, a click picks (the page never gets that
// click), Esc or a right click cancels, and picking stops by itself after a
// timeout (30 s by default). The result is a Pick record (see
// schema/pick.schema.json), the same record the Windows app writes.
//
// One file, no dependencies, three ways in:
//   - a host evaluates this file, then awaits ElementPicker.start({ timeout: 30 })
//     (for example through the DevTools protocol's Runtime.evaluate with
//     awaitPromise and returnByValue); it resolves with the pick's JSON, or
//     null on cancel or timeout;
//   - the extension in extension/ injects it into the active tab (in the
//     extension's isolated world, where the page cannot reach it);
//   - a bookmarklet made by js/make-bookmarklet.mjs.
//
// Only trusted input (the user's, or a DevTools-protocol Input event) picks
// or cancels. Form values are never copied: the value attribute of text-like
// inputs and the content of textareas are replaced by a marker, and the
// live value of a field is never read. Query values and the fragment are
// removed from URLs unless the host asks to keep them.
//
// Evaluating the file returns the API (and sets globalThis.ElementPicker).
globalThis.ElementPicker = (function () {
  'use strict';

  var VERSION = '0.1.0';
  var FORMAT_VERSION = 1;
  // The Markdown cuts values at this many characters, and HTML at HTML_LIMIT.
  var VALUE_LIMIT = 200;
  var HTML_LIMIT = 1500;
  // The record's own limits: the same as element-picker-core's `limits`.
  var LIMITS = {
    name: 200, attributeName: 200, attributeValue: 1000, attributes: 64, styleValue: 1000,
    pathStep: 200, pathSteps: 64, url: 2000, html: HTML_LIMIT, note: 400, notes: 16,
    componentName: 200, componentFile: 500
  };
  var DEFAULT_TIMEOUT_S = 30;
  var MAX_TIMEOUT_S = 600;
  var UI_ATTR = 'data-element-picker';
  var PROBE_ATTR = 'data-element-picker-probe';
  var MARKER = '[hidden by element-picker]';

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

  // Cuts s to at most limit characters (code points), the last being … when
  // cut. Never spreads more than 2 × limit code units, whatever the length.
  function cut(s, limit) {
    s = String(s);
    if (s.length <= limit) return s;
    var head = s.length > 2 * limit ? s.slice(0, 2 * limit) : s;
    var chars = Array.from(head);
    if (head === s && chars.length <= limit) return s;
    return chars.slice(0, Math.max(0, limit - 1)).join('') + '\u2026';
  }

  function longestRun(s, ch) {
    var best = 0;
    var run = 0;
    for (var i = 0; i < s.length; i++) {
      if (s[i] === ch) { run++; if (run > best) best = run; } else { run = 0; }
    }
    return best;
  }

  function repeat(ch, n) {
    var out = '';
    for (var i = 0; i < n; i++) out += ch;
    return out;
  }

  // An inline code span no backtick run inside can close.
  function code(s) {
    var run = longestRun(s, '`');
    if (run === 0) return '`' + s + '`';
    var fence = repeat('`', run + 1);
    return fence + ' ' + s + ' ' + fence;
  }

  // Outside text (notes) as one line of plain prose that cannot start a
  // heading, list, quote or fence, nor any inline Markdown.
  function prose(s) {
    var out = collapse(s).replace(/[\\`*_[\]<>#~|!]/g, function (c) { return '\\' + c; });
    if (/^[-+=]/.test(out)) out = '\\' + out;
    out = out.replace(/^(\d+)([.)])/, '$1\\$2');
    return out;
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

  // The record's limits, applied exactly as element-picker-core's
  // Pick::apply_limits does: values are cut, lists shortened, and a note
  // names the limits that were applied. Changes `p` in place and returns it.
  function applyLimits(p) {
    var applied = [];
    function hit(cond, what) { if (cond && applied.indexOf(what) < 0) applied.push(what); }
    function fit(obj, key, limit) {
      if (obj == null || obj[key] == null) return false;
      var v = cut(obj[key], limit);
      if (v === obj[key]) return false;
      obj[key] = v;
      return true;
    }
    var c = false;
    c = fit(p, 'name', LIMITS.name) || c;
    c = fit(p, 'text', LIMITS.name) || c;
    c = fit(p.context, 'title', LIMITS.name) || c;
    c = fit(p.context, 'window_title', LIMITS.name) || c;
    hit(c, 'name/text/title ' + LIMITS.name);

    var keys = Object.keys(p.attributes);
    var attrs = {};
    var overName = false;
    var overValue = false;
    keys.forEach(function (k, i) {
      if (i >= LIMITS.attributes) return;
      var nk = cut(k, LIMITS.attributeName);
      var nv = cut(p.attributes[k], LIMITS.attributeValue);
      overName = overName || nk !== k;
      overValue = overValue || nv !== p.attributes[k];
      if (!(nk in attrs)) attrs[nk] = nv;
    });
    hit(overName, 'attribute name ' + LIMITS.attributeName);
    hit(overValue, 'attribute value ' + LIMITS.attributeValue);
    hit(keys.length > LIMITS.attributes, LIMITS.attributes + ' attributes');
    p.attributes = attrs;

    var overStyle = false;
    Object.keys(p.styles).forEach(function (k) { overStyle = fit(p.styles, k, LIMITS.styleValue) || overStyle; });
    hit(overStyle, 'style value ' + LIMITS.styleValue);

    var overStep = false;
    p.path = p.path.map(function (step) { var v = cut(step, LIMITS.pathStep); overStep = overStep || v !== step; return v; });
    hit(overStep, 'path step ' + LIMITS.pathStep);
    if (p.path.length > LIMITS.pathSteps) {
      p.path = ['\u2026'].concat(p.path.slice(p.path.length - (LIMITS.pathSteps - 1)));
      hit(true, LIMITS.pathSteps + ' path steps');
    }

    var u = fit(p.context, 'url', LIMITS.url);
    u = fit(p.context, 'frame_url', LIMITS.url) || u;
    hit(u, 'URL ' + LIMITS.url);
    hit(fit(p, 'html', LIMITS.html), 'HTML ' + LIMITS.html);
    if (p.component) {
      var cn = fit(p.component, 'framework', LIMITS.componentName);
      cn = fit(p.component, 'name', LIMITS.componentName) || cn;
      hit(cn, 'component name ' + LIMITS.componentName);
      hit(fit(p.component, 'file', LIMITS.componentFile), 'component file ' + LIMITS.componentFile);
    }
    var overNote = false;
    p.notes = p.notes.map(function (n) { var v = cut(n, LIMITS.note); overNote = overNote || v !== n; return v; });
    hit(overNote, 'note ' + LIMITS.note);
    hit(p.notes.length > LIMITS.notes, LIMITS.notes + ' notes');
    if (applied.length) {
      p.notes = p.notes.slice(0, LIMITS.notes - 1);
      p.notes.push('Cut to fit the record\'s limits (characters, or items): ' + applied.join(', ') + '.');
    }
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
    line('### Picked element: ' + value(p.label));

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
    line('- picked at: ' + value(p.picked_at));

    if (p.html != null) {
      s += '\n#### HTML\n';
      var html = cut(p.html.trim(), HTML_LIMIT);
      var fence = repeat('`', Math.max(3, longestRun(html, '`') + 1));
      line(fence + 'html\n' + html + '\n' + fence);
    }

    if (p.notes && p.notes.length) {
      s += '\n#### NOTES\n';
      p.notes.forEach(function (n) { line('- ' + prose(n)); });
    }

    line('\n_Values over ' + VALUE_LIMIT + ' characters are cut and end with \u2026; HTML is cut at ' + HTML_LIMIT + ' characters._');
    return s;
  }

  // ------------------------------------------------------- DOM, safely
  //
  // Every DOM read goes through the prototypes' own methods and getters,
  // saved when this file is evaluated. A form control named getAttribute,
  // ownerDocument or attributes (forms and documents let named controls
  // shadow their methods), or a property a page defines on an element,
  // cannot change what the picker reads.

  var HAS_DOM = typeof Element !== 'undefined' && typeof Node !== 'undefined';

  function getterOf(proto, name) {
    try {
      var d = proto && Object.getOwnPropertyDescriptor(proto, name);
      return d && d.get ? d.get : null;
    } catch (e) { return null; }
  }

  var D = HAS_DOM ? {
    getAttribute: Element.prototype.getAttribute,
    hasAttribute: Element.prototype.hasAttribute,
    setAttribute: Element.prototype.setAttribute,
    removeAttribute: Element.prototype.removeAttribute,
    rect: Element.prototype.getBoundingClientRect,
    elQSA: Element.prototype.querySelectorAll,
    elQS: Element.prototype.querySelector,
    docQSA: Document.prototype.querySelectorAll,
    fragQSA: DocumentFragment.prototype.querySelectorAll,
    docById: Document.prototype.getElementById,
    fragById: DocumentFragment.prototype.getElementById,
    docFromPoint: Document.prototype.elementsFromPoint,
    rootFromPoint: typeof ShadowRoot !== 'undefined' ? ShadowRoot.prototype.elementsFromPoint : null,
    getRootNode: Node.prototype.getRootNode,
    contains: Node.prototype.contains,
    matches: Element.prototype.matches,
    localName: getterOf(Element.prototype, 'localName'),
    attributes: getterOf(Element.prototype, 'attributes'),
    children: getterOf(Element.prototype, 'children'),
    shadowRoot: getterOf(Element.prototype, 'shadowRoot'),
    clientLeft: getterOf(Element.prototype, 'clientLeft'),
    clientTop: getterOf(Element.prototype, 'clientTop'),
    parentNode: getterOf(Node.prototype, 'parentNode'),
    nodeType: getterOf(Node.prototype, 'nodeType'),
    ownerDocument: getterOf(Node.prototype, 'ownerDocument'),
    textContent: getterOf(Node.prototype, 'textContent'),
    childNodes: getterOf(Node.prototype, 'childNodes'),
    nodeValue: getterOf(Node.prototype, 'nodeValue'),
    innerText: typeof HTMLElement !== 'undefined' ? getterOf(HTMLElement.prototype, 'innerText') : null,
    host: typeof ShadowRoot !== 'undefined' ? getterOf(ShadowRoot.prototype, 'host') : null,
    frameDoc: typeof HTMLIFrameElement !== 'undefined' ? getterOf(HTMLIFrameElement.prototype, 'contentDocument') : null,
    defaultView: getterOf(Document.prototype, 'defaultView'),
    documentElement: getterOf(Document.prototype, 'documentElement'),
    title: getterOf(Document.prototype, 'title'),
    attrName: getterOf(Attr.prototype, 'name'),
    attrValue: getterOf(Attr.prototype, 'value'),
    getComputedStyle: typeof window !== 'undefined' ? window.getComputedStyle : null
  } : null;

  function ln(el) { return D.localName.call(el); }
  function attr(el, n) { return D.getAttribute.call(el, n); }
  function hasAttr(el, n) { return D.hasAttribute.call(el, n); }
  function parentOf(n) { return D.parentNode.call(n); }
  function typeOf(n) { return D.nodeType.call(n); }
  function docOf(n) { return D.ownerDocument.call(n); }
  function winOf(doc) { return D.defaultView.call(doc); }
  function hostOf(root) { return D.host.call(root); }
  function shadowOf(el) { return D.shadowRoot.call(el); }
  function rectOf(el) { return D.rect.call(el); }
  function kidsOf(el) { return D.children.call(el); }
  function rootOf(n) { return D.getRootNode.call(n); }
  function isShadowRoot(n) { return !!n && typeOf(n) === 11 && !!D.host && hostOf(n) != null; }
  function qsa(root, sel) { return typeOf(root) === 9 ? D.docQSA.call(root, sel) : typeOf(root) === 11 ? D.fragQSA.call(root, sel) : D.elQSA.call(root, sel); }
  function byId(root, id) { return typeOf(root) === 9 ? D.docById.call(root, id) : D.fragById.call(root, id); }

  function elementChildren(node) {
    var out = [];
    var all = D.childNodes.call(node);
    for (var i = 0; i < all.length; i++) if (typeOf(all[i]) === 1) out.push(all[i]);
    return out;
  }

  function isUi(el) {
    try { return !!el && typeOf(el) === 1 && hasAttr(el, UI_ATTR); } catch (e) { return false; }
  }

  function cssEscape(s) {
    return String(s).replace(/[^a-zA-Z0-9_\u00a0-\uffff-]/g, function (ch) { return '\\' + ch; }).replace(/^(\d)/, '\\3$1 ');
  }

  function classesOf(el) {
    var cls = attr(el, 'class');
    return cls ? String(cls).split(/\s+/).filter(Boolean) : [];
  }

  // One selector step for el: tag, #id, up to three classes, and
  // :nth-of-type(n) when that is still not unique among its siblings.
  function step(el) {
    var tag = ln(el);
    var id = attr(el, 'id');
    var idPart = id && /^\S+$/.test(id) ? '#' + cssEscape(id) : '';
    var uniqueId = false;
    if (idPart) {
      try { uniqueId = qsa(rootOf(el), idPart).length === 1; } catch (e) { uniqueId = false; }
    }
    var classes = classesOf(el).slice(0, 3);
    var out = tag + idPart + classes.map(function (c) { return '.' + cssEscape(c); }).join('');
    var parent = parentOf(el);
    if (!uniqueId && parent && (typeOf(parent) === 1 || typeOf(parent) === 11 || typeOf(parent) === 9)) {
      var kids = typeOf(parent) === 1 ? kidsOf(parent) : elementChildren(parent);
      var index = 0;
      var same = 0;
      var alike = 0;
      for (var i = 0; i < kids.length; i++) {
        var sib = kids[i];
        if (ln(sib) !== tag) continue;
        same++;
        if (sib === el) { index = same; continue; }
        var sibClasses = classesOf(sib);
        if ((attr(sib, 'id') || '') === (id || '') &&
          classes.every(function (c) { return sibClasses.indexOf(c) >= 0; })) alike++;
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
      if (typeOf(node) === 1) {
        steps.push(step(node));
        var parent = parentOf(node);
        if (isShadowRoot(parent)) {
          steps.push('#shadow-root');
          node = hostOf(parent);
          continue;
        }
        if (parent && typeOf(parent) === 9) {
          var frame = null;
          try { frame = winOf(parent).frameElement; } catch (e) { frame = null; }
          if (frame) {
            steps.push('#document');
            node = frame;
            continue;
          }
          break;
        }
        node = parent;
      } else {
        node = parentOf(node);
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
    text: 'textbox', url: 'textbox', password: 'textbox'
  };
  var NAME_FROM_CONTENT = /^(button|cell|checkbox|columnheader|gridcell|heading|link|menuitem|menuitemcheckbox|menuitemradio|option|radio|row|rowheader|switch|tab|tooltip|treeitem)$/;
  // Inputs whose value attribute is a label or an identifier, not something typed.
  var VALUE_IS_LABEL = /^(button|submit|reset|image|checkbox|radio)$/;

  function inputType(el) {
    return String(attr(el, 'type') || 'text').toLowerCase();
  }

  // True for fields whose value is (or may mirror) what someone typed.
  function holdsTypedValue(el) {
    var tag = ln(el);
    return tag === 'textarea' || (tag === 'input' && !VALUE_IS_LABEL.test(inputType(el)));
  }

  function roleOf(el) {
    var explicit = attr(el, 'role');
    if (explicit && String(explicit).trim()) return String(explicit).trim().split(/\s+/)[0];
    var tag = ln(el);
    if (tag === 'a' || tag === 'area') return hasAttr(el, 'href') ? 'link' : null;
    if (tag === 'img') return attr(el, 'alt') === '' ? 'presentation' : 'img';
    if (tag === 'select') return (hasAttr(el, 'multiple') || Number(attr(el, 'size')) > 1) ? 'listbox' : 'combobox';
    if (tag === 'input') {
      var type = inputType(el);
      if (hasAttr(el, 'list') && /^(text|search|tel|url|email)$/.test(type)) return 'combobox';
      return INPUT_ROLES[type] || null;
    }
    if (tag === 'section' && !(hasAttr(el, 'aria-label') || hasAttr(el, 'aria-labelledby'))) return null;
    if (tag === 'svg') return 'graphics-document';
    return IMPLICIT_ROLES[tag] || null;
  }

  // Visible text, whitespace collapsed. Fields that hold typed text give none.
  function textOf(el) {
    if (holdsTypedValue(el)) return '';
    var t = '';
    try { t = D.innerText ? D.innerText.call(el) : D.textContent.call(el); } catch (e) {
      try { t = D.textContent.call(el); } catch (e2) { t = ''; }
    }
    // Long texts are cut later; there is no need to collapse megabytes.
    return collapse(String(t == null ? '' : t).slice(0, 8 * LIMITS.name));
  }

  function labelsOf(el) {
    var out = [];
    var node = parentOf(el);
    while (node && typeOf(node) === 1) {
      if (ln(node) === 'label') out.push(node);
      node = parentOf(node);
    }
    var id = attr(el, 'id');
    if (id) {
      try {
        var found = qsa(rootOf(el), 'label[for="' + String(id).replace(/["\\]/g, '\\$&') + '"]');
        for (var i = 0; i < found.length; i++) if (out.indexOf(found[i]) < 0) out.push(found[i]);
      } catch (e) { /* odd id */ }
    }
    return out;
  }

  // An approximation of the accessible name (ARIA labelledby, label, the
  // form-control rules, alt, content for roles named from content, title).
  // It never reads what was typed into a field.
  function nameOf(el, role) {
    try {
      var root = rootOf(el);
      var by = attr(el, 'aria-labelledby');
      if (by) {
        var parts = String(by).split(/\s+/).map(function (id) {
          var ref = null;
          try { ref = byId(typeOf(root) === 9 || typeOf(root) === 11 ? root : docOf(el), id); } catch (e) { ref = null; }
          return ref ? textOf(ref) : '';
        }).filter(Boolean);
        if (parts.length) return parts.join(' ');
      }
      var aria = attr(el, 'aria-label');
      if (aria && String(aria).trim()) return collapse(aria);
      var tag = ln(el);
      if (tag === 'input' || tag === 'select' || tag === 'textarea' || tag === 'meter' || tag === 'progress' || tag === 'output') {
        var type = inputType(el);
        if (tag === 'input' && /^(button|submit|reset)$/.test(type)) {
          return attr(el, 'value') || ({ submit: 'Submit', reset: 'Reset' })[type] || null;
        }
        if (tag === 'input' && type === 'image') return attr(el, 'alt') || attr(el, 'value') || 'Submit';
        var l = labelsOf(el).map(textOf).filter(Boolean).join(' ');
        if (l) return l;
        var ph = attr(el, 'placeholder');
        if (ph && String(ph).trim()) return collapse(ph);
      }
      if (tag === 'img' || tag === 'area') {
        var alt = attr(el, 'alt');
        if (alt != null && String(alt).trim()) return collapse(alt);
      }
      var inner = { fieldset: 'legend', figure: 'figcaption', table: 'caption' }[tag];
      if (inner) { var child = D.elQS.call(el, inner); if (child) return textOf(child); }
      if (tag === 'svg') { var st = D.elQS.call(el, 'title'); if (st) return collapse(D.textContent.call(st) || ''); }
      if (role && NAME_FROM_CONTENT.test(role)) {
        var content = textOf(el);
        if (content) return content;
      }
      var title = attr(el, 'title');
      if (title && String(title).trim()) return collapse(title);
    } catch (e) { /* never throw from a page */ }
    return null;
  }

  function stylesOf(el) {
    var out = {};
    var cs;
    try {
      var win = winOf(docOf(el));
      try { cs = D.getComputedStyle.call(win, el); } catch (e) { cs = win.getComputedStyle(el); }
    } catch (e) { return out; }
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

  // Attributes in document order; one more than the limit is read so the
  // limits can say the rest was left out. Typed values are hidden.
  function attributesOf(el, hidden) {
    var out = {};
    var list = D.attributes.call(el);
    var n = Math.min(list.length, LIMITS.attributes + 1);
    var typed = holdsTypedValue(el);
    for (var i = 0; i < n; i++) {
      var a = list[i];
      var name = D.attrName.call(a);
      var v = D.attrValue.call(a);
      if (typed && name === 'value') { v = MARKER; hidden.value = true; }
      out[name] = v;
    }
    return out;
  }

  var VOID = /^(area|base|br|col|embed|hr|img|input|link|meta|param|source|track|wbr)$/;
  var RAW_TEXT = /^(style|script|xmp|iframe|noembed|noframes|plaintext|noscript)$/;

  function escText(s) { return s.replace(/&/g, '&amp;').replace(/\u00a0/g, '&nbsp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'); }
  function escAttr(s) { return s.replace(/&/g, '&amp;').replace(/\u00a0/g, '&nbsp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;'); }

  // The element's HTML, written by the picker (not outerHTML) so that form
  // values can be hidden and a huge subtree costs no more than the excerpt:
  // writing stops a little past `budget` characters.
  function htmlOf(el, budget, hidden) {
    var out = [];
    var size = 0;
    function put(s) { out.push(s); size += s.length; }
    function walk(node, rawParent) {
      if (size > budget) return;
      var t = typeOf(node);
      if (t === 3) {
        var text = String(D.nodeValue.call(node) || '');
        put(rawParent ? text : escText(text));
      } else if (t === 8) {
        put('<!--' + String(D.nodeValue.call(node) || '') + '-->');
      } else if (t === 1) {
        var tag = ln(node);
        var typed = holdsTypedValue(node);
        put('<' + tag);
        var list = D.attributes.call(node);
        for (var i = 0; i < list.length && size <= budget; i++) {
          var name = D.attrName.call(list[i]);
          var v = String(D.attrValue.call(list[i]));
          if (typed && name === 'value') { v = MARKER; hidden.value = true; }
          put(' ' + name + '="' + escAttr(v) + '"');
        }
        put('>');
        if (VOID.test(tag)) return;
        if (tag === 'textarea') {
          if (D.childNodes.call(node).length) { put(MARKER); hidden.value = true; }
        } else {
          var kids = D.childNodes.call(node);
          for (var k = 0; k < kids.length && size <= budget; k++) walk(kids[k], RAW_TEXT.test(tag));
        }
        put('</' + tag + '>');
      }
    }
    walk(el, false);
    return out.join('').trim();
  }

  // The URL with query values and the fragment removed (the keys stay), so
  // tokens in links do not travel with a pick. `keep` leaves it whole.
  function scrubUrl(u, keep) {
    u = String(u);
    if (keep) return u;
    try {
      var url = new URL(u);
      var keys = [];
      url.searchParams.forEach(function (v, k) { if (keys.indexOf(k) < 0) keys.push(k); });
      url.hash = '';
      url.search = keys.length ? '?' + keys.map(function (k) { return encodeURIComponent(k) + '='; }).join('&') : '';
      return url.href;
    } catch (e) {
      return u.split('#')[0].split('?')[0];
    }
  }

  function basename(file) {
    var b = String(file).split(/[\\/]/).pop() || '';
    return b.replace(/\.[^.]+$/, '');
  }

  function positiveInt(v) {
    return typeof v === 'number' && isFinite(v) && v >= 0 && v < 1e9 ? Math.floor(v) : null;
  }

  // The component behind el in a development build, or null. This only
  // works in the page's own JavaScript world (where React, Vue and Svelte
  // keep their data on elements); every read is guarded.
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
            name: name ? String(name) : null,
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
        var vname = vt.name || vt.__name || (vfile ? basename(vfile) : null);
        return { framework: 'vue', name: vname ? String(vname) : null, file: vfile, line: null, column: null };
      }
      // Vue 2.
      var vm = el.__vue__;
      if (vm && vm.$options) {
        var o = vm.$options;
        var v2 = o.name || o._componentTag || (o.__file ? basename(o.__file) : null);
        return { framework: 'vue', name: v2 ? String(v2) : null, file: o.__file ? String(o.__file) : null, line: null, column: null };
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
    try {
      while (node && guard++ < 50) {
        if (typeOf(node) === 1) {
          var c = componentOf(node);
          if (c) return c;
        }
        var parent = parentOf(node);
        node = isShadowRoot(parent) ? hostOf(parent) : parent;
      }
    } catch (e) { /* never throw from a page */ }
    return null;
  }

  // Takes component data from outside (the page's world, through the
  // extension) as untrusted: known frameworks only, strings and numbers
  // checked, lengths limited. Returns a new record.
  function acceptComponent(pick, raw) {
    if (!raw || typeof raw !== 'object') return pick;
    var fw = typeof raw.framework === 'string' && /^(react|vue|svelte)$/.test(raw.framework) ? raw.framework : null;
    if (!fw) return pick;
    function str(v, n) { return typeof v === 'string' && v.length ? cut(v, n) : null; }
    var comp = {
      framework: fw,
      name: str(raw.name, LIMITS.componentName),
      file: str(raw.file, LIMITS.componentFile),
      line: positiveInt(raw.line),
      column: positiveInt(raw.column)
    };
    var f = JSON.parse(JSON.stringify(pick));
    f.component = comp;
    f.context = f.context || {};
    f.context.framework = fw;
    return applyLimits(record(f));
  }

  // Builds the Pick record for el. hit (optional) carries frame offsets and
  // notes from the pointer's hit test; options.keepQuery keeps URLs whole.
  function capture(el, hit, options) {
    hit = hit || {};
    options = options || {};
    if (options.testFailCapture) throw new Error('capture failed on purpose (testFailCapture)');
    var doc = docOf(el);
    var win = winOf(doc);
    var topWin = globalThis.window || win;
    var topDoc = topWin.document;
    var b = rectOf(el);
    var ox = hit.offsetX || 0;
    var oy = hit.offsetY || 0;
    var role = roleOf(el);
    var name = nameOf(el, role);
    var text = textOf(el);
    var notes = (hit.notes || []).slice();
    var root = rootOf(el);
    if (isShadowRoot(root)) {
      notes.push('The element is inside an open shadow root of <' + ln(hostOf(root)) + '>.');
    }
    if (doc !== topDoc) {
      notes.push('The element is inside a same-origin frame; its position is given in the top page\'s viewport.');
    }
    var hidden = { value: false };
    var attributes = attributesOf(el, hidden);
    var html = null;
    try { html = htmlOf(el, LIMITS.html + 200, hidden); } catch (e) { html = null; }
    if (hidden.value) notes.push('Form values are hidden: element-picker never copies what is typed into a field.');
    var component = nearestComponent(el);
    var url = scrubUrl(topWin.location.href, options.keepQuery);
    var frameUrl = doc !== topDoc ? scrubUrl(win.location.href, options.keepQuery) : null;
    if (url !== String(topWin.location.href) || (frameUrl && frameUrl !== String(win.location.href))) {
      notes.push('Query values and the fragment were removed from the URL (keepQuery keeps them).');
    }
    var title = D.title.call(topDoc);
    var pick = record({
      source: 'web',
      element: ln(el),
      name: name || null,
      role: role,
      text: text || null,
      path: pathOf(el),
      attributes: attributes,
      styles: stylesOf(el),
      rect: { top: round2(b.top + oy), left: round2(b.left + ox), width: round2(b.width), height: round2(b.height), space: 'viewport' },
      context: {
        url: url,
        title: title ? collapse(title) : null,
        frame_url: frameUrl,
        viewport: { width: topWin.innerWidth, height: topWin.innerHeight },
        device_pixel_ratio: round2(topWin.devicePixelRatio || 1),
        framework: component ? component.framework : null
      },
      component: component,
      html: html,
      notes: notes.map(String)
    });
    return applyLimits(pick);
  }

  // What is left when the full capture fails: the tag and the box, and why.
  function fallbackPick(el, hit, error, options) {
    var tag = 'unknown';
    var rect = { top: 0, left: 0, width: 0, height: 0 };
    try { tag = ln(el) || tag; } catch (e) { /* keep unknown */ }
    try {
      var b = rectOf(el);
      rect = { top: round2(b.top + ((hit && hit.offsetY) || 0)), left: round2(b.left + ((hit && hit.offsetX) || 0)), width: round2(b.width), height: round2(b.height) };
    } catch (e) { /* keep zeros */ }
    var message = error && error.message ? String(error.message) : String(error);
    var topWin = globalThis.window;
    return applyLimits(record({
      source: 'web',
      element: tag,
      path: [],
      rect: { top: rect.top, left: rect.left, width: rect.width, height: rect.height, space: 'viewport' },
      context: { url: scrubUrl(topWin.location.href, options && options.keepQuery) },
      notes: ['The picker could not read this element fully (' + cut(message, 160) + '); this pick has only its tag and box.']
    }));
  }

  // ----------------------------------------------------------- hit test

  function topElementAt(scope, x, y) {
    var list = typeOf(scope) === 9 ? D.docFromPoint.call(scope, x, y) : (D.rootFromPoint ? D.rootFromPoint.call(scope, x, y) : []);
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
      var sr = shadowOf(el);
      if (sr) {
        var inner = topElementAt(sr, x - ox, y - oy);
        if (inner && inner !== el && D.contains.call(sr, inner)) { el = inner; continue; }
      }
      var tag = ln(el);
      if (tag === 'iframe' || tag === 'frame') {
        var fdoc = null;
        try { fdoc = tag === 'iframe' && D.frameDoc ? D.frameDoc.call(el) : el.contentDocument; } catch (e) { fdoc = null; }
        if (fdoc && D.documentElement.call(fdoc)) {
          var r = rectOf(el);
          var cs = D.getComputedStyle.call(winOf(docOf(el)), el);
          var fx = r.left + D.clientLeft.call(el) + (parseFloat(cs.paddingLeft) || 0);
          var fy = r.top + D.clientTop.call(el) + (parseFloat(cs.paddingTop) || 0);
          var innerEl = topElementAt(fdoc, x - ox - fx, y - oy - fy);
          if (innerEl) {
            ox += fx;
            oy += fy;
            el = innerEl;
            continue;
          }
        } else {
          var src = attr(el, 'src') || '';
          notes.push('The pointer is over a cross-origin frame' + (src ? ' (' + cut(scrubUrl(src, false), VALUE_LIMIT) + ')' : '') +
            ' that the picker cannot enter. This pick is the <' + tag + '> element itself; open the frame\'s URL in its own tab to pick inside it.');
          return { el: el, offsetX: ox, offsetY: oy, notes: notes, crossOrigin: true };
        }
      }
      break;
    }
    return el ? { el: el, offsetX: ox, offsetY: oy, notes: notes, crossOrigin: false } : null;
  }

  function pickAt(x, y, options) {
    var hit = hitTest(x, y);
    return hit ? capture(hit.el, hit, options) : null;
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

  // The picker's own shadow roots are closed (pages cannot read or change
  // them); this list lets tests and hosts read their text.
  var uiRoots = [];

  function el(doc, tag, style, text) {
    var e = doc.createElement(tag);
    if (style) D.setAttribute.call(e, 'style', style);
    if (text != null) e.textContent = text;
    return e;
  }

  // The topmost open modal dialog, if any: the rest of the page is inert
  // while it is open, so the picker's UI goes inside it.
  function modalParent(doc) {
    try {
      var open = D.docQSA.call(doc, 'dialog');
      for (var i = open.length - 1; i >= 0; i--) {
        if (D.matches.call(open[i], ':modal')) return open[i];
      }
    } catch (e) { /* :modal unsupported */ }
    return null;
  }

  // A host element in the top layer (a manual popover where supported) with
  // a closed shadow root, so page CSS and scripts cannot reach the UI.
  function makeHost(doc, fullscreen) {
    var host = doc.createElement('div');
    D.setAttribute.call(host, UI_ATTR, '');
    var base = 'all: initial; position: fixed; z-index: 2147483647; margin: 0; padding: 0; border: 0; background: transparent; overflow: visible; display: block;';
    D.setAttribute.call(host, 'style', base + (fullscreen ? ' inset: 0; width: 100vw; height: 100vh; cursor: crosshair;' : ' inset: auto; width: 0; height: 0;'));
    var shadow = host.attachShadow({ mode: 'closed' });
    uiRoots.push(shadow);
    (modalParent(doc) || doc.body || D.documentElement.call(doc)).appendChild(host);
    try {
      D.setAttribute.call(host, 'popover', 'manual');
      host.showPopover();
    } catch (e) { D.removeAttribute.call(host, 'popover'); }
    return { host: host, shadow: shadow };
  }

  function dropHost(ui) {
    try { if (hasAttr(ui.host, 'popover')) ui.host.hidePopover(); } catch (e) { /* already hidden */ }
    try { ui.host.remove(); } catch (e) { /* gone */ }
    var i = uiRoots.indexOf(ui.shadow);
    if (i >= 0) uiRoots.splice(i, 1);
  }

  function uiText() {
    return uiRoots.map(function (r) { return r.textContent; }).join('\n');
  }

  function writeClipboard(text) {
    function fallback() {
      try {
        var ta = document.createElement('textarea');
        D.setAttribute.call(ta, UI_ATTR, '');
        ta.value = text;
        D.setAttribute.call(ta, 'style', 'position: fixed; top: -1000px; opacity: 0;');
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
  var lastPicked = null;

  function isPicking() {
    return !!session;
  }

  function cancel() {
    if (session) session.finish(null);
  }

  // Starts picking. Options:
  //   timeout    seconds before picking stops by itself (default 30, at most 600)
  //   format     'json' (default) or 'markdown': what the promise resolves with
  //   copy       'markdown', 'json' or false (default): copy the pick on click
  //   card       true to show the tag and hover card after a pick (default false)
  //   keepQuery  true to keep query values and the fragment in URLs
  // Resolves with the pick as a string, or null on cancel or timeout.
  function start(options) {
    options = options || {};
    if (session) session.finish(null);
    var timeout = Number(options.timeout);
    if (!(timeout > 0)) timeout = DEFAULT_TIMEOUT_S;
    timeout = Math.min(timeout, MAX_TIMEOUT_S);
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

    function hideHighlight() {
      box.style.display = 'none';
      tag.style.display = 'none';
    }

    function show(x, y) {
      lastPoint = { x: x, y: y };
      var hit = null;
      try { hit = hitTest(x, y); } catch (e) { hit = null; }
      last = hit;
      if (!hit) { hideHighlight(); return; }
      try {
        var r = rectOf(hit.el);
        var left = r.left + hit.offsetX;
        var topY = r.top + hit.offsetY;
        box.style.display = 'block';
        box.style.left = left + 'px';
        box.style.top = topY + 'px';
        box.style.width = r.width + 'px';
        box.style.height = r.height + 'px';
        box.style.borderColor = hit.crossOrigin ? THEME.warn : THEME.accent;
        tag.textContent = ln(hit.el) + (hit.crossOrigin ? ' \u00b7 cross-origin, cannot enter' : '');
        tag.style.background = hit.crossOrigin ? THEME.warn : THEME.accent;
        tag.style.display = 'block';
        var ty = topY - 20;
        if (ty < 2) ty = topY + r.height + 4;
        if (ty > win.innerHeight - 18) ty = Math.max(2, win.innerHeight - 20);
        tag.style.left = Math.max(2, Math.min(left, win.innerWidth - 160)) + 'px';
        tag.style.top = ty + 'px';
      } catch (e) {
        hideHighlight();
      }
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
      var pick = null;
      var error = null;
      show(e.clientX, e.clientY);
      if (last) {
        lastPicked = last.el;
        try { pick = capture(last.el, last, options); } catch (err) { error = err; }
        if (!pick) {
          try { pick = fallbackPick(last.el, last, error, options); } catch (err2) { pick = null; }
        }
      }
      if (!pick) { finish(null); return; }
      if (options.copy === 'markdown' || options.copy === 'json') {
        // Copy now, while the click still counts as a user gesture.
        writeClipboard(options.copy === 'json' ? toJSON(pick) : toMarkdown(pick));
      }
      finish(pick);
    }
    function onKey(e) {
      if (!e.isTrusted) return;
      if (e.key === 'Escape') { swallow(e); finish(null); }
    }
    function onScroll() {
      if (lastPoint) show(lastPoint.x, lastPoint.y);
    }

    // Pointer events go to the shield. They are caught on window in the
    // capture phase, the first stop of their path, so the page's own
    // listeners (even capture listeners on document) never see them. Only
    // trusted events act; synthetic ones (a page's dispatchEvent) are
    // swallowed and ignored.
    var POINTER_EVENTS = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'dblclick', 'auxclick',
      'contextmenu', 'pointermove', 'mousemove', 'pointerover', 'pointerout', 'mouseover', 'mouseout',
      'touchstart', 'touchmove', 'touchend'];
    function onPointer(e) {
      if (e.target !== host) return;
      try {
        if (!e.isTrusted) { swallow(e); return; }
        if (e.type === 'pointermove' || e.type === 'mousemove') { swallow(e); onMove(e); return; }
        if (e.type === 'pointerdown' || e.type === 'mousedown') { onDown(e); return; }
        if (e.type === 'click') { onClick(e); return; }
        swallow(e);
      } catch (err) {
        // Whatever went wrong, the page must not stay covered.
        try { swallow(e); } catch (err2) { /* nothing more to do */ }
        finish(null);
      }
    }
    POINTER_EVENTS.forEach(function (t) { win.addEventListener(t, onPointer, true); });
    win.addEventListener('keydown', onKey, true);
    win.addEventListener('scroll', onScroll, true);

    function onMenu(e) {
      if (e.target === host) { swallow(e); win.setTimeout(remove, 0); }
    }
    var removed = false;
    function remove() {
      if (removed) return;
      removed = true;
      POINTER_EVENTS.forEach(function (t) { win.removeEventListener(t, onPointer, true); });
      win.removeEventListener('contextmenu', onMenu, true);
      dropHost(ui);
    }

    function finish(pick, lingerMs) {
      if (!session || session.id !== id) return;
      session = null;
      if (timer) win.clearTimeout(timer);
      if (frame) win.cancelAnimationFrame(frame);
      win.removeEventListener('keydown', onKey, true);
      win.removeEventListener('scroll', onScroll, true);
      // Remove the shield after this event has finished dispatching, so the
      // rest of the click (mouseup, click) cannot land on the page.
      box.style.display = 'none';
      tag.style.display = 'none';
      hint.style.display = 'none';
      if (lingerMs) {
        win.addEventListener('contextmenu', onMenu, true);
        win.setTimeout(remove, lingerMs);
      } else {
        win.setTimeout(remove, 0);
      }
      if (pick && options.card) {
        try { showCard(pick, { copied: options.copy || null }); } catch (e) { /* the pick still stands */ }
      }
      if (!pick) { resolveFn(null); return; }
      var out;
      try { out = options.format === 'markdown' ? toMarkdown(pick) : toJSON(pick); } catch (e) { out = null; }
      resolveFn(out);
    }

    var id = Math.random();
    session = { id: id, finish: finish, box: box, tag: tag, moves: function () { return moves; } };
    timer = win.setTimeout(function () { finish(null); }, timeout * 1000);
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

  // ------------------------------------------- component through worlds
  //
  // In the extension the picker runs in an isolated world, which cannot see
  // the data development builds keep on elements. The extension marks the
  // picked element (markLast), asks the page's world for its component
  // (componentOfMarked, run there), removes the mark (unmarkLast) and takes
  // the answer as untrusted (acceptComponent).

  function markLast(token) {
    if (!lastPicked) return false;
    D.setAttribute.call(lastPicked, PROBE_ATTR, String(token));
    return true;
  }

  function unmarkLast() {
    if (lastPicked) {
      try { D.removeAttribute.call(lastPicked, PROBE_ATTR); } catch (e) { /* gone */ }
    }
  }

  function componentOfMarked(token) {
    var sel = '[' + PROBE_ATTR + '="' + String(token).replace(/["\\]/g, '\\$&') + '"]';
    var seen = 0;
    function find(root) {
      if (seen++ > 5000) return null;
      var hit = qsa(root, sel);
      if (hit.length) return hit[0];
      var all = qsa(root, '*');
      for (var i = 0; i < all.length; i++) {
        var sr = shadowOf(all[i]);
        if (sr) { var inSr = find(sr); if (inSr) return inSr; }
        if (ln(all[i]) === 'iframe') {
          var fd = null;
          try { fd = D.frameDoc.call(all[i]); } catch (e) { fd = null; }
          if (fd) { var inFrame = find(fd); if (inFrame) return inFrame; }
        }
      }
      return null;
    }
    try {
      var target = find(document);
      return target ? nearestComponent(target) : null;
    } catch (e) { return null; }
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
    function iconButton(glyph, title, done, text) {
      var b = el(doc, 'button', 'all: unset; cursor: pointer; ' + font + ' padding: 2px 7px; border: 1px solid ' + line + '; border-radius: 5px; color: ' + ink + ';', glyph);
      b.title = title;
      b.setAttribute('aria-label', title);
      b.addEventListener('click', function (e) {
        e.stopPropagation();
        if (!e.isTrusted) return;
        writeClipboard(text()).then(function (ok) { chipNote.textContent = ok ? done : 'copy failed'; });
      });
      return b;
    }
    head.appendChild(iconButton('\u2398 MD', 'Copy Markdown (for an AI agent)', 'Markdown copied', function () { return toMarkdown(pick); }));
    head.appendChild(iconButton('{ }', 'Copy JSON', 'JSON copied', function () { return toJSON(pick); }));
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
    chipClose.addEventListener('click', function (e) { e.stopPropagation(); if (e.isTrusted) closeCard(); });
    function onKey(e) { if (e.isTrusted && e.key === 'Escape') closeCard(); }
    win.addEventListener('keydown', onKey, true);
    card = {
      cleanup: function () {
        win.removeEventListener('keydown', onKey, true);
        win.clearTimeout(hideTimer);
        dropHost(ui);
      },
      open: open,
      chip: chip,
      panel: panel
    };
    return true;
  }

  // Where the card's tag is and whether its card is open (for tests).
  function cardState() {
    if (!card) return null;
    var c = card.chip.getBoundingClientRect();
    return { chip: { left: c.left, top: c.top, width: c.width, height: c.height }, open: card.panel.style.display === 'block' };
  }

  return {
    version: VERSION,
    formatVersion: FORMAT_VERSION,
    styleKeys: STYLE_KEYS.slice(),
    limits: JSON.parse(JSON.stringify(LIMITS)),
    defaultTimeout: DEFAULT_TIMEOUT_S,
    marker: MARKER,
    VALUE_LIMIT: VALUE_LIMIT,
    HTML_LIMIT: HTML_LIMIT,
    start: start,
    cancel: cancel,
    isPicking: isPicking,
    state: state,
    pickAt: pickAt,
    capture: capture,
    applyLimits: applyLimits,
    toMarkdown: toMarkdown,
    toJSON: toJSON,
    label: function (pick) { return makeLabel(pick.source, pick.element, pick.name); },
    showCard: showCard,
    closeCard: closeCard,
    cardState: cardState,
    uiText: uiText,
    copy: writeClipboard,
    markLast: markLast,
    unmarkLast: unmarkLast,
    componentOfMarked: componentOfMarked,
    acceptComponent: acceptComponent
  };
})();
