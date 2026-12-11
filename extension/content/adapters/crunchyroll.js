// Adapter per Crunchyroll.
(function () {
  'use strict';
  self.FilmPartyAdapters = self.FilmPartyAdapters || [];
  self.FilmPartyAdapters.push({
    name: 'crunchyroll',
    match: (host) => host === 'www.crunchyroll.com' || host === 'crunchyroll.com',
    findVideo: () => document.querySelector('video'),
    isReady: (video) => !!video && video.readyState >= 3,
  });
})();
