//! FilmParty: stanze di visione sincronizzata per massimo 4 persone.
//!
//! Il software sincronizza solo i comandi di riproduzione (play, pausa,
//! posizione) tra partecipanti che guardano lo stesso contenuto ciascuno
//! con il proprio account. Non trasmette, non ritrasmette né registra video.

pub mod landing;
pub mod room;
pub mod server;

pub use filmparty_core::{clock, protocol};
