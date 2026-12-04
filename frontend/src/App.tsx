import React, { useCallback, useEffect, useRef, useState } from 'react'
import { api, getSessionToken, subscribeEvents } from './api/client'
import type {
  SmartPickerConfigScore,
  SmartPickerRequest,
  SmartPickerResult,
  StrategyInfo,
  ZapretStatus,
  ZapretUpdateInfo,
} from './api/types'
import { Layout, type NavTab } from './components/Layout'
import { DashboardPage } from './pages/DashboardPage'
import { SmartPickerPage } from './pages/SmartPickerPage'
import { NetworkLabPage } from './pages/NetworkLabPage'
import { StrategiesPage } from './pages/StrategiesPage'
import { SettingsPage } from './pages/SettingsPage'

export const App: React.FC = () => {
  const [tab, setTab] = useState<NavTab>('dashboard')
  const [status, setStatus] = useState<ZapretStatus | null>(null)
  const [strategies, setStrategies] = useState<StrategyInfo[]>([])
  const [busyAction, setBusyAction] = useState<string | null>(null)
  const [toast, setToast] = useState<{ type: 'ok' | 'err'; text: string } | null>(null)

  const [pickerRunning, setPickerRunning] = useState(false)
  const [pickerProgress, setPickerProgress] = useState<{
    stage: string
    current: number
    total: number
    config_name: string | null
    message: string
  } | null>(null)
  const [pickerPartial, setPickerPartial] = useState<SmartPickerConfigScore[]>([])
  const [pickerResult, setPickerResult] = useState<SmartPickerResult | null>(null)
  const [logs, setLogs] = useState<{ level: string; message: string; ts: string }[]>([])
  const [labProgress, setLabProgress] = useState<{
    task: string
    step: string
    percent: number
  } | null>(null)
  const [updateInfo, setUpdateInfo] = useState<ZapretUpdateInfo | null>(null)
  const [updateProgress, setUpdateProgress] = useState<{
    stage: string
    percent: number
    message: string
  } | null>(null)

  const toastTimerRef = useRef<number | null>(null)

  const showToast = (type: 'ok' | 'err', text: string) => {
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current)
    }
    setToast({ type, text })
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null)
      toastTimerRef.current = null
    }, 5000)
  }

  const refreshAll = useCallback(async () => {
    try {
      const [st, strats, last, upd] = await Promise.all([
        api.getStatus(),
        api.getStrategies(),
        api.getSmartPickerLast().catch(() => null),
        api.getUpdaterStatus().catch(() => null),
      ])
      setStatus(st)
      setStrategies(strats)
      if (last) setPickerResult(last)
      if (upd) setUpdateInfo(upd)
    } catch (e) {
      showToast('err', e instanceof Error ? e.message : String(e))
    }
  }, [])

  useEffect(() => {
    getSessionToken()
    refreshAll()
    const unsub = subscribeEvents((ev) => {
      if (ev.type === 'status') {
        setStatus(ev.status)
      } else if (ev.type === 'log') {
        setLogs((prev) => [...prev.slice(-200), { level: ev.level, message: ev.message, ts: ev.ts }])
      } else if (ev.type === 'smart_picker_progress') {
        setPickerRunning(true)
        setPickerProgress({
          stage: ev.stage,
          current: ev.current,
          total: ev.total,
          config_name: ev.config_name,
          message: ev.message,
        })
      } else if (ev.type === 'smart_picker_partial') {
        setPickerPartial((prev) => {
          const idx = prev.findIndex((x) => x.file_name === ev.item.file_name)
          if (idx >= 0) {
            const copy = [...prev]
            copy[idx] = ev.item
            return copy
          }
          return [...prev, ev.item]
        })
      } else if (ev.type === 'smart_picker_done') {
        setPickerRunning(false)
        setPickerProgress(null)
        setPickerResult(ev.result)
        refreshAll()
        showToast('ok', 'Умный подбор завершён')
      } else if (ev.type === 'smart_picker_error') {
        setPickerRunning(false)
        setPickerProgress(null)
        showToast('err', ev.message)
        refreshAll()
      } else if (ev.type === 'lab_progress') {
        setLabProgress({ task: ev.task, step: ev.step, percent: ev.percent })
      } else if (ev.type === 'update_available') {
        setUpdateInfo(ev.info)
      } else if (ev.type === 'update_progress') {
        setUpdateProgress({ stage: ev.stage, percent: ev.percent, message: ev.message })
      } else if (ev.type === 'update_done') {
        setUpdateProgress(null)
        setUpdateInfo(ev.info)
        refreshAll()
        showToast('ok', ev.message)
      } else if (ev.type === 'update_error') {
        setUpdateProgress(null)
        showToast('err', ev.message)
      }
    })
    return unsub
  }, [refreshAll])

  const handleApplyStrategy = async (fileName: string, mode: 'service' | 'standalone') => {
    setBusyAction('apply')
    try {
      const st = await api.applyStrategy(fileName, mode)
      setStatus(st)
      showToast(
        'ok',
        mode === 'service'
          ? `Стратегия ${fileName} установлена службой`
          : `Стратегия ${fileName} запущена автономно`,
      )
    } catch (e) {
      showToast('err', e instanceof Error ? e.message : String(e))
    } finally {
      setBusyAction(null)
    }
  }

  const handleStopZapret = async () => {
    setBusyAction('stop')
    try {
      setStatus(await api.stopZapret())
      showToast('ok', 'Zapret остановлен')
    } catch (e) {
      showToast('err', e instanceof Error ? e.message : String(e))
    } finally {
      setBusyAction(null)
    }
  }

  const handleStartCurrent = async () => {
    const target =
      strategies.find(
        (s) => s.name === status?.service_strategy || s.file_name === status?.active_strategy_guess,
      )?.file_name || strategies[0]?.file_name
    if (!target) return
    await handleApplyStrategy(target, status?.service_installed ? 'service' : 'standalone')
  }

  const handleRemoveService = async () => {
    setBusyAction('remove')
    try {
      setStatus(await api.removeService())
      showToast('ok', 'Служба zapret и WinDivert удалены')
    } catch (e) {
      showToast('err', e instanceof Error ? e.message : String(e))
    } finally {
      setBusyAction(null)
    }
  }

  const handleStartPicker = async (req: SmartPickerRequest) => {
    setPickerPartial([])
    setPickerResult(null)
    setPickerRunning(true)
    try {
      await api.startSmartPicker(req)
    } catch (e) {
      setPickerRunning(false)
      showToast('err', e instanceof Error ? e.message : String(e))
    }
  }

  const handleInstallUpdate = async () => {
    try {
      setUpdateProgress({ stage: 'start', percent: 5, message: 'Подготовка обновления...' })
      await api.installUpdate()
    } catch (e) {
      setUpdateProgress(null)
      showToast('err', e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <Layout
      activeTab={tab}
      onTabChange={setTab}
      status={status}
      updateInfo={updateInfo}
      updateProgress={updateProgress}
      busyAction={busyAction}
      onRefreshStatus={async () => {
        setBusyAction('refresh')
        await refreshAll()
        setBusyAction(null)
      }}
      onStopZapret={handleStopZapret}
      onStartCurrent={handleStartCurrent}
      onElevate={async () => {
        try {
          await api.relaunchElevated()
          showToast('ok', 'Перезапуск с правами администратора...')
          window.setTimeout(() => window.close(), 400)
        } catch (e) {
          showToast('err', e instanceof Error ? e.message : String(e))
        }
      }}
      onInstallUpdate={handleInstallUpdate}
      onExitApp={() => api.exitApp().then(() => window.close())}
    >
      {toast && (
        <div className="fixed bottom-6 right-6 z-50 flex items-center gap-2 rounded-lg border border-border-strong bg-elevated px-4 py-2.5 text-sm text-text shadow-lg">
          <span className={`status-dot ${toast.type === 'ok' ? 'bg-ok' : 'bg-err'}`} />
          <span>{toast.text}</span>
        </div>
      )}

      {tab === 'dashboard' && (
        <DashboardPage
          status={status}
          strategies={strategies}
          lastPicker={pickerResult}
          busyAction={busyAction}
          onApplyStrategy={handleApplyStrategy}
          onNavigate={setTab}
        />
      )}

      {tab === 'smart_picker' && (
        <SmartPickerPage
          strategies={strategies}
          running={pickerRunning}
          progress={pickerProgress}
          partialResults={pickerPartial}
          result={pickerResult}
          logs={logs}
          onStart={handleStartPicker}
          onCancel={() => api.cancelSmartPicker()}
          onApplyWinner={handleApplyStrategy}
        />
      )}

      {tab === 'lab' && (
        <NetworkLabPage
          labProgress={labProgress}
          onClearLabProgress={() => setLabProgress(null)}
        />
      )}

      {tab === 'strategies' && (
        <StrategiesPage
          strategies={strategies}
          activeStrategy={status?.service_strategy || status?.active_strategy_guess || null}
          busyAction={busyAction}
          onApplyStrategy={handleApplyStrategy}
          onRefreshStrategies={refreshAll}
        />
      )}

      {tab === 'settings' && (
        <SettingsPage
          updateInfo={updateInfo}
          updateInstalling={!!updateProgress}
          onUpdateInfoChange={setUpdateInfo}
          onInstallUpdate={handleInstallUpdate}
          onStatusChanged={refreshAll}
          onRemoveService={handleRemoveService}
        />
      )}
    </Layout>
  )
}
