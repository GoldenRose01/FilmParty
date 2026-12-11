// Script comune delle pagine dei siti. Collega il lettore video della pagina
// al background: invia i comandi locali e applica quelli remoti.
// Non legge né trasmette il flusso video: usa solo i controlli del lettore.
(function () {
  'use strict';
  const { planRemoteApply, EchoFilter, localCommand } = self.FilmPartyLib;

  const adapter = (self.FilmPartyAdapters || []).find((a) =>
    a.match(location.hostname, location.pathname)
  );
  if (!adapter) return;

  const echo = new EchoFilter();
  const hooked = new WeakSet();
  let video = null;
  let lastPlayback = null;
  let lastOffset = null;
  let overlay = null;
  let roomInfo = null;
  // Vero se uno stato remoto non è stato applicato perché il player non era pronto.
  let pendingApply = false;

  const port = chrome.runtime.connect({ name: 'content' });

  function applyRemote() {
    if (!lastPlayback || lastOffset === null) return;
    video = adapter.findVideo();
    if (!adapter.isReady(video)) {
      pendingApply = true; // riprovato a 'canplay'
      return;
    }
    pendingApply = false;
    const serverNow = Date.now() + lastOffset;
    const plan = planRemoteApply(video, lastPlayback, serverNow);
    echo.expect(plan);
    if (plan.seekTo !== null) video.currentTime = plan.seekTo;
    if (plan.play && video.paused) {
      video.play().catch(() => {
        // Il browser ha bloccato l'avvio automatico: nessun evento di eco arriverà.
        echo.clear();
        showNote('Premi play per sincronizzarti');
      });
    } else if (!plan.play && !video.paused) {
      video.pause();
    }
  }

  function hookVideo(v) {
    if (!v || hooked.has(v)) return;
    hooked.add(v);
    video = v;
    const send = (kind) => {
      const cmd = localCommand(kind, v, adapter.isReady(v), echo);
      if (cmd) port.postMessage({ type: 'local_control', action: cmd.action, position_ms: cmd.position_ms });
    };
    v.addEventListener('play', () => send('play'));
    v.addEventListener('pause', () => send('pause'));
    v.addEventListener('seeked', () => send('seeked'));
    // Riapplica solo uno stato rimasto in sospeso: uno stato già applicato
    // potrebbe essere vecchio e annullerebbe un seek locale appena fatto.
    v.addEventListener('canplay', () => {
      if (pendingApply) applyRemote();
    });
    applyRemote();
  }

  function scanForVideo() {
    const v = adapter.findVideo();
    if (v) hookVideo(v);
  }

  // ---- overlay minimo, costruito solo con textContent ----
  function ensureOverlay() {
    if (overlay) return overlay;
    overlay = document.createElement('div');
    overlay.setAttribute('data-filmparty', 'overlay');
    Object.assign(overlay.style, {
      position: 'fixed',
      right: '12px',
      bottom: '12px',
      zIndex: '2147483647',
      background: 'rgba(20,20,20,0.85)',
      color: '#fff',
      font: '13px system-ui, sans-serif',
      padding: '8px 10px',
      borderRadius: '8px',
      display: 'none',
    });
    document.documentElement.appendChild(overlay);
    return overlay;
  }

  function renderOverlay() {
    const el = ensureOverlay();
    el.textContent = '';
    if (!roomInfo) {
      el.style.display = 'none';
      return;
    }
    el.style.display = 'block';
    const title = document.createElement('div');
    title.textContent = `FilmParty · stanza ${roomInfo.code} · ${roomInfo.members.length}/4`;
    el.appendChild(title);
    const names = document.createElement('div');
    names.style.opacity = '0.8';
    names.textContent = roomInfo.members.map((m) => m.name).join(', ');
    el.appendChild(names);
  }

  let noteTimer = null;
  function showNote(text) {
    const el = ensureOverlay();
    el.textContent = text;
    el.style.display = 'block';
    clearTimeout(noteTimer);
    noteTimer = setTimeout(renderOverlay, 4000);
  }

  port.onMessage.addListener((msg) => {
    if (msg.type === 'status') {
      roomInfo = msg.room;
      renderOverlay();
    } else if (msg.type === 'playback') {
      lastPlayback = msg.playback;
      lastOffset = msg.offset;
      if (lastPlayback && msg.offset !== null) applyRemote();
    }
  });

  port.postMessage({ type: 'get_status' });
  port.postMessage({ type: 'get_playback' });

  // I lettori cambiano spesso il video nel DOM: controlla periodicamente.
  setInterval(scanForVideo, 1000);
  scanForVideo();
})();
