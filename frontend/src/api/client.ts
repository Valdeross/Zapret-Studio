import type {
  AbCompareResult,
  AllSettingsResponse,
  IpPoolsReport,
  NetworkRestrictionsReport,
  SmartPickerRequest,
  SmartPickerResult,
  StrategyInfo,
  SystemDiagnosticsReport,
  TspuLabReport,
  WsEvent,
  ZapretStatus,
  ZapretUpdateConfig,
  ZapretUpdateInfo,
} from './types'

const TOKEN_KEY = 'zapret_studio_token'

export function getSessionToken(): string {
  const params = new URLSearchParams(window.location.search)
  const fromUrl = params.get('token')
  if (fromUrl) {
    try {
      localStorage.setItem(TOKEN_KEY, fromUrl)
    } catch {
      // ignore storage errors
    }
    sessionStorage.setItem(TOKEN_KEY, fromUrl)
    params.delete('token')
    const cleanUrl = `${window.location.pathname}${params.toString() ? `?${params.toString()}` : ''}`
    window.history.replaceState({}, '', cleanUrl)
    return fromUrl
  }
  const fromSession = sessionStorage.getItem(TOKEN_KEY)
  if (fromSession) return fromSession
  try {
    return localStorage.getItem(TOKEN_KEY) ?? ''
  } catch {
    return ''
  }
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const token = getSessionToken()
  const headers = new Headers(init?.headers)
  if (token) headers.set('X-Session-Token', token)
  if (init?.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }

  const res = await fetch(path, { ...init, headers })
  if (!res.ok) {
    let msg = `HTTP ${res.status}`
    const txt = await res.text().catch(() => '')
    if (txt) {
      try {
        const data = JSON.parse(txt)
        if (data?.error) {
          msg = data.error
        } else {
          msg = txt
        }
      } catch {
        msg = txt
      }
    }
    throw new Error(msg)
  }
  return res.json() as Promise<T>
}

export const api = {
  getStatus: () => apiFetch<ZapretStatus>('/api/status'),
  relaunchElevated: () => apiFetch<{ ok: boolean }>('/api/system/elevate', { method: 'POST' }),
  exitApp: () => apiFetch<{ ok: boolean }>('/api/system/exit', { method: 'POST' }),

  getStrategies: () => apiFetch<StrategyInfo[]>('/api/strategies'),
  applyStrategy: (file_name: string, mode: 'service' | 'standalone') =>
    apiFetch<ZapretStatus>('/api/strategies/apply', {
      method: 'POST',
      body: JSON.stringify({ file_name, mode }),
    }),
  stopZapret: () => apiFetch<ZapretStatus>('/api/strategies/stop', { method: 'POST' }),
  removeService: () => apiFetch<ZapretStatus>('/api/strategies/remove-service', { method: 'POST' }),
  createCustomStrategy: (payload: {
    base_file: string
    new_name: string
    discord_ttl: number | null
    discord_repeats: number | null
    tcp_repeats: number | null
    tcp_fooling: string | null
    use_active_discord_fake: boolean
  }) =>
    apiFetch<StrategyInfo>('/api/strategies/create', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  getSettings: () => apiFetch<AllSettingsResponse>('/api/settings'),
  setGameFilter: (payload: { mode: string; tcp_range: string; udp_range: string }) =>
    apiFetch<AllSettingsResponse>('/api/settings/game-filter', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  setYoutubeWs: (mode: string) =>
    apiFetch<AllSettingsResponse>('/api/settings/youtube-ws', {
      method: 'POST',
      body: JSON.stringify({ mode }),
    }),
  setIpsetMode: (mode: 'loaded' | 'none' | 'any') =>
    apiFetch<AllSettingsResponse>('/api/settings/ipset', {
      method: 'POST',
      body: JSON.stringify({ mode }),
    }),
  updateIpsetFromGithub: () =>
    apiFetch<AllSettingsResponse>('/api/settings/ipset/update', { method: 'POST' }),
  replaceActiveFake: (target: 'discord' | 'game', source_file: string) =>
    apiFetch<AllSettingsResponse>('/api/settings/fakes', {
      method: 'POST',
      body: JSON.stringify({ target, source_file }),
    }),

  readListFile: (name: string) =>
    apiFetch<{ name: string; content: string }>(`/api/lists/${encodeURIComponent(name)}`),
  writeListFile: (name: string, content: string) =>
    apiFetch<{ name: string; saved: boolean }>(`/api/lists/${encodeURIComponent(name)}`, {
      method: 'PUT',
      body: JSON.stringify({ content }),
    }),

  runSystemDiagnostics: () =>
    apiFetch<SystemDiagnosticsReport>('/api/diagnostics/system', { method: 'POST' }),
  fixTcpTimestamps: () =>
    apiFetch<{ ok: boolean; message: string }>('/api/diagnostics/fix-timestamps', {
      method: 'POST',
    }),
  clearDiscordCache: () =>
    apiFetch<{ ok: boolean; cleared: string[]; message: string }>(
      '/api/diagnostics/clear-discord-cache',
      { method: 'POST' },
    ),

  startSmartPicker: (req: SmartPickerRequest) =>
    apiFetch<{ started: boolean }>('/api/smart-picker/start', {
      method: 'POST',
      body: JSON.stringify(req),
    }),
  cancelSmartPicker: () => apiFetch<{ cancelled: boolean }>('/api/smart-picker/cancel', { method: 'POST' }),
  getSmartPickerLast: () => apiFetch<SmartPickerResult | null>('/api/smart-picker/last'),
  getSmartPickerHistory: () =>
    apiFetch<{ files: { name: string; modified: string; size_bytes: number }[] }>(
      '/api/smart-picker/history',
    ),
  readReportFile: (name: string) =>
    apiFetch<{ name: string; content: string }>(
      `/api/smart-picker/history/${encodeURIComponent(name)}`,
    ),

  runTspuLab: (payload: { custom_16kb_host?: string; ttl_target?: string; ab_compare?: boolean }) =>
    apiFetch<TspuLabReport | AbCompareResult<TspuLabReport>>('/api/lab/tspu', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  runIpPoolsLab: (payload: {
    custom_targets?: string[]
    sample_amazon_ipset?: boolean
    sample_cloudflare_ipset?: boolean
    ab_compare?: boolean
  }) =>
    apiFetch<IpPoolsReport | AbCompareResult<IpPoolsReport>>('/api/lab/ip-pools', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  runRestrictionsLab: () =>
    apiFetch<NetworkRestrictionsReport>('/api/lab/restrictions', { method: 'POST' }),
  cancelLab: () => apiFetch<{ cancelled: boolean }>('/api/lab/cancel', { method: 'POST' }),

  getUpdaterStatus: () => apiFetch<ZapretUpdateInfo>('/api/updater/status'),
  checkUpdates: () => apiFetch<ZapretUpdateInfo>('/api/updater/check', { method: 'POST' }),
  setUpdaterConfig: (cfg: ZapretUpdateConfig) =>
    apiFetch<ZapretUpdateInfo>('/api/updater/config', {
      method: 'POST',
      body: JSON.stringify(cfg),
    }),
  installUpdate: () => apiFetch<{ started: boolean }>('/api/updater/install', { method: 'POST' }),
}

export function subscribeEvents(onEvent: (ev: WsEvent) => void): () => void {
  let closed = false
  let ws: WebSocket | null = null
  let retryTimer: number | null = null

  const connect = () => {
    if (closed) return
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
    const token = encodeURIComponent(getSessionToken())
    ws = new WebSocket(`${proto}//${window.location.host}/ws/events?token=${token}`)
    ws.onmessage = (e) => {
      try {
        const parsed = JSON.parse(e.data) as WsEvent
        onEvent(parsed)
      } catch {
        // ignore malformed frames
      }
    }
    ws.onclose = () => {
      if (!closed) {
        retryTimer = window.setTimeout(connect, 1500)
      }
    }
    ws.onerror = () => {
      ws?.close()
    }
  }

  connect()
  return () => {
    closed = true
    if (retryTimer !== null) clearTimeout(retryTimer)
    ws?.close()
  }
}
