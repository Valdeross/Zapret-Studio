import React, { useState } from 'react'
import { AlertTriangle, Play, Plus, ShieldCheck } from 'lucide-react'
import { api } from '../api/client'
import type { StrategyInfo } from '../api/types'

interface StrategiesPageProps {
  strategies: StrategyInfo[]
  activeStrategy: string | null
  busyAction: string | null
  onApplyStrategy: (fileName: string, mode: 'service' | 'standalone') => void
  onRefreshStrategies: () => void
}

export const StrategiesPage: React.FC<StrategiesPageProps> = ({
  strategies,
  activeStrategy,
  busyAction,
  onApplyStrategy,
  onRefreshStrategies,
}) => {
  const [selected, setSelected] = useState<StrategyInfo | null>(strategies[0] ?? null)
  const [builderOpen, setBuilderOpen] = useState(false)
  const [newName, setNewName] = useState('custom-discord-dbd')
  const [discordTtl, setDiscordTtl] = useState('')
  const [discordRepeats, setDiscordRepeats] = useState('6')
  const [tcpRepeats, setTcpRepeats] = useState('8')
  const [tcpFooling, setTcpFooling] = useState('ts')
  const [useActiveFake, setUseActiveFake] = useState(true)
  const [builderError, setBuilderError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)

  const current =
    strategies.find((s) => s.file_name === selected?.file_name) ?? strategies[0] ?? null

  const openBuilderForCurrent = () => {
    if (!current) return
    const discordSec = current.sections.find(
      (sec) => sec.protocol === 'UDP' && sec.l7_filters.some((l) => l === 'discord' || l === 'stun'),
    )
    const tcpSec = current.sections.find((sec) => sec.protocol === 'TCP' && sec.fooling)
    setNewName(`${current.name}-custom`)
    setDiscordTtl(discordSec?.ttl !== null && discordSec?.ttl !== undefined ? String(discordSec.ttl) : '')
    setDiscordRepeats(
      discordSec?.repeats !== null && discordSec?.repeats !== undefined
        ? String(discordSec.repeats)
        : '',
    )
    setTcpRepeats(
      tcpSec?.repeats !== null && tcpSec?.repeats !== undefined ? String(tcpSec.repeats) : '',
    )
    setTcpFooling(tcpSec?.fooling ?? '')
    setUseActiveFake(
      discordSec?.fake_bins.some((b) => b.toUpperCase() === 'ACTIVE_DISCORD_UDP.BIN') ?? true,
    )
    setBuilderError(null)
    setBuilderOpen(true)
  }

  const parseOptionalInt = (raw: string, min: number, max: number, label: string): number | null => {
    const t = raw.trim()
    if (!t) return null
    if (!/^\d+$/.test(t)) {
      throw new Error(`Поле «${label}» должно содержать целое число`)
    }
    const n = Number(t)
    if (n < min || n > max) {
      throw new Error(`Поле «${label}» должно быть в диапазоне ${min}..${max}`)
    }
    return n
  }

  const handleCreate = async () => {
    if (!current) return
    setSaving(true)
    setBuilderError(null)
    try {
      const ttlVal = parseOptionalInt(discordTtl, 1, 255, 'Discord UDP TTL')
      const dcRepVal = parseOptionalInt(discordRepeats, 1, 100, 'Discord Repeats')
      const tcpRepVal = parseOptionalInt(tcpRepeats, 1, 100, 'TCP Repeats')
      const created = await api.createCustomStrategy({
        base_file: current.file_name,
        new_name: newName.trim(),
        discord_ttl: ttlVal,
        discord_repeats: dcRepVal,
        tcp_repeats: tcpRepVal,
        tcp_fooling: tcpFooling.trim() || null,
        use_active_discord_fake: useActiveFake,
      })
      onRefreshStrategies()
      setSelected(created)
      setBuilderOpen(false)
    } catch (e) {
      setBuilderError(e instanceof Error ? e.message : String(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div className="space-y-1">
          <h1 className="text-2xl font-medium tracking-[-0.015em] text-text">
            Стратегии и конструктор
          </h1>
          <p className="text-sm text-secondary">
            Разбор правил winws.exe по секциям --new, аудит синтаксиса .bat и создание конфигов
          </p>
        </div>

        {current && (
          <button
            onClick={() => (builderOpen ? setBuilderOpen(false) : openBuilderForCurrent())}
            className="btn"
          >
            <Plus className="h-4 w-4 text-secondary" strokeWidth={1.5} />
            <span>Создать на базе выбранной</span>
          </button>
        )}
      </div>

      {builderOpen && current && (
        <div className="card-elevated space-y-4 border-border-strong">
          <div className="text-sm font-medium text-text">
            Конструктор стратегии на базе{' '}
            <span className="font-mono text-accent">{current.file_name}</span>
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5">
            <div>
              <label className="mb-1.5 block text-xs text-muted">Имя нового .bat</label>
              <input
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                className="input font-mono text-xs"
              />
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">Discord UDP TTL</label>
              <input
                value={discordTtl}
                onChange={(e) => setDiscordTtl(e.target.value)}
                placeholder="пусто (рекомендуется)"
                className="input font-mono text-xs"
              />
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">Discord Repeats</label>
              <input
                value={discordRepeats}
                onChange={(e) => setDiscordRepeats(e.target.value)}
                className="input font-mono text-xs"
              />
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">TCP Repeats</label>
              <input
                value={tcpRepeats}
                onChange={(e) => setTcpRepeats(e.target.value)}
                className="input font-mono text-xs"
              />
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">TCP Fooling</label>
              <select
                value={tcpFooling}
                onChange={(e) => setTcpFooling(e.target.value)}
                className="input font-mono text-xs"
              >
                <option value="">Оставить как в базе</option>
                <option value="ts">ts</option>
                <option value="badseq">badseq</option>
                <option value="md5sig">md5sig</option>
                <option value="ts,badseq">ts,badseq</option>
              </select>
            </div>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <label className="flex cursor-pointer items-center gap-2 text-xs text-secondary">
              <input
                type="checkbox"
                checked={useActiveFake}
                onChange={(e) => setUseActiveFake(e.target.checked)}
                className="accent-accent"
              />
              <span>Привязать ACTIVE_DISCORD_UDP.bin для голоса Discord</span>
            </label>
            <div className="flex items-center gap-2">
              <button onClick={() => setBuilderOpen(false)} className="btn">
                Отмена
              </button>
              <button onClick={handleCreate} disabled={saving} className="btn-primary">
                Сохранить .bat
              </button>
            </div>
          </div>
          {builderError && <div className="text-xs text-err">{builderError}</div>}
        </div>
      )}

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Left List */}
        <div className="card max-h-[660px] space-y-1 overflow-y-auto p-3 lg:col-span-4">
          {strategies.map((s) => {
            const isActive = s.name === activeStrategy || s.file_name === activeStrategy
            const isSelected = current?.file_name === s.file_name
            return (
              <button
                key={s.file_name}
                onClick={() => setSelected(s)}
                className={`relative flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-xs transition-colors duration-150 ${
                  isSelected
                    ? 'bg-elevated text-text shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
                    : 'text-secondary hover:bg-bg hover:text-text'
                }`}
              >
                <div className="min-w-0 pr-2">
                  <div className="flex items-center gap-2 truncate font-mono font-medium text-text">
                    {isActive && <span className="status-dot bg-ok" />}
                    <span className="truncate">{s.file_name}</span>
                  </div>
                  <div className="mt-1 flex flex-wrap gap-1.5 font-mono text-xs text-muted">
                    {s.tags.slice(0, 3).map((t) => (
                      <span key={t}>{t}</span>
                    ))}
                  </div>
                </div>
                {s.warnings.some((w) => w.severity !== 'info') && (
                  <AlertTriangle
                    className={`h-4 w-4 shrink-0 ${
                      s.warnings.some((w) => w.severity === 'error') ? 'text-err' : 'text-warn'
                    }`}
                    strokeWidth={1.5}
                  />
                )}
              </button>
            )
          })}
        </div>

        {/* Right Inspector */}
        <div className="card space-y-4 lg:col-span-8">
          {current ? (
            <>
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border pb-4">
                <div>
                  <h2 className="font-mono text-base font-medium text-text">
                    {current.file_name}
                  </h2>
                  <div className="text-xs text-muted tabular-nums">
                    Секций фильтрации: {current.sections.length}
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    disabled={!!busyAction}
                    onClick={() => onApplyStrategy(current.file_name, 'standalone')}
                    className="btn"
                  >
                    <Play className="h-4 w-4 text-secondary" strokeWidth={1.5} />
                    <span>Автономно</span>
                  </button>
                  <button
                    disabled={!!busyAction}
                    onClick={() => onApplyStrategy(current.file_name, 'service')}
                    className="btn-primary"
                  >
                    <ShieldCheck className="h-4 w-4" strokeWidth={1.5} />
                    <span>Установить службой</span>
                  </button>
                </div>
              </div>

              {current.warnings.length > 0 && (
                <div className="space-y-2">
                  {current.warnings.map((w, idx) => (
                    <div
                      key={idx}
                      className={`rounded-lg border p-3 text-xs ${
                        w.severity === 'error'
                          ? 'border-err/30 bg-err/10 text-err'
                          : w.severity === 'info'
                            ? 'border-accent/30 bg-accent/10 text-accent'
                            : 'border-warn/30 bg-warn/10 text-warn'
                      }`}
                    >
                      <div className="font-medium">{w.message}</div>
                      {w.detail && <div className="mt-1 text-secondary">{w.detail}</div>}
                    </div>
                  ))}
                </div>
              )}

              <div className="max-h-[480px] space-y-2.5 overflow-y-auto pr-1">
                {current.sections.map((sec) => (
                  <div
                    key={sec.index}
                    className="space-y-1.5 rounded-lg border border-border bg-bg p-3 text-xs"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-mono font-medium text-accent tabular-nums">
                        #{sec.index + 1}
                        {sec.name ? ` · ${sec.name}` : ''} · {sec.protocol} [{sec.ports || 'all'}]
                      </span>
                      <span className="font-mono text-text">
                        desync: {sec.desync_methods.join(', ') || '—'}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-3 font-mono text-xs text-secondary">
                      {sec.payloads.length > 0 && <span>payload: {sec.payloads.join(',')}</span>}
                      {sec.l7_filters.length > 0 && <span>L7: {sec.l7_filters.join(',')}</span>}
                      {sec.fooling && <span>fooling: {sec.fooling}</span>}
                      {sec.ttl !== null && <span className="text-warn">ttl: {sec.ttl}</span>}
                      {sec.autottl && <span>autottl: {sec.autottl}</span>}
                      {sec.repeats !== null && <span>repeats: {sec.repeats}</span>}
                      {sec.seqovl !== null && <span>seqovl: {sec.seqovl}</span>}
                    </div>
                    {sec.hostlists.length > 0 && (
                      <div className="font-mono text-xs text-muted">
                        hostlist: {sec.hostlists.join(', ')}
                      </div>
                    )}
                    {sec.ipsets.length > 0 && (
                      <div className="font-mono text-xs text-muted">
                        ipset: {sec.ipsets.join(', ')}
                      </div>
                    )}
                    {sec.fake_bins.length > 0 && (
                      <div className="font-mono text-xs text-secondary">
                        fakes: {sec.fake_bins.join(', ')}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </>
          ) : (
            <div className="text-sm text-muted">Выберите стратегию слева</div>
          )}
        </div>
      </div>
    </div>
  )
}
