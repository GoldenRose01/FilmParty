// Test end-to-end: due profili Chromium con l'estensione caricata, un server
// FilmParty locale e una pagina YouTube simulata che serve un video di prova.
//
// Uso (dalla radice del repo, con il server già avviato su ws://localhost:8080/ws):
//   FIXTURE=/percorso/fixture.webm NODE_PATH=$(npm root -g) node extension/test/e2e/run.js
//
// Il video di prova si genera con ffmpeg, ad esempio:
//   ffmpeg -f lavfi -i testsrc=duration=60:size=640x360:rate=25 -c:v libvpx -b:v 300k -g 25 fixture.webm
const path = require('path');
const fs = require('fs');
const os = require('os');
const { chromium } = require('playwright');

const EXTENSION = path.resolve(__dirname, '../..');
const FIXTURE = process.env.FIXTURE;
const CHROME = '/opt/pw-browsers/chromium';

if (!FIXTURE || !fs.existsSync(FIXTURE)) {
  console.error('Imposta FIXTURE=/percorso/video.webm');
  process.exit(2);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const VIDEO_PATH = 'https://www.youtube.com/fixture.webm';

// Risponde alla richiesta del video con supporto Range, necessario per il seek.
function serveVideo(route) {
  const data = fs.readFileSync(FIXTURE);
  const size = data.length;
  const range = route.request().headers().range;
  if (!range) {
    return route.fulfill({
      status: 200,
      contentType: 'video/webm',
      headers: { 'Accept-Ranges': 'bytes', 'Content-Length': String(size) },
      body: data,
    });
  }
  const m = /bytes=(\d*)-(\d*)/.exec(range);
  const start = m[1] ? parseInt(m[1], 10) : 0;
  const end = m[2] ? Math.min(parseInt(m[2], 10), size - 1) : size - 1;
  return route.fulfill({
    status: 206,
    contentType: 'video/webm',
    headers: {
      'Accept-Ranges': 'bytes',
      'Content-Range': `bytes ${start}-${end}/${size}`,
      'Content-Length': String(end - start + 1),
    },
    body: data.subarray(start, end + 1),
  });
}

async function launchProfile(name) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), `fp-${name}-`));
  const context = await chromium.launchPersistentContext(userDataDir, {
    executablePath: CHROME,
    headless: true,
    args: [
      '--no-sandbox',
      `--disable-extensions-except=${EXTENSION}`,
      `--load-extension=${EXTENSION}`,
      '--autoplay-policy=no-user-gesture-required',
    ],
  });
  // Pagina YouTube simulata: il content script gira sul dominio reale.
  await context.route(VIDEO_PATH, serveVideo);
  await context.route('https://www.youtube.com/watch*', (route) =>
    route.fulfill({
      contentType: 'text/html',
      body: `<!doctype html><title>fixture</title><video class="html5-main-video" src="${VIDEO_PATH}" preload="auto" style="width:640px"></video>`,
    })
  );
  let [worker] = context.serviceWorkers();
  if (!worker) worker = await context.waitForEvent('serviceworker');
  const extId = new URL(worker.url()).host;
  return { context, extId };
}

async function popupAction(ctx, fn) {
  const page = await ctx.context.newPage();
  await page.goto(`chrome-extension://${ctx.extId}/popup/popup.html`);
  await fn(page);
  return page;
}

async function main() {
  const failures = [];
  const check = (cond, msg) => {
    console.log(`${cond ? 'OK  ' : 'FAIL'} ${msg}`);
    if (!cond) failures.push(msg);
  };

  const host = await launchProfile('host');
  const guest = await launchProfile('guest');

  try {
    // Ana crea la stanza, Bruno entra con il codice.
    const hp = await popupAction(host, async (p) => {
      await p.fill('#name', 'Ana');
      await p.click('#create');
      await p.waitForSelector('#room-section:not([hidden])', { timeout: 8000 });
    });
    await hp.waitForFunction(() => document.getElementById('room-code').textContent.length === 6, null, { timeout: 8000 });
    const code = await hp.textContent('#room-code');
    check(code.length === 6, `stanza creata con codice ${code}`);

    const gp = await popupAction(guest, async (p) => {
      await p.fill('#name', 'Bruno');
      await p.fill('#code', code);
      await p.click('#join');
      await p.waitForSelector('#room-section:not([hidden])', { timeout: 8000 });
    });
    await gp.waitForFunction(() => document.getElementById('room-count').textContent === '2', null, { timeout: 8000 });
    check(true, 'Bruno è entrato nella stanza');

    // Entrambi aprono la pagina del "sito".
    const hv = await host.context.newPage();
    await hv.goto('https://www.youtube.com/watch?v=test');
    const gv = await guest.context.newPage();
    await gv.goto('https://www.youtube.com/watch?v=test');
    for (const page of [hv, gv]) {
      await page.waitForFunction(() => {
        const v = document.querySelector('video');
        return v && v.readyState >= 3;
      }, null, { timeout: 15000 });
    }

    // Attesa per la stima dell'orologio (ping iniziali) prima di comandare.
    await sleep(2500);

    // Play da Ana: Bruno deve partire entro un secondo circa.
    const t0 = Date.now();
    await hv.evaluate(() => document.querySelector('video').play());
    await gv.waitForFunction(() => !document.querySelector('video').paused, null, { timeout: 5000 });
    const latency = Date.now() - t0;
    check(latency < 1500, `play propagato a Bruno in ${latency} ms`);

    // Seek da Bruno a 20 s: Ana deve trovarsi vicina a 20 s.
    await gv.evaluate(() => {
      const v = document.querySelector('video');
      v.currentTime = 20;
    });
    await hv.waitForFunction(() => Math.abs(document.querySelector('video').currentTime - 20) < 1.5, null, { timeout: 5000 });
    const hostTime = await hv.evaluate(() => document.querySelector('video').currentTime);
    check(Math.abs(hostTime - 20) < 1.5, `seek propagato, Ana a ${hostTime.toFixed(2)} s`);

    // Pausa da Ana: Bruno deve fermarsi.
    await hv.evaluate(() => document.querySelector('video').pause());
    await gv.waitForFunction(() => document.querySelector('video').paused, null, { timeout: 5000 });
    check(true, 'pausa propagata a Bruno');
  } catch (err) {
    failures.push(String(err && err.message ? err.message : err));
    console.log('FAIL', err && err.message ? err.message : err);
  } finally {
    await host.context.close();
    await guest.context.close();
  }

  console.log(failures.length === 0 ? '\nE2E OK' : `\nE2E FALLITO: ${failures.length} problemi`);
  process.exit(failures.length === 0 ? 0 : 1);
}

main();
