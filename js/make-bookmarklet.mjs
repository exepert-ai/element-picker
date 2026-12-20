// Writes js/dist/bookmarklet.txt: a javascript: URL holding all of
// picker.js. Saved as a bookmark, a click on it starts picking on the page;
// the pick's Markdown goes to the clipboard and the card shows it.
// Pages whose Content Security Policy blocks javascript: URLs refuse it;
// use the extension there.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const src = fs.readFileSync(path.join(here, 'picker.js'), 'utf8');

export function bookmarkletCode(pickerSource) {
  return `(function(){${pickerSource}\n;ElementPicker.start({timeout:60}).then(function(j){if(!j)return;var p=JSON.parse(j);` +
    `ElementPicker.copy(ElementPicker.toMarkdown(p)).then(function(ok){ElementPicker.showCard(p,{copied:ok?'markdown':null});});});})();`;
}

export function bookmarklet(pickerSource) {
  return 'javascript:' + encodeURIComponent(bookmarkletCode(pickerSource));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  fs.mkdirSync(path.join(here, 'dist'), { recursive: true });
  const url = bookmarklet(src);
  fs.writeFileSync(path.join(here, 'dist', 'bookmarklet.txt'), url + '\n');
  console.log(`js/dist/bookmarklet.txt written (${url.length} characters)`);
}
