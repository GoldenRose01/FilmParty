//! Connessione WebSocket verso il server FilmParty, con riconnessione e ping.

use std::sync::Arc;
use std::time::Duration;

use filmparty_core::protocol::{ClientMsg, ServerMsg};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::session::now_ms;
use crate::shared::Shared;

const PING_EVERY: Duration = Duration::from_secs(20);
const RETRY_EVERY: Duration = Duration::from_secs(3);

/// Mantiene la connessione per tutta la vita dell'app, riconnettendosi se cade.
pub async fn run(shared: Arc<Shared>, url: String) {
    loop {
        match tokio_tungstenite::connect_async(url.as_str()).await {
            Ok((ws, _)) => {
                let (tx, mut rx) = mpsc::unbounded_channel::<ClientMsg>();
                shared.set_out(Some(tx.clone()));
                let effects = shared.session().on_connected();
                shared.run(effects);

                let (mut sink, mut stream) = ws.split();
                let mut ping = tokio::time::interval(PING_EVERY);
                loop {
                    tokio::select! {
                        frame = stream.next() => {
                            match frame {
                                Some(Ok(Message::Text(text))) => {
                                    if let Ok(msg) = serde_json::from_str::<ServerMsg>(text.as_str()) {
                                        let effects = shared.session().on_server(msg, now_ms());
                                        shared.run(effects);
                                    }
                                }
                                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                                Some(Ok(_)) => {}
                            }
                        }
                        out = rx.recv() => {
                            let Some(msg) = out else { break };
                            let Ok(text) = serde_json::to_string(&msg) else { continue };
                            if sink.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        _ = ping.tick() => {
                            let _ = tx.send(ClientMsg::Ping { client_time_ms: now_ms() });
                        }
                    }
                }
                shared.set_out(None);
                let effects = shared.session().on_disconnected();
                shared.run(effects);
            }
            Err(_) => {
                shared.session().set_error("server non raggiungibile");
                shared.run(vec![crate::session::Effect::Status]);
            }
        }
        tokio::time::sleep(RETRY_EVERY).await;
    }
}
