//! Stato condiviso tra connessione, comandi Tauri e le due WebView.

use std::sync::{Mutex, MutexGuard};

use filmparty_core::protocol::ClientMsg;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::UnboundedSender;

use crate::session::{Effect, Session};

pub const CONTENT_LABEL: &str = "content";
pub const STATUS_EVENT: &str = "room-status";
pub const DEEP_LINK_EVENT: &str = "deep-link-join";

pub struct Shared {
    pub app: AppHandle,
    /// URL WebSocket del server in uso, per costruire i link di invito.
    pub server_url: String,
    session: Mutex<Session>,
    /// Canale verso la connessione attiva, se c'è.
    out: Mutex<Option<UnboundedSender<ClientMsg>>>,
}

impl Shared {
    pub fn new(app: AppHandle, server_url: String) -> Self {
        Self {
            app,
            server_url,
            session: Mutex::new(Session::new()),
            out: Mutex::new(None),
        }
    }

    /// Accesso allo stato della sessione. Il lock va rilasciato prima di `run`.
    pub fn session(&self) -> MutexGuard<'_, Session> {
        self.session.lock().expect("lock della sessione avvelenato")
    }

    pub fn set_out(&self, tx: Option<UnboundedSender<ClientMsg>>) {
        *self.out.lock().expect("lock del canale avvelenato") = tx;
    }

    pub fn sender(&self) -> Option<UnboundedSender<ClientMsg>> {
        self.out.lock().expect("lock del canale avvelenato").clone()
    }

    /// Esegue gli effetti restituiti dalla sessione. Non va chiamata con il lock della sessione.
    pub fn run(&self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Send(msg) => {
                    if let Some(tx) = self.sender() {
                        let _ = tx.send(msg);
                    }
                }
                Effect::Apply(req) => {
                    let arg = json!({ "seekTo": req.seek_to, "play": req.play });
                    if let Some(content) = self.app.get_webview(CONTENT_LABEL) {
                        let _ = content.eval(format!("window.__fp && window.__fp.apply({arg})"));
                    }
                }
                Effect::Status => {
                    let status = self.session().status();
                    let _ = self.app.emit(STATUS_EVENT, status);
                }
            }
        }
    }
}
