// Shim iniettato nelle pagine dei servizi di streaming dal browser FilmParty.
// Usa gli adapter condivisi con l'estensione per trovare il lettore e riporta
// gli eventi al processo Rust, che decide i comandi di sincronizzazione.
// Non legge né trasmette il flusso video: usa solo i controlli del lettore.
(function () {
  'use strict';
  if (window.__fp) return;
  const adapter = (self.FilmPartyAdapters || []).find((a) =>
    a.match(location.hostname, location.pathname)
  );
  if (!adapter) return;

  const invoke = (args) =>
    window.__TAURI_INTERNALS__.invoke('page_event', { event: args }).catch(() => {});

  let video = null;
  const hooked = new WeakSet();

  function report(kind) {
    if (!video) return;
    invoke({
      kind,
      t: video.currentTime,
      paused: video.paused,
      ready: adapter.isReady(video),
    });
  }

  function hookVideo(v) {
    if (!v || hooked.has(v)) return;
    hooked.add(v);
    video = v;
    v.addEventListener('play', () => report('play'));
    v.addEventListener('pause', () => report('pause'));
    v.addEventListener('seeked', () => report('seeked'));
    v.addEventListener('canplay', () => report('canplay'));
  }

  // Comandi dal processo Rust.
  window.__fp = {
    apply(cmd) {
      if (!video || !adapter.isReady(video)) return;
      if (cmd.seekTo !== null && cmd.seekTo !== undefined) {
        video.currentTime = cmd.seekTo;
      }
      if (cmd.play && video.paused) {
        video.play().catch(() => invoke({ kind: 'play_blocked', t: video.currentTime, paused: true, ready: true }));
      } else if (!cmd.play && !video.paused) {
        video.pause();
      }
    },
  };

  const scan = () => {
    const v = adapter.findVideo();
    if (v) hookVideo(v);
  };
  setInterval(() => {
    scan();
    report('heartbeat');
  }, 500);
  scan();
})();
