# Third-party notices

`element-picker.exe` contains code from the crates below. Where a crate is
offered under a choice of licences, element-picker uses it under the MIT
License. element-picker itself is MIT licensed (see `LICENSE`).

`js/picker.js` and the browser extension contain no third-party code.
React, React DOM and Vue are used only by the test fixture pages
(`js/fixtures/`), installed from npm by `npm ci`, and are not part of
anything shipped.

| Crate | Version | Used for | Licence |
|---|---|---|---|
| [windows](https://github.com/microsoft/windows-rs), windows-core, windows-result, windows-strings, windows-link, windows-collections, windows-future, windows-numerics, windows-threading | 0.62.2 and companions | Win32, COM and UI Automation bindings | MIT OR Apache-2.0 |
| [serde](https://github.com/serde-rs/serde), serde_core | 1.0.230 | the Pick record's serialisation | MIT OR Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | 1.0.157 | JSON | MIT OR Apache-2.0 |
| [itoa](https://github.com/dtolnay/itoa) | 1.0.19 | integer formatting inside serde_json | MIT OR Apache-2.0 |
| [zmij](https://github.com/dtolnay/zmij) | 1.0.23 | float formatting inside serde_json | MIT |
| [memchr](https://github.com/BurntSushi/memchr) | 2.8.4 | byte search inside serde_json | Unlicense OR MIT |

Used only while compiling (procedural macros, not in the exe): serde_derive,
windows-implement, windows-interface, proc-macro2, quote, syn and
unicode-ident (MIT OR Apache-2.0; unicode-ident also Unicode-3.0).

Used only by the tests (a dev-dependency, never in the exe): the
`jsonschema` crate and the crates it pulls in (see `Cargo.lock`), which check
the records against `schema/pick.schema.json`. CI also installs the Python
`jsonschema` package (pinned) for its command-line smoke test.

## MIT License

The crates above are licensed under the MIT License, with these copyright
notices:

- windows-rs crates: Copyright (c) Microsoft Corporation.
- serde, serde_core, serde_json, itoa, zmij: Copyright (c) David Tolnay and the serde contributors
- memchr: Copyright (c) 2015 Andrew Gallant

```
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
