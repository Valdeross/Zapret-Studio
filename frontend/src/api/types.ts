export interface ZapretStatus {
  zapret_root: string
  is_elevated: boolean
  core_engine: string
  service_installed: boolean
  service_status: 'RUNNING' | 'STOPPED' | 'STOP_PENDING' | 'NOT_INSTALLED' | 'UNKNOWN'
  service_strategy: string | null
  windivert_status: string
  winws_running: boolean
  winws_pids: number[]
  winws_cmdlines: string[]
  active_mode: 'service' | 'standalone' | 'stopped'
  active_strategy_guess: string | null
  ipset_mode: 'loaded' | 'none' | 'any'
  ipset_count: number
  game_filter_mode: 'disabled' | 'all' | 'tcp' | 'udp'
  youtube_ws_mode: 'disabled' | 'ws-disorder' | 'ws-disorder2' | 'ws-fake'
  active_discord_fake: string | null
  active_game_fake: string | null
}

export interface ValidationWarning {
  code: string
  severity: 'error' | 'warning' | 'info'
  message: string
  detail: string | null
}

export interface StrategySection {
  index: number
  name: string | null
  protocol: string
  ports: string
  l7_filters: string[]
  payloads: string[]
  hostlists: string[]
  ipsets: string[]
  desync_methods: string[]
  fooling: string | null
  ttl: number | null
  autottl: string | null
  repeats: number | null
  seqovl: number | null
  fake_bins: string[]
  raw_args: string[]
}

export interface StrategyInfo {
  name: string
  file_name: string
  file_path: string
  engine: string
  tags: string[]
  uses_legacy_game_filter: boolean
  sections: StrategySection[]
  warnings: ValidationWarning[]
  raw_args: string[]
  service_args: string
}

export interface GameFilterSettings {
  mode: 'disabled' | 'all' | 'tcp' | 'udp'
  tcp_range: string
  udp_range: string
}

export interface IpsetSettings {
  mode: 'loaded' | 'none' | 'any'
  line_count: number
  has_backup: boolean
}

export interface FakeBinInfo {
  name: string
  file_name: string
  size_bytes: number
  sha256: string
}

export interface ActiveFakesInfo {
  current_discord_fake: string | null
  current_game_fake: string | null
  available_bins: FakeBinInfo[]
}

export interface YoutubeWsSettings {
  mode: 'disabled' | 'ws-disorder' | 'ws-disorder2' | 'ws-fake'
}

export interface AllSettingsResponse {
  game_filter: GameFilterSettings
  youtube_ws: YoutubeWsSettings
  ipset: IpsetSettings
  fakes: ActiveFakesInfo
}

export interface DiagnosticCheckItem {
  id: string
  name: string
  status: 'ok' | 'warn' | 'error'
  message: string
  detail: string | null
  can_auto_fix: boolean
  fix_action: string | null
}

export interface SystemDiagnosticsReport {
  checked_at: string
  zapret_root: string
  checks: DiagnosticCheckItem[]
}

export type ProbeVerdict =
  | 'OK'
  | 'TSPU_16KB_FREEZE'
  | 'DPI_SNI_RST'
  | 'DPI_SNI_DROP'
  | 'IP_BLACKHOLE'
  | 'IP_RST'
  | 'DNS_HIJACK_OR_MITM'
  | 'GEO_BLOCK'
  | 'TIMEOUT'
  | 'ERROR'

export interface EndpointProbeResult {
  name: string
  category: string
  url: string
  host: string
  resolved_ip: string | null
  verdict: ProbeVerdict
  http_status: number | null
  dns_ms: number | null
  tcp_ms: number | null
  tls_ms: number | null
  ttfb_ms: number | null
  total_ms: number | null
  bytes_read: number
  detail: string
}

export interface Dpi16KbProtoLine {
  protocol: string
  code: string
  up_bytes: number
  down_bytes: number
  time_sec: number
  status: 'OK' | 'LIKELY_BLOCKED' | 'FAIL' | 'UNSUPPORTED'
}

export interface Dpi16KbTargetResult {
  id: string
  provider: string
  country: string
  host: string
  lines: Dpi16KbProtoLine[]
  warned: boolean
}

export interface TracertHop {
  hop: number
  rtt_ms: number | null
  ip: string | null
  timed_out: boolean
}

export interface TtlEstimate {
  target_host: string
  hops: TracertHop[]
  estimated_tspu_hop: number | null
  recommended_ttl_range: string
  ttl6_assessment: string
}

export interface StunProbeResult {
  server: string
  ok: boolean
  rtt_ms: number | null
  mapped_addr: string | null
  detail: string
}

export interface QuicProbeResult {
  host: string
  ok: boolean
  rtt_ms: number | null
  detail: string
}

export interface DiscordVoiceProbe {
  tcp_endpoints: EndpointProbeResult[]
  stun_probes: StunProbeResult[]
  quic_probes: QuicProbeResult[]
  voice_ready: boolean
  summary: string
}

export interface TspuLabReport {
  mode_label: string
  ran_at: string
  endpoints: EndpointProbeResult[]
  dpi_16kb: Dpi16KbTargetResult[]
  dpi_16kb_blocked_count: number
  ttl_estimate: TtlEstimate | null
  discord_voice: DiscordVoiceProbe
}

export type PoolDiagnosis = 'OK' | 'TSPU_DPI' | 'IP_BANNED' | 'GEO_BLOCKED' | 'ERROR'

export interface IpPoolProbeResult {
  provider: string
  target: string
  host_header: string | null
  resolved_ip: string | null
  icmp_ok: boolean
  icmp_ms: number | null
  tcp443_ok: boolean
  tcp443_ms: number | null
  neutral_sni_ok: boolean
  target_sni_ok: boolean
  payload_64kb_ok: boolean
  http_status: number | null
  diagnosis: PoolDiagnosis
  explanation: string
}

export interface IpPoolsReport {
  mode_label: string
  ran_at: string
  results: IpPoolProbeResult[]
  summary: {
    ok: number
    tspu_dpi: number
    ip_banned: number
    geo_blocked: number
    error: number
  }
}

export interface DnsSpoofResult {
  domain: string
  system_ips: string[]
  doh_cf_ips: string[]
  doh_google_ips: string[]
  spoofed: boolean
  reason: string
}

export interface SpeedProbeResult {
  label: string
  region: string
  url: string
  ok: boolean
  bytes: number
  duration_ms: number
  mbps: number
  detail: string
}

export interface PortMatrixItem {
  protocol: 'TCP' | 'UDP'
  port: number
  label: string
  target: string
  ok: boolean
  rtt_ms: number | null
  detail: string
}

export interface ExternalIpInfo {
  ip: string | null
  isp: string | null
  asn: string | null
  country: string | null
  city: string | null
}

export interface NetworkRestrictionsReport {
  ran_at: string
  external_ip: ExternalIpInfo
  dns_spoof: DnsSpoofResult[]
  dns_protocols: {
    udp53_cf_ok: boolean
    udp53_google_ok: boolean
    dot853_ok: boolean
    doh443_ok: boolean
  }
  mtu: {
    max_payload_bytes: number | null
    estimated_mtu: number | null
    ipv6_reachable: boolean
    warning: string | null
  }
  speed_tests: SpeedProbeResult[]
  throttling_detected: boolean
  throttling_note: string
  port_matrix: PortMatrixItem[]
}

export interface AbCompareResult<T> {
  without_zapret: T
  with_zapret: T
  strategy_name: string | null
}

export type SmartPickerPreset = 'discord_dbd_aws' | 'balanced' | 'discord' | 'youtube'

export interface SmartPickerRequest {
  preset: SmartPickerPreset
  configs: string[] // empty = all
  run_baseline: boolean
  deep_top_n: number
  auto_tune_udp_fake: boolean
  switch_ipset_any: boolean
}

export interface SubsystemScores {
  discord_web: number
  discord_voice: number
  dbd_aws: number
  youtube: number
  anti_tspu: number
  cloudflare: number
}

export interface SmartPickerConfigScore {
  file_name: string
  stage: 'baseline' | 'screening' | 'deep' | 'failed'
  total_score: number
  subsystems: SubsystemScores
  median_latency_ms: number | null
  dpi_16kb_ok: number
  dpi_16kb_total: number
  discord_voice_ok: boolean
  dbd_aws_ok: number
  dbd_aws_total: number
  youtube_ok: number
  youtube_total: number
  notes: string[]
  endpoints: EndpointProbeResult[]
  voice_probe: DiscordVoiceProbe | null
  warnings: ValidationWarning[]
}

export interface FakeTuneCandidate {
  bin_name: string
  stun_ok: number
  stun_total: number
  quic_ok: number
  quic_total: number
  avg_rtt_ms: number | null
  selected: boolean
}

export interface SmartPickerResult {
  run_id: string
  ran_at: string
  preset: SmartPickerPreset
  baseline: SmartPickerConfigScore | null
  results: SmartPickerConfigScore[]
  winner: SmartPickerConfigScore | null
  winner_reason: string
  fake_tune_results: FakeTuneCandidate[]
  recommended_discord_fake: string | null
  saved_report_path: string | null
}

export interface ZapretUpdateConfig {
  auto_check_on_startup: boolean
  auto_install: boolean
}

export interface ZapretUpdateInfo {
  local_version: string
  latest_version: string | null
  update_available: boolean
  release_name: string | null
  published_at: string | null
  release_url: string
  changelog: string | null
  asset_name: string | null
  asset_size_bytes: number | null
  download_url: string | null
  checked_at: string
  error: string | null
  config: ZapretUpdateConfig
}

export type WsEvent =
  | { type: 'log'; level: 'info' | 'warn' | 'error' | 'ok'; message: string; ts: string }
  | { type: 'status'; status: ZapretStatus }
  | {
      type: 'smart_picker_progress'
      stage: string
      current: number
      total: number
      config_name: string | null
      message: string
    }
  | { type: 'smart_picker_partial'; item: SmartPickerConfigScore }
  | { type: 'smart_picker_done'; result: SmartPickerResult }
  | { type: 'smart_picker_error'; message: string }
  | { type: 'lab_progress'; task: string; step: string; percent: number }
  | { type: 'update_available'; info: ZapretUpdateInfo }
  | { type: 'update_progress'; stage: string; percent: number; message: string }
  | { type: 'update_done'; info: ZapretUpdateInfo; message: string }
  | { type: 'update_error'; message: string }
