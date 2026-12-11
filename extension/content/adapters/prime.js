// Adapter per Prime Video (primevideo.com e amazon.* /gp/video).
(function () {
  'use strict';
  self.FilmPartyAdapters = self.FilmPartyAdapters || [];
  self.FilmPartyAdapters.push({
    name: 'prime',
    match: (host, path) =>
      host.endsWith('primevideo.com') || (/^www\.amazon\./.test(host) && path.startsWith('/gp/video')),
    findVideo: () =>
      document.querySelector('.webPlayerSDKContainer video') || document.querySelector('video'),
    isReady: (video) => !!video && video.readyState >= 3,
  });
})();
