(function () {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const port = chrome.runtime.connect({ name: 'popup' });

  port.onMessage.addListener((msg) => {
    if (msg.type !== 'status') return;
    $('conn').textContent = msg.connected ? 'Connesso al server' : 'Non connesso';
    $('error').hidden = !msg.error;
    $('error').textContent = msg.error || '';
    const inRoom = !!msg.room;
    $('join-section').hidden = inRoom;
    $('room-section').hidden = !inRoom;
    if (inRoom) {
      $('room-code').textContent = msg.room.code || '…';
      $('room-count').textContent = msg.room.members.length;
      const list = $('members');
      list.textContent = '';
      for (const m of msg.room.members) {
        const li = document.createElement('li');
        li.textContent = m.name;
        list.appendChild(li);
      }
    }
  });

  function name() {
    return $('name').value.trim();
  }

  $('create').addEventListener('click', () => {
    if (!name()) return showLocalError('Inserisci un nome');
    port.postMessage({ type: 'create_room', name: name() });
  });
  $('join').addEventListener('click', () => {
    if (!name()) return showLocalError('Inserisci un nome');
    if (!$('code').value.trim()) return showLocalError('Inserisci il codice');
    port.postMessage({ type: 'join_room', code: $('code').value, name: name() });
  });
  $('leave').addEventListener('click', () => port.postMessage({ type: 'leave' }));

  function showLocalError(text) {
    $('error').hidden = false;
    $('error').textContent = text;
  }

  port.postMessage({ type: 'get_status' });
})();
