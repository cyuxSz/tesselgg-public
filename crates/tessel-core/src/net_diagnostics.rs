#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionPath {
    DirectP2p,
    LanDirect,
    RelayFallback,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeerNetSample {
    pub rtt_ms: u32,
    pub packet_loss_pct: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetDiagnosticsSummary {
    pub avg_rtt_ms: f32,
    pub jitter_ms: f32,
    pub packet_loss_pct: f32,
    pub quality_label: &'static str,
    pub path: ConnectionPath,
}

pub fn summarize_samples(
    path: ConnectionPath,
    samples: &[PeerNetSample],
) -> NetDiagnosticsSummary {
    if samples.is_empty() {
        return NetDiagnosticsSummary {
            avg_rtt_ms: 0.0,
            jitter_ms: 0.0,
            packet_loss_pct: 0.0,
            quality_label: if path == ConnectionPath::Disconnected {
                "Desconectado"
            } else {
                "Sin datos"
            },
            path,
        };
    }

    let avg_rtt_ms =
        samples.iter().map(|sample| sample.rtt_ms as f32).sum::<f32>() / samples.len() as f32;

    let jitter_ms = if samples.len() < 2 {
        0.0
    } else {
        samples
            .windows(2)
            .map(|pair| {
                let previous = pair[0].rtt_ms as f32;
                let current = pair[1].rtt_ms as f32;
                (current - previous).abs()
            })
            .sum::<f32>()
            / (samples.len() - 1) as f32
    };

    let packet_loss_pct = (samples
        .iter()
        .map(|sample| {
            if sample.packet_loss_pct.is_finite() {
                sample.packet_loss_pct
            } else {
                100.0
            }
        })
        .sum::<f32>()
        / samples.len() as f32)
        .clamp(0.0, 100.0);

    let quality_label = if path == ConnectionPath::Disconnected {
        "Desconectado"
    } else if avg_rtt_ms <= 50.0 && jitter_ms <= 15.0 && packet_loss_pct <= 1.0 {
        "Excelente"
    } else if avg_rtt_ms <= 100.0 && jitter_ms <= 30.0 && packet_loss_pct <= 3.0 {
        "Buena"
    } else if avg_rtt_ms <= 200.0 && jitter_ms <= 60.0 && packet_loss_pct <= 8.0 {
        "Aceptable"
    } else {
        "Mala"
    };

    NetDiagnosticsSummary {
        avg_rtt_ms,
        jitter_ms,
        packet_loss_pct,
        quality_label,
        path,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickJoinInvite {
    pub code: String,
    pub expires_at_unix: u64,
    pub max_players: u8,
    pub qr_payload: String,
}

impl QuickJoinInvite {
    pub fn is_valid_at(&self, now_unix: u64) -> bool {
        !self.code.is_empty() && now_unix < self.expires_at_unix
    }
}

pub fn build_quick_join_invite(
    ticket: impl AsRef<str>,
    now_unix: u64,
    ttl_secs: u64,
) -> QuickJoinInvite {
    let code = ticket.as_ref().to_owned();
    let ttl_secs = if ttl_secs == 0 { 900 } else { ttl_secs };

    QuickJoinInvite {
        qr_payload: format!("tessel://quick-join/{code}"),
        code,
        expires_at_unix: now_unix.saturating_add(ttl_secs),
        max_players: 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_average_jitter_and_loss() {
        let summary = summarize_samples(
            ConnectionPath::DirectP2p,
            &[
                PeerNetSample {
                    rtt_ms: 40,
                    packet_loss_pct: 0.0,
                },
                PeerNetSample {
                    rtt_ms: 60,
                    packet_loss_pct: 2.0,
                },
            ],
        );

        assert_eq!(summary.avg_rtt_ms, 50.0);
        assert_eq!(summary.jitter_ms, 20.0);
        assert_eq!(summary.packet_loss_pct, 1.0);
        assert_eq!(summary.quality_label, "Buena");
    }

    #[test]
    fn empty_disconnected_samples_are_labeled_disconnected() {
        let summary = summarize_samples(ConnectionPath::Disconnected, &[]);

        assert_eq!(summary.quality_label, "Desconectado");
        assert_eq!(summary.avg_rtt_ms, 0.0);
    }

    #[test]
    fn quick_join_invite_uses_fifteen_minute_default() {
        let invite = build_quick_join_invite("ABC123", 1_000, 0);

        assert_eq!(invite.expires_at_unix, 1_900);
        assert_eq!(invite.max_players, 8);
        assert_eq!(invite.qr_payload, "tessel://quick-join/ABC123");
        assert!(invite.is_valid_at(1_899));
        assert!(!invite.is_valid_at(1_900));
    }
}
