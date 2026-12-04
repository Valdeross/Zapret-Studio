use std::collections::HashMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZapretStatus {
    pub zapret_root: String,
    pub is_elevated: bool,
    pub core_engine: String,
    pub service_installed: bool,
    pub service_status: String,
    pub service_strategy: Option<String>,
    pub windivert_status: String,
    pub winws_running: bool,
    pub winws_pids: Vec<u32>,
    pub winws_cmdlines: Vec<String>,
    pub active_mode: String,
    pub active_strategy_guess: Option<String>,
    pub ipset_mode: String,
    pub ipset_count: usize,
    pub game_filter_mode: String,
    pub youtube_ws_mode: String,
    pub active_discord_fake: Option<String>,
    pub active_game_fake: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationWarning {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategySection {
    pub index: usize,
    pub name: Option<String>,
    pub protocol: String,
    pub ports: String,
    pub l7_filters: Vec<String>,
    pub payloads: Vec<String>,
    pub hostlists: Vec<String>,
    pub ipsets: Vec<String>,
    pub desync_methods: Vec<String>,
    pub fooling: Option<String>,
    pub ttl: Option<u8>,
    pub autottl: Option<String>,
    pub repeats: Option<u32>,
    pub seqovl: Option<u32>,
    pub fake_bins: Vec<String>,
    pub raw_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyInfo {
    pub name: String,
    pub file_name: string_alias::Str,
    pub file_path: String,
    pub engine: String,
    pub tags: Vec<String>,
    pub uses_legacy_game_filter: bool,
    pub sections: Vec<StrategySection>,
    pub warnings: Vec<ValidationWarning>,
    pub raw_args: Vec<String>,
    pub service_args: String,
}

mod string_alias {
    pub type Str = String;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameFilterSettings {
    pub mode: String,
    pub tcp_range: String,
    pub udp_range: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpsetSettings {
    pub mode: String,
    pub line_count: usize,
    pub has_backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FakeBinInfo {
    pub name: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveFakesInfo {
    pub current_discord_fake: Option<String>,
    pub current_game_fake: Option<String>,
    pub available_bins: Vec<FakeBinInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YoutubeWsSettings {
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllSettingsResponse {
    pub game_filter: GameFilterSettings,
    pub youtube_ws: YoutubeWsSettings,
    pub ipset: IpsetSettings,
    pub fakes: ActiveFakesInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticCheckItem {
    pub id: String,
    pub name: String,
    pub status: String,
    pub message: String,
    pub detail: Option<String>,
    pub can_auto_fix: bool,
    pub fix_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemDiagnosticsReport {
    pub checked_at: String,
    pub zapret_root: String,
    pub checks: Vec<DiagnosticCheckItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProbeVerdict {
    Ok,
    #[serde(rename = "TSPU_16KB_FREEZE")]
    Tspu16KbFreeze,
    #[serde(rename = "DPI_SNI_RST")]
    DpiSniRst,
    #[serde(rename = "DPI_SNI_DROP")]
    DpiSniDrop,
    #[serde(rename = "IP_BLACKHOLE")]
    IpBlackhole,
    #[serde(rename = "IP_RST")]
    IpRst,
    #[serde(rename = "DNS_HIJACK_OR_MITM")]
    DnsHijackOrMitm,
    #[serde(rename = "GEO_BLOCK")]
    GeoBlock,
    Timeout,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointProbeResult {
    pub name: String,
    pub category: String,
    pub url: String,
    pub host: String,
    pub resolved_ip: Option<String>,
    pub verdict: ProbeVerdict,
    pub http_status: Option<u16>,
    pub dns_ms: Option<f64>,
    pub tcp_ms: Option<f64>,
    pub tls_ms: Option<f64>,
    pub ttfb_ms: Option<f64>,
    pub total_ms: Option<f64>,
    pub bytes_read: usize,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dpi16KbProtoLine {
    pub protocol: String,
    pub code: String,
    pub up_bytes: u64,
    pub down_bytes: u64,
    pub time_sec: f64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dpi16KbTargetResult {
    pub id: String,
    pub provider: String,
    pub country: String,
    pub host: String,
    pub lines: Vec<Dpi16KbProtoLine>,
    pub warned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TracertHop {
    pub hop: u8,
    pub rtt_ms: Option<f64>,
    pub ip: Option<String>,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtlEstimate {
    pub target_host: String,
    pub hops: Vec<TracertHop>,
    pub estimated_tspu_hop: Option<u8>,
    pub recommended_ttl_range: String,
    pub ttl6_assessment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StunProbeResult {
    pub server: String,
    pub ok: bool,
    pub rtt_ms: Option<f64>,
    pub mapped_addr: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuicProbeResult {
    pub host: String,
    pub ok: bool,
    pub rtt_ms: Option<f64>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscordVoiceProbe {
    pub tcp_endpoints: Vec<EndpointProbeResult>,
    pub stun_probes: Vec<StunProbeResult>,
    pub quic_probes: Vec<QuicProbeResult>,
    pub voice_ready: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TspuLabReport {
    pub mode_label: String,
    pub ran_at: String,
    pub endpoints: Vec<EndpointProbeResult>,
    pub dpi_16kb: Vec<Dpi16KbTargetResult>,
    pub dpi_16kb_blocked_count: usize,
    pub ttl_estimate: Option<TtlEstimate>,
    pub discord_voice: DiscordVoiceProbe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PoolDiagnosis {
    Ok,
    #[serde(rename = "TSPU_DPI")]
    TspuDpi,
    #[serde(rename = "IP_BANNED")]
    IpBanned,
    #[serde(rename = "GEO_BLOCKED")]
    GeoBlocked,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpPoolProbeResult {
    pub provider: String,
    pub target: String,
    pub host_header: Option<String>,
    pub resolved_ip: Option<String>,
    pub icmp_ok: bool,
    pub icmp_ms: Option<f64>,
    pub tcp443_ok: bool,
    pub tcp443_ms: Option<f64>,
    pub neutral_sni_ok: bool,
    pub target_sni_ok: bool,
    pub payload_64kb_ok: bool,
    pub http_status: Option<u16>,
    pub diagnosis: PoolDiagnosis,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IpPoolSummary {
    pub ok: usize,
    pub tspu_dpi: usize,
    pub ip_banned: usize,
    pub geo_blocked: usize,
    pub error: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpPoolsReport {
    pub mode_label: String,
    pub ran_at: String,
    pub results: Vec<IpPoolProbeResult>,
    pub summary: IpPoolSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsSpoofResult {
    pub domain: String,
    pub system_ips: Vec<String>,
    pub doh_cf_ips: Vec<String>,
    pub doh_google_ips: Vec<String>,
    pub spoofed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsProtocolsStatus {
    pub udp53_cf_ok: bool,
    pub udp53_google_ok: bool,
    pub dot853_ok: bool,
    pub doh443_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtuStatus {
    pub max_payload_bytes: Option<u16>,
    pub estimated_mtu: Option<u16>,
    pub ipv6_reachable: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedProbeResult {
    pub label: String,
    pub region: String,
    pub url: String,
    pub ok: bool,
    pub bytes: usize,
    pub duration_ms: f64,
    pub mbps: f64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortMatrixItem {
    pub protocol: String,
    pub port: u16,
    pub label: string_alias::Str,
    pub target: String,
    pub ok: bool,
    pub rtt_ms: Option<f64>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExternalIpInfo {
    pub ip: Option<String>,
    pub isp: Option<String>,
    pub asn: Option<String>,
    pub country: Option<String>,
    pub city: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkRestrictionsReport {
    pub ran_at: String,
    pub external_ip: ExternalIpInfo,
    pub dns_spoof: Vec<DnsSpoofResult>,
    pub dns_protocols: DnsProtocolsStatus,
    pub mtu: MtuStatus,
    pub speed_tests: Vec<SpeedProbeResult>,
    pub throttling_detected: bool,
    pub throttling_note: String,
    pub port_matrix: Vec<PortMatrixItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbCompareResult<T> {
    pub without_zapret: T,
    pub with_zapret: T,
    pub strategy_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartPickerPreset {
    DiscordDbdAws,
    Balanced,
    Discord,
    Youtube,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartPickerRequest {
    pub preset: SmartPickerPreset,
    #[serde(default)]
    pub configs: Vec<String>,
    #[serde(default = "default_true")]
    pub run_baseline: bool,
    #[serde(default = "default_top_n")]
    pub deep_top_n: usize,
    #[serde(default = "default_true")]
    pub auto_tune_udp_fake: bool,
    #[serde(default = "default_true")]
    pub switch_ipset_any: bool,
}

fn default_true() -> bool {
    true
}
fn default_top_n() -> usize {
    5
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SubsystemScores {
    pub discord_web: f64,
    pub discord_voice: f64,
    pub dbd_aws: f64,
    pub youtube: f64,
    pub anti_tspu: f64,
    pub cloudflare: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartPickerConfigScore {
    pub file_name: String,
    pub stage: String,
    pub total_score: f64,
    pub subsystems: SubsystemScores,
    pub median_latency_ms: Option<f64>,
    pub dpi_16kb_ok: usize,
    pub dpi_16kb_total: usize,
    pub discord_voice_ok: bool,
    pub dbd_aws_ok: usize,
    pub dbd_aws_total: usize,
    pub youtube_ok: usize,
    pub youtube_total: usize,
    pub notes: Vec<String>,
    pub endpoints: Vec<EndpointProbeResult>,
    pub voice_probe: Option<DiscordVoiceProbe>,
    pub warnings: Vec<ValidationWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FakeTuneCandidate {
    pub bin_name: String,
    pub stun_ok: usize,
    pub stun_total: usize,
    pub quic_ok: usize,
    pub quic_total: usize,
    pub avg_rtt_ms: Option<f64>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartPickerResult {
    pub run_id: String,
    pub ran_at: String,
    pub preset: SmartPickerPreset,
    pub baseline: Option<SmartPickerConfigScore>,
    pub results: Vec<SmartPickerConfigScore>,
    pub winner: Option<SmartPickerConfigScore>,
    pub winner_reason: String,
    pub fake_tune_results: Vec<FakeTuneCandidate>,
    pub recommended_discord_fake: Option<String>,
    pub saved_report_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZapretUpdateConfig {
    pub auto_check_on_startup: bool,
    pub auto_install: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZapretUpdateInfo {
    pub local_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_name: Option<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub changelog: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub download_url: Option<String>,
    pub checked_at: String,
    pub error: Option<String>,
    pub config: ZapretUpdateConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    Log {
        level: String,
        message: String,
        ts: String,
    },
    Status {
        status: ZapretStatus,
    },
    SmartPickerProgress {
        stage: String,
        current: usize,
        total: usize,
        config_name: Option<String>,
        message: String,
    },
    SmartPickerPartial {
        item: SmartPickerConfigScore,
    },
    SmartPickerDone {
        result: SmartPickerResult,
    },
    SmartPickerError {
        message: String,
    },
    LabProgress {
        task: String,
        step: String,
        percent: u8,
    },
    UpdateAvailable {
        info: ZapretUpdateInfo,
    },
    UpdateProgress {
        stage: String,
        percent: u8,
        message: String,
    },
    UpdateDone {
        info: ZapretUpdateInfo,
        message: String,
    },
    UpdateError {
        message: String,
    },
}

pub type BaselineMap = HashMap<String, ProbeVerdict>;
