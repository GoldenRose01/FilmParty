// Logica pura di sincronizzazione della riproduzione.
// Nessun accesso al DOM qui: il video viene passato come oggetto { currentTime, paused }.
(function (root) {
  'use strict';

  const DRIFT_THRESHOLD_SEC = 0.5;

  /** Posizione attesa in millisecondi, all'istante serverNowMs (orologio server stimato). */
  function expectedPositionMs(playback, serverNowMs) {
    if (!playback.playing) return playback.position_ms;
    return playback.position_ms + Math.max(0, serverNowMs - playback.updated_at_ms);
  }

  /**
   * Decide come portare il video allo stato remoto.
   * Restituisce { seekTo: secondi | null, play: boolean }.
   */
  function planRemoteApply(video, playback, serverNowMs, threshold = DRIFT_THRESHOLD_SEC) {
    const targetSec = expectedPositionMs(playback, serverNowMs) / 1000;
    const drift = Math.abs(video.currentTime - targetSec);
    return {
      seekTo: drift > threshold ? targetSec : null,
      play: playback.playing,
    };
  }

  /**
   * Evita l'eco: riconosce gli eventi del video che il client ha provocato
   * applicando uno stato remoto, confrontando il valore atteso con quello reale.
   * Un'azione dell'utente, anche subito dopo un comando remoto, non viene scartata.
   */
  class EchoFilter {
    constructor() {
      this.paused = null; // stato di pausa che abbiamo appena applicato
      this.seekSec = null; // posizione di seek che abbiamo appena applicato
    }

    /** Registra ciò che si sta per applicare. `plan` è il risultato di planRemoteApply. */
    expect(plan) {
      this.paused = !plan.play;
      this.seekSec = plan.seekTo;
    }

    /** Annulla le attese, per esempio se play() è stato rifiutato dal browser. */
    clear() {
      this.paused = null;
      this.seekSec = null;
    }

    /** True se l'evento `kind` ('play', 'pause' o 'seeked') è un eco da scartare. */
    isEcho(kind, video) {
      if (kind === 'seeked') {
        const echo =
          this.seekSec !== null && Math.abs(video.currentTime - this.seekSec) < 0.5;
        this.seekSec = null;
        return echo;
      }
      const echo = this.paused !== null && this.paused === video.paused;
      this.paused = null;
      return echo;
    }
  }

  /**
   * Converte un evento locale del video in un comando per il server,
   * oppure null se non va inviato. `kind` è 'play', 'pause' o 'seeked'.
   */
  function localCommand(kind, video, ready, echo) {
    if (!ready) return null;
    if (echo && echo.isEcho(kind, video)) return null;
    const positionMs = Math.round(video.currentTime * 1000);
    if (kind === 'play') return { action: 'play', position_ms: positionMs };
    if (kind === 'pause') return { action: 'pause', position_ms: positionMs };
    if (kind === 'seeked') return { action: 'seek', position_ms: positionMs };
    return null;
  }

  const api = {
    DRIFT_THRESHOLD_SEC,
    expectedPositionMs,
    planRemoteApply,
    EchoFilter,
    localCommand,
  };
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api;
  } else {
    root.FilmPartyLib = Object.assign(root.FilmPartyLib || {}, api);
  }
})(typeof globalThis !== 'undefined' ? globalThis : this);
