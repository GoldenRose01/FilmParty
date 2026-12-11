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
    $('create').hidden = !!room;
    $('join').hidden = !!room;
    $('code').hidden = !!room;
    $('name').hidden = !!room;
    $('status').classList.remove('error');
    $('status').textContent = status.error || (status.connected ? 'Connesso' : 'Server non connesso');
    if (status.error) $('status').classList.add('error');
  }

  listen('room-status', (event) => render(event.payload));

  $('address').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') run('navigate', { input: $('address').value });
  });
  $('back').addEventListener('click', () => run('content_back'));
  $('forward').addEventListener('click', () => run('content_forward'));
  $('reload').addEventListener('click', () => run('content_reload'));

  $('create').addEventListener('click', () => {
    const name = $('name').value.trim();
    if (!name) return showError('Inserisci un nome');
    run('room_create', { name });
  });
  $('join').addEventListener('click', () => {
    const name = $('name').value.trim();
    const code = $('code').value.trim();
    if (!name) return showError('Inserisci un nome');
    if (!code) return showError('Inserisci il codice');
    run('room_join', { code, name });
  });
  $('leave').addEventListener('click', () => run('room_leave'));

  invoke('room_status').then(render).catch(() => {});
})();
