// element-picker extension: the toolbar button (or Alt+Shift+C) starts
// picking in the active tab. The pick's Markdown or JSON goes to the
// clipboard and a small card by the element shows its tag and sections.
//
// Everything runs from files in this folder: no remote code, no network.

const PICK_TIMEOUT_S = 60;

async function setBadge(tabId, text, title) {
  try {
    await chrome.action.setBadgeText({ tabId, text });
    await chrome.action.setTitle({ tabId, title });
    if (text) {
      setTimeout(() => {
        chrome.action.setBadgeText({ tabId, text: '' }).catch(() => {});
        chrome.action.setTitle({ tabId, title: 'Pick an element (Alt+Shift+C)' }).catch(() => {});
      }, 4000);
    }
  } catch {
    // The tab went away.
  }
}

async function pick(tab) {
  if (!tab || tab.id == null) return;
  const tabId = tab.id;
  const { format = 'markdown' } = await chrome.storage.sync.get('format');
  try {
    // picker.js runs in the page's own world, where development builds keep
    // their component data (React fibers, Vue instances, Svelte metadata).
    await chrome.scripting.executeScript({ target: { tabId }, files: ['picker.js'], world: 'MAIN' });
    await setBadge(tabId, '', 'Picking: click an element, Esc cancels');
    const [{ result }] = await chrome.scripting.executeScript({
      target: { tabId },
      world: 'MAIN',
      args: [format, PICK_TIMEOUT_S],
      func: async (fmt, timeout) => {
        const json = await globalThis.ElementPicker.start({ timeout });
        if (!json) return null;
        const p = JSON.parse(json);
        const text = fmt === 'json' ? globalThis.ElementPicker.toJSON(p) : globalThis.ElementPicker.toMarkdown(p);
        // Right after the click, while it still counts as a user gesture.
        const copied = await globalThis.ElementPicker.copy(text);
        return { json, text, copied };
      },
    });
    if (!result) {
      await setBadge(tabId, '', 'Pick an element (Alt+Shift+C)');
      return;
    }
    let copied = result.copied;
    if (!copied) {
      // The page refused the clipboard; the extension's own clipboardWrite
      // permission works from its isolated world.
      const [{ result: ok }] = await chrome.scripting.executeScript({
        target: { tabId },
        args: [result.text],
        func: (text) => {
          const ta = document.createElement('textarea');
          ta.value = text;
          ta.setAttribute('style', 'position: fixed; top: -1000px; opacity: 0;');
          document.documentElement.appendChild(ta);
          ta.select();
          const done = document.execCommand('copy');
          ta.remove();
          return done;
        },
      });
      copied = ok;
    }
    await chrome.scripting.executeScript({
      target: { tabId },
      world: 'MAIN',
      args: [result.json, copied ? format : null],
      func: (json, copiedAs) => globalThis.ElementPicker.showCard(JSON.parse(json), { copied: copiedAs }) && undefined,
    });
    await setBadge(tabId, copied ? '\u2713' : '!', copied ? `Copied as ${format === 'json' ? 'JSON' : 'Markdown'}` : 'Picked, but the clipboard was refused: use the card\'s copy buttons');
  } catch (e) {
    // chrome:// pages, the Web Store and other pages extensions may not script.
    await setBadge(tabId, '\u00d7', `element-picker cannot run on this page: ${e && e.message ? e.message : e}`);
  }
}

chrome.action.onClicked.addListener((tab) => {
  pick(tab);
});
