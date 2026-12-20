// Copies picker.js into extension/ (an unpacked extension can only load its
// own files). The tests fail when the two copies differ.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
fs.copyFileSync(path.join(here, 'picker.js'), path.join(here, '..', 'extension', 'picker.js'));
console.log('extension/picker.js updated');
