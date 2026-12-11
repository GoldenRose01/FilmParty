// Barra degli strumenti: stato della stanza e navigazione. Non tocca i siti.
(function () {
  'use strict';
  const { invoke } = window.__TAURI_INTERNALS__;
  const { listen } = window.__TAURI__.event;
  const $ = (id) => document.getElementById(id);

  const run = (cmd, args) => invoke(cmd, args).catch((e) => showError(String(e)));

  function showError(text) {
    $('status').textContent = text;
    $('status').classList.add('error');
  }

  function render(status) {
    const room = status.room;
    $('room').textContent = room
      ? `Stanza ${room.code || '…'} · ${room.members.length}/4`
      : 'Nessuna stanza';
    $('leave').hidden = !room;
    $('copy').hidden = !(room && room.code);
    $('create').hidden = !!room;
    $('join').hidden = !!room;
    $('code').hidden = !!room;
    $('name').hidden = !!room;
    $('status').classList.remove('error');
    $('status').textContent = status.error || (status.connected ? 'Connesso' : 'Server non connesso');
    if (status.error) $('status').classList.add('error');
  }

  listen('room-status', (event) => render(event.payload));

  // Codice ricevuto da un link filmparty://join/CODICE (anche da un secondo avvio).
  listen('deep-link-join', (event) => {
    $('code').value = String(event.payload || '');
    if ($('name').value.trim()) {
      run('room_join', { code: $('code').value, name: $('name').value.trim() });
    } else {
      showError('Inserisci il tuo nome per entrare nella stanza');
      $('name').focus();
    }
  });

  // Il nome resta tra un avvio e l'altro: si digita una volta sola.
  const savedName = localStorage.getItem('fp-name');
  if (savedName) $('name').value = savedName;
  $('name').addEventListener('change', () => localStorage.setItem('fp-name', $('name').value.trim()));

  $('copy').addEventListener('click', async () => {
    const link = await invoke('invite_link').catch(() => null);
    if (!link) return showError('Nessun link: entra prima in una stanza');
    try {
      await navigator.clipboard.writeText(link);
      $('status').classList.remove('error');
      $('status').textContent = 'Link copiato';
    } catch (_) {
      $('address').value = link;
      showError('Copia il link dalla barra degli indirizzi');
    }
  });

  $('address').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') run('navigate', { input: $('address').value });
  });
  $('back').addEventListener('click', () => run('content_back'));
  $('forward').addEventListener('click', () => run('content_forward'));
  $('reload').addEventListener('click', () => run('content_reload'));

  $('create').addEventListener('click', () => {
    const name = $('name').value.trim();
    if (!name) return showError('Inserisci un nome');
    localStorage.setItem('fp-name', name);
    run('room_create', { name });
  });
  $('join').addEventListener('click', () => {
    const name = $('name').value.trim();
    const code = $('code').value.trim();
    if (!name) return showError('Inserisci un nome');
    if (!code) return showError('Inserisci il codice');
    localStorage.setItem('fp-name', name);
    run('room_join', { code, name });
  });
  $('leave').addEventListener('click', () => run('room_leave'));

  invoke('room_status').then(render).catch(() => {});
})();
