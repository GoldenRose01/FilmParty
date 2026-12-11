//! Stato della sessione di visione: stanza, orologio, sincronizzazione del lettore.
//! Nessun I/O qui: le azioni (invio di messaggi, script da eseguire) vengono restituite
//! al chiamante, così la logica si testa senza rete né finestre.

use std::time::Instant;

use std::collections::VecDeque;

use filmparty_core::clock::{ClockSample, best_offset};
use filmparty_core::model::{Member, MemberId, Playback};
use filmparty_core::protocol::{ClientMsg, PlaybackAction, ServerMsg};
use filmparty_core::sync::{
    ApplyPlan, EchoFilter, LocalCommand, LocalEvent, LocalVideo, local_command, plan_remote_apply,
};
use serde::{Deserialize, Serialize};

/// Evento inviato dalla pagina dei contenuti (script di shim).
#[derive(Debug, Clone, Deserialize)]
pub struct PageEvent {
    pub kind: String,
    pub t: f64,
    pub paused: bool,
    pub ready: bool,
}

/// Ultimo stato del lettore riportato dalla pagina.
#[derive(Debug, Clone, Copy)]
struct VideoReport {
    video: LocalVideo,
    ready: bool,
    at: Instant,
}

/// Richiesta di azione da eseguire sulla pagina.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyRequest {
    pub seek_to: Option<f64>,
    pub play: bool,
}

/// Vista della stanza mandata alla barra degli strumenti.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RoomView {
    pub code: String,
    pub you: MemberId,
    pub members: Vec<Member>,
}

/// Stato completo mandato alla barra degli strumenti.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StatusView {
    pub connected: bool,
    pub room: Option<RoomView>,
    pub error: Option<String>,
}

/// Azione che la sessione chiede di eseguire all'esterno.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Invia un messaggio al server.
    Send(ClientMsg),
    /// Esegue un'applicazione sul lettore della pagina.
    Apply(ApplyRequest),
    /// Lo stato della stanza è cambiato.
    Status,
}

#[derive(Debug, Default)]
pub struct Session {
    room: Option<RoomView>,
    playback: Option<Playback>,
    /// Nome dell'utente, da riusare per rientrare dopo una riconnessione.
    name: Option<String>,
    /// Azione in attesa di una connessione aperta (creazione o ingresso).
    pending: Option<ClientMsg>,
    connected: bool,
    error: Option<String>,
    samples: VecDeque<ClockSample>,
    echo: EchoFilter,
    video: Option<VideoReport>,
    /// Uno stato remoto attende che il lettore sia pronto.
    pending_apply: bool,
}

/// Campioni ping-pong conservati per la stima dell'offset.
const MAX_CLOCK_SAMPLES: usize = 8;

/// Errori del server dopo cui la stanza non esiste più o non è mai stata aperta.
const ROOM_LOST_ERRORS: &[&str] = &[
    "stanza non trovata",
    "stanza chiusa per inattività",
    "la stanza è piena (massimo 4 partecipanti)",
    "il nome non può essere vuoto",
    "il nome è troppo lungo",
];

/// Millisecondi di orologio locale.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_error(&mut self, message: &str) {
        self.error = Some(message.to_string());
    }

    pub fn status(&self) -> StatusView {
        StatusView {
            connected: self.connected,
            room: self.room.clone(),
            error: self.error.clone(),
        }
    }

    // ----- azioni dell'utente (barra degli strumenti) -----

    pub fn request_create(&mut self, name: &str) -> Vec<Effect> {
        self.error = None;
        self.name = Some(name.to_string());
        self.start(ClientMsg::CreateRoom {
            name: name.to_string(),
        })
    }

    pub fn request_join(&mut self, code: &str, name: &str) -> Vec<Effect> {
        self.error = None;
        self.name = Some(name.to_string());
        let code = code.trim().to_ascii_uppercase();
        self.room = Some(RoomView {
            code: code.clone(),
            you: 0,
            members: vec![],
        });
        self.start(ClientMsg::JoinRoom {
            code,
            name: name.to_string(),
        })
    }

    /// Invia subito se la connessione è aperta, altrimenti lo tiene per dopo.
    fn start(&mut self, msg: ClientMsg) -> Vec<Effect> {
        if self.connected {
            self.pending = None;
            vec![Effect::Send(msg)]
        } else {
            self.pending = Some(msg);
            vec![]
        }
    }

    pub fn request_leave(&mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.connected && self.room.is_some() {
            effects.push(Effect::Send(ClientMsg::Leave));
        }
        self.room = None;
        self.playback = None;
        self.pending = None;
        self.pending_apply = false;
        self.echo.clear();
        effects.push(Effect::Status);
        effects
    }

    // ----- eventi della connessione -----

    /// La connessione si è aperta: rientra nella stanza o invia l'azione in attesa.
    pub fn on_connected(&mut self) -> Vec<Effect> {
        self.connected = true;
        self.error = None;
        let mut effects = Vec::new();
        // Un'azione in attesa (creazione o ingresso) ha la precedenza: evita un doppio join.
        if let Some(msg) = self.pending.take() {
            effects.push(Effect::Send(msg));
        } else if let (Some(room), Some(name)) = (
            self.room.as_ref().filter(|r| !r.code.is_empty()),
            self.name.clone(),
        ) {
            effects.push(Effect::Send(ClientMsg::JoinRoom {
                code: room.code.clone(),
                name,
            }));
        }
        effects.push(Effect::Status);
        effects
    }

    pub fn on_disconnected(&mut self) -> Vec<Effect> {
        self.connected = false;
        // Una creazione interrotta prima del codice non è recuperabile.
        if self.room.as_ref().is_some_and(|r| r.code.is_empty()) {
            self.room = None;
            self.error = Some("connessione interrotta durante la creazione".into());
        }
        vec![Effect::Status]
    }

    /// Un messaggio dal server.
    pub fn on_server(&mut self, msg: ServerMsg, client_now_ms: u64) -> Vec<Effect> {
        match msg {
            ServerMsg::RoomCreated {
                code,
                you,
                members,
                playback,
            }
            | ServerMsg::Joined {
                code,
                you,
                members,
                playback,
            } => {
                self.room = Some(RoomView { code, you, members });
                self.playback = Some(playback);
                self.error = None;
                let mut effects = vec![Effect::Status];
                effects.extend(self.apply_remote(client_now_ms));
                effects
            }
            ServerMsg::MemberJoined { member } => {
                if let Some(room) = self.room.as_mut() {
                    room.members.push(member);
                }
                vec![Effect::Status]
            }
            ServerMsg::MemberLeft { id } => {
                if let Some(room) = self.room.as_mut() {
                    room.members.retain(|m| m.id != id);
                }
                vec![Effect::Status]
            }
            ServerMsg::State { playback } => {
                if self.room.is_none() {
                    return vec![];
                }
                self.playback = Some(playback);
                self.apply_remote(client_now_ms)
            }
            ServerMsg::Pong {
                client_time_ms,
                server_time_ms,
            } => {
                self.samples.push_back(ClockSample {
                    t0: client_time_ms as i64,
                    t1: server_time_ms as i64,
                    t2: server_time_ms as i64,
                    t3: client_now_ms as i64,
                });
                while self.samples.len() > MAX_CLOCK_SAMPLES {
                    self.samples.pop_front();
                }
                // Dopo il primo campione lo stato remoto può essere applicato.
                if self.pending_apply {
                    return self.apply_remote(client_now_ms);
                }
                vec![]
            }
            ServerMsg::Error { message } => {
                let room_lost = ROOM_LOST_ERRORS.contains(&message.as_str());
                self.error = Some(message);
                if room_lost {
                    self.room = None;
                    self.playback = None;
                }
                vec![Effect::Status]
            }
        }
    }

    // ----- eventi della pagina dei contenuti -----

    pub fn on_page_event(
        &mut self,
        ev: PageEvent,
        now: Instant,
        client_now_ms: u64,
    ) -> Vec<Effect> {
        let video = LocalVideo {
            current_time_sec: ev.t,
            paused: ev.paused,
        };
        self.video = Some(VideoReport {
            video,
            ready: ev.ready,
            at: now,
        });

        let event = match ev.kind.as_str() {
            "play" => LocalEvent::Play,
            "pause" => LocalEvent::Pause,
            "seeked" => LocalEvent::Seeked,
            "play_blocked" => {
                self.echo.clear();
                return vec![];
            }
            "canplay" => {
                return if self.pending_apply {
                    self.apply_remote(client_now_ms)
                } else {
                    vec![]
                };
            }
            _ => return vec![], // heartbeat e altri eventi: solo stato
        };

        if self.room.is_none() {
            return vec![];
        }
        match local_command(event, video, ev.ready, &mut self.echo) {
            Some(cmd) => vec![Effect::Send(to_client_msg(cmd))],
            None => vec![],
        }
    }

    /// Calcola l'applicazione dello stato remoto sul lettore, se possibile.
    fn apply_remote(&mut self, client_now_ms: u64) -> Vec<Effect> {
        let Some(playback) = self.playback else {
            return vec![];
        };
        let samples: Vec<ClockSample> = self.samples.iter().copied().collect();
        let Some(offset) = best_offset(&samples) else {
            self.pending_apply = true;
            return vec![];
        };
        let estimate = self.estimate_video(Instant::now());
        match estimate {
            Some((video, true)) => {
                let server_now = (client_now_ms as i64 + offset).max(0) as u64;
                let plan: ApplyPlan = plan_remote_apply(video, &playback, server_now);
                self.echo.expect(&plan);
                self.pending_apply = false;
                vec![Effect::Apply(ApplyRequest {
                    seek_to: plan.seek_to,
                    play: plan.play,
                })]
            }
            _ => {
                self.pending_apply = true;
                vec![]
            }
        }
    }

    /// Stima della posizione attuale del lettore, avanzando il tempo trascorso dall'ultimo report.
    fn estimate_video(&self, now: Instant) -> Option<(LocalVideo, bool)> {
        let report = self.video?;
        let mut video = report.video;
        if !video.paused {
            video.current_time_sec += now.duration_since(report.at).as_secs_f64();
        }
        Some((video, report.ready))
    }
}

fn to_client_msg(cmd: LocalCommand) -> ClientMsg {
    match cmd {
        LocalCommand::Play { position_ms } => ClientMsg::Control {
            action: PlaybackAction::Play,
            position_ms,
        },
        LocalCommand::Pause { position_ms } => ClientMsg::Control {
            action: PlaybackAction::Pause,
            position_ms,
        },
        LocalCommand::Seek { position_ms } => ClientMsg::Control {
            action: PlaybackAction::Seek,
            position_ms,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn member(id: MemberId, name: &str) -> Member {
        Member {
            id,
            name: name.into(),
        }
    }

    fn joined(code: &str, playing: bool, position_ms: u64, at_ms: u64) -> ServerMsg {
        ServerMsg::Joined {
            code: code.into(),
            you: 2,
            members: vec![member(1, "Ana"), member(2, "Bruno")],
            playback: Playback {
                playing,
                position_ms,
                updated_at_ms: at_ms,
            },
        }
    }

    fn page(kind: &str, t: f64, paused: bool) -> PageEvent {
        PageEvent {
            kind: kind.into(),
            t,
            paused,
            ready: true,
        }
    }

    /// Porta l'orologio a un offset noto (server = client + 0).
    fn sync_clock(s: &mut Session, now: u64) {
        s.on_server(
            ServerMsg::Pong {
                client_time_ms: now,
                server_time_ms: now,
            },
            now,
        );
    }

    #[test]
    fn join_before_connection_is_sent_once_on_open() {
        let mut s = Session::new();
        assert!(s.request_join("abc123", "Bruno").is_empty());
        let effects = s.on_connected();
        let sends: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Send(_)))
            .collect();
        assert_eq!(sends.len(), 1, "un solo join, nessun doppio invio");
        assert_eq!(
            sends[0],
            &Effect::Send(ClientMsg::JoinRoom {
                code: "ABC123".into(),
                name: "Bruno".into()
            })
        );
    }

    #[test]
    fn reconnect_rejoins_saved_room_without_duplicate() {
        let mut s = Session::new();
        s.request_join("ABC123", "Bruno");
        s.on_connected();
        s.on_server(joined("ABC123", false, 0, 0), 0);
        s.on_disconnected();
        let effects = s.on_connected();
        assert_eq!(
            effects
                .iter()
                .filter(|e| matches!(e, Effect::Send(_)))
                .count(),
            1
        );
    }

    #[test]
    fn local_play_becomes_control_message() {
        let mut s = Session::new();
        s.request_join("ABC123", "Bruno");
        s.on_connected();
        s.on_server(joined("ABC123", false, 0, 0), 0);
        let effects = s.on_page_event(page("play", 42.0, false), Instant::now(), 0);
        assert_eq!(
            effects,
            vec![Effect::Send(ClientMsg::Control {
                action: PlaybackAction::Play,
                position_ms: 42_000
            })]
        );
    }

    #[test]
    fn remote_state_is_applied_with_seek_and_play() {
        let mut s = Session::new();
        s.request_join("ABC123", "Bruno");
        s.on_connected();
        sync_clock(&mut s, 1_000);
        // La pagina riporta il lettore fermo a 0 s e pronto.
        s.on_page_event(page("heartbeat", 0.0, true), Instant::now(), 1_000);
        // Il server dice: in riproduzione da 10 s, aggiornato a t=1000.
        let effects = s.on_server(joined("ABC123", true, 10_000, 1_000), 1_000);
        let apply: Vec<_> = effects
            .iter()
            .filter_map(|e| match e {
                Effect::Apply(a) => Some(a.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(apply.len(), 1);
        assert!(apply[0].play);
        // Il lettore non è ancora avviato (0 s): va portato a ~10 s.
        assert!(apply[0].seek_to.is_some());
    }

    #[test]
    fn echo_of_applied_play_is_not_sent_back_but_user_pause_is() {
        let mut s = Session::new();
        s.request_join("ABC123", "Bruno");
        s.on_connected();
        sync_clock(&mut s, 1_000);
        s.on_page_event(page("heartbeat", 0.0, true), Instant::now(), 1_000);
        s.on_server(joined("ABC123", true, 0, 1_000), 1_000);

        // Il lettore segnala di essere partito per effetto del nostro comando.
        let eco = s.on_page_event(page("play", 0.0, false), Instant::now(), 1_000);
        assert!(eco.is_empty(), "l'eco non torna al server");

        let pause = s.on_page_event(page("pause", 5.0, true), Instant::now(), 1_000);
        assert_eq!(
            pause,
            vec![Effect::Send(ClientMsg::Control {
                action: PlaybackAction::Pause,
                position_ms: 5_000
            })]
        );
    }

    #[test]
    fn join_failure_clears_optimistic_room() {
        let mut s = Session::new();
        s.request_join("NOPE00", "Ana");
        s.on_connected();
        s.on_server(
            ServerMsg::Error {
                message: "stanza non trovata".into(),
            },
            0,
        );
        assert!(s.status().room.is_none());
        assert_eq!(s.status().error.as_deref(), Some("stanza non trovata"));
    }

    #[test]
    fn page_events_without_room_send_nothing() {
        let mut s = Session::new();
        let effects = s.on_page_event(page("play", 1.0, false), Instant::now(), 0);
        assert!(effects.is_empty());
    }

    #[test]
    fn remote_state_waits_while_player_not_ready() {
        let mut s = Session::new();
        s.request_join("ABC123", "Bruno");
        s.on_connected();
        sync_clock(&mut s, 1_000);
        let not_ready = PageEvent {
            kind: "heartbeat".into(),
            t: 0.0,
            paused: true,
            ready: false,
        };
        s.on_page_event(not_ready, Instant::now(), 1_000);
        let effects = s.on_server(joined("ABC123", true, 0, 1_000), 1_000);
        assert!(!effects.iter().any(|e| matches!(e, Effect::Apply(_))));

        let canplay = PageEvent {
            kind: "canplay".into(),
            t: 0.0,
            paused: true,
            ready: true,
        };
        let effects = s.on_page_event(canplay, Instant::now(), 1_000);
        assert!(effects.iter().any(|e| matches!(e, Effect::Apply(_))));
    }

    #[test]
    fn estimate_advances_only_when_playing() {
        let mut s = Session::new();
        let t0 = Instant::now();
        s.on_page_event(page("heartbeat", 10.0, false), t0, 0);
        let later = t0 + Duration::from_secs(2);
        let est = s.estimate_video(later).unwrap();
        assert!((est.0.current_time_sec - 12.0).abs() < 1e-6);

        s.on_page_event(page("heartbeat", 10.0, true), t0, 0);
        let est = s.estimate_video(later).unwrap();
        assert!((est.0.current_time_sec - 10.0).abs() < 1e-6);
    }
}
