# Changelog

## 0.1.0

First release, from the EXEPERT project, where the same record will
describe picks made inside EXEPERT.

- `element-picker-core`: the `Pick` record (source web, windows or rune;
  element, name, label, path, attributes, styles, rect, context, component,
  html, notes, picked_at), as JSON, as Markdown for an AI agent's prompt
  (fixed sections, values cut at 200 characters and HTML at 1500, and the
  block says so; code spans, the HTML fence and notes are built so that
  content cannot break out of them) and as a short label. Every record is
  bounded by the same limits in Rust, JavaScript and the schema, with a note
  when one was applied. `schema/pick.schema.json` describes the record and
  is checked against the Rust type.
- `js/picker.js`: one dependency-free file that picks an element of a web
  page: a highlight with the tag name follows the pointer, a click picks and
  never reaches the page, Esc or a right click cancels, a timeout (30 s by
  default) stops it. Goes through open shadow roots and same-origin frames, and says
  when a cross-origin frame cannot be entered. Captures 28 computed styles in
  a fixed order, attributes in document order, the box, text, ARIA role and
  accessible name, an HTML excerpt, and the component and source file of
  React 16–18, Vue 2 and 3 and Svelte development builds. Usable from a host
  through the DevTools protocol, from the extension and as a bookmarklet.
  Reads the DOM through saved prototype methods, ends every pick even when
  a read throws, acts only on trusted input, works above modal dialogs,
  hides typed form values and drops URL query values and fragments by
  default.
- `element-picker-uia`: the UI Automation element under a screen point with
  its ancestors, properties, patterns, process and window. Rune apps
  (FrameworkId "Rune") become `source: rune` with their element key in
  `attributes.key`. Also holds the small safe Win32 layer the app uses, so
  all `unsafe` code of the workspace is in this crate.
- `element-picker.exe`: a tray app with a global hotkey
  (Ctrl+Alt+Shift+F12 by default; hotkeys that shadow common shortcuts are
  refused) and a click-through highlight that never takes focus; the pick's
  Markdown goes to the clipboard (never to the cloud clipboard, and by
  default not to the clipboard history) and a panel shows it, with copy
  buttons and the last ten picks. One copy per session; the tray icon
  survives an Explorer restart. `element-picker pick` and
  `element-picker at <x> <y>` print one pick for scripts and agents.
- The browser extension (Manifest V3, loaded unpacked): the toolbar button or
  Alt+Shift+C picks in the active tab, copies Markdown or JSON and shows the
  card. The picker runs in the extension's isolated world; the page's world
  is asked only for component data, taken as untrusted. Permissions:
  activeTab, scripting, clipboardWrite and storage (local only).
- Tests: golden JSON and Markdown files shared by the Rust and JavaScript
  renderers; picker.js driven in headless Edge over the DevTools protocol on
  six fixture pages; UI Automation picks of a fixture window.
