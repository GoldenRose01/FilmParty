# FilmParty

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

## Test

```bash
cargo test
cargo clippy --all-targets
```
