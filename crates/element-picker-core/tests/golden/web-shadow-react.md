### Picked element: `<span>`

#### ELEMENT
- tag: `span`
- name: `` Ready `now` ``
- text: `` Ready `now` ``
- source: web page

#### PATH
`html > body > status-card#card > #shadow-root > div.wrap > span.badge:nth-of-type(2)`

#### ATTRIBUTES
- `class`: `badge`
- `title`: `x y`
- `data-long`: `` Ready `now` and a very long trailing sentence that keeps going past the two hundred character limit so that the renderer has to cut it, which is the whole point of this particular fixture, yes, still… ``

#### COMPUTED STYLES
- `color`: `rgb(0, 0, 0)`

#### POSITION & SIZE
- top: 10.25, left: 0, width: 50, height: 18.5 (CSS px, relative to the viewport)

#### COMPONENT
- framework: `react`
- name: `StatusBadge`
- file: `src/StatusBadge.jsx:12:5`

#### CONTEXT
- page title: `Shadow`
- url: `http://127.0.0.1:8000/shadow.html`
- framework: `react`
- picked at: `2026-12-20T09:31:00.000Z`

#### HTML
````html
<span class="badge">```Ready```</span>
````

#### NOTES
- The element is inside an open shadow root of \<status-card\>.

_Values over 200 characters are cut and end with …; HTML is cut at 1500 characters._
