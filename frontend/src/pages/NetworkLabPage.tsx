import React, { useState } from 'react'
import { Activity, Globe, Network, Play, ShieldAlert, Square } from 'lucide-react'
import { api } from '../api/client'
import type {
  AbCompareResult,
  IpPoolsReport,
  NetworkRestrictionsReport,
  TspuLabReport,
} from '../api/types'
import { PoolDiagnosisBadge, VerdictBadge } from '../components/StatusBadges'

type LabTab = 'tspu' | 'ip_pools' | 'restrictions'

interface NetworkLabPageProps {
  labProgress: { task: string; step: string; percent: number } | null
  onClearLabProgress: () => void
}

function isAbResult<T>(val: T | AbCompareResult<T>): val is AbCompareResult<T> {
  return typeof val === 'object' && val !== null && 'without_zapret' in val && 'with_zapret' in val
}

export const NetworkLabPage: React.FC<NetworkLabPageProps> = ({
  labProgress,
  onClearLabProgress,
}) => {
  const [tab, setTab] = useState<LabTab>('tspu')
  const [abCompare, setAbCompare] = useState(false)
  const [running, setRunning] = useState(false)
  const [cancelling, setCancelling] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const [custom16KbHost, setCustom16KbHost] = useState('')
  const [ttlTarget, setTtlTarget] = useState('discord.com')
  const [tspuSingle, setTspuSingle] = useState<TspuLabReport | null>(null)
  const [tspuAb, setTspuAb] = useState<AbCompareResult<TspuLabReport> | null>(null)

  const [customPoolTargets, setCustomPoolTargets] = useState('')
  const [sampleAmazon, setSampleAmazon] = useState(true)
  const [sampleCloudflare, setSampleCloudflare] = useState(true)
  const [poolsSingle, setPoolsSingle] = useState<IpPoolsReport | null>(null)
  const [poolsAb, setPoolsAb] = useState<AbCompareResult<IpPoolsReport> | null>(null)

  const [restrictions, setRestrictions] = useState<NetworkRestrictionsReport | null>(null)

  const runCurrentTab = async () => {
    setError(null)
    onClearLabProgress()
    setCancelling(false)
    setRunning(true)
    try {
      if (tab === 'tspu') {
        const res = await api.runTspuLab({
          custom_16kb_host: custom16KbHost.trim() || undefined,
          ttl_target: ttlTarget.trim() || 'discord.com',
          ab_compare: abCompare,
        })
        if (isAbResult(res)) {
          setTspuAb(res)
          setTspuSingle(res.with_zapret)
        } else {
          setTspuSingle(res)
          setTspuAb(null)
        }
      } else if (tab === 'ip_pools') {
        const targets = customPoolTargets
          .split(/[\n,;]+/)
          .map((x) => x.trim())
          .filter(Boolean)
        const res = await api.runIpPoolsLab({
          custom_targets: targets,
          sample_amazon_ipset: sampleAmazon,
          sample_cloudflare_ipset: sampleCloudflare,
          ab_compare: abCompare,
        })
        if (isAbResult(res)) {
          setPoolsAb(res)
          setPoolsSingle(res.with_zapret)
        } else {
          setPoolsSingle(res)
          setPoolsAb(null)
        }
      } else {
        const res = await api.runRestrictionsLab()
        setRestrictions(res)
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setCancelling(false)
      setRunning(false)
    }
  }

  const handleCancel = async () => {
    setCancelling(true)
    try {
      await api.cancelLab()
    } catch {
      setCancelling(false)
    }
  }

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div className="space-y-1">
          <h1 className="text-2xl font-medium tracking-[-0.015em] text-text">
            Лаборатория ТСПУ и IP-пулов
          </h1>
          <p className="text-sm text-secondary">
            Раздельная диагностика DPI/ТСПУ, банов IP-подсетей, геоблоков и ограничений канала
          </p>
        </div>

        <div className="flex items-center gap-3">
          {tab !== 'restrictions' && (
            <label className="flex h-9 cursor-pointer items-center gap-2 rounded-lg border border-border bg-surface px-3 text-xs text-secondary hover:text-text">
              <input
                type="checkbox"
                checked={abCompare}
                disabled={running}
                onChange={(e) => setAbCompare(e.target.checked)}
                className="accent-accent"
              />
              <span>A/B сравнение (Без Zapret vs С Zapret)</span>
            </label>
          )}
          {running ? (
            <button onClick={handleCancel} disabled={cancelling} className="btn-danger">
              <Square className="h-4 w-4" strokeWidth={1.5} />
              <span>{cancelling ? 'Остановка...' : 'Остановить'}</span>
            </button>
          ) : (
            <button onClick={runCurrentTab} className="btn-primary">
              <Play className="h-4 w-4" strokeWidth={1.5} />
              <span>Запустить тест</span>
            </button>
          )}
        </div>
      </div>

      {/* Subtabs */}
      <div className="flex flex-wrap gap-2 border-b border-border pb-3">
        {[
          { id: 'tspu' as const, label: 'ТСПУ / DPI (16–20 КБ, SNI, TTL, STUN)', icon: ShieldAlert },
          { id: 'ip_pools' as const, label: 'Бан IP-пулов (AWS, CF, DBD, Discord)', icon: Network },
          { id: 'restrictions' as const, label: 'Сетевые ограничения (DNS, MTU, Шейпинг)', icon: Globe },
        ].map((item) => {
          const Icon = item.icon
          const active = tab === item.id
          return (
            <button
              key={item.id}
              onClick={() => setTab(item.id)}
              className={`inline-flex h-9 items-center gap-2 rounded-lg border px-3 text-xs font-medium transition-colors duration-150 ${
                active
                  ? 'border-border-strong bg-elevated text-text shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
                  : 'border-transparent bg-transparent text-secondary hover:bg-surface hover:text-text'
              }`}
            >
              <Icon className="h-4 w-4 text-muted" strokeWidth={1.5} />
              <span>{item.label}</span>
            </button>
          )
        })}
      </div>

      {running && labProgress && (
        <div className="card space-y-2 border-border-strong">
          <div className="flex items-center justify-between text-xs">
            <span className="font-medium text-text">{labProgress.step}</span>
            <span className="font-mono tabular-nums text-secondary">{labProgress.percent}%</span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-bg">
            <div
              className="h-full bg-accent transition-[width] duration-300 ease-out"
              style={{ width: `${labProgress.percent}%` }}
            />
          </div>
        </div>
      )}

      {error && (
        <div className="card border-err/30 bg-err/10 text-sm text-err">{error}</div>
      )}

      {/* TAB 1: TSPU */}
      {tab === 'tspu' && (
        <div className="space-y-6">
          <div className="card flex flex-wrap items-end gap-4">
            <div className="min-w-[220px] flex-1">
              <label className="mb-1.5 block text-xs text-muted">
                Цель для оценки TTL до ТСПУ
              </label>
              <input
                value={ttlTarget}
                onChange={(e) => setTtlTarget(e.target.value)}
                placeholder="discord.com"
                className="input font-mono text-xs"
              />
            </div>
            <div className="min-w-[220px] flex-1">
              <label className="mb-1.5 block text-xs text-muted">
                Свой хост для теста 16–20 КБ (опционально)
              </label>
              <input
                value={custom16KbHost}
                onChange={(e) => setCustom16KbHost(e.target.value)}
                placeholder="cdn.discordapp.com"
                className="input font-mono text-xs"
              />
            </div>
          </div>

          {tspuAb && (
            <div className="card-elevated space-y-2 text-xs">
              <div className="font-medium text-text">
                A/B сравнение (стратегия: {tspuAb.strategy_name ?? 'текущая'})
              </div>
              <div className="grid grid-cols-1 gap-3 font-mono tabular-nums sm:grid-cols-3">
                <div className="text-secondary">
                  Цели OK: {tspuAb.without_zapret.endpoints.filter((e) => e.verdict === 'OK').length} →{' '}
                  <span className="text-ok">
                    {tspuAb.with_zapret.endpoints.filter((e) => e.verdict === 'OK').length}
                  </span>{' '}
                  / {tspuAb.with_zapret.endpoints.length}
                </div>
                <div className="text-secondary">
                  16–20 КБ блок: {tspuAb.without_zapret.dpi_16kb_blocked_count} →{' '}
                  <span className="text-ok">{tspuAb.with_zapret.dpi_16kb_blocked_count}</span>
                </div>
                <div className="text-secondary">
                  Discord Voice: {tspuAb.without_zapret.discord_voice.voice_ready ? 'OK' : 'FAIL'} →{' '}
                  <span
                    className={
                      tspuAb.with_zapret.discord_voice.voice_ready ? 'text-ok' : 'text-err'
                    }
                  >
                    {tspuAb.with_zapret.discord_voice.voice_ready ? 'OK' : 'FAIL'}
                  </span>
                </div>
              </div>
            </div>
          )}

          {tspuSingle && (
            <>
              <div className="card overflow-hidden p-0">
                <div className="border-b border-border px-5 py-3.5 text-sm font-medium text-text">
                  Классификатор блокировок (Discord, DBD, AWS, YouTube, Cloudflare)
                </div>
                <div className="overflow-x-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="border-b border-border bg-bg/50 text-muted">
                      <tr>
                        <th className="px-4 py-2.5 font-normal">Сервис</th>
                        <th className="px-3 py-2.5 font-normal">Хост / IP</th>
                        <th className="px-3 py-2.5 font-normal">Вердикт</th>
                        <th className="px-3 py-2.5 text-right font-normal">TCP</th>
                        <th className="px-3 py-2.5 text-right font-normal">TLS</th>
                        <th className="px-3 py-2.5 text-right font-normal">Байт</th>
                        <th className="px-4 py-2.5 font-normal">Детали</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border">
                      {tspuSingle.endpoints.map((ep) => (
                        <tr key={ep.name} className="hover:bg-elevated/60">
                          <td className="px-4 py-2.5 font-medium text-text">{ep.name}</td>
                          <td className="px-3 py-2.5 font-mono text-secondary">
                            {ep.host} {ep.resolved_ip ? `(${ep.resolved_ip})` : ''}
                          </td>
                          <td className="px-3 py-2.5">
                            <VerdictBadge verdict={ep.verdict} />
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                            {ep.tcp_ms?.toFixed(0) ?? '—'} ms
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                            {ep.tls_ms?.toFixed(0) ?? '—'} ms
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                            {ep.bytes_read}
                          </td>
                          <td
                            className="max-w-xs truncate px-4 py-2.5 text-muted"
                            title={ep.detail}
                          >
                            {ep.detail}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
                {tspuSingle.ttl_estimate && (
                  <div className="card space-y-3">
                    <div className="flex items-center justify-between gap-2">
                      <h3 className="text-sm font-medium text-text">
                        Дистанция до ТСПУ (TTL): {tspuSingle.ttl_estimate.target_host}
                      </h3>
                      <span className="status-pill font-mono text-accent">
                        {tspuSingle.ttl_estimate.recommended_ttl_range}
                      </span>
                    </div>
                    <p className="text-xs text-secondary">
                      {tspuSingle.ttl_estimate.ttl6_assessment}
                    </p>
                    <div className="max-h-44 space-y-0.5 overflow-y-auto rounded-lg border border-border bg-bg p-3 font-mono text-xs">
                      {tspuSingle.ttl_estimate.hops.map((h) => (
                        <div key={h.hop} className="flex justify-between py-0.5">
                          <span className="text-muted">Hop {h.hop.toString().padStart(2, '0')}</span>
                          <span className="text-text">{h.ip ?? '*'}</span>
                          <span className="tabular-nums text-secondary">
                            {h.timed_out ? 'timeout' : `${h.rtt_ms?.toFixed(0) ?? '?'} ms`}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                <div className="card space-y-3">
                  <div className="flex items-center justify-between">
                    <h3 className="text-sm font-medium text-text">
                      Discord Voice, STUN (UDP) и QUIC
                    </h3>
                    <span className="status-pill">
                      <span
                        className={`status-dot ${
                          tspuSingle.discord_voice.voice_ready ? 'bg-ok' : 'bg-warn'
                        }`}
                      />
                      <span>
                        {tspuSingle.discord_voice.voice_ready ? 'Voice Ready' : 'Проблемы UDP'}
                      </span>
                    </span>
                  </div>
                  <p className="text-xs text-secondary">{tspuSingle.discord_voice.summary}</p>
                  <div className="space-y-2 font-mono text-xs">
                    {tspuSingle.discord_voice.stun_probes.map((s) => (
                      <div
                        key={s.server}
                        className="flex justify-between rounded-lg border border-border bg-bg px-3 py-2"
                      >
                        <span className="text-secondary">STUN {s.server}</span>
                        <span className={s.ok ? 'text-ok' : 'text-err'}>
                          {s.ok ? `OK (${s.rtt_ms?.toFixed(0)} ms) → ${s.mapped_addr}` : s.detail}
                        </span>
                      </div>
                    ))}
                    {tspuSingle.discord_voice.quic_probes.map((q) => (
                      <div
                        key={q.host}
                        className="flex justify-between rounded-lg border border-border bg-bg px-3 py-2"
                      >
                        <span className="text-secondary">QUIC UDP/443 {q.host}</span>
                        <span className={q.ok ? 'text-ok' : 'text-warn'}>
                          {q.ok ? `OK (${q.rtt_ms?.toFixed(0)} ms)` : q.detail}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              </div>

              <div className="card overflow-hidden p-0">
                <div className="flex items-center justify-between border-b border-border px-5 py-3.5 text-sm font-medium text-text">
                  <span>Тест ТСПУ TCP 16–20 КБ Freeze</span>
                  <span className="font-mono text-xs tabular-nums text-secondary">
                    Блокировок: {tspuSingle.dpi_16kb_blocked_count} / {tspuSingle.dpi_16kb.length}
                  </span>
                </div>
                <div className="overflow-x-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="border-b border-border bg-bg/50 text-muted">
                      <tr>
                        <th className="px-4 py-2.5 font-normal">Цель (Провайдер)</th>
                        <th className="px-3 py-2.5 font-normal">HTTP/1.1</th>
                        <th className="px-3 py-2.5 font-normal">TLS 1.2</th>
                        <th className="px-4 py-2.5 font-normal">TLS 1.3</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border font-mono">
                      {tspuSingle.dpi_16kb.map((t) => (
                        <tr key={t.id} className="hover:bg-elevated/60">
                          <td className="px-4 py-2.5 font-sans">
                            <span className="font-medium text-text">{t.id}</span>{' '}
                            <span className="text-muted">({t.provider})</span>
                          </td>
                          {['HTTP', 'TLS1.2', 'TLS1.3'].map((proto) => {
                            const line = t.lines.find((l) => l.protocol === proto)
                            if (!line) {
                              return (
                                <td key={proto} className="px-3 py-2.5 text-muted">
                                  —
                                </td>
                              )
                            }
                            const cls =
                              line.status === 'OK'
                                ? 'text-ok'
                                : line.status === 'LIKELY_BLOCKED'
                                  ? 'text-warn'
                                  : line.status === 'UNSUPPORTED'
                                    ? 'text-muted'
                                    : 'text-err'
                            return (
                              <td key={proto} className={`px-3 py-2.5 tabular-nums ${cls}`}>
                                {line.status} ({Math.round(line.down_bytes / 1024)} КБ,{' '}
                                {line.time_sec.toFixed(1)} с)
                              </td>
                            )
                          })}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </>
          )}
        </div>
      )}

      {/* TAB 2: IP POOLS */}
      {tab === 'ip_pools' && (
        <div className="space-y-6">
          <div className="card space-y-4">
            <div className="flex flex-wrap items-center gap-5 text-xs text-secondary">
              <label className="flex cursor-pointer items-center gap-2 hover:text-text">
                <input
                  type="checkbox"
                  checked={sampleAmazon}
                  onChange={(e) => setSampleAmazon(e.target.checked)}
                  className="accent-accent"
                />
                <span>Выборка IP из lists\ipset-amazon.txt</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2 hover:text-text">
                <input
                  type="checkbox"
                  checked={sampleCloudflare}
                  onChange={(e) => setSampleCloudflare(e.target.checked)}
                  className="accent-accent"
                />
                <span>Выборка IP из lists\ipset-cloudflare.txt</span>
              </label>
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">
                Дополнительные IP / CIDR / домены для проверки
              </label>
              <textarea
                rows={2}
                value={customPoolTargets}
                onChange={(e) => setCustomPoolTargets(e.target.value)}
                placeholder="104.16.132.229, gamelift.eu-central-1.amazonaws.com"
                className="textarea-input font-mono"
              />
            </div>
          </div>

          {poolsAb && (
            <div className="card-elevated font-mono text-xs tabular-nums text-secondary">
              A/B IP-пулы ({poolsAb.strategy_name ?? 'текущая'}): OK{' '}
              {poolsAb.without_zapret.summary.ok} →{' '}
              <span className="text-ok">{poolsAb.with_zapret.summary.ok}</span> | ТСПУ DPI{' '}
              {poolsAb.without_zapret.summary.tspu_dpi} → {poolsAb.with_zapret.summary.tspu_dpi} |
              IP Бан <span className="text-err">{poolsAb.with_zapret.summary.ip_banned}</span>
            </div>
          )}

          {poolsSingle && (
            <>
              <div className="grid grid-cols-2 gap-4 sm:grid-cols-4">
                <div className="card space-y-2">
                  <div className="text-xs text-muted">Доступно</div>
                  <div className="font-mono text-2xl font-medium leading-none tabular-nums text-ok">
                    {poolsSingle.summary.ok}
                  </div>
                </div>
                <div className="card space-y-2">
                  <div className="text-xs text-muted">Режет ТСПУ (чинится Zapret)</div>
                  <div className="font-mono text-2xl font-medium leading-none tabular-nums text-warn">
                    {poolsSingle.summary.tspu_dpi}
                  </div>
                </div>
                <div className="card space-y-2">
                  <div className="text-xs text-muted">Бан IP-пула (нужен VPN)</div>
                  <div className="font-mono text-2xl font-medium leading-none tabular-nums text-err">
                    {poolsSingle.summary.ip_banned}
                  </div>
                </div>
                <div className="card space-y-2">
                  <div className="text-xs text-muted">Геоблок 403/451</div>
                  <div className="font-mono text-2xl font-medium leading-none tabular-nums text-geo">
                    {poolsSingle.summary.geo_blocked}
                  </div>
                </div>
              </div>

              <div className="card overflow-hidden p-0">
                <div className="overflow-x-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="border-b border-border bg-bg/50 text-muted">
                      <tr>
                        <th className="px-4 py-2.5 font-normal">Провайдер</th>
                        <th className="px-3 py-2.5 font-normal">Цель / IP</th>
                        <th className="px-3 py-2.5 text-right font-normal">ICMP</th>
                        <th className="px-3 py-2.5 text-right font-normal">TCP 443</th>
                        <th className="px-3 py-2.5 font-normal">SNI (нейтр / цел)</th>
                        <th className="px-3 py-2.5 font-normal">64 КБ</th>
                        <th className="px-4 py-2.5 font-normal">Диагноз</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border">
                      {poolsSingle.results.map((r, i) => (
                        <tr key={`${r.target}-${i}`} className="hover:bg-elevated/60">
                          <td className="px-4 py-2.5 font-medium text-text">{r.provider}</td>
                          <td className="px-3 py-2.5 font-mono text-secondary">
                            {r.target}{' '}
                            {r.resolved_ip && r.resolved_ip !== r.target
                              ? `(${r.resolved_ip})`
                              : ''}
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                            {r.icmp_ok ? `${r.icmp_ms?.toFixed(0)} ms` : 'fail'}
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                            {r.tcp443_ok ? `${r.tcp443_ms?.toFixed(0)} ms` : 'fail'}
                          </td>
                          <td className="px-3 py-2.5 font-mono text-secondary">
                            {r.neutral_sni_ok ? 'OK' : 'FAIL'} / {r.target_sni_ok ? 'OK' : 'FAIL'}
                          </td>
                          <td className="px-3 py-2.5 font-mono text-secondary">
                            {r.payload_64kb_ok ? 'OK' : 'FAIL'}
                          </td>
                          <td className="px-4 py-2.5 space-y-1">
                            <PoolDiagnosisBadge diagnosis={r.diagnosis} />
                            <div className="text-xs text-muted">{r.explanation}</div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </>
          )}
        </div>
      )}

      {/* TAB 3: NETWORK RESTRICTIONS */}
      {tab === 'restrictions' && restrictions && (
        <div className="space-y-6">
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <div className="card space-y-1.5">
              <div className="text-xs text-muted">Внешний IP и провайдер</div>
              <div className="font-mono text-lg font-medium text-text">
                {restrictions.external_ip.ip ?? 'Не определён'}
              </div>
              <div className="text-xs text-secondary">
                {restrictions.external_ip.isp ?? '—'} · {restrictions.external_ip.asn ?? ''}
              </div>
              <div className="text-xs text-muted">
                {restrictions.external_ip.country ?? ''} {restrictions.external_ip.city ?? ''}
              </div>
            </div>

            <div className="card space-y-2">
              <div className="text-xs text-muted">DNS-протоколы</div>
              <div className="grid grid-cols-2 gap-1.5 font-mono text-xs">
                <span className="text-secondary">
                  UDP/53 CF:{' '}
                  <span className={restrictions.dns_protocols.udp53_cf_ok ? 'text-ok' : 'text-err'}>
                    {restrictions.dns_protocols.udp53_cf_ok ? 'OK' : 'BLOCK'}
                  </span>
                </span>
                <span className="text-secondary">
                  UDP/53 Google:{' '}
                  <span
                    className={
                      restrictions.dns_protocols.udp53_google_ok ? 'text-ok' : 'text-err'
                    }
                  >
                    {restrictions.dns_protocols.udp53_google_ok ? 'OK' : 'BLOCK'}
                  </span>
                </span>
                <span className="text-secondary">
                  DoT/853:{' '}
                  <span className={restrictions.dns_protocols.dot853_ok ? 'text-ok' : 'text-err'}>
                    {restrictions.dns_protocols.dot853_ok ? 'OK' : 'BLOCK'}
                  </span>
                </span>
                <span className="text-secondary">
                  DoH/443:{' '}
                  <span className={restrictions.dns_protocols.doh443_ok ? 'text-ok' : 'text-err'}>
                    {restrictions.dns_protocols.doh443_ok ? 'OK' : 'BLOCK'}
                  </span>
                </span>
              </div>
            </div>

            <div className="card space-y-1.5">
              <div className="text-xs text-muted">Path MTU и IPv6</div>
              <div className="font-mono text-lg font-medium tabular-nums text-text">
                MTU {restrictions.mtu.estimated_mtu ?? '—'}
              </div>
              <div className="text-xs text-secondary">
                IPv6:{' '}
                <span className={restrictions.mtu.ipv6_reachable ? 'text-warn' : 'text-ok'}>
                  {restrictions.mtu.ipv6_reachable ? 'Активен' : 'Выключен'}
                </span>
              </div>
              {restrictions.mtu.warning && (
                <div className="text-xs text-warn">{restrictions.mtu.warning}</div>
              )}
            </div>
          </div>

          <div className="card overflow-hidden p-0">
            <div className="border-b border-border px-5 py-3.5 text-sm font-medium text-text">
              Проверка подмены DNS (Системный DNS vs DoH 1.1.1.1 / 8.8.8.8)
            </div>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-border bg-bg/50 text-muted">
                  <tr>
                    <th className="px-4 py-2.5 font-normal">Домен</th>
                    <th className="px-3 py-2.5 font-normal">Системный DNS</th>
                    <th className="px-3 py-2.5 font-normal">DoH Cloudflare / Google</th>
                    <th className="px-4 py-2.5 font-normal">Статус</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-border font-mono">
                  {restrictions.dns_spoof.map((d) => (
                    <tr key={d.domain}>
                      <td className="px-4 py-2.5 font-medium text-text">{d.domain}</td>
                      <td className="px-3 py-2.5 text-secondary">
                        {d.system_ips.join(', ') || '—'}
                      </td>
                      <td className="px-3 py-2.5 text-secondary">
                        {(d.doh_cf_ips.length ? d.doh_cf_ips : d.doh_google_ips).join(', ') || '—'}
                      </td>
                      <td className="px-4 py-2.5 font-sans">
                        <span
                          className={
                            d.spoofed
                              ? 'font-medium text-err'
                              : d.reason.includes('Отличаются')
                                ? 'text-warn'
                                : 'text-ok'
                          }
                        >
                          {d.spoofed ? `Подмена: ${d.reason}` : d.reason}
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
            <div className="card space-y-3">
              <div className="flex items-center justify-between">
                <h3 className="text-sm font-medium text-text">Тест шейпинга скорости (1 МБ)</h3>
                <Activity className="h-4 w-4 text-muted" strokeWidth={1.5} />
              </div>
              <div className="text-xs text-secondary">{restrictions.throttling_note}</div>
              <div className="space-y-2.5">
                {restrictions.speed_tests.map((s) => (
                  <div key={s.label} className="space-y-1">
                    <div className="flex justify-between font-mono text-xs tabular-nums">
                      <span className="text-secondary">
                        {s.label} ({s.region})
                      </span>
                      <span className={s.ok ? 'text-text' : 'text-err'}>
                        {s.ok
                          ? `${s.mbps.toFixed(1)} Mbps (${s.duration_ms.toFixed(0)} ms)`
                          : s.detail}
                      </span>
                    </div>
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-bg">
                      <div
                        className={`h-full rounded-full ${s.ok ? 'bg-accent' : 'bg-err'}`}
                        style={{ width: `${Math.min(100, (s.mbps / 100) * 100)}%` }}
                      />
                    </div>
                  </div>
                ))}
              </div>
            </div>

            <div className="card space-y-3">
              <h3 className="text-sm font-medium text-text">Матрица портов и протоколов</h3>
              <div className="grid grid-cols-1 gap-2 font-mono text-xs sm:grid-cols-2">
                {restrictions.port_matrix.map((p) => (
                  <div
                    key={`${p.protocol}-${p.port}`}
                    className="flex items-center justify-between rounded-lg border border-border bg-bg px-3 py-2"
                  >
                    <span className="text-text">
                      {p.protocol}/{p.port} <span className="text-muted">{p.label}</span>
                    </span>
                    <span className={`tabular-nums ${p.ok ? 'text-ok' : 'text-err'}`}>
                      {p.ok ? (p.rtt_ms !== null ? `${p.rtt_ms.toFixed(0)} ms` : 'OK') : 'BLOCK'}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
