import React, { useEffect, useState } from 'react'
import { Download, RefreshCw, Save, Trash2, Wrench } from 'lucide-react'
import { api } from '../api/client'
import type {
  AllSettingsResponse,
  SystemDiagnosticsReport,
  ZapretUpdateInfo,
} from '../api/types'

interface SettingsPageProps {
  updateInfo: ZapretUpdateInfo | null
  updateInstalling: boolean
  onUpdateInfoChange: (info: ZapretUpdateInfo) => void
  onInstallUpdate: () => void
  onStatusChanged: () => void
  onRemoveService: () => void
}

const LIST_FILES = [
  { id: 'list-general-user.txt', label: 'list-general-user.txt' },
  { id: 'list-exclude-user.txt', label: 'list-exclude-user.txt' },
  { id: 'ipset-exclude-user.txt', label: 'ipset-exclude-user.txt' },
  { id: 'targets.txt', label: 'targets.txt' },
]

export const SettingsPage: React.FC<SettingsPageProps> = ({
  updateInfo,
  updateInstalling,
  onUpdateInfoChange,
  onInstallUpdate,
  onStatusChanged,
  onRemoveService,
}) => {
  const [settings, setSettings] = useState<AllSettingsResponse | null>(null)
  const [gfMode, setGfMode] = useState('all')
  const [gfTcp, setGfTcp] = useState('1024-65535')
  const [gfUdp, setGfUdp] = useState('1024-65535')
  const [busy, setBusy] = useState<string | null>(null)
  const [msg, setMsg] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)

  const [activeList, setActiveList] = useState(LIST_FILES[0].id)
  const [listContent, setListContent] = useState('')
  const [diag, setDiag] = useState<SystemDiagnosticsReport | null>(null)

  const loadSettings = async () => {
    const s = await api.getSettings()
    setSettings(s)
    setGfMode(s.game_filter.mode)
    setGfTcp(s.game_filter.tcp_range)
    setGfUdp(s.game_filter.udp_range)
  }

  const loadList = async (name: string) => {
    const res = await api.readListFile(name)
    setListContent(res.content)
  }

  useEffect(() => {
    loadSettings().catch((e) => setErr(String(e)))
  }, [])

  useEffect(() => {
    loadList(activeList).catch((e) => setErr(String(e)))
  }, [activeList])

  const runAction = async (key: string, fn: () => Promise<void>, okText?: string) => {
    setBusy(key)
    setErr(null)
    setMsg(null)
    try {
      await fn()
      if (okText) setMsg(okText)
      onStatusChanged()
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(null)
    }
  }

  return (
    <div className="space-y-6">
      <div className="space-y-1">
        <h1 className="text-2xl font-medium tracking-[-0.015em] text-text">
          Настройки и среда Windows
        </h1>
        <p className="text-sm text-secondary">
          Game Filter, IPSet, активные фейки, пользовательские списки и диагностика конфликтов
        </p>
      </div>

      {msg && (
        <div className="card border-ok/30 bg-ok/10 py-3 text-xs text-ok">{msg}</div>
      )}
      {err && (
        <div className="card border-err/30 bg-err/10 py-3 text-xs text-err">{err}</div>
      )}

      {/* GitHub Auto-Updater */}
      <div className="card space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="space-y-1">
            <h2 className="text-base font-medium text-text">Обновления Zapret (GitHub)</h2>
            <p className="text-xs text-secondary">
              Репозиторий Flowseal/zapret-discord-youtube · пользовательские списки и Zapret Studio сохраняются
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              disabled={!!busy || updateInstalling}
              onClick={() =>
                runAction('upd-check', async () => {
                  const res = await api.checkUpdates()
                  onUpdateInfoChange(res)
                  if (!res.update_available && !res.error) {
                    setMsg(`Установлена актуальная версия ${res.local_version}`)
                  } else if (res.error) {
                    setErr(res.error)
                  }
                })
              }
              className="btn"
            >
              <RefreshCw
                className={`h-4 w-4 text-secondary ${busy === 'upd-check' ? 'animate-spin' : ''}`}
                strokeWidth={1.5}
              />
              <span>Проверить обновления</span>
            </button>

            <button
              disabled={
                !!busy ||
                updateInstalling ||
                !updateInfo?.update_available ||
                !updateInfo?.download_url
              }
              onClick={onInstallUpdate}
              className="btn-primary"
            >
              <Download className="h-4 w-4" strokeWidth={1.5} />
              <span>Установить обновление</span>
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="rounded-lg border border-border bg-bg p-3 space-y-1">
            <div className="text-xs text-muted">Текущая версия</div>
            <div className="font-mono text-sm font-medium text-text tabular-nums">
              {updateInfo?.local_version ?? '—'}
            </div>
          </div>
          <div className="rounded-lg border border-border bg-bg p-3 space-y-1">
            <div className="text-xs text-muted">Последняя на GitHub</div>
            <div className="flex items-center gap-2 font-mono text-sm font-medium text-text tabular-nums">
              {updateInfo?.update_available && <span className="status-dot bg-accent" />}
              <span>{updateInfo?.latest_version ?? 'не проверялось'}</span>
            </div>
          </div>
          <div className="rounded-lg border border-border bg-bg p-3 space-y-1">
            <div className="text-xs text-muted">Архив обновления</div>
            <div className="truncate font-mono text-xs text-secondary tabular-nums">
              {updateInfo?.asset_name
                ? `${updateInfo.asset_name} (${Math.round((updateInfo.asset_size_bytes ?? 0) / 1024)} КБ)`
                : '—'}
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-5 text-xs text-secondary">
          <label className="flex cursor-pointer items-center gap-2 hover:text-text">
            <input
              type="checkbox"
              checked={updateInfo?.config.auto_check_on_startup ?? true}
              disabled={!!busy || !updateInfo}
              onChange={(e) => {
                if (!updateInfo) return
                const checked = e.target.checked
                runAction('upd-cfg-check', async () => {
                  const res = await api.setUpdaterConfig({
                    auto_check_on_startup: checked,
                    auto_install: updateInfo.config.auto_install,
                  })
                  onUpdateInfoChange(res)
                })
              }}
              className="accent-accent"
            />
            <span>Проверять обновления при запуске</span>
          </label>

          <label className="flex cursor-pointer items-center gap-2 hover:text-text">
            <input
              type="checkbox"
              checked={updateInfo?.config.auto_install ?? false}
              disabled={!!busy || !updateInfo}
              onChange={(e) => {
                if (!updateInfo) return
                const checked = e.target.checked
                runAction('upd-cfg-inst', async () => {
                  const res = await api.setUpdaterConfig({
                    auto_check_on_startup: updateInfo.config.auto_check_on_startup,
                    auto_install: checked,
                  })
                  onUpdateInfoChange(res)
                })
              }}
              className="accent-accent"
            />
            <span>Автоматически устанавливать обновления при запуске в папку Zapret</span>
          </label>
        </div>

        {updateInfo?.changelog && (
          <details className="rounded-lg border border-border bg-bg p-3 text-xs">
            <summary className="cursor-pointer font-medium text-secondary hover:text-text">
              Список изменений релиза {updateInfo.latest_version}
            </summary>
            <pre className="mt-2 max-h-48 overflow-y-auto whitespace-pre-wrap font-mono text-xs text-muted">
              {updateInfo.changelog}
            </pre>
          </details>
        )}
      </div>

      {/* YouTube WS (Zapret 2.0 Googlevideo wssize) */}
      <div className="card space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="space-y-1">
            <h2 className="text-base font-medium text-text">
              YouTube WS (профиль googlevideo wssize)
            </h2>
            <p className="text-xs text-secondary">
              Отдельный Lua-профиль Zapret 2.0 для прогрузки видео с googlevideo.com
            </p>
          </div>
          <span className="font-mono text-xs text-secondary">
            {settings?.youtube_ws.mode ?? '—'}
          </span>
        </div>
        <div className="flex flex-wrap gap-2">
          {(
            [
              { id: 'ws-disorder', label: 'ws-disorder (по умолчанию)' },
              { id: 'ws-disorder2', label: 'ws-disorder2' },
              { id: 'ws-fake', label: 'ws-fake' },
              { id: 'disabled', label: 'disabled' },
            ] as const
          ).map((m) => (
            <button
              key={m.id}
              disabled={!!busy}
              onClick={() =>
                runAction(
                  `ytws-${m.id}`,
                  async () => setSettings(await api.setYoutubeWs(m.id)),
                  `YouTube WS переключён в режим ${m.id}. Переустановите службу для применения`,
                )
              }
              className={`btn font-mono text-xs ${
                settings?.youtube_ws.mode === m.id ? 'border-border-strong bg-hover text-text' : ''
              }`}
            >
              {settings?.youtube_ws.mode === m.id && <span className="status-dot bg-accent" />}
              <span>{m.label}</span>
            </button>
          ))}
        </div>
        <p className="text-xs text-muted">
          Помогает восстановить загрузку видеопотока YouTube за счёт уменьшения window size (при включении тест YouTubeVideoRedirect может показывать ошибку даже при рабочей прогрузке видео)
        </p>
      </div>

      {/* GameFilter + IPSet */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <div className="card space-y-4">
          <h2 className="text-base font-medium text-text">Game Filter (игровые порты)</h2>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1.5 block text-xs text-muted">Режим</label>
              <select
                value={gfMode}
                onChange={(e) => setGfMode(e.target.value)}
                className="input font-mono text-xs"
              >
                <option value="disabled">disabled</option>
                <option value="all">all (TCP + UDP)</option>
                <option value="tcp">tcp</option>
                <option value="udp">udp</option>
              </select>
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">TCP порты</label>
              <input
                value={gfTcp}
                onChange={(e) => setGfTcp(e.target.value)}
                className="input font-mono text-xs"
              />
            </div>
            <div>
              <label className="mb-1.5 block text-xs text-muted">UDP порты</label>
              <input
                value={gfUdp}
                onChange={(e) => setGfUdp(e.target.value)}
                className="input font-mono text-xs"
              />
            </div>
          </div>
          <button
            disabled={!!busy}
            onClick={() =>
              runAction(
                'gf',
                async () => {
                  const s = await api.setGameFilter({
                    mode: gfMode,
                    tcp_range: gfTcp,
                    udp_range: gfUdp,
                  })
                  setSettings(s)
                },
                'Game Filter обновлён. Перезапустите службу для применения',
              )
            }
            className="btn-primary"
          >
            <Save className="h-4 w-4" strokeWidth={1.5} />
            <span>Сохранить Game Filter</span>
          </button>
        </div>

        <div className="card space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="text-base font-medium text-text">IPSet фильтр (ipset-all.txt)</h2>
            <span className="font-mono text-xs tabular-nums text-secondary">
              {settings?.ipset.mode ?? '—'} · {settings?.ipset.line_count ?? 0} строк
            </span>
          </div>
          <div className="flex flex-wrap gap-2">
            {(['loaded', 'none', 'any'] as const).map((m) => (
              <button
                key={m}
                disabled={!!busy}
                onClick={() =>
                  runAction(
                    `ipset-${m}`,
                    async () => setSettings(await api.setIpsetMode(m)),
                    `IPSet переключён в режим ${m}`,
                  )
                }
                className={`btn font-mono text-xs ${
                  settings?.ipset.mode === m ? 'border-border-strong bg-hover text-text' : ''
                }`}
              >
                {settings?.ipset.mode === m && <span className="status-dot bg-accent" />}
                <span>{m}</span>
              </button>
            ))}
            <button
              disabled={!!busy}
              onClick={() =>
                runAction(
                  'ipset-upd',
                  async () => setSettings(await api.updateIpsetFromGithub()),
                  'ipset-all.txt обновлён с GitHub',
                )
              }
              className="btn text-xs"
            >
              <Download className="h-4 w-4 text-secondary" strokeWidth={1.5} />
              <span>Обновить с GitHub</span>
            </button>
          </div>
          <p className="text-xs text-secondary">
            loaded — фильтрация по списку IP; none — только hostlist; any — весь трафик через фильтр
          </p>
        </div>
      </div>

      {/* Active Fakes */}
      {settings && (
        <div className="card space-y-4">
          <h2 className="text-base font-medium text-text">Активные бинарные фейки (bin/*.bin)</h2>
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            <div>
              <label className="mb-1.5 block text-xs text-muted">
                ACTIVE_DISCORD_UDP.bin (текущий:{' '}
                <span className="font-mono text-text">
                  {settings.fakes.current_discord_fake ?? 'не совпал'}
                </span>
                )
              </label>
              <select
                value={settings.fakes.current_discord_fake ?? ''}
                disabled={!!busy}
                onChange={(e) => {
                  const val = e.target.value
                  if (!val) return
                  runAction(
                    'fake-dc',
                    async () => setSettings(await api.replaceActiveFake('discord', val)),
                    `ACTIVE_DISCORD_UDP.bin заменён на ${val}`,
                  )
                }}
                className="input font-mono text-xs"
              >
                <option value="">Выберите .bin</option>
                {settings.fakes.available_bins.map((b) => (
                  <option key={b.file_name} value={b.file_name}>
                    {b.file_name} ({b.size_bytes} B)
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="mb-1.5 block text-xs text-muted">
                ACTIVE_GAME_UDP.bin (текущий:{' '}
                <span className="font-mono text-text">
                  {settings.fakes.current_game_fake ?? 'не совпал'}
                </span>
                )
              </label>
              <select
                value={settings.fakes.current_game_fake ?? ''}
                disabled={!!busy}
                onChange={(e) => {
                  const val = e.target.value
                  if (!val) return
                  runAction(
                    'fake-game',
                    async () => setSettings(await api.replaceActiveFake('game', val)),
                    `ACTIVE_GAME_UDP.bin заменён на ${val}`,
                  )
                }}
                className="input font-mono text-xs"
              >
                <option value="">Выберите .bin</option>
                {settings.fakes.available_bins.map((b) => (
                  <option key={b.file_name} value={b.file_name}>
                    {b.file_name} ({b.size_bytes} B)
                  </option>
                ))}
              </select>
            </div>
          </div>
        </div>
      )}

      {/* User Lists Editor */}
      <div className="card space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-base font-medium text-text">Редактор списков доменов и IP</h2>
          <div className="flex flex-wrap gap-2">
            {LIST_FILES.map((f) => (
              <button
                key={f.id}
                onClick={() => setActiveList(f.id)}
                className={`btn font-mono text-xs ${
                  activeList === f.id ? 'border-border-strong bg-hover text-text' : ''
                }`}
              >
                {activeList === f.id && <span className="status-dot bg-accent" />}
                <span>{f.label}</span>
              </button>
            ))}
          </div>
        </div>
        <textarea
          rows={9}
          value={listContent}
          onChange={(e) => setListContent(e.target.value)}
          className="textarea-input font-mono leading-relaxed"
        />
        <div className="flex justify-end">
          <button
            disabled={!!busy}
            onClick={() =>
              runAction(
                'save-list',
                async () => {
                  await api.writeListFile(activeList, listContent)
                  await loadList(activeList)
                },
                `Файл ${activeList} сохранён`,
              )
            }
            className="btn-primary"
          >
            <Save className="h-4 w-4" strokeWidth={1.5} />
            <span>Сохранить {activeList}</span>
          </button>
        </div>
      </div>

      {/* System Diagnostics */}
      <div className="card space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-base font-medium text-text">Системная диагностика Windows</h2>
          <div className="flex flex-wrap items-center gap-2">
            <button
              disabled={!!busy}
              onClick={() =>
                runAction('diag', async () => {
                  setDiag(await api.runSystemDiagnostics())
                })
              }
              className="btn-primary"
            >
              <RefreshCw
                className={`h-4 w-4 ${busy === 'diag' ? 'animate-spin' : ''}`}
                strokeWidth={1.5}
              />
              <span>Запустить диагностику</span>
            </button>
            <button
              disabled={!!busy}
              onClick={() =>
                runAction('clear-dc', async () => {
                  const res = await api.clearDiscordCache()
                  setMsg(res.message)
                })
              }
              className="btn"
            >
              <Wrench className="h-4 w-4 text-secondary" strokeWidth={1.5} />
              <span>Очистить кэш Discord</span>
            </button>
            <button disabled={!!busy} onClick={onRemoveService} className="btn-danger">
              <Trash2 className="h-4 w-4" strokeWidth={1.5} />
              <span>Удалить службу zapret</span>
            </button>
          </div>
        </div>

        {diag && (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {diag.checks.map((c) => (
              <div
                key={c.id}
                className="flex items-start justify-between gap-3 rounded-lg border border-border bg-bg p-3.5 text-xs"
              >
                <div className="space-y-1">
                  <div className="flex items-center gap-2 font-medium text-text">
                    <span
                      className={`status-dot ${
                        c.status === 'ok'
                          ? 'bg-ok'
                          : c.status === 'warn'
                            ? 'bg-warn'
                            : 'bg-err'
                      }`}
                    />
                    <span>{c.name}</span>
                  </div>
                  <div className="pl-3.5 text-secondary">{c.message}</div>
                  {c.detail && (
                    <div className="pl-3.5 font-mono text-xs text-muted">{c.detail}</div>
                  )}
                </div>
                {c.can_auto_fix && c.fix_action === 'fix_timestamps' && (
                  <button
                    onClick={() =>
                      runAction(
                        'fix-ts',
                        async () => {
                          await api.fixTcpTimestamps()
                          setDiag(await api.runSystemDiagnostics())
                        },
                        'TCP Timestamps включены',
                      )
                    }
                    className="btn shrink-0 text-xs"
                  >
                    Исправить
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}
