const test = require('node:test');
const assert = require('node:assert/strict');
const { offsetAndDelay, ClockSync } = require('../lib/clock.js');

test('symmetric network gives exact offset', () => {
  // Server avanti di 1000 ms, andata e ritorno di 20 ms.
  const r = offsetAndDelay({ t0: 5000, t1: 6020, t2: 6022, t3: 5042 });
  assert.equal(r.offset, 1000);
  assert.equal(r.delay, 40);
});

test('ClockSync picks the sample with the lowest delay', () => {
  const c = new ClockSync();
  c.addSample(0, 500, 500, 300); // offset 350, delay 300
  c.addSample(0, 110, 111, 21); // offset 100, delay 20
  assert.equal(c.offset(), 100);
});

test('ClockSync is null without samples and keeps only the last N', () => {
  const c = new ClockSync(2);
  assert.equal(c.offset(), null);
  c.addSample(0, 1000, 1000, 10);
  c.addSample(0, 1000, 1000, 10);
  c.addSample(0, 1000, 1000, 10);
  assert.equal(c.samples.length, 2);
});
