import React, { useMemo, useState } from 'react'
import {
  AlertTriangle,
  ChevronDown,
  ChevronRight,
  Crosshair,
  FileText,
  Play,
  ShieldCheck,
  Square,
} from 'lucide-react'
import type {
  SmartPickerConfigScore,
  SmartPickerPreset,
  SmartPickerRequest,
  SmartPickerResult,
  StrategyInfo,
} from '../api/types'
import { VerdictBadge } from '../components/StatusBadges'

interface SmartPickerPageProps {
  strategies: StrategyInfo[]
  running: boolean
  progress: {
    stage: string
    current: number
    total: number
    config_name: string | null
    message: string
  } | null
  partialResults: SmartPickerConfigScore[]
  result: SmartPickerResult | null
  logs: { level: string; message: string; ts: string }[]
  onStart: (req: SmartPickerRequest) => void
  onCancel: () => void
  onApplyWinner: (fileName: string, mode: 'service' | 'standalone') => void
}

const PRESETS: { id: SmartPickerPreset; label: string; desc: string }[] = [
  {
    id: 'discord_dbd_aws',
    label: 'Discord + Dead by Daylight + AWS',
    desc: 'Discord Web/Voice/STUN, BHVR/GameLift, AWS CloudFront и анти-ТСПУ 16–20 КБ',
  },
  {
    id: 'balanced',
    label: 'Сбалансированный',
    desc: 'Равные веса для Discord, YouTube, DBD/AWS, Cloudflare и ТСПУ 16–20 КБ',
  },
  {
    id: 'discord',
    label: 'Фокус на Discord',
    desc: 'Приоритет Gateway, discord.media, UDP STUN и QUIC',
  },
  {
    id: 'youtube',
    label: 'YouTube и видеопоток',
    desc: 'Загрузка payload YouTube/googlevideo, QUIC и обход 16–20 КБ freeze',
  },
]

export const SmartPickerPage: React.FC<SmartPickerPageProps> = ({
  strategies,
  running,
  progress,
  partialResults,
  result,
  logs,
  onStart,
  onCancel,
  onApplyWinner,
}) => {
  const [preset, setPreset] = useState<SmartPickerPreset>('discord_dbd_aws')
  const [selectAll, setSelectAll] = useState(true)
  const [selectedConfigs, setSelectedConfigs] = useState<string[]>([])
  const [runBaseline, setRunBaseline] = useState(true)
  const [deepTopNInput, setDeepTopNInput] = useState('5')
  const [autoTuneFake, setAutoTuneFake] = useState(true)
  const [switchIpsetAny, setSwitchIpsetAny] = useState(true)
  const [expandedRow, setExpandedRow] = useState<string | null>(null)
  const [showLogs, setShowLogs] = useState(false)

  const displayRows = useMemo(() => {
    if (result && !running) {
      return [...result.results].sort((a, b) => b.total_score - a.total_score)
    }
    return [...partialResults].sort((a, b) => b.total_score - a.total_score)
  }, [partialResults, result, running])

  const toggleConfig = (name: string) => {
    setSelectedConfigs((prev) =>
      prev.includes(name) ? prev.filter((x) => x !== name) : [...prev, name],
    )
  }

  const clampDeepTopN = (raw: string): number => {
    const parsed = parseInt(raw.trim(), 10)
    if (Number.isNaN(parsed)) return 5
    return Math.max(1, Math.min(15, parsed))
  }

  const handleRun = () => {
    const clamped = clampDeepTopN(deepTopNInput)
    setDeepTopNInput(String(clamped))
    onStart({
      preset,
      configs: selectAll ? [] : selectedConfigs,
      run_baseline: runBaseline,
      deep_top_n: clamped,
      auto_tune_udp_fake: autoTuneFake,
      switch_ipset_any: switchIpsetAny,
    })
  }

  const pct =
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.current / progress.total) * 100))
      : 0

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div className="space-y-1">
          <h1 className="text-2xl font-medium tracking-[-0.015em] text-text">
            Умный подбор конфига
          </h1>
          <p className="text-sm text-secondary">
            Автоматическое тестирование стратегий с временной остановкой службы и замером ТСПУ 16–20 КБ
          </p>
        </div>

        <div className="flex items-center gap-3">
          <button onClick={() => setShowLogs((v) => !v)} className="btn">
            <FileText className="h-4 w-4 text-secondary" strokeWidth={1.5} />
            <span className="tabular-nums">Журнал ({logs.length})</span>
          </button>
          {running ? (
            <button onClick={onCancel} className="btn-danger">
              <Square className="h-4 w-4" strokeWidth={1.5} />
              <span>Остановить подбор</span>
            </button>
          ) : (
            <button
              onClick={handleRun}
              disabled={!selectAll && selectedConfigs.length === 0}
              className="btn-primary"
            >
              <Crosshair className="h-4 w-4" strokeWidth={1.5} />
              <span>Запустить подбор</span>
            </button>
          )}
        </div>
      </div>

      {/* Config Panel */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        <div className="card space-y-5 lg:col-span-8">
          <div className="text-sm font-medium text-text">Профиль приоритетов</div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            {PRESETS.map((p) => {
              const active = preset === p.id
              return (
                <button
                  key={p.id}
                  disabled={running}
                  onClick={() => setPreset(p.id)}
                  className={`rounded-lg border p-3.5 text-left transition-colors duration-150 ease-out focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent ${
                    active
                      ? 'border-border-strong bg-elevated shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
                      : 'border-border bg-bg hover:border-border-strong hover:bg-surface'
                  }`}
                >
                  <div className="flex items-center gap-2 text-sm font-medium text-text">
                    <span
                      className={`status-dot ${active ? 'bg-accent' : 'bg-muted/40'}`}
                    />
                    <span>{p.label}</span>
                  </div>
                  <div className="mt-1.5 pl-3.5 text-xs text-secondary">{p.desc}</div>
                </button>
              )
            })}
          </div>

          <div className="flex flex-wrap items-center gap-5 border-t border-border pt-4 text-xs text-secondary">
            <label className="flex cursor-pointer items-center gap-2 hover:text-text">
              <input
                type="checkbox"
                checked={runBaseline}
                disabled={running}
                onChange={(e) => setRunBaseline(e.target.checked)}
                className="accent-accent"
              />
              <span>Снять Baseline без Zapret</span>
            </label>
            <label className="flex cursor-pointer items-center gap-2 hover:text-text">
              <input
                type="checkbox"
                checked={autoTuneFake}
                disabled={running}
                onChange={(e) => setAutoTuneFake(e.target.checked)}
                className="accent-accent"
              />
              <span>Автоподбор ACTIVE_DISCORD_UDP.bin</span>
            </label>
            <label className="flex cursor-pointer items-center gap-2 hover:text-text">
              <input
                type="checkbox"
                checked={switchIpsetAny}
                disabled={running}
                onChange={(e) => setSwitchIpsetAny(e.target.checked)}
                className="accent-accent"
              />
              <span>Временно ipset=any на тесте</span>
            </label>
            <label className="flex items-center gap-2">
              <span>Топ-N глубоко:</span>
              <input
                type="number"
                min={1}
                max={15}
                value={deepTopNInput}
                disabled={running}
                onChange={(e) => setDeepTopNInput(e.target.value)}
                onBlur={() => setDeepTopNInput(String(clampDeepTopN(deepTopNInput)))}
                className="input h-8 w-16 text-center font-mono text-xs tabular-nums"
              />
            </label>
          </div>
        </div>

        <div className="card flex flex-col space-y-3 lg:col-span-4">
          <div className="flex items-center justify-between">
            <span className="text-sm font-medium text-text tabular-nums">
              Стратегии ({selectAll ? strategies.length : selectedConfigs.length})
            </span>
            <label className="flex cursor-pointer items-center gap-1.5 text-xs text-accent">
              <input
                type="checkbox"
                checked={selectAll}
                disabled={running}
                onChange={(e) => setSelectAll(e.target.checked)}
                className="accent-accent"
              />
              <span>Все .bat</span>
            </label>
          </div>
          <div className="max-h-48 space-y-0.5 overflow-y-auto pr-1 text-xs">
            {strategies.map((s) => {
              const checked = selectAll || selectedConfigs.includes(s.file_name)
              return (
                <label
                  key={s.file_name}
                  className={`flex h-7 items-center justify-between rounded px-2 ${
                    selectAll ? 'opacity-60' : 'cursor-pointer hover:bg-elevated'
                  }`}
                >
                  <span className="flex items-center gap-2 truncate font-mono text-text">
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={running || selectAll}
                      onChange={() => toggleConfig(s.file_name)}
                      className="accent-accent"
                    />
                    <span className="truncate">{s.file_name}</span>
                  </span>
                  {s.warnings.some((w) => w.severity !== 'info') && (
                    <AlertTriangle
                      className="h-4 w-4 shrink-0 text-warn"
                      strokeWidth={1.5}
                    />
                  )}
                </label>
              )
            })}
          </div>
        </div>
      </div>

      {/* Progress Bar */}
      {running && progress && (
        <div className="card space-y-2.5 border-border-strong">
          <div className="flex items-center justify-between text-sm">
            <div className="flex items-center gap-2">
              <span className="status-dot bg-accent" />
              <span className="font-medium text-text">
                {progress.stage}
                {progress.config_name ? ` · ${progress.config_name}` : ''}
              </span>
            </div>
            <span className="font-mono text-xs tabular-nums text-secondary">
              {progress.current}/{progress.total} ({pct}%)
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-bg">
            <div
              className="h-full bg-accent transition-[width] duration-300 ease-out"
              style={{ width: `${pct}%` }}
            />
          </div>
          <div className="text-xs text-muted">{progress.message}</div>
        </div>
      )}

      {/* Winner Banner */}
      {result?.winner && !running && (
        <div className="card-elevated border-border-strong space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1.5">
              <div className="flex items-center gap-2.5">
                <span className="status-dot bg-ok" />
                <span className="text-base font-medium text-text">
                  Оптимальная стратегия:{' '}
                  <span className="font-mono">{result.winner.file_name}</span>
                </span>
                <span className="font-mono text-sm font-medium tabular-nums text-accent">
                  {result.winner.total_score.toFixed(1)} / 100
                </span>
              </div>
              <p className="text-xs text-secondary">{result.winner_reason}</p>
              {result.recommended_discord_fake && (
                <p className="text-xs text-ok">
                  Подобран UDP-фейк для Discord:{' '}
                  <span className="font-mono">{result.recommended_discord_fake}</span>
                </p>
              )}
              {result.saved_report_path && (
                <p className="font-mono text-xs text-muted">
                  Отчёт: {result.saved_report_path}
                </p>
              )}
            </div>

            <div className="flex items-center gap-3">
              <button
                onClick={() => onApplyWinner(result.winner!.file_name, 'standalone')}
                className="btn"
              >
                <Play className="h-4 w-4 text-secondary" strokeWidth={1.5} />
                <span>Автономно</span>
              </button>
              <button
                onClick={() => onApplyWinner(result.winner!.file_name, 'service')}
                className="btn-primary"
              >
                <ShieldCheck className="h-4 w-4" strokeWidth={1.5} />
                <span>Установить службой</span>
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Results Table */}
      {(displayRows.length > 0 || result?.baseline) && (
        <div className="card overflow-hidden p-0">
          <div className="flex items-center justify-between border-b border-border px-5 py-3.5">
            <span className="text-sm font-medium text-text">
              Рейтинг стратегий
            </span>
            {result?.baseline && (
              <span className="text-xs text-muted">
                Сравнение относительно Baseline без Zapret
              </span>
            )}
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-border bg-bg/50 text-muted">
                <tr>
                  <th className="px-4 py-2.5 font-normal">Конфиг</th>
                  <th className="px-3 py-2.5 font-normal">Этап</th>
                  <th className="px-3 py-2.5 text-right font-normal">Балл</th>
                  <th className="px-3 py-2.5 text-right font-normal">Discord Web</th>
                  <th className="px-3 py-2.5 text-right font-normal">Discord Voice</th>
                  <th className="px-3 py-2.5 text-right font-normal">DBD / AWS</th>
                  <th className="px-3 py-2.5 text-right font-normal">YouTube</th>
                  <th className="px-3 py-2.5 text-right font-normal">16–20 КБ</th>
                  <th className="px-4 py-2.5 text-right font-normal">Задержка</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border">
                {result?.baseline && (
                  <tr className="bg-bg/40 text-muted">
                    <td className="px-4 py-2.5 font-mono">Baseline (без Zapret)</td>
                    <td className="px-3 py-2.5">baseline</td>
                    <td className="px-3 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.total_score.toFixed(1)}
                    </td>
                    <td className="px-3 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.subsystems.discord_web.toFixed(0)}%
                    </td>
                    <td className="px-3 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.subsystems.discord_voice.toFixed(0)}%
                    </td>
                    <td className="px-3 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.subsystems.dbd_aws.toFixed(0)}%
                    </td>
                    <td className="px-3 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.subsystems.youtube.toFixed(0)}%
                    </td>
                    <td className="px-3 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.dpi_16kb_ok}/{result.baseline.dpi_16kb_total}
                    </td>
                    <td className="px-4 py-2.5 text-right font-mono tabular-nums">
                      {result.baseline.median_latency_ms?.toFixed(0) ?? '—'} ms
                    </td>
                  </tr>
                )}

                {displayRows.map((row) => {
                  const isExpanded = expandedRow === row.file_name
                  const isWinner = result?.winner?.file_name === row.file_name
                  return (
                    <React.Fragment key={row.file_name}>
                      <tr
                        onClick={() =>
                          setExpandedRow(isExpanded ? null : row.file_name)
                        }
                        className={`cursor-pointer transition-colors duration-150 hover:bg-elevated ${
                          isWinner ? 'bg-elevated/60' : ''
                        }`}
                      >
                        <td className="px-4 py-2.5 font-mono font-medium text-text">
                          <div className="flex items-center gap-2">
                            {isExpanded ? (
                              <ChevronDown className="h-4 w-4 text-muted" strokeWidth={1.5} />
                            ) : (
                              <ChevronRight className="h-4 w-4 text-muted" strokeWidth={1.5} />
                            )}
                            <span>{row.file_name}</span>
                            {isWinner && <span className="status-dot bg-ok" />}
                            {row.warnings.some((w) => w.severity !== 'info') && (
                              <AlertTriangle
                                className="h-4 w-4 text-warn"
                                strokeWidth={1.5}
                              />
                            )}
                          </div>
                        </td>
                        <td className="px-3 py-2.5">
                          <span className="status-pill font-mono">{row.stage}</span>
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono font-medium tabular-nums text-text">
                          {row.total_score.toFixed(1)}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                          {row.subsystems.discord_web.toFixed(0)}%
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                          {row.subsystems.discord_voice.toFixed(0)}%
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                          {row.subsystems.dbd_aws.toFixed(0)}%
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                          {row.subsystems.youtube.toFixed(0)}%
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono tabular-nums text-secondary">
                          {row.dpi_16kb_ok}/{row.dpi_16kb_total}
                        </td>
                        <td className="px-4 py-2.5 text-right font-mono tabular-nums text-muted">
                          {row.median_latency_ms?.toFixed(0) ?? '—'} ms
                        </td>
                      </tr>

                      {isExpanded && (
                        <tr className="bg-bg">
                          <td colSpan={9} className="p-4">
                            <div className="space-y-3">
                              {row.notes.length > 0 && (
                                <div className="space-y-1 text-xs text-secondary">
                                  {row.notes.map((n, idx) => (
                                    <div key={idx}>· {n}</div>
                                  ))}
                                </div>
                              )}
                              <div className="grid grid-cols-1 gap-2 md:grid-cols-2 lg:grid-cols-3">
                                {row.endpoints.map((ep) => (
                                  <div
                                    key={ep.name}
                                    className="flex items-center justify-between rounded-lg border border-border bg-surface px-3 py-2"
                                  >
                                    <div className="min-w-0 pr-2">
                                      <div className="truncate font-medium text-text">
                                        {ep.name}
                                      </div>
                                      <div className="truncate font-mono text-xs tabular-nums text-muted">
                                        {ep.bytes_read} B · {ep.total_ms?.toFixed(0) ?? '—'} ms
                                      </div>
                                    </div>
                                    <VerdictBadge verdict={ep.verdict} />
                                  </div>
                                ))}
                              </div>
                            </div>
                          </td>
                        </tr>
                      )}
                    </React.Fragment>
                  )
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Live Logs */}
      {showLogs && (
        <div className="card space-y-3">
          <div className="text-sm font-medium text-text">Журнал выполнения</div>
          <div className="max-h-56 space-y-1 overflow-y-auto rounded-lg border border-border bg-bg p-3 font-mono text-xs">
            {logs.length === 0 ? (
              <div className="text-muted">Событий пока нет</div>
            ) : (
              logs.map((l, idx) => (
                <div
                  key={idx}
                  className={
                    l.level === 'error'
                      ? 'text-err'
                      : l.level === 'warn'
                        ? 'text-warn'
                        : l.level === 'ok'
                          ? 'text-ok'
                          : 'text-secondary'
                  }
                >
                  [{l.ts}] {l.message}
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  )
}
