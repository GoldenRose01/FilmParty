const test = require('node:test');
const assert = require('node:assert/strict');
const { expectedPositionMs, planRemoteApply, EchoFilter, localCommand } = require('../lib/sync.js');

test('expected position advances only while playing', () => {
  const paused = { playing: false, position_ms: 10000, updated_at_ms: 0 };
  assert.equal(expectedPositionMs(paused, 5000), 10000);
  const playing = { ...paused, playing: true };
  assert.equal(expectedPositionMs(playing, 5000), 15000);
});

test('small drift is not corrected, large drift is', () => {
  const playback = { playing: true, position_ms: 10000, updated_at_ms: 0 };
  const close = { currentTime: 15.3, paused: false };
  assert.deepEqual(planRemoteApply(close, playback, 5000), { seekTo: null, play: true });
  const far = { currentTime: 30, paused: false };
  assert.deepEqual(planRemoteApply(far, playback, 5000), { seekTo: 15, play: true });
});

test('paused remote state seeks to the stored position and pauses', () => {
  const playback = { playing: false, position_ms: 60000, updated_at_ms: 0 };
  const plan = planRemoteApply({ currentTime: 12, paused: false }, playback, 999999);
  assert.deepEqual(plan, { seekTo: 60, play: false });
});

test('echo filter drops the echo of a remote pause but not a user action', () => {
  const echo = new EchoFilter();
  const video = { currentTime: 42, paused: true };
  echo.expect({ play: false, seekTo: null });
  // Evento causato dal nostro video.pause(): ignorato.
  assert.equal(localCommand('pause', video, true, echo), null);
  // Poi l'utente riprende e mette in pausa: questi eventi vanno inviati.
  video.paused = false;
  assert.deepEqual(localCommand('play', video, true, echo), { action: 'play', position_ms: 42000 });
  video.paused = true;
  assert.deepEqual(localCommand('pause', video, true, echo), { action: 'pause', position_ms: 42000 });
});

test('echo filter drops only the seek that was applied, not an immediate user seek', () => {
  const echo = new EchoFilter();
  const video = { currentTime: 15, paused: false };
  echo.expect({ play: true, seekTo: 15 });
  assert.equal(localCommand('seeked', video, true, echo), null);
  // Un seek dell'utente subito dopo non è un eco e va inviato.
  video.currentTime = 20;
  assert.deepEqual(localCommand('seeked', video, true, echo), { action: 'seek', position_ms: 20000 });
});

test('local events are mapped to commands and skipped while not ready', () => {
  const video = { currentTime: 3.25 };
  assert.deepEqual(localCommand('play', video, true, null), { action: 'play', position_ms: 3250 });
  assert.deepEqual(localCommand('seeked', video, true, null), { action: 'seek', position_ms: 3250 });
  assert.equal(localCommand('play', video, false, null), null);
});
