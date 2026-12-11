// Adapter per Disney+.
(function () {
  'use strict';
  self.FilmPartyAdapters = self.FilmPartyAdapters || [];
  self.FilmPartyAdapters.push({
    name: 'disney',
    match: (host) => host === 'www.disneyplus.com' || host === 'disneyplus.com',
    findVideo: () => document.querySelector('video'),
    isReady: (video) => !!video && video.readyState >= 3,
  });
})();
