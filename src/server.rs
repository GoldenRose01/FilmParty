//! Server WebSocket: un endpoint `/ws` che gestisce le stanze.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;

use crate::room::{MemberId, Registry, RoomError};
use filmparty_core::protocol::{ClientMsg, ServerMsg};

/// Parametri operativi del server. I default sono quelli di produzione.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Dimensione massima di un messaggio WebSocket in byte.
    pub max_message_bytes: usize,
    /// Chiude la connessione se non arriva nulla per questo intervallo.
    /// Il client deve inviare `ping` più spesso (consigliato ogni 20 s).
    pub idle_timeout: Duration,
    /// Numero massimo di comandi `control` al secondo per connessione.
    pub control_per_sec: u32,
    /// Una stanza senza attività per questo tempo viene chiusa.
    pub room_idle_ttl_ms: u64,
    /// Ogni quanto controllare le stanze inattive.
    pub sweep_every: Duration,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            max_message_bytes: 16 * 1024,
            idle_timeout: Duration::from_secs(60),
            control_per_sec: 10,
            room_idle_ttl_ms: 6 * 60 * 60 * 1000,
            sweep_every: Duration::from_secs(60),
        }
    }
}

/// Limite a finestra fissa di un secondo, per una singola connessione.
#[derive(Debug)]
pub struct RateLimiter {
    max_per_sec: u32,
    window_start_ms: u64,
    count: u32,
}

impl RateLimiter {
    pub fn new(max_per_sec: u32) -> Self {
        Self {
            max_per_sec,
            window_start_ms: 0,
            count: 0,
        }
    }

    /// Registra un evento all'istante `now_ms` e dice se è ammesso.
    pub fn allow(&mut self, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.window_start_ms) >= 1_000 {
            self.window_start_ms = now_ms;
            self.count = 0;
        }
        if self.count < self.max_per_sec {
            self.count += 1;
            true
        } else {
            false
        }
    }
}

/// Stato condiviso: il registro delle stanze e il canale di ogni connessione.
#[derive(Default)]
struct Hub {
    inner: Mutex<HubInner>,
}

#[derive(Default)]
struct HubInner {
    registry: Registry,
    senders: HashMap<MemberId, mpsc::UnboundedSender<ServerMsg>>,
}

#[derive(Clone)]
struct AppState {
    hub: Arc<Hub>,
    config: Arc<ServerConfig>,
}

impl Hub {
    fn send_to(inner: &HubInner, id: MemberId, msg: ServerMsg) {
        if let Some(tx) = inner.senders.get(&id) {
            let _ = tx.send(msg);
        }
    }

    fn send_all(inner: &HubInner, ids: &[MemberId], msg: &ServerMsg) {
        for id in ids {
            Self::send_to(inner, *id, msg.clone());
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Costruisce il router con la configurazione di default.
pub fn router() -> Router {
    router_with(ServerConfig::default())
}

/// Costruisce il router con una configurazione esplicita e avvia
/// la task che chiude le stanze inattive. Richiede un runtime Tokio attivo.
pub fn router_with(config: ServerConfig) -> Router {
    let state = AppState {
        hub: Arc::new(Hub::default()),
        config: Arc::new(config),
    };
    spawn_sweeper(state.clone());
    Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/r/{code}", get(invite))
        .route("/ws", get(ws_handler))
        .with_state(state)
}

async fn root() -> &'static str {
    "FilmParty"
}

async fn health() -> &'static str {
    "ok"
}

/// Pagina del link di invito. Codici non validi ricevono 400.
async fn invite(
    axum::extract::Path(code): axum::extract::Path<String>,
) -> axum::response::Response {
    match crate::landing::render(&code) {
        Some(html) => axum::response::Html(html).into_response(),
        None => (axum::http::StatusCode::BAD_REQUEST, "codice non valido").into_response(),
    }
}

fn spawn_sweeper(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(state.config.sweep_every);
        loop {
            tick.tick().await;
            let ttl = state.config.room_idle_ttl_ms;
            let mut guard = state.hub.inner.lock().expect("lock dell'hub avvelenato");
            let inner = &mut *guard;
            for members in inner.registry.expire_idle(now_ms(), ttl) {
                let msg = ServerMsg::Error {
                    message: "stanza chiusa per inattività".into(),
                };
                Hub::send_all(inner, &members, &msg);
                for id in members {
                    inner.senders.remove(&id);
                }
            }
        }
    });
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    let max = state.config.max_message_bytes;
    ws.max_message_size(max)
        .max_frame_size(max)
        .on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMsg>();

    // Invia al client i messaggi accodati dal server.
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let Ok(text) = serde_json::to_string(&msg) else {
                continue;
            };
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    let mut me: Option<MemberId> = None;
    let mut limiter = RateLimiter::new(state.config.control_per_sec);

    loop {
        let next = tokio::time::timeout(state.config.idle_timeout, stream.next()).await;
        let Ok(Some(Ok(frame))) = next else {
            break; // timeout, errore di rete o chiusura
        };
        match frame {
            Message::Text(text) => match serde_json::from_str::<ClientMsg>(text.as_str()) {
                Ok(ClientMsg::Control { .. }) if !limiter.allow(now_ms()) => {
                    let _ = tx.send(ServerMsg::Error {
                        message: "troppi comandi, rallenta".into(),
                    });
                }
                Ok(msg) => handle_message(&state.hub, &tx, &mut me, msg),
                Err(_) => {
                    let _ = tx.send(ServerMsg::Error {
                        message: "messaggio non valido".into(),
                    });
                }
            },
            Message::Close(_) => break,
            _ => {}
        }
    }

    if let Some(id) = me {
        leave_room(&state.hub, id);
    }
    writer.abort();
}

fn handle_message(
    hub: &Hub,
    tx: &mpsc::UnboundedSender<ServerMsg>,
    me: &mut Option<MemberId>,
    msg: ClientMsg,
) {
    let mut guard = hub.inner.lock().expect("lock dell'hub avvelenato");
    let inner = &mut *guard;

    match msg {
        ClientMsg::Ping { client_time_ms } => {
            let _ = tx.send(ServerMsg::Pong {
                client_time_ms,
                server_time_ms: now_ms(),
            });
        }
        ClientMsg::CreateRoom { name } => {
            if me.is_some() {
                send_error_text(tx, "sei già in una stanza");
                return;
            }
            match inner.registry.create_room(&name, now_ms()) {
                Ok(joined) => {
                    let id = joined.you;
                    inner.senders.insert(id, tx.clone());
                    *me = Some(id);
                    let _ = tx.send(ServerMsg::RoomCreated {
                        code: joined.code,
                        you: id,
                        members: joined.members,
                        playback: joined.playback,
                    });
                }
                Err(e) => send_error(tx, &e),
            }
        }
        ClientMsg::JoinRoom { code, name } => {
            if me.is_some() {
                send_error_text(tx, "sei già in una stanza");
                return;
            }
            match inner.registry.join_room(&code, &name, now_ms()) {
                Ok((joined, newcomer)) => {
                    let id = joined.you;
                    inner.senders.insert(id, tx.clone());
                    *me = Some(id);
                    let others: Vec<MemberId> = joined
                        .members
                        .iter()
                        .map(|m| m.id)
                        .filter(|m| *m != id)
                        .collect();
                    Hub::send_all(
                        inner,
                        &others,
                        &ServerMsg::MemberJoined { member: newcomer },
                    );
                    let _ = tx.send(ServerMsg::Joined {
                        code: joined.code,
                        you: id,
                        members: joined.members,
                        playback: joined.playback,
                    });
                }
                Err(e) => send_error(tx, &e),
            }
        }
        ClientMsg::Control {
            action,
            position_ms,
        } => {
            let Some(id) = *me else {
                send_error(tx, &RoomError::NotInRoom);
                return;
            };
            match inner.registry.control(id, action, position_ms, now_ms()) {
                Ok((playback, recipients)) => {
                    Hub::send_all(inner, &recipients, &ServerMsg::State { playback });
                }
                Err(e) => send_error(tx, &e),
            }
        }
        ClientMsg::Leave => {
            drop(guard);
            match me.take() {
                Some(id) => leave_room(hub, id),
                None => send_error(tx, &RoomError::NotInRoom),
            }
        }
    }
}

fn send_error(tx: &mpsc::UnboundedSender<ServerMsg>, err: &RoomError) {
    send_error_text(tx, err.message());
}

fn send_error_text(tx: &mpsc::UnboundedSender<ServerMsg>, message: &str) {
    let _ = tx.send(ServerMsg::Error {
        message: message.into(),
    });
}

/// Rimuove un membro dalla stanza e avvisa gli altri.
fn leave_room(hub: &Hub, id: MemberId) {
    let mut inner = hub.inner.lock().expect("lock dell'hub avvelenato");
    inner.senders.remove(&id);
    if let Some(left) = inner.registry.leave(id) {
        let msg = ServerMsg::MemberLeft { id };
        Hub::send_all(&inner, &left.remaining, &msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_allows_burst_then_refills_each_second() {
        let mut rl = RateLimiter::new(3);
        assert!(rl.allow(0));
        assert!(rl.allow(10));
        assert!(rl.allow(20));
        assert!(!rl.allow(30));
        assert!(rl.allow(1_000));
    }
}
