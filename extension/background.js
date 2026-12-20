// element-picker extension: the toolbar button (or Alt+Shift+C) starts
// picking in the active tab. The pick's Markdown or JSON goes to the
// clipboard and a small card by the element shows its tag and sections.
//
// The picker, the capture, the rendering and the clipboard write all run in
// the extension's isolated world, which the page's scripts cannot see or
// change, and only trusted (real) input picks. The page's own world is used
// for one thing: reading the component name and source file that React, Vue
// and Svelte development builds keep on elements. That answer is taken as
// untrusted (known frameworks only, types checked, lengths limited).
//
// Everything runs from files in this folder: no remote code, no network.
// The two settings are kept with chrome.storage.local, on this machine only.

const PICK_TIMEOUT_S = 60;
const TITLE = 'Pick an element (Alt+Shift+C)';

async function setBadge(tabId, text, title) {
  try {
    await chrome.action.setBadgeText({ tabId, text });
    await chrome.action.setTitle({ tabId, title });
    if (text) {
      setTimeout(() => {
        chrome.action.setBadgeText({ tabId, text: '' }).catch(() => {});
        chrome.action.setTitle({ tabId, title: TITLE }).catch(() => {});
      }, 4000);
    }
  } catch {
    // The tab went away.
  }
}

async function run(tabId, world, func, args = []) {
  const [{ result }] = await chrome.scripting.executeScript({ target: { tabId }, world, func, args });
  return result;
}

async function pick(tab) {
  if (!tab || tab.id == null) return;
  const tabId = tab.id;
  const { format = 'markdown', keepQuery = false } = await chrome.storage.local.get(['format', 'keepQuery']);
  try {
    await chrome.scripting.executeScript({ target: { tabId }, files: ['picker.js'], world: 'ISOLATED' });
    await setBadge(tabId, '', 'Picking: click an element, Esc cancels');
    const token = crypto.randomUUID();
    const json = await run(tabId, 'ISOLATED', async (timeout, keep, mark) => {
      const j = await globalThis.ElementPicker.start({ timeout, keepQuery: keep });
      if (j) globalThis.ElementPicker.markLast(mark);
      return j;
    }, [PICK_TIMEOUT_S, keepQuery, token]);
    if (!json) {
      await setBadge(tabId, '', TITLE);
      return;
    }

    // The component, from the page's world. Whatever comes back is checked
    // in the isolated world by acceptComponent.
    let raw = null;
    try {
      await chrome.scripting.executeScript({ target: { tabId }, files: ['picker.js'], world: 'MAIN' });
      raw = await run(tabId, 'MAIN', (mark) => {
        try {
          const found = globalThis.ElementPicker && globalThis.ElementPicker.componentOfMarked(mark);
          return found ? JSON.parse(JSON.stringify(found)) : null;
        } catch {
          return null;
        }
      }, [token]);
    } catch {
      raw = null;
    }

    const outcome = await run(tabId, 'ISOLATED', async (pickJson, untrusted, fmt) => {
      const EP = globalThis.ElementPicker;
      EP.unmarkLast();
      const p = EP.acceptComponent(JSON.parse(pickJson), untrusted);
      const text = fmt === 'json' ? EP.toJSON(p) : EP.toMarkdown(p);
      // writeText needs the click's user activation; when that is gone, the
      // copy falls back to execCommand, which clipboardWrite allows here.
      const copied = await EP.copy(text);
      EP.showCard(p, { copied: copied ? fmt : null });
      return copied;
    }, [json, raw, format]);
    await setBadge(tabId, outcome ? '\u2713' : '!', outcome ? `Copied as ${format === 'json' ? 'JSON' : 'Markdown'}` : 'Picked, but the clipboard was refused: use the card\'s copy buttons');
  } catch (e) {
    // chrome:// pages, the Web Store and other pages extensions may not script.
    await setBadge(tabId, '\u00d7', `element-picker cannot run on this page: ${e && e.message ? e.message : e}`);
  }
}

chrome.action.onClicked.addListener((tab) => {
  pick(tab);
});
