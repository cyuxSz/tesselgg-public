#![forbid(unsafe_code)]
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::Instant;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum SessionRole { Host, Guest }
impl SessionRole { pub fn label(self) -> &'static str { match self { Self::Host => "Host (Anfitrión)", Self::Guest => "Guest (Invitado)" } } }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResourceAllocation { pub cpu_cores_for_games: usize, pub ram_soft_quota_gb: f32, pub network_mbps_budget: f32, pub measured_net_mbps: Option<f32>, pub wizard_completed: bool }
impl ResourceAllocation {
    pub fn recommended_for(cores: usize, ram_gb: f32, mbps: Option<f32>, role: SessionRole) -> Self {
        let reserve = if role == SessionRole::Host && cores >= 8 { 2 } else { 1 };
        Self { cpu_cores_for_games: cores.saturating_sub(reserve).max(1), ram_soft_quota_gb: (ram_gb * 0.70).max(4.0).round(), network_mbps_budget: mbps.map(|m| (m * 0.80).clamp(5.0, 80.0).round()).unwrap_or(if role == SessionRole::Host { 35.0 } else { 45.0 }), measured_net_mbps: mbps, wizard_completed: false }
    }
    pub fn bitrate_kbps(&self) -> u32 { (self.network_mbps_budget.clamp(3.0, 150.0) * 1000.0) as u32 }
}
pub async fn measure_download_mbps() -> Result<f32> {
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(8)).build()?;
    let start = Instant::now();
    let bytes = client.get("https://speed.cloudflare.com/__down?bytes=5000000").send().await?.error_for_status()?.bytes().await?;
    Ok((((bytes.len() as f64 * 8.0) / start.elapsed().as_secs_f64().max(0.05)) / 1_000_000.0) as f32)
}
