<h1 align="center">element-picker</h1>

<p align="center">
  Point at any UI element, on a web page or in a Windows app,<br>
  and hand your AI coding agent its exact facts instead of a guess.
</p>

<p align="center">
  <a href="https://github.com/exepert-ai/element-picker/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/exepert-ai/element-picker/ci.yml?branch=main&style=for-the-badge&label=CI&labelColor=0b0c10&color=c8f000"></a>
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/LICENCE-MIT-2de2e6?style=for-the-badge&labelColor=0b0c10"></a>
</p>

"Make that button match the toolbar" goes better when the agent knows which
button, its selector path, its attributes, its computed colours and font, and
its box. element-picker picks an element the way an inspector does (a frame
and a tag follow the pointer, a click picks) and writes everything down in
one format, the **Pick** record, as JSON or as a compact Markdown block to
paste into a prompt.

- **A Windows app**, one 360 KiB exe: a hotkey starts a pick of any control on
  screen through UI Automation; the Markdown lands on the clipboard and a
  panel shows the pick. `element-picker pick` and `element-picker at x y`
  do the same for scripts and agents.
- **A web picker**, `js/picker.js`: one dependency-free file for any page,
  with CSS selector path, computed styles, shadow DOM, frames, and the
  component and source file of React, Vue and Svelte development builds.
  Inject it from a host (DevTools protocol, Playwright), use the browser
  extension, or a bookmarklet.
- **Rust crates**: `element-picker-core` (the record and its renderings) and
  `element-picker-uia` (UI Automation to Pick).

It comes from the [EXEPERT](https://github.com/exepert-ai) project, where
the same record describes elements picked inside EXEPERT's own Rune UI.
No part of element-picker has network code (see `// privacy` for what a
pick holds and where it can go).

## `// demo`

All pictures are of the project's own fixture window and fixture page.

| Picking a Windows control | The panel after the pick |
|---|---|
| <img src="docs/media/overlay.png" width="440" alt="A blue frame around the Save button of the fixture window, with the tag Button &quot;Save&quot; 120 × 34 above it"> | <img src="docs/media/panel.png" width="400" alt="The element-picker panel: the tag Button &quot;Save&quot;, copy buttons, and the sections ELEMENT, PATH, ATTRIBUTES, POSITION &amp; SIZE and CONTEXT, with a note that a native pick has no CSS and no DOM path"> |

| Picking a web element | The card after the pick (hover the tag) |
|---|---|
| <img src="docs/media/web-highlight.png" width="440" alt="A blue frame with the label button around the Save changes button of a page"> | <img src="docs/media/web-card.png" width="440" alt="The in-page card: the tag &lt;button&gt;, copy buttons, ELEMENT, PATH, ATTRIBUTES, COMPUTED STYLES and POSITION &amp; SIZE"> |

What the agent gets for the web pick above, as `picker.js` wrote it (the
test server's port replaced; 20 of the 28 styles left out here):

~~~~markdown
### Picked element: `<button>`

#### ELEMENT
- tag: `button`
- name: `Save changes`
- role: `button`
- text: `Save changes`
- source: web page

#### PATH
`html > body > main#app > div.toolbar > button#save.btn.btn-primary`

#### ATTRIBUTES
- `id`: `save`
- `class`: `btn btn-primary`
- `type`: `submit`
- `data-testid`: `save-button`

#### COMPUTED STYLES
- `color`: `rgb(255, 255, 255)`
- `backgroundColor`: `rgb(37, 99, 235)`
- `fontSize`: `14px`
- `fontFamily`: `Arial`
- `display`: `block`
- `padding`: `8px 14px`
- `border`: `0px none rgb(255, 255, 255)`
- `borderRadius`: `6px`

#### POSITION & SIZE
- top: 37, left: 37, width: 116.73, height: 32 (CSS px, relative to the viewport)

#### CONTEXT
- page title: `Plain fixture`
- url: `http://127.0.0.1:8000/fixtures/plain.html`
- viewport: 1280 × 800 CSS px, device pixel ratio 1
- picked at: `2026-12-20T12:30:13.780Z`

#### HTML
```html
<button id="save" class="btn btn-primary" type="submit" data-testid="save-button">Save changes</button>
```

_Values over 200 characters are cut and end with …; HTML is cut at 1500 characters._
~~~~

(`display` is `block` because the button is a flex item.)

## `// install`

There are no prebuilt downloads yet. Build from source with Rust 1.89 or
newer (MSVC toolchain):

```sh
git clone https://github.com/exepert-ai/element-picker
cd element-picker
cargo build --release -p element-picker    # target/release/element-picker.exe
```

The browser extension and `js/picker.js` need no build.

## `// use`

### The Windows app

Run `element-picker.exe` with no arguments: it sits in the tray.

- **Ctrl+Alt+Shift+F12** (or a left click on the tray icon) starts a pick. A
  frame and a tag such as `Button "Save"  120 × 34` follow the control under
  the pointer. The highlight never takes focus and lets the pointer through.
- **Click** picks. That click is swallowed, so the app under it never gets
  it.
- **Esc** or a **right click** cancels; they are swallowed too. Picking stops
  by itself after 30 s.
- Those three, and the release of each of them, are the only input
  element-picker ever swallows, and only while a pick is in progress.
- After a pick, the Markdown is on the clipboard and the panel shows the tag,
  ELEMENT, PATH, ATTRIBUTES, POSITION & SIZE and CONTEXT, with buttons to
  copy the Markdown or the JSON again, and the last ten picks.
- The tray menu shows the hotkey and opens the settings file,
  `%APPDATA%\element-picker\config.json`:

  ```json
  { "hotkey": "Ctrl+Alt+Shift+F12", "theme": "system", "timeout_s": 30, "clipboard_history": false }
  ```

  `theme` is `system` (dark, unless Windows is set to light mode for apps),
  `dark` or `light`. `element-picker --hotkey Ctrl+Alt+P` sets the hotkey
  for one run, and "Reload settings" keeps it. A global hotkey takes its
  combination from every app, so element-picker refuses one that would
  shadow a common shortcut: it needs two modifiers (or one with F13–F24), and
  combinations such as Ctrl+Shift+C (inspect element in browsers),
  Ctrl+Shift+P (the VS Code command palette) or Win+Shift+S are refused by
  name. The default, Ctrl+Alt+Shift+F12, is used by no default shortcut of
  Windows, Chrome, Edge, VS Code or Cursor: Cursor's built-in key bindings
  were read for every Ctrl+Shift+Alt combination (it has them only on arrows,
  Page Up/Down, C, I and Y, and on no F-key).
- Starting the tray app a second time shows the first one's panel; after
  Explorer restarts, the tray icon comes back by itself.

### The command line, for scripts and agents

```text
element-picker pick [--format md|json] [--timeout <s>]   one interactive pick, printed
element-picker at <x> <y> [--format md|json] [--panel]   the element at a screen point, no interaction
element-picker --version
```

Exit codes: 0 picked, 2 cancelled or timed out, 1 error, 64 bad arguments.
Coordinates are physical screen pixels (the process is per-monitor DPI
aware). An agent can ask its user to point at something:

```sh
element-picker pick --format json --timeout 20 > pick.json
```

The exe is a GUI-subsystem program so that the tray app opens no console.
Output to a pipe or a file always works; in an interactive PowerShell, pipe
it (`element-picker pick | Out-String`) so the shell waits for it.

### The browser extension

For Chrome and Edge, loaded unpacked for now: open `chrome://extensions` or
`edge://extensions`, turn on developer mode, choose **Load unpacked** and
pick the `extension` folder.

The toolbar button or **Alt+Shift+C** starts a pick in the active tab. After
the click, the Markdown (or the JSON: see the extension's options) is on the
clipboard, and a tag such as `<button>` sits by the element; hover it for
the card, with copy buttons. Esc or × closes it.

Permissions, and why:

| Permission | Why |
|---|---|
| `activeTab` | Reach the tab you clicked the button in, only then, and no other. No host permissions at all. |
| `scripting` | Inject `picker.js` (shipped in the extension, never fetched) into that tab. |
| `clipboardWrite` | Copy the pick when the page itself refuses the clipboard. |
| `storage` | Remember two settings, with `chrome.storage.local` (this computer only, never synced): copy as Markdown or JSON, and whether URLs keep their query values. |

The extension has no content scripts, no background network access and no
remote code. It cannot run on pages browsers protect (`chrome://`, `edge://`,
the web stores, the PDF viewer); the badge shows × there.

The picker, the capture, the rendering and the clipboard write run in the
extension's isolated world: the page's scripts cannot see the picker,
replace it, patch what it calls, or read its card (its shadow roots are
closed). Only real input picks or cancels; a page's synthetic clicks and
keys do nothing. The page's own world is used for one thing: reading the
component name and source file a development build keeps on the element
(the picked element carries a `data-element-picker-probe` attribute for that
moment). The answer is taken as untrusted: known frameworks only, types
checked, lengths limited.

### `picker.js` from a host

Evaluate the file in the page, then await a pick. Through the DevTools
protocol:

```js
const src = fs.readFileSync('js/picker.js', 'utf8');
await cdp.send('Runtime.evaluate', { expression: src });
const { result } = await cdp.send('Runtime.evaluate', {
  expression: 'ElementPicker.start({ timeout: 30 })',
  awaitPromise: true,
  returnByValue: true,
});
const pick = result.value ? JSON.parse(result.value) : null; // null: cancelled or timed out
```

With Playwright: `await page.addScriptTag({ content: src })`, then
`await page.evaluate(() => ElementPicker.start({ timeout: 30 }))`.

| Call | What it does |
|---|---|
| `ElementPicker.start({ timeout, format, copy, card, keepQuery })` | Starts picking. Resolves with the pick's JSON (`format: 'markdown'` for Markdown), or `null` on Esc, right click or timeout. `timeout` defaults to 30 s (at most 600). `copy: 'markdown' \| 'json'` copies on the click; `card: true` shows the card after; `keepQuery: true` keeps query values and the fragment in URLs. |
| `ElementPicker.pickAt(x, y, options)` | The record for the element at a viewport point, with no UI. |
| `ElementPicker.capture(element, hit, options)` | The record for an element you already have. |
| `ElementPicker.applyLimits(pick)` | Cuts a record to its limits (the same as the Rust crate's `apply_limits`). |
| `ElementPicker.toMarkdown(pick)`, `toJSON(pick)` | The two renderings (the same as the Rust crate's). |
| `ElementPicker.showCard(pick)`, `closeCard()` | The tag and card. |
| `ElementPicker.cancel()`, `isPicking()`, `state()`, `uiText()`, `cardState()` | Control and inspection. |

Only trusted input picks or cancels: the user's, or a DevTools-protocol
`Input` event (which is how Playwright and the tests drive it). If reading an
element fails partway (a page can make a lot of things throw), the pick still
ends, with the tag, the box and a note, and the page is never left covered.

### The bookmarklet

`node js/make-bookmarklet.mjs` writes `js/dist/bookmarklet.txt`, a
`javascript:` URL with all of `picker.js` in it. Save it as a bookmark's
address; clicking the bookmark picks on the current page, copies the
Markdown and shows the card. Pages whose Content Security Policy forbids
`javascript:` URLs refuse it: use the extension there.

### The Rust crates

```rust
let uia = element_picker_uia::Uia::new()?;          // Windows only
let pick = uia.pick_at(400, 300)?;                  // physical screen pixels
println!("{}", pick.to_markdown());

let pick = element_picker_core::Pick::from_json(&json_from_picker_js)?;
```

## `// the Pick format`

[`schema/pick.schema.json`](schema/pick.schema.json) is the full
description; the Rust type, `picker.js` and the schema are checked against
each other in the tests.

| Field | Web | Windows / Rune |
|---|---|---|
| `version` | `1` | `1` |
| `source` | `web` | `windows`, or `rune` for FrameworkId "Rune" |
| `element` | tag name, `button` | control type, `Button` |
| `name` | accessible name (approximated: ARIA, labels, alt, content, title) | UIA Name |
| `role`, `text` | ARIA role (explicit or implied); visible text | not set |
| `label` | `<button>` | `Button "Save"` |
| `path` | CSS selector steps, with `#shadow-root` and `#document` (frame) markers | `ControlType "Name" #AutomationId` from the top-level window down |
| `attributes` | the attributes, in document order (typed values hidden: see `// privacy`) | AutomationId, ClassName, FrameworkId, LocalizedControlType, HelpText, AccessKey, AcceleratorKey, IsEnabled, IsOffscreen, IsKeyboardFocusable, HasKeyboardFocus, Patterns; Rune adds `key` first |
| `styles` | 28 computed styles in a fixed order: color, backgroundColor, fontSize, fontFamily, fontWeight, lineHeight, letterSpacing, textAlign, display, position, zIndex, width, height, margin, padding, border, borderRadius, boxShadow, opacity, overflow, gap, flexDirection, justifyContent, alignItems, flex, gridTemplateColumns, gridTemplateRows, transform | empty |
| `rect` | `top`, `left`, `width`, `height` in CSS px of the top page's viewport (`space: viewport`) | physical screen px (`space: screen`) |
| `context` | `url`, `title`, `frame_url`, `viewport`, `device_pixel_ratio`, `framework` | `window_title`, `process` (file name only), `pid`, `framework` (FrameworkId) |
| `component` | `framework`, `name`, `file`, `line`, `column` from React 16–18 (`_debugSource`, component name), Vue 2/3 (`__file`, `__name`), Svelte (`__svelte_meta`) development builds | not set |
| `html` | the element's HTML as the picker writes it (like `outerHTML`, with typed values hidden), at most 1500 characters | not set |
| `notes` | what the picker could not see or left out: a cross-origin frame, a shadow root, hidden form values, a shortened URL, cut values | a Chromium tree, an off-screen element, a Rune element without a key, cut values |
| `picked_at` | RFC 3339, UTC | RFC 3339, UTC |

The Markdown has the sections ELEMENT, PATH, ATTRIBUTES, COMPUTED STYLES,
POSITION & SIZE, then COMPONENT, CONTEXT, HTML and NOTES when they have
something, always in this order. Values over 200 characters are cut and end
with …, HTML over 1500 characters likewise, and the block ends by saying so.
The Markdown cannot be broken out of: code spans and the HTML fence are
always longer than any backtick run inside them, and notes (which can hold
text from the page, such as a frame's address) are escaped so they cannot
start a heading, a list, a quote, a fence or a link. The golden files in
[`crates/element-picker-core/tests/golden`](crates/element-picker-core/tests/golden)
show complete examples for each source, a hostile one among them.

Every record is bounded, whatever the page or the app holds, and the same
limits are in the schema: names, text and titles 200 characters, at most 64
attributes (names 200, values 1000), style values 1000, at most 64 path steps
of 200, URLs 2000, HTML 1500, at most 16 notes of 400, component names 200
and files 500. When a limit was applied, a note at the end of NOTES names
it.

## `// limits`

- **A native pick has no CSS and no DOM path.** UI Automation reports a
  control's type, name, ids, state, patterns and box, nothing about how it is
  styled. The panel and the Markdown say so every time. For a web page, use
  the web picker.
- **Browsers and Electron apps through UI Automation**: Chromium exposes its
  accessibility tree (FrameworkId "Chrome"), with roles, names and boxes
  only. The pick notes it and points to the web picker.
- **Rune apps** report FrameworkId "Rune" and each element's key as its
  AutomationId, so `attributes.key` is exact. Hit-testing returns the
  element the app exposes at that point, which can be a layout container
  rather than the control you meant.
- **Apps running as administrator**: Windows does not show a non-elevated
  program their input or (mostly) their UI, so while one is in front the
  hotkey and the picking click may not register there, and picks of it are
  thin or fail. Run element-picker as administrator to pick in them. The
  panel says so too. (Not tested yet: no elevated app was started for it.)
- **Swapped mouse buttons**: picking uses the buttons as the hook reports
  them (left picks, right cancels); with buttons swapped in Windows settings
  this has not been tested.
- **Shadow DOM**: open shadow roots are entered. Closed ones cannot be, and
  the picker cannot tell one is there: the pick is the host, with no note.
- **Modal dialogs**: while a `<dialog>` opened with `showModal()` is open,
  the rest of the page is inert, so the picker puts its UI inside that dialog
  (tested); picks inside the dialog work.
- **Frames**: same-origin frames are entered (their box is given in the top
  page's viewport, ignoring CSS transforms and zoom on the frame). A
  cross-origin frame cannot be read from the page: the pick is the
  `<iframe>` itself, with a note. Open the frame's URL in its own tab to pick
  inside it.
- **Components**: tested with React 18 and Vue 3 development builds and
  Svelte's element metadata. React 19 removed `_debugSource`, so React 19
  picks can carry the component's name at most (not tested yet); production
  builds of any framework carry neither. The lookups are guarded; a
  component that cannot be read is left out.
- **Page listeners**: the picker catches pointer events on `window` in the
  capture phase, before any listener of the page's document or elements. A
  page that registered its own capture listener on `window` first still sees
  them (targeted at the picker's shield, not at its elements).
- **The accessible name** is an approximation of the ARIA algorithm, good for
  common controls.
- **In the page's own world** (a host's `Runtime.evaluate`, the bookmarklet)
  the picker reads the DOM through the methods it saved when it loaded, so
  named form controls and properties set on elements cannot fool it, but a
  page that replaced DOM methods before the picker loaded can. The extension
  avoids this by running in its isolated world.

## `// how it is built`

- **The Windows app is plain Win32 and GDI**, through Microsoft's `windows`
  crate, with no UI toolkit. The highlight is a colour-keyed layered window
  (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST`),
  sized to the element and its tag, so it never takes focus and the pointer
  goes through it. The panel is one double-buffered window drawn by the app
  (dark or light, its own scrollbar, tooltips). A toolkit would have added
  megabytes and start-up time for two windows. Measured on the development
  PC (release build, Windows 11):

  | | |
  |---|---|
  | exe size | 360 KiB (368,640 bytes) |
  | start and exit (`--version`) | 18–23 ms |
  | `at x y` (start, UI Automation, print) | 65–94 ms |
  | tray app, idle | 3.2 MB private, 18.4 MB working set (six runs) |

- **The pointer and keyboard hooks exist only while a pick is in
  progress.** They swallow the left press that picks, the right press and
  Esc that cancel, and the release of each (the hooks stay until it has
  come, at most 1.5 s); nothing else. The hooks carry their own deadline,
  two seconds after the app's, past which they swallow nothing even if the
  app stopped responding. The hook thread never sleeps: a busy clipboard is
  retried from a timer.
- **Nothing waits forever on another app.** A UI Automation call that does
  not come back is given up after 15 s in a pick (10 s for `at`), with an
  error; the tray app starts a fresh UI Automation thread for the next pick.
- **UI Automation runs on its own thread.** Its calls can reach back into the
  windows being read, the app's own panel included, so the UI thread never
  makes them or waits for them.
- **All `unsafe` code is in `element-picker-uia`**, in short calls each with
  a `SAFETY` note: the UI Automation reader and the small Win32 layer the app
  is built on (`desktop`). `element-picker-core` and the app are
  `#![forbid(unsafe_code)]`.
- **One renderer, written twice.** `picker.js` must run in any page with no
  dependencies, so it carries its own copy of the Markdown rules. The golden
  files make the Rust and JavaScript renderings identical byte for byte, and
  the JSON both write is the same text.

## `// privacy`

No part of element-picker opens a network connection: the app has no
network code, the extension has no host permissions and fetches nothing,
and `picker.js` only reads the page it runs in. A pick goes where you put
it: the clipboard, stdout, or the panel's history of ten, which lives in
memory and is gone when the app quits. Two things outside element-picker can
carry it further, and are worth knowing about:

- **The clipboard.** The Windows app marks every copy so that Windows does
  not upload it to the cloud clipboard (`CanUploadToCloudClipboard` = 0)
  and, unless `clipboard_history` is on, does not keep it in the clipboard
  history (`CanIncludeInClipboardHistory` = 0). Clipboard managers can still
  read it (it does not set `ExcludeClipboardContentFromMonitorProcessing`,
  since the point is to paste it somewhere). The extension and the
  bookmarklet copy through the browser, which cannot set these marks: with
  Windows' clipboard sync turned on, Windows may sync those copies.
- **The extension's settings** are kept with `chrome.storage.local`, on this
  computer only (they are not synced with your browser account).

What a pick holds, and what it leaves out by default:

- **Form values are never copied.** In a web pick, the `value` attribute of
  every input whose value is typed (all types but button, submit, reset,
  image, checkbox and radio, so password, hidden and text fields included)
  is replaced by `[hidden by element-picker]`, in the attributes and in the
  HTML excerpt (for the element and everything inside it, such as a form's
  hidden token), and a textarea's content likewise. A note says so. The live
  value of a field is never read. This matters for React: a controlled input
  copies what was typed into its `value` attribute, and the tests check that
  typed text stays out.
- **Contenteditable** elements are ordinary page content: their text is
  captured like any other text (it is on the screen).
- **URLs** lose their query values and fragment by default (the keys stay:
  `?token=&page=`), in the page's URL, a frame's URL and a cross-origin
  frame's address in the notes, with a note when anything was removed.
  `keepQuery: true` (the extension has a setting for it) keeps them.
  Attributes are copied as they are, so a link's `href` keeps its query.
- **Native picks** hold control names and the window title; the Windows app
  never reads a text field's value.

## `// development`

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # window tests are skipped
ELEMENT_PICKER_WINDOW_TESTS=1 cargo test -p element-picker-uia   # opens the fixture window for a few seconds
UPDATE_GOLDEN=1 cargo test -p element-picker-core               # rewrite the golden files

cd js
npm ci                    # React 18 and Vue 3, for the fixture pages only
node test/run.mjs         # golden files, then picker.js in headless Edge (EDGE_PATH=… for another browser)
node sync-extension.mjs   # copy picker.js into extension/ after changing it
```

`apps/uia-fixture` opens the fixture window by itself (`uia-fixture --at
200 200 --seconds 10`) and prints its controls' rectangles, for trying the
picker. Two switches help testing the app without real input:
`ELEMENT_PICKER_SELFTEST_PICK=x,y element-picker pick` picks that point by
itself after 0.8 s (the app posts itself the message a click would; nothing
is sent to the system), and `ELEMENT_PICKER_DEBUG=1` prints the highlight's
layout to stderr.

| Path | What |
|---|---|
| `crates/element-picker-core` | the Pick record, JSON and Markdown, golden files |
| `crates/element-picker-uia` | UI Automation, and the Win32 layer (`desktop`) |
| `apps/element-picker` | the tray app and the command line |
| `apps/uia-fixture` | the fixture window |
| `js/picker.js` | the web picker; `js/fixtures`, `js/test` its pages and tests |
| `extension` | the browser extension (its `picker.js` is a copy) |
| `schema/pick.schema.json` | the record's JSON Schema |

## `// licence`

MIT, see [LICENSE](LICENSE). The exe contains crates under their own
licences: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
