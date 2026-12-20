// The extension's two settings, kept with chrome.storage.local (this
// machine only, never synced): which form a pick is copied in, and whether
// URLs keep their query values and fragment.
const radios = document.querySelectorAll('input[name="format"]');
const keep = document.getElementById('keepQuery');
const saved = document.getElementById('saved');
chrome.storage.local.get(['format', 'keepQuery']).then(({ format = 'markdown', keepQuery = false }) => {
  radios.forEach((r) => { r.checked = r.value === format; });
  keep.checked = keepQuery;
});
radios.forEach((r) => r.addEventListener('change', () => {
  chrome.storage.local.set({ format: r.value }).then(() => {
    saved.textContent = `Saved: picks are copied as ${r.value === 'json' ? 'JSON' : 'Markdown'}.`;
  });
}));
keep.addEventListener('change', () => {
  chrome.storage.local.set({ keepQuery: keep.checked }).then(() => {
    saved.textContent = keep.checked ? 'Saved: URLs keep their query values and fragment.' : 'Saved: query values and the fragment are removed from URLs.';
  });
});
