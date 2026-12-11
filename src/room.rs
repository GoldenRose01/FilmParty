//! Stanze di visione condivisa: membri, stato della riproduzione e regole.
//!
//! Nessuna parte di questo modulo trasmette o registra contenuti video:
//! gestisce solo chi è nella stanza e a che punto è la riproduzione.
//! Ogni partecipante guarda il contenuto con il proprio account.

use std::collections::HashMap;

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::protocol::PlaybackAction;

/// Numero massimo di partecipanti per stanza.
pub const MAX_MEMBERS: usize = 4;
/// Lunghezza del codice di invito.
pub const CODE_LEN: usize = 6;
/// Alfabeto del codice di invito, senza caratteri facili da confondere (0/O, 1/I).
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Lunghezza massima di un nome visualizzato.
pub const MAX_NAME_LEN: usize = 32;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomError {
    EmptyName,
    NameTooLong,
    NotFound,
    Full,
    NotInRoom,
}

impl RoomError {
    pub fn message(&self) -> &'static str {
        match self {
            RoomError::EmptyName => "il nome non può essere vuoto",
            RoomError::NameTooLong => "il nome è troppo lungo",
            RoomError::NotFound => "stanza non trovata",
            RoomError::Full => "la stanza è piena (massimo 4 partecipanti)",
            RoomError::NotInRoom => "non sei in nessuna stanza",
        }
    }
}

#[derive(Debug)]
struct Room {
    members: Vec<Member>,
    playback: Playback,
    last_activity_ms: u64,
}

/// Esito di un'operazione che cambia la stanza: codice, membri e stato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joined {
    pub code: String,
    pub you: MemberId,
    pub members: Vec<Member>,
    pub playback: Playback,
}

/// Esito dell'uscita di un membro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub code: String,
    /// Membri rimasti nella stanza, da avvisare dell'uscita.
    pub remaining: Vec<MemberId>,
}

/// Registro di tutte le stanze attive.
#[derive(Debug, Default)]
pub struct Registry {
    rooms: HashMap<String, Room>,
    member_room: HashMap<MemberId, String>,
    next_id: MemberId,
}

fn validate_name(name: &str) -> Result<String, RoomError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(RoomError::EmptyName);
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(RoomError::NameTooLong);
    }
    Ok(trimmed.to_string())
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    fn new_member_id(&mut self) -> MemberId {
        self.next_id += 1;
        self.next_id
    }

    fn new_code(&self) -> String {
        let mut rng = rand::rng();
        loop {
            let code: String = (0..CODE_LEN)
                .map(|_| CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())] as char)
                .collect();
            if !self.rooms.contains_key(&code) {
                return code;
            }
        }
    }

    /// Crea una stanza con `name` come primo membro.
    pub fn create_room(&mut self, name: &str, now_ms: u64) -> Result<Joined, RoomError> {
        let name = validate_name(name)?;
        let code = self.new_code();
        let id = self.new_member_id();
        let member = Member { id, name };
        let playback = Playback::paused_at_zero(now_ms);
        self.rooms.insert(
            code.clone(),
            Room {
                members: vec![member.clone()],
                playback,
                last_activity_ms: now_ms,
            },
        );
        self.member_room.insert(id, code.clone());
        Ok(Joined {
            code,
            you: id,
            members: vec![member],
            playback,
        })
    }

    /// Aggiunge un membro a una stanza esistente, se non è piena.
    pub fn join_room(
        &mut self,
        code: &str,
        name: &str,
        now_ms: u64,
    ) -> Result<(Joined, Member), RoomError> {
        let name = validate_name(name)?;
        let code = code.trim().to_ascii_uppercase();
        let room = self.rooms.get(&code).ok_or(RoomError::NotFound)?;
        if room.members.len() >= MAX_MEMBERS {
            return Err(RoomError::Full);
        }
        let id = self.new_member_id();
        let member = Member { id, name };
        let room = self.rooms.get_mut(&code).expect("stanza appena verificata");
        room.members.push(member.clone());
        room.last_activity_ms = now_ms;
        self.member_room.insert(id, code.clone());
        let joined = Joined {
            code,
            you: id,
            members: room.members.clone(),
            playback: room.playback,
        };
        Ok((joined, member))
    }

    /// Rimuove un membro. Se la stanza resta vuota viene chiusa.
    pub fn leave(&mut self, id: MemberId) -> Option<Left> {
        let code = self.member_room.remove(&id)?;
        let room = self.rooms.get_mut(&code)?;
        room.members.retain(|m| m.id != id);
        if room.members.is_empty() {
            self.rooms.remove(&code);
            return Some(Left {
                code,
                remaining: vec![],
            });
        }
        let remaining = room.members.iter().map(|m| m.id).collect();
        Some(Left { code, remaining })
    }

    /// Applica un comando di riproduzione e restituisce il nuovo stato
    /// e i membri a cui inviarlo.
    pub fn control(
        &mut self,
        id: MemberId,
        action: PlaybackAction,
        position_ms: u64,
        now_ms: u64,
    ) -> Result<(Playback, Vec<MemberId>), RoomError> {
        let code = self.member_room.get(&id).ok_or(RoomError::NotInRoom)?;
        let room = self.rooms.get_mut(code).ok_or(RoomError::NotFound)?;
        let playing = match action {
            PlaybackAction::Play => true,
            PlaybackAction::Pause => false,
            // Un salto temporale non cambia se si sta riproducendo o meno.
            PlaybackAction::Seek => room.playback.playing,
        };
        room.playback = Playback {
            playing,
            position_ms,
            updated_at_ms: now_ms,
        };
        room.last_activity_ms = now_ms;
        let recipients = room.members.iter().map(|m| m.id).collect();
        Ok((room.playback, recipients))
    }

    /// Chiude le stanze senza attività da più di `ttl_ms` millisecondi.
    /// Restituisce, per ogni stanza chiusa, i membri che ne facevano parte.
    pub fn expire_idle(&mut self, now_ms: u64, ttl_ms: u64) -> Vec<Vec<MemberId>> {
        let expired: Vec<String> = self
            .rooms
            .iter()
            .filter(|(_, r)| now_ms.saturating_sub(r.last_activity_ms) > ttl_ms)
            .map(|(code, _)| code.clone())
            .collect();
        let mut closed = Vec::new();
        for code in expired {
            if let Some(room) = self.rooms.remove(&code) {
                let ids: Vec<MemberId> = room.members.iter().map(|m| m.id).collect();
                for id in &ids {
                    self.member_room.remove(id);
                }
                closed.push(ids);
            }
        }
        closed
    }

    pub fn room_of(&self, id: MemberId) -> Option<&str> {
        self.member_room.get(&id).map(String::as_str)
    }

    pub fn member_count(&self, code: &str) -> Option<usize> {
        self.rooms.get(code).map(|r| r.members.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_accepts_four_and_rejects_fifth() {
        let mut reg = Registry::new();
        let created = reg.create_room("Ana", 0).unwrap();
        let code = created.code.clone();
        for name in ["Bruno", "Carla", "Dario"] {
            reg.join_room(&code, name, 0).unwrap();
        }
        assert_eq!(reg.member_count(&code), Some(MAX_MEMBERS));
        assert_eq!(
            reg.join_room(&code, "Elena", 0).unwrap_err(),
            RoomError::Full
        );
        assert_eq!(reg.member_count(&code), Some(4));
    }

    #[test]
    fn join_is_case_insensitive_and_trims() {
        let mut reg = Registry::new();
        let code = reg.create_room("Ana", 0).unwrap().code;
        let padded = format!("  {}  ", code.to_lowercase());
        assert!(reg.join_room(&padded, "Bruno", 0).is_ok());
    }

    #[test]
    fn unknown_room_is_not_found() {
        let mut reg = Registry::new();
        assert_eq!(
            reg.join_room("NOPE00", "Ana", 0).unwrap_err(),
            RoomError::NotFound
        );
    }

    #[test]
    fn invalid_names_are_rejected() {
        let mut reg = Registry::new();
        assert_eq!(reg.create_room("   ", 0).unwrap_err(), RoomError::EmptyName);
        let long = "x".repeat(MAX_NAME_LEN + 1);
        assert_eq!(
            reg.create_room(&long, 0).unwrap_err(),
            RoomError::NameTooLong
        );
    }

    #[test]
    fn leaving_last_member_closes_room() {
        let mut reg = Registry::new();
        let created = reg.create_room("Ana", 0).unwrap();
        let (joined, _) = reg.join_room(&created.code, "Bruno", 0).unwrap();

        let left = reg.leave(created.you).unwrap();
        assert_eq!(left.remaining, vec![joined.you]);
        assert_eq!(reg.member_count(&created.code), Some(1));

        let left = reg.leave(joined.you).unwrap();
        assert!(left.remaining.is_empty());
        assert_eq!(reg.member_count(&created.code), None);
    }

    #[test]
    fn freed_slot_can_be_reused() {
        let mut reg = Registry::new();
        let created = reg.create_room("Ana", 0).unwrap();
        let mut ids = vec![created.you];
        for name in ["Bruno", "Carla", "Dario"] {
            ids.push(reg.join_room(&created.code, name, 0).unwrap().0.you);
        }
        reg.leave(ids[0]).unwrap();
        assert!(reg.join_room(&created.code, "Elena", 0).is_ok());
    }

    #[test]
    fn playback_position_advances_only_while_playing() {
        let paused = Playback {
            playing: false,
            position_ms: 10_000,
            updated_at_ms: 0,
        };
        assert_eq!(paused.position_at(5_000), 10_000);

        let playing = Playback {
            playing: true,
            ..paused
        };
        assert_eq!(playing.position_at(5_000), 15_000);
    }

    #[test]
    fn control_updates_state_and_notifies_everyone() {
        let mut reg = Registry::new();
        let created = reg.create_room("Ana", 0).unwrap();
        let (bruno, _) = reg.join_room(&created.code, "Bruno", 0).unwrap();

        let (state, recipients) = reg
            .control(bruno.you, PlaybackAction::Play, 0, 1_000)
            .unwrap();
        assert!(state.playing);
        assert_eq!(recipients.len(), 2);
        assert_eq!(state.position_at(3_000), 2_000);

        // Il seek mantiene lo stato di riproduzione.
        let (state, _) = reg
            .control(created.you, PlaybackAction::Seek, 60_000, 4_000)
            .unwrap();
        assert!(state.playing);
        assert_eq!(state.position_ms, 60_000);

        let (state, _) = reg
            .control(created.you, PlaybackAction::Pause, 61_000, 5_000)
            .unwrap();
        assert!(!state.playing);
        assert_eq!(state.position_at(9_000), 61_000);
    }

    #[test]
    fn control_outside_room_is_rejected() {
        let mut reg = Registry::new();
        assert_eq!(
            reg.control(999, PlaybackAction::Play, 0, 0).unwrap_err(),
            RoomError::NotInRoom
        );
    }

    #[test]
    fn idle_rooms_expire_and_free_members() {
        let mut reg = Registry::new();
        let old = reg.create_room("Ana", 0).unwrap();
        let fresh = reg.create_room("Bruno", 0).unwrap();
        // La stanza "fresh" riceve attività dopo 9 ore: non deve scadere.
        reg.control(fresh.you, PlaybackAction::Play, 0, 9 * 3_600_000)
            .unwrap();

        let closed = reg.expire_idle(10 * 3_600_000, 6 * 3_600_000);
        assert_eq!(closed, vec![vec![old.you]]);
        assert_eq!(reg.member_count(&old.code), None);
        assert_eq!(reg.room_of(old.you), None);
        assert_eq!(reg.member_count(&fresh.code), Some(1));
    }
}
