import React, { useState } from 'react'
import {
  AlertTriangle,
  ArrowRight,
  Crosshair,
  FlaskConical,
  Play,
  ShieldCheck,
} from 'lucide-react'
import type { SmartPickerResult, StrategyInfo, ZapretStatus } from '../api/types'
import type { NavTab } from '../components/Layout'

interface DashboardPageProps {
  status: ZapretStatus | null
  strategies: StrategyInfo[]
  lastPicker: SmartPickerResult | null
  busyAction: string | null
  onApplyStrategy: (fileName: string, mode: 'service' | 'standalone') => void
  onNavigate: (tab: NavTab) => void
}

function pluralizeConfigs(n: number): string {
  const mod100 = n % 100
  const mod10 = n % 10
  if (mod100 >= 11 && mod100 <= 14) return `${n} конфигов`
  if (mod10 === 1) return `${n} конфиг`
  if (mod10 >= 2 && mod10 <= 4) return `${n} конфига`
  return `${n} конфигов`
}

export const DashboardPage: React.FC<DashboardPageProps> = ({
  status,
  strategies,
  lastPicker,
  busyAction,
  onApplyStrategy,
  onNavigate,
}) => {
  const defaultSelected =
    strategies.find(
      (s) => s.name === status?.service_strategy || s.file_name === status?.active_strategy_guess,
    )?.file_name ||
    strategies[0]?.file_name ||
    ''

  const [selectedBat, setSelectedBat] = useState<string>('')

  const currentStrategyObj = strategies.find(
    (s) => s.name === status?.service_strategy || s.file_name === status?.active_strategy_guess,
  )
  const isRunning = status?.winws_running || status?.service_status === 'RUNNING'
  const currentWarnings = strategies
    .filter((s) => s.warnings.some((w) => w.severity !== 'info'))
    .slice(0, 5)

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div className="space-y-1">
          <h1 className="text-2xl font-medium tracking-[-0.015em] text-text">Обзор</h1>
          <p className="text-sm text-secondary">
            Директория установки:{' '}
            <span className="font-mono text-text">{status?.zapret_root ?? '—'}</span>
          </p>
        </div>

        <div className="flex items-center gap-3">
          <button onClick={() => onNavigate('lab')} className="btn">
            <FlaskConical className="h-4 w-4 text-secondary" strokeWidth={1.5} />
            <span>Лаборатория ТСПУ</span>
          </button>
          <button onClick={() => onNavigate('smart_picker')} className="btn-primary">
            <Crosshair className="h-4 w-4" strokeWidth={1.5} />
            <span>Умный подбор</span>
          </button>
        </div>
      </div>

      {/* Stat Strip — pure figures, no decorative icons */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <div className="card space-y-2">
          <div className="text-xs text-muted">Служба Windows</div>
          <div className="font-mono text-2xl font-medium leading-none tabular-nums text-text">
            {status?.service_status ?? '—'}
          </div>
          <div className="text-xs text-secondary">
            WinDivert:{' '}
            <span className="font-mono text-text">{status?.windivert_status ?? '—'}</span>
          </div>
        </div>

        <div className="card space-y-2">
          <div className="text-xs text-muted">
            Процесс {status?.core_engine === 'winws2' ? 'winws2.exe' : 'winws.exe'}
          </div>
          <div className="font-mono text-2xl font-medium leading-none tabular-nums text-text">
            {status?.winws_running ? status.winws_pids[0] ?? 'ON' : 'OFF'}
          </div>
          <div className="text-xs text-secondary">
            Режим:{' '}
            <span className="text-text">
              {status?.active_mode === 'service'
                ? 'служба'
                : status?.active_mode === 'standalone'
                  ? 'автономный'
                  : 'остановлен'}
            </span>
          </div>
        </div>

        <div className="card space-y-2">
          <div className="text-xs text-muted">Фильтр подсетей IPSet</div>
          <div className="font-mono text-2xl font-medium leading-none tabular-nums text-text">
            {status?.ipset_count?.toLocaleString('ru-RU') ?? '0'}
          </div>
          <div className="text-xs text-secondary">
            Режим:{' '}
            <span className="font-mono text-text">{status?.ipset_mode ?? '—'}</span>
            {' · '}GameFilter:{' '}
            <span className="font-mono text-text">{status?.game_filter_mode ?? '—'}</span>
          </div>
        </div>

        <div className="card space-y-2">
          <div className="text-xs text-muted">Активные UDP-фейки</div>
          <div className="truncate font-mono text-sm font-medium text-text">
            {status?.active_discord_fake ?? 'не определён'}
          </div>
          <div className="truncate font-mono text-xs text-secondary">
            Game: {status?.active_game_fake ?? 'не определён'}
          </div>
        </div>
      </div>

      {/* Asymmetric 12-col workspace */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Left 8 cols: Bypass Pipeline + Strategy Control + Telemetry */}
        <div className="card space-y-6 lg:col-span-8">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="space-y-1">
              <h2 className="text-base font-medium text-text">Контур обхода и переключение</h2>
              <p className="text-xs text-secondary">
                Управление активной стратегией и прохождением пакетов через WinDivert
              </p>
            </div>
            <span className="status-pill font-mono">
              <span className={`status-dot ${isRunning ? 'bg-ok' : 'bg-muted'}`} />
              <span>{pluralizeConfigs(strategies.length)}</span>
            </span>
          </div>

          {/* Pipeline Moment */}
          <div className="grid grid-cols-2 gap-3 rounded-lg border border-border bg-bg p-4 sm:grid-cols-4">
            <div className="space-y-1">
              <div className="text-xs text-muted">1. Перехват</div>
              <div className="font-mono text-xs text-text">WinDivert64</div>
              <div className="text-xs text-secondary">{status?.windivert_status ?? '—'}</div>
            </div>
            <div className="space-y-1">
              <div className="text-xs text-muted">2. Ядро и правила</div>
              <div className="truncate font-mono text-xs text-text">
                {currentStrategyObj
                  ? `${currentStrategyObj.engine} · ${currentStrategyObj.sections.length} секций`
                  : '—'}
              </div>
              <div className="truncate text-xs text-secondary">
                {currentStrategyObj?.tags.slice(0, 2).join(', ') || 'нет тегов'}
              </div>
            </div>
            <div className="space-y-1">
              <div className="text-xs text-muted">3. YouTube WS / UDP</div>
              <div className="truncate font-mono text-xs text-text">
                {status?.youtube_ws_mode ?? '—'}
              </div>
              <div className="truncate font-mono text-xs text-secondary">
                DC: {status?.active_discord_fake ?? '—'}
              </div>
            </div>
            <div className="space-y-1">
              <div className="text-xs text-muted">4. Состояние</div>
              <div className="flex items-center gap-1.5 font-mono text-xs text-text">
                <span className={`status-dot ${isRunning ? 'bg-ok' : 'bg-muted'}`} />
                <span>{isRunning ? 'Активен' : 'Выключен'}</span>
              </div>
              <div className="truncate font-mono text-xs text-secondary">
                {status?.service_strategy ?? status?.active_strategy_guess ?? '—'}
              </div>
            </div>
          </div>

          {/* Strategy Selector */}
          <div className="flex flex-wrap items-center gap-3">
            <select
              value={selectedBat || defaultSelected}
              onChange={(e) => setSelectedBat(e.target.value)}
              className="input max-w-md flex-1 font-mono text-xs"
            >
              {strategies.map((s) => (
                <option key={s.file_name} value={s.file_name}>
                  {s.file_name}
                  {s.warnings.length > 0 ? ` (${s.warnings.length} замеч.)` : ''}
                </option>
              ))}
            </select>

            <button
              disabled={!!busyAction || !(selectedBat || defaultSelected)}
              onClick={() => onApplyStrategy(selectedBat || defaultSelected, 'service')}
              className="btn-primary"
            >
              <ShieldCheck className="h-4 w-4" strokeWidth={1.5} />
              <span>Установить службой</span>
            </button>

            <button
              disabled={!!busyAction || !(selectedBat || defaultSelected)}
              onClick={() => onApplyStrategy(selectedBat || defaultSelected, 'standalone')}
              className="btn"
            >
              <Play className="h-4 w-4 text-secondary" strokeWidth={1.5} />
              <span>Автономно</span>
            </button>
          </div>

          {/* Last Smart Picker Telemetry */}
          <div className="border-t border-border pt-5 space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-sm font-medium text-text">
                Результат последнего умного подбора
              </span>
              <button
                onClick={() => onNavigate('smart_picker')}
                className="inline-flex items-center gap-1 text-xs text-accent hover:underline"
              >
                <span>Открыть подбор</span>
                <ArrowRight className="h-4 w-4" strokeWidth={1.5} />
              </button>
            </div>

            {lastPicker?.winner ? (
              <div className="space-y-4 rounded-lg border border-border bg-bg p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span className="status-dot bg-ok" />
                    <span className="font-mono text-sm font-medium text-text">
                      {lastPicker.winner.file_name}
                    </span>
                  </div>
                  <span className="font-mono text-sm font-medium tabular-nums text-accent">
                    {lastPicker.winner.total_score.toFixed(1)} / 100
                  </span>
                </div>

                <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
                  {[
                    { label: 'Discord Web', val: lastPicker.winner.subsystems.discord_web },
                    { label: 'Discord Voice', val: lastPicker.winner.subsystems.discord_voice },
                    { label: 'DBD / AWS', val: lastPicker.winner.subsystems.dbd_aws },
                    { label: 'YouTube', val: lastPicker.winner.subsystems.youtube },
                    { label: 'ТСПУ 16–20 КБ', val: lastPicker.winner.subsystems.anti_tspu },
                  ].map((item) => (
                    <div key={item.label} className="space-y-1.5">
                      <div className="flex justify-between text-xs">
                        <span className="text-muted">{item.label}</span>
                        <span className="font-mono tabular-nums text-text">
                          {item.val.toFixed(0)}%
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-elevated">
                        <div
                          className="h-full rounded-full bg-accent"
                          style={{ width: `${Math.min(100, item.val)}%` }}
                        />
                      </div>
                    </div>
                  ))}
                </div>

                <p className="text-xs text-secondary">{lastPicker.winner_reason}</p>
              </div>
            ) : (
              <div className="rounded-lg border border-border bg-bg p-4 text-xs text-secondary">
                Подбор в текущей сессии ещё не выполнялся. Запустите «Умный подбор», чтобы
                измерить работу стратегий для Discord, Dead by Daylight, AWS и YouTube
              </div>
            )}
          </div>
        </div>

        {/* Right 4 cols: Config Warnings */}
        <div className="card flex flex-col justify-between space-y-4 lg:col-span-4">
          <div className="space-y-4">
            <div className="flex items-center justify-between">
              <h2 className="text-base font-medium text-text">Аудит конфигов</h2>
              <button
                onClick={() => onNavigate('strategies')}
                className="text-xs text-accent hover:underline"
              >
                Все файлы
              </button>
            </div>

            {currentWarnings.length > 0 ? (
              <div className="divide-y divide-border rounded-lg border border-border bg-bg">
                {currentWarnings.map((s) => {
                  const topWarn =
                    s.warnings.find((w) => w.severity === 'error') ??
                    s.warnings.find((w) => w.severity !== 'info') ??
                    s.warnings[0]
                  return (
                    <div key={s.file_name} className="p-3 space-y-1">
                      <div className="flex items-center gap-2 font-mono text-xs font-medium text-text">
                        <AlertTriangle
                          className={`h-4 w-4 shrink-0 ${
                            topWarn?.severity === 'error' ? 'text-err' : 'text-warn'
                          }`}
                          strokeWidth={1.5}
                        />
                        <span className="truncate">{s.file_name}</span>
                      </div>
                      <div className="pl-6 text-xs text-secondary">{topWarn?.message}</div>
                    </div>
                  )
                })}
              </div>
            ) : (
              <div className="rounded-lg border border-border bg-bg p-4 text-xs text-secondary">
                Синтаксических проблем в .bat стратегиях не обнаружено
              </div>
            )}
          </div>

          <div className="border-t border-border pt-4 text-xs text-muted">
            Рекомендация: при проблемах с голосом в Discord проверьте наличие жёсткого{' '}
            <span className="font-mono text-secondary">--dpi-desync-ttl</span> и оцените хоп
            ТСПУ во вкладке «Лаборатория ТСПУ»
          </div>
        </div>
      </div>
    </div>
  )
}
