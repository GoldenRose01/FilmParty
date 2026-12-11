//! Server WebSocket: un endpoint `/ws` che gestisce le stanze.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;

use crate::protocol::{ClientMsg, ServerMsg};
use crate::room::{MemberId, Registry, RoomError};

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

/// Costruisce il router del server.
pub fn router() -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .with_state(Arc::new(Hub::default()))
}

async fn ws_handler(ws: WebSocketUpgrade, State(hub): State<Arc<Hub>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, hub))
}

async fn handle_socket(socket: WebSocket, hub: Arc<Hub>) {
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

    // Identità di questa connessione dentro una stanza, se ne ha una.
    let mut me: Option<MemberId> = None;

    while let Some(Ok(frame)) = stream.next().await {
        match frame {
            Message::Text(text) => match serde_json::from_str::<ClientMsg>(text.as_str()) {
                Ok(msg) => handle_message(&hub, &tx, &mut me, msg),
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
        leave_room(&hub, id);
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
                let _ = tx.send(ServerMsg::Error {
                    message: "sei già in una stanza".into(),
                });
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
                let _ = tx.send(ServerMsg::Error {
                    message: "sei già in una stanza".into(),
                });
                return;
            }
            match inner.registry.join_room(&code, &name) {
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
            if let Some(id) = me.take() {
                leave_room(hub, id);
            } else {
                send_error(tx, &RoomError::NotInRoom);
            }
        }
    }
}

fn send_error(tx: &mpsc::UnboundedSender<ServerMsg>, err: &RoomError) {
    let _ = tx.send(ServerMsg::Error {
        message: err.message().into(),
    });
}

/// Rimuove un membro dalla stanza e avvisa gli altri.
fn leave_room(hub: &Hub, id: MemberId) {
    let mut inner = hub.inner.lock().expect("lock dell'hub avvelenato");
    inner.senders.remove(&id);
    if let Some(left) = inner.registry.leave(id) {
        let msg = ServerMsg::MemberLeft { id };
        let inner_ref = &*inner;
        Hub::send_all(inner_ref, &left.remaining, &msg);
    }
}
