// Adapter per YouTube: usa il lettore HTML5 della pagina.
(function () {
  'use strict';
  self.FilmPartyAdapters = self.FilmPartyAdapters || [];
  self.FilmPartyAdapters.push({
    name: 'youtube',
    match: (host) => host === 'www.youtube.com' || host === 'youtube.com',
    findVideo: () =>
      document.querySelector('video.html5-main-video') || document.querySelector('video'),
    // Durante le pubblicità il video non va sincronizzato.
    isReady: (video) =>
      !!video && video.readyState >= 3 && !document.querySelector('.ad-showing'),
  });
})();
