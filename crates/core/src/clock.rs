//! Stima dell'offset tra l'orologio del client e quello del server,
//! con lo stesso schema ping-pong usato da NTP.

/// Un campione di scambio ping-pong.
///
/// * `t0`: il client invia il ping (orologio client)
/// * `t1`: il server riceve il ping (orologio server)
/// * `t2`: il server risponde (orologio server)
/// * `t3`: il client riceve la risposta (orologio client)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockSample {
    pub t0: i64,
    pub t1: i64,
    pub t2: i64,
    pub t3: i64,
}

impl ClockSample {
    /// Restituisce `(offset, delay)` in millisecondi.
    ///
    /// `offset` è quanto l'orologio del server è avanti rispetto a quello
    /// del client: `server_time = client_time + offset`.
    /// `delay` è il tempo di andata e ritorno della rete, senza il tempo
    /// di elaborazione del server.
    pub fn offset_and_delay(&self) -> (i64, i64) {
        let offset = ((self.t1 - self.t0) + (self.t2 - self.t3)) / 2;
        let delay = (self.t3 - self.t0) - (self.t2 - self.t1);
        (offset, delay)
    }
}

/// Sceglie l'offset del campione con il ritardo di rete minore,
/// che è il più affidabile. Restituisce `None` se non ci sono campioni.
pub fn best_offset(samples: &[ClockSample]) -> Option<i64> {
    samples
        .iter()
        .map(|s| s.offset_and_delay())
        .min_by_key(|&(_, delay)| delay)
        .map(|(offset, _)| offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symmetric_network_gives_exact_offset() {
        // Server avanti di 1000 ms, rete con 20 ms di andata e 20 ms di ritorno.
        let s = ClockSample {
            t0: 5_000,
            t1: 5_000 + 20 + 1_000,
            t2: 5_000 + 20 + 1_000 + 2,
            t3: 5_000 + 20 + 20 + 2,
        };
        let (offset, delay) = s.offset_and_delay();
        assert_eq!(offset, 1_000);
        assert_eq!(delay, 40);
    }

    #[test]
    fn best_offset_prefers_lowest_delay() {
        let noisy = ClockSample {
            t0: 0,
            t1: 500,
            t2: 500,
            t3: 300,
        }; // offset 350, delay 300
        let clean = ClockSample {
            t0: 0,
            t1: 110,
            t2: 111,
            t3: 21,
        }; // offset 100, delay 20
        assert_eq!(best_offset(&[noisy, clean]), Some(100));
    }

    #[test]
    fn best_offset_empty_is_none() {
        assert_eq!(best_offset(&[]), None);
    }
}
