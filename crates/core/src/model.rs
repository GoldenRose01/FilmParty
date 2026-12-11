//! Tipi del dominio condivisi: membri di una stanza e stato della riproduzione.

use serde::{Deserialize, Serialize};

/// Numero massimo di partecipanti per stanza.
pub const MAX_MEMBERS: usize = 4;

pub type MemberId = u64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: MemberId,
    pub name: String,
}

/// Stato della riproduzione condiviso.
///
/// `updated_at_ms` è l'istante del server in cui è cambiato lo stato.
/// La posizione attuale si ricava con [`Playback::position_at`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playback {
    pub playing: bool,
    pub position_ms: u64,
    pub updated_at_ms: u64,
}

impl Playback {
    pub fn paused_at_zero(now_ms: u64) -> Self {
        Self {
            playing: false,
            position_ms: 0,
            updated_at_ms: now_ms,
        }
    }

    /// Posizione del contenuto all'istante `now_ms` del server.
    pub fn position_at(&self, now_ms: u64) -> u64 {
        if self.playing {
            self.position_ms + now_ms.saturating_sub(self.updated_at_ms)
        } else {
            self.position_ms
        }
    }
}
