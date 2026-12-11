// Adapter per Max (play.max.com).
(function () {
  'use strict';
  self.FilmPartyAdapters = self.FilmPartyAdapters || [];
  self.FilmPartyAdapters.push({
    name: 'max',
    match: (host) => host === 'play.max.com',
    findVideo: () => document.querySelector('video'),
    isReady: (video) => !!video && video.readyState >= 3,
  });
})();
