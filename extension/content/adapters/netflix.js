// Adapter per Netflix: solo controlli del lettore già presenti nella pagina.
(function () {
  'use strict';
  self.FilmPartyAdapters = self.FilmPartyAdapters || [];
  self.FilmPartyAdapters.push({
    name: 'netflix',
    match: (host) => host === 'www.netflix.com' || host === 'netflix.com',
    findVideo: () => document.querySelector('.watch-video video') || document.querySelector('video'),
    isReady: (video) => !!video && video.readyState >= 3,
  });
})();
