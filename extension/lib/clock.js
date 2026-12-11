// Stima dell'offset dell'orologio rispetto al server (porta di src/clock.rs).
// server_time = client_time + offset.
(function (root) {
  'use strict';

  /** Un campione: t0 invio (client), t1 e t2 ricezione/risposta (server), t3 ricezione (client). */
  function offsetAndDelay(s) {
    const offset = Math.round(((s.t1 - s.t0) + (s.t2 - s.t3)) / 2);
    const delay = (s.t3 - s.t0) - (s.t2 - s.t1);
    return { offset, delay };
  }

  class ClockSync {
    constructor(maxSamples = 8) {
      this.maxSamples = maxSamples;
      this.samples = [];
    }

    addSample(t0, t1, t2, t3) {
      this.samples.push({ t0, t1, t2, t3 });
      if (this.samples.length > this.maxSamples) this.samples.shift();
    }

    /** Offset del campione con il ritardo minore, oppure null se non ci sono campioni. */
    offset() {
      let best = null;
      for (const s of this.samples) {
        const r = offsetAndDelay(s);
        if (best === null || r.delay < best.delay) best = r;
      }
      return best ? best.offset : null;
    }
  }

  const api = { offsetAndDelay, ClockSync };
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api;
  } else {
    root.FilmPartyLib = Object.assign(root.FilmPartyLib || {}, api);
  }
})(typeof globalThis !== 'undefined' ? globalThis : this);
