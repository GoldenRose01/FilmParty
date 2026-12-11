# FilmParty

Licenza: GPL-3.0 (vedi `LICENSE`).

## Installazione (Windows)

1. Scarica `FilmParty_<versione>_x64-setup.exe` dall'ultima release.
2. Verifica il file (opzionale ma consigliato, vedi sotto).
3. Esegui l'installer. Su SmartScreen scegli "Ulteriori informazioni" → "Esegui comunque": l'installer non è firmato con un certificato.

Per entrare in una stanza basta il link di invito: si apre direttamente in FilmParty. Se l'app manca, la pagina del link spiega come scaricarla.

### Verifica dell'integrità

```bash
sha256sum -c SHA256SUMS
ssh-keygen -Y verify -f allowed_signers -I release -n filmparty-release -s SHA256SUMS.sig < SHA256SUMS
```

`allowed_signers` e `SHA256SUMS.sig` sono negli asset della release. La chiave pubblica è in `release/filmparty-release.pub`.

Stanze di visione sincronizzata, in stile Teleparty, per un massimo di **4 partecipanti** per stanza.

Il server sincronizza i comandi di riproduzione (play, pausa, posizione) tra chi è nella stanza.
Ogni partecipante guarda il contenuto con il **proprio** account e il proprio abbonamento.
Il software non trasmette, non ritrasmette e non registra video.

## Avvio

```bash
cargo run --release
# FILMPARTY_ADDR=0.0.0.0:8080 cargo run --release   per cambiare indirizzo
```

Endpoint WebSocket: `ws://<host>:8080/ws`

## Protocollo (JSON)

Client → server:

```json
{"type": "create_room", "name": "Ana"}
{"type": "join_room", "code": "ABC234", "name": "Bruno"}
{"type": "control", "action": "play" | "pause" | "seek", "position_ms": 42000}
{"type": "ping", "client_time_ms": 1700000000000}
{"type": "leave"}
```

Server → client: `room_created`, `joined`, `member_joined`, `member_left`, `state`, `pong`, `error`.

### Sincronizzazione dell'orologio

Il client invia `ping` e registra `t0` (invio) e `t3` (ricezione di `pong`). Il server
risponde con `server_time_ms`, che è `t1 = t2`. Con `clock::ClockSample` e
`clock::best_offset` si ottiene l'offset da usare per calcolare la posizione attuale:

```
posizione_attuale = position_ms + (ora_server_stimata - updated_at_ms)   se playing
```

## Estensione Chrome

Cartella `extension/` (Manifest V3, Chrome e Chromium).

1. Avvia il server (`cargo run --release`).
2. Apri `chrome://extensions`, attiva la modalità sviluppatore e scegli «Carica estensione non pacchettizzata», poi seleziona la cartella `extension/`.
3. Se il server non è su `ws://localhost:8080/ws`, imposta l'URL nelle opzioni dell'estensione.
4. Dal popup crea una stanza (o entra con il codice). Poi apri il sito con il **tuo** account.

Siti supportati: YouTube, Netflix, Prime Video, Disney+, Max, Crunchyroll.

Il client comanda solo il lettore ufficiale della pagina (`play`, `pause`, posizione). Non cattura schermo o audio, non legge né ritrasmette il flusso video e non aggira DRM.

### Limiti noti

- Pubblicità, caricamento e buffering non vengono sincronizzati: il client attende che il lettore sia pronto.
- Un sito che cambia il proprio lettore può rompere il relativo adapter in `extension/content/adapters/`.
- Il server deve essere raggiungibile con `wss://` se non è in locale.
- Ogni partecipante deve avere un abbonamento valido al servizio. I termini d'uso dei servizi restano a carico dell'utente.

### Browser desktop (Tauri)

Cartella `browser/`: finestra con barra degli strumenti e pagina dei servizi, con la stessa sincronizzazione dell'estensione. Richiede WebKitGTK su Linux (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`) o WebView2 su Windows.

```bash
cargo run -p filmparty-browser          # serve il server avviato su ws://localhost:8080/ws
FILMPARTY_SERVER=wss://tuo-server/ws cargo run -p filmparty-browser
```

Il browser comanda solo il lettore ufficiale della pagina. Naviga solo sui servizi di streaming e sui domini di accesso (vedi `browser/src-tauri/src/nav.rs`); il resto viene bloccato.

### Memoria misurata (un video su YouTube, somma di tutti i processi)

| Applicazione | RAM |
|---|---|
| Chromium headless, una scheda | ~1311 MB |
| FilmParty Browser (WebKitGTK), una scheda | ~1309 MB |

Misura singola, su Linux, nelle stesse condizioni. Con YouTube il costo è dominato dalla pagina (JavaScript e iframe), non dal motore: il browser non è sensibilmente più leggero per questo sito.

## Test

```bash
node --test extension/test/clock.test.js extension/test/sync.test.js
cargo test --workspace
```

Test end-to-end con due profili Chromium e una pagina YouTube simulata (il server deve essere in ascolto su `localhost:8080`):

```bash
ffmpeg -f lavfi -i testsrc=duration=60:size=640x360:rate=25 -c:v libvpx -b:v 300k -g 25 fixture.webm
FIXTURE=$PWD/fixture.webm NODE_PATH=$(npm root -g) node extension/test/e2e/run.js
```

Verificato automaticamente: creazione e ingresso in stanza, propagazione di play, seek e pausa. **Non verificato in automatico**: Netflix, Prime Video, Disney+, Max e Crunchyroll richiedono un account reale. Checklist manuale, da fare con due account diversi su browser separati:

- [ ] Stanza creata e membri visibili nell'overlay
- [ ] Play e pausa propagati entro ~1 s
- [ ] Seek propagato (scarto massimo ~0.5 s)
- [ ] Pubblicità non inviano comandi agli altri
- [ ] Quinto partecipante rifiutato

## Test

```bash
cargo test
cargo clippy --all-targets
```
