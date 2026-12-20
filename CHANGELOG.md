# Changelog

## 0.1.0

First release, from the EXEPERT project, where the same record will
describe picks made inside EXEPERT.

- `element-picker-core`: the `Pick` record (source web, windows or rune;
  element, name, label, path, attributes, styles, rect, context, component,
  html, notes, picked_at), as JSON, as Markdown for an AI agent's prompt
  (fixed sections, values cut at 200 characters and HTML at 1500, and the
  block says so) and as a short label. `schema/pick.schema.json` describes
  the record and is checked against the Rust type.
- `js/picker.js`: one dependency-free file that picks an element of a web
  page: a highlight with the tag name follows the pointer, a click picks and
  never reaches the page, Esc or a right click cancels, an optional timeout
  stops it. Goes through open shadow roots and same-origin frames, and says
  when a cross-origin frame cannot be entered. Captures 28 computed styles in
  a fixed order, attributes in document order, the box, text, ARIA role and
  accessible name, trimmed outerHTML, and the component and source file of
  React 16–18, Vue 2 and 3 and Svelte development builds. Usable from a host
  through the DevTools protocol, from the extension and as a bookmarklet.
- `element-picker-uia`: the UI Automation element under a screen point with
  its ancestors, properties, patterns, process and window. Rune apps
  (FrameworkId "Rune") become `source: rune` with their element key in
  `attributes.key`. Also holds the small safe Win32 layer the app uses, so
  all `unsafe` code of the workspace is in this crate.
- `element-picker.exe` (345 KiB): a tray app with a global hotkey
  (Ctrl+Shift+C by default) and a click-through highlight that never takes
  focus; the pick's Markdown goes to the clipboard and a panel shows it, with
  copy buttons and the last ten picks. `element-picker pick` and
  `element-picker at <x> <y>` print one pick for scripts and agents.
- The browser extension (Manifest V3, loaded unpacked): the toolbar button or
  Alt+Shift+C picks in the active tab, copies Markdown or JSON and shows the
  card. Permissions: activeTab, scripting, clipboardWrite and storage.
- Tests: golden JSON and Markdown files shared by the Rust and JavaScript
  renderers; picker.js driven in headless Edge over the DevTools protocol on
  six fixture pages; UI Automation picks of a fixture window.
