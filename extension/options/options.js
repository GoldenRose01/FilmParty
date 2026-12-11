(function () {
  'use strict';
  const DEFAULT = 'ws://localhost:8080/ws';
  chrome.storage.sync.get({ serverUrl: DEFAULT }).then(({ serverUrl }) => {
    document.getElementById('url').value = serverUrl;
  });
  document.getElementById('save').addEventListener('click', async () => {
    const value = document.getElementById('url').value.trim();
    if (!/^wss?:\/\//.test(value)) {
      document.getElementById('saved').textContent = 'URL non valido';
      return;
    }
    await chrome.storage.sync.set({ serverUrl: value });
    document.getElementById('saved').textContent = 'Salvato';
  });
})();
