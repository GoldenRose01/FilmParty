//! Messaggi scambiati tra client e server, codificati in JSON.

use serde::{Deserialize, Serialize};

use crate::model::{Member, MemberId, Playback};

/// Azione di controllo della riproduzione inviata da un partecipante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackAction {
    Play,
    Pause,
    Seek,
}

/// Messaggi inviati dal client al server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    CreateRoom {
        name: String,
    },
    JoinRoom {
        code: String,
        name: String,
    },
    Control {
        action: PlaybackAction,
        /// Posizione del contenuto, in millisecondi, al momento dell'azione.
        position_ms: u64,
    },
    /// Richiesta di sincronizzazione dell'orologio (ping-pong).
    Ping {
        client_time_ms: u64,
    },
    Leave,
}

/// Messaggi inviati dal server al client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    RoomCreated {
        code: String,
        you: MemberId,
        members: Vec<Member>,
        playback: Playback,
    },
    Joined {
        code: String,
        you: MemberId,
        members: Vec<Member>,
        playback: Playback,
    },
    MemberJoined {
        member: Member,
    },
    MemberLeft {
        id: MemberId,
    },
    State {
        playback: Playback,
    },
    Pong {
        client_time_ms: u64,
        server_time_ms: u64,
    },
    Error {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_control_message() {
        let json = r#"{"type":"control","action":"seek","position_ms":42000}"#;
        let msg: ClientMsg = serde_json::from_str(json).unwrap();
        assert_eq!(
            msg,
            ClientMsg::Control {
                action: PlaybackAction::Seek,
                position_ms: 42_000
            }
        );
    }

    #[test]
    fn serializes_error_message() {
        let msg = ServerMsg::Error {
            message: "stanza piena".into(),
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(json, r#"{"type":"error","message":"stanza piena"}"#);
    }
}
