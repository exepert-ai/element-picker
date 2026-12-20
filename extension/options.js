// Saves the one setting the extension has: which form a pick is copied in.
const radios = document.querySelectorAll('input[name="format"]');
chrome.storage.sync.get('format').then(({ format = 'markdown' }) => {
  radios.forEach((r) => { r.checked = r.value === format; });
});
radios.forEach((r) => r.addEventListener('change', () => {
  chrome.storage.sync.set({ format: r.value }).then(() => {
    document.getElementById('saved').textContent = `Saved: picks are copied as ${r.value === 'json' ? 'JSON' : 'Markdown'}.`;
  });
}));
