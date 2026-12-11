//! Logica pura di sincronizzazione della riproduzione (porta di `extension/lib/sync.js`).
//! Nessun accesso a player o rete: i valori entrano ed escono come numeri.

use crate::model::Playback;

/// Sopra questa differenza (secondi) il client esegue un seek.
pub const DRIFT_THRESHOLD_SEC: f64 = 0.5;

/// Stato del lettore locale necessario per decidere le azioni.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalVideo {
    pub current_time_sec: f64,
    pub paused: bool,
}

/// Azioni da applicare al lettore per allinearlo allo stato remoto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ApplyPlan {
    /// Posizione verso cui fare seek, in secondi, se la deriva è troppo grande.
    pub seek_to: Option<f64>,
    pub play: bool,
}

/// Posizione attesa in millisecondi, all'istante `server_now_ms`.
pub fn expected_position_ms(playback: &Playback, server_now_ms: u64) -> u64 {
    playback.position_at(server_now_ms)
}

/// Decide come portare il lettore allo stato remoto.
pub fn plan_remote_apply(video: LocalVideo, playback: &Playback, server_now_ms: u64) -> ApplyPlan {
    let target_sec = expected_position_ms(playback, server_now_ms) as f64 / 1000.0;
    let drift = (video.current_time_sec - target_sec).abs();
    ApplyPlan {
        seek_to: (drift > DRIFT_THRESHOLD_SEC).then_some(target_sec),
        play: playback.playing,
    }
}

/// Tipo di evento locale del lettore che può produrre un comando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalEvent {
    Play,
    Pause,
    Seeked,
}

/// Comando da inviare al server, derivato da un evento locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalCommand {
    Play { position_ms: u64 },
    Pause { position_ms: u64 },
    Seek { position_ms: u64 },
}

/// Riconosce gli eventi provocati dal client stesso mentre applica uno stato remoto.
/// Confronta valori attesi con quelli reali, così le azioni dell'utente non vengono scartate.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct EchoFilter {
    paused: Option<bool>,
    seek_sec: Option<f64>,
}

impl EchoFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra ciò che si sta per applicare.
    pub fn expect(&mut self, plan: &ApplyPlan) {
        self.paused = Some(!plan.play);
        self.seek_sec = plan.seek_to;
    }

    /// Annulla le attese, per esempio se l'avvio automatico è stato bloccato.
    pub fn clear(&mut self) {
        self.paused = None;
        self.seek_sec = None;
    }

    /// True se l'evento è un eco da scartare. Consuma l'attesa corrispondente.
    pub fn is_echo(&mut self, event: LocalEvent, video: LocalVideo) -> bool {
        match event {
            LocalEvent::Seeked => {
                let echo = self
                    .seek_sec
                    .is_some_and(|s| (video.current_time_sec - s).abs() < 0.5);
                self.seek_sec = None;
                echo
            }
            LocalEvent::Play | LocalEvent::Pause => {
                let echo = self.paused == Some(video.paused);
                self.paused = None;
                echo
            }
        }
    }
}

/// Converte un evento locale in un comando, oppure `None` se non va inviato.
pub fn local_command(
    event: LocalEvent,
    video: LocalVideo,
    ready: bool,
    echo: &mut EchoFilter,
) -> Option<LocalCommand> {
    if !ready || echo.is_echo(event, video) {
        return None;
    }
    let position_ms = (video.current_time_sec * 1000.0).round() as u64;
    Some(match event {
        LocalEvent::Play => LocalCommand::Play { position_ms },
        LocalEvent::Pause => LocalCommand::Pause { position_ms },
        LocalEvent::Seeked => LocalCommand::Seek { position_ms },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pb(playing: bool, position_ms: u64, updated_at_ms: u64) -> Playback {
        Playback {
            playing,
            position_ms,
            updated_at_ms,
        }
    }

    #[test]
    fn expected_position_advances_only_while_playing() {
        assert_eq!(expected_position_ms(&pb(false, 10_000, 0), 5_000), 10_000);
        assert_eq!(expected_position_ms(&pb(true, 10_000, 0), 5_000), 15_000);
    }

    #[test]
    fn small_drift_is_not_corrected_large_drift_is() {
        let playback = pb(true, 10_000, 0);
        let close = LocalVideo {
            current_time_sec: 15.3,
            paused: false,
        };
        assert_eq!(
            plan_remote_apply(close, &playback, 5_000),
            ApplyPlan {
                seek_to: None,
                play: true
            }
        );
        let far = LocalVideo {
            current_time_sec: 30.0,
            paused: false,
        };
        assert_eq!(
            plan_remote_apply(far, &playback, 5_000),
            ApplyPlan {
                seek_to: Some(15.0),
                play: true
            }
        );
    }

    #[test]
    fn paused_remote_state_seeks_and_pauses() {
        let playback = pb(false, 60_000, 0);
        let plan = plan_remote_apply(
            LocalVideo {
                current_time_sec: 12.0,
                paused: false,
            },
            &playback,
            999_999,
        );
        assert_eq!(
            plan,
            ApplyPlan {
                seek_to: Some(60.0),
                play: false
            }
        );
    }

    #[test]
    fn echo_of_remote_pause_is_dropped_but_user_actions_are_sent() {
        let mut echo = EchoFilter::new();
        echo.expect(&ApplyPlan {
            seek_to: None,
            play: false,
        });
        let paused = LocalVideo {
            current_time_sec: 42.0,
            paused: true,
        };
        assert_eq!(
            local_command(LocalEvent::Pause, paused, true, &mut echo),
            None
        );

        let playing = LocalVideo {
            current_time_sec: 42.0,
            paused: false,
        };
        assert_eq!(
            local_command(LocalEvent::Play, playing, true, &mut echo),
            Some(LocalCommand::Play {
                position_ms: 42_000
            })
        );
        assert_eq!(
            local_command(LocalEvent::Pause, paused, true, &mut echo),
            Some(LocalCommand::Pause {
                position_ms: 42_000
            })
        );
    }

    #[test]
    fn only_the_applied_seek_is_dropped() {
        let mut echo = EchoFilter::new();
        echo.expect(&ApplyPlan {
            seek_to: Some(15.0),
            play: true,
        });
        let at_15 = LocalVideo {
            current_time_sec: 15.0,
            paused: false,
        };
        assert_eq!(
            local_command(LocalEvent::Seeked, at_15, true, &mut echo),
            None
        );

        let at_20 = LocalVideo {
            current_time_sec: 20.0,
            paused: false,
        };
        assert_eq!(
            local_command(LocalEvent::Seeked, at_20, true, &mut echo),
            Some(LocalCommand::Seek {
                position_ms: 20_000
            })
        );
    }

    #[test]
    fn events_are_skipped_while_not_ready() {
        let mut echo = EchoFilter::new();
        let v = LocalVideo {
            current_time_sec: 3.25,
            paused: false,
        };
        assert_eq!(local_command(LocalEvent::Play, v, false, &mut echo), None);
        assert_eq!(
            local_command(LocalEvent::Seeked, v, true, &mut echo),
            Some(LocalCommand::Seek { position_ms: 3250 })
        );
    }
}
