import React, { useEffect, useRef } from 'react'
import {
  Crosshair,
  FlaskConical,
  LayoutDashboard,
  Play,
  Power,
  RefreshCw,
  Settings,
  ShieldAlert,
  SlidersHorizontal,
  Square,
} from 'lucide-react'
import type { ZapretStatus, ZapretUpdateInfo } from '../api/types'

export type NavTab = 'dashboard' | 'smart_picker' | 'lab' | 'strategies' | 'settings'

interface LayoutProps {
  activeTab: NavTab
  onTabChange: (tab: NavTab) => void
  status: ZapretStatus | null
  updateInfo: ZapretUpdateInfo | null
  updateProgress: { stage: string; percent: number; message: string } | null
  busyAction: string | null
  onRefreshStatus: () => void
  onStopZapret: () => void
  onStartCurrent: () => void
  onElevate: () => void
  onInstallUpdate: () => void
  onExitApp: () => void
  children: React.ReactNode
}

const NAV_ITEMS: {
  id: NavTab
  label: string
  icon: React.ComponentType<{ className?: string; strokeWidth?: string | number }>
}[] = [
  { id: 'dashboard', label: 'Обзор', icon: LayoutDashboard },
  { id: 'smart_picker', label: 'Умный подбор', icon: Crosshair },
  { id: 'lab', label: 'Лаборатория ТСПУ', icon: FlaskConical },
  { id: 'strategies', label: 'Стратегии', icon: SlidersHorizontal },
  { id: 'settings', label: 'Настройки и среда', icon: Settings },
]

export const Layout: React.FC<LayoutProps> = ({
  activeTab,
  onTabChange,
  status,
  updateInfo,
  updateProgress,
  busyAction,
  onRefreshStatus,
  onStopZapret,
  onStartCurrent,
  onElevate,
  onInstallUpdate,
  onExitApp,
  children,
}) => {
  const mainRef = useRef<HTMLElement | null>(null)
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 })
  }, [activeTab])

  const isRunning = status?.winws_running || status?.service_status === 'RUNNING'
  const currentStrat =
    status?.service_strategy || status?.active_strategy_guess || 'Не выбрана'

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-bg text-text">
      {/* Sidebar */}
      <aside className="flex w-60 shrink-0 flex-col border-r border-border bg-sidebar">
        <div className="flex h-14 items-center gap-2.5 border-b border-border px-4">
          <img
            src="/logo-mark.png"
            alt="Zapret Studio"
            className="h-6 w-6 shrink-0 rounded-md"
          />
          <span className="text-[15px] font-medium text-text">Zapret Studio</span>
        </div>

        <nav className="flex-1 space-y-1 p-3">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon
            const active = activeTab === item.id
            return (
              <button
                key={item.id}
                onClick={() => onTabChange(item.id)}
                className={`relative flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-left text-sm transition-colors duration-150 ease-out focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent ${
                  active
                    ? 'bg-elevated font-medium text-text shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
                    : 'font-normal text-secondary hover:bg-surface hover:text-text'
                }`}
              >
                {active && (
                  <span className="absolute left-0 top-2 bottom-2 w-0.5 rounded-r bg-accent" />
                )}
                <Icon
                  className={`h-4 w-4 shrink-0 ${active ? 'text-text' : 'text-muted'}`}
                  strokeWidth={1.5}
                />
                <span className="truncate">{item.label}</span>
              </button>
            )
          })}
        </nav>

        <div className="border-t border-border p-4 space-y-3 text-xs">
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-muted">
              <span>Версия / Ядро</span>
              <span className="flex items-center gap-1.5 font-mono text-secondary tabular-nums">
                {updateInfo?.update_available && <span className="status-dot bg-accent" />}
                <span>
                  v{updateInfo?.local_version ?? '—'} · {status?.core_engine ?? 'winws2'}
                </span>
              </span>
            </div>
            <div className="flex items-center justify-between text-muted">
              <span>YouTube WS</span>
              <span className="font-mono text-secondary">
                {status?.youtube_ws_mode ?? '—'}
              </span>
            </div>
            <div className="flex items-center justify-between text-muted">
              <span>IPSet</span>
              <span className="font-mono text-secondary tabular-nums">
                {status?.ipset_mode ?? '—'} · {status?.ipset_count ?? 0}
              </span>
            </div>
            <div className="flex items-center justify-between text-muted">
              <span>GameFilter</span>
              <span className="font-mono text-secondary">
                {status?.game_filter_mode ?? '—'}
              </span>
            </div>
          </div>
          <button
            onClick={onExitApp}
            className="flex h-8 w-full items-center justify-center gap-2 rounded-lg border border-border bg-surface text-xs font-normal text-secondary transition-colors duration-150 ease-out hover:border-border-strong hover:text-err focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
          >
            <Power className="h-4 w-4 shrink-0" strokeWidth={1.5} />
            <span>Выйти полностью</span>
          </button>
        </div>
      </aside>

      {/* Main Column */}
      <div className="flex min-w-0 flex-1 flex-col">
        {/* Top Bar */}
        <header className="flex min-h-14 shrink-0 flex-wrap items-center justify-between gap-2 border-b border-border bg-bg px-6 py-2">
          <div className="flex min-w-0 items-center gap-3">
            <span className="status-pill">
              <span
                className={`status-dot ${isRunning ? 'bg-ok' : 'bg-muted'}`}
              />
              <span className="text-text">
                {status?.active_mode === 'service'
                  ? 'Служба активна'
                  : status?.active_mode === 'standalone'
                    ? 'Автономный winws'
                    : 'Остановлено'}
              </span>
            </span>

            <div className="truncate text-sm">
              <span className="text-muted">Конфиг: </span>
              <span className="font-mono text-text">{currentStrat}</span>
            </div>

            {status && !status.is_elevated && (
              <button
                onClick={onElevate}
                className="status-pill border-warn/30 text-warn transition-colors duration-150 hover:bg-warn/10"
              >
                <ShieldAlert className="h-4 w-4 shrink-0" strokeWidth={1.5} />
                <span>Запустить от администратора</span>
              </button>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <button
              onClick={onRefreshStatus}
              disabled={!!busyAction}
              className="btn w-9 px-0"
              aria-label="Обновить статус"
              title="Обновить статус"
            >
              <RefreshCw
                className={`h-4 w-4 text-secondary ${busyAction === 'refresh' ? 'animate-spin' : ''}`}
                strokeWidth={1.5}
              />
            </button>

            {isRunning ? (
              <button
                onClick={onStopZapret}
                disabled={!!busyAction}
                className="btn-danger"
              >
                <Square className="h-4 w-4 shrink-0" strokeWidth={1.5} />
                <span>Остановить</span>
              </button>
            ) : (
              <button
                onClick={onStartCurrent}
                disabled={!!busyAction}
                className="btn-primary"
              >
                <Play className="h-4 w-4 shrink-0" strokeWidth={1.5} />
                <span>Запустить</span>
              </button>
            )}
          </div>
        </header>

        {/* Scrollable Content */}
        <main ref={mainRef} className="flex-1 overflow-y-auto px-6 py-6">
          <div className="mx-auto max-w-[1440px] space-y-6">
            {updateProgress && (
              <div className="card-elevated space-y-2 border-border-strong">
                <div className="flex items-center justify-between text-xs">
                  <div className="flex items-center gap-2">
                    <span className="status-dot bg-accent" />
                    <span className="font-medium text-text">
                      Обновление Zapret: {updateProgress.message}
                    </span>
                  </div>
                  <span className="font-mono tabular-nums text-secondary">
                    {updateProgress.percent}%
                  </span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-bg">
                  <div
                    className="h-full bg-accent transition-[width] duration-300 ease-out"
                    style={{ width: `${updateProgress.percent}%` }}
                  />
                </div>
              </div>
            )}

            {!updateProgress && updateInfo?.update_available && (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border-strong bg-elevated px-5 py-3 shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]">
                <div className="flex items-center gap-2.5 text-xs">
                  <span className="status-dot bg-accent" />
                  <span className="text-text">
                    Доступно обновление Zapret{' '}
                    <span className="font-mono text-secondary">
                      {updateInfo.local_version} → {updateInfo.latest_version}
                    </span>
                  </span>
                  {updateInfo.asset_size_bytes && (
                    <span className="font-mono text-muted tabular-nums">
                      ({Math.round(updateInfo.asset_size_bytes / 1024)} КБ)
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => onTabChange('settings')}
                    className="btn h-8 px-3 text-xs"
                  >
                    Подробнее
                  </button>
                  <button
                    onClick={onInstallUpdate}
                    className="btn-primary h-8 px-3 text-xs"
                  >
                    Обновить сейчас
                  </button>
                </div>
              </div>
            )}

            <div key={activeTab} className="animate-view-enter">
              {children}
            </div>
          </div>
        </main>
      </div>
    </div>
  )
}
