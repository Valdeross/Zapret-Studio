<div align="center">
  <img src="assets/icon-master.png" alt="Zapret Studio" width="112" height="112" />
  <h1>Zapret Studio</h1>
  <p>
    Нативный десктопный интерфейс, умный подбор стратегий и лаборатория диагностики ТСПУ / IP-пулов для <strong>Zapret 2 (winws2.exe + Lua)</strong> на Windows
  </p>

  <p>
    <img src="https://img.shields.io/badge/Rust-1.85%2B-18181b?style=flat-square&logo=rust&logoColor=ededed" alt="Rust" />
    <img src="https://img.shields.io/badge/React-18%20%2B%20TypeScript-18181b?style=flat-square&logo=react&logoColor=5b9bf8" alt="React" />
    <img src="https://img.shields.io/badge/Zapret-2.0%20(winws2)-18181b?style=flat-square&colorA=18181b&colorB=5b9bf8" alt="Zapret 2.0" />
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-18181b?style=flat-square&logo=windows&logoColor=ededed" alt="Windows" />
    <img src="https://img.shields.io/badge/License-MIT-18181b?style=flat-square" alt="MIT License" />
  </p>
</div>

---

## О проекте

**Zapret Studio** заменяет ручную работу с консольными скриптами `service.bat` и `test zapret.ps1`, объединяя управление службой Windows `zapret`, многоэтапный подбор оптимальных стратегий и глубокую сетевую диагностику в одном лёгком исполняемом файле (`~4 МБ`) на **Rust + Edge WebView (`--app`)** с иконкой в системном трее.

### Ключевые возможности

- **Управление ядром Zapret 2 (`winws2.exe`) и v1 (`winws.exe`)**
  - Установка, переустановка, запуск, остановка и удаление службы Windows `zapret` и драйвера `WinDivert`, а также автономный запуск выбранной стратегии без установки службы.
  - Автоматическая миграция существующей службы со старого `winws.exe` на `winws2.exe`.
  - Управление параметрами `YouTube WS` (`ws-disorder`, `ws-disorder2`, `ws-fake`, `disabled`), `Game Filter` (TCP/UDP диапазоны портов), `IPSet` (`loaded` / `none` / `any` + обновление с GitHub) и активными UDP-фейками (`ACTIVE_DISCORD_UDP.bin`, `ACTIVE_GAME_UDP.bin`).
  - Встроенный редактор пользовательских списков (`list-general-user.txt`, `list-exclude-user.txt`, `ipset-exclude-user.txt`, `targets.txt`) и системная диагностика Windows (BFE, TCP Timestamps с авто-исправлением, конфликты драйверов, кэш Discord).

- **Умный подбор конфига (Smart Config Picker)**
  - Готовые профили весов: **Discord + Dead by Daylight + AWS**, *Сбалансированный*, *Фокус на Discord*, *YouTube и видеопоток*.
  - Автоматическая временная остановка службы на время теста и гарантированное восстановление исходного состояния и `ipset-all.txt` через `TestSessionGuard` + `state_recovery.json`.
  - 4 этапа: **Baseline (без Zapret)** → **Скрининг** → **Глубокий бенчмарк Топ-N** (HTTP/1.1, TLS 1.2/1.3, 64 КБ payload, Discord Voice/STUN/Media, DBD/BHVR/GameLift) → **Автоподбор `ACTIVE_DISCORD_UDP.bin`**.
  - Сохранение подробных отчётов (`.json` и `.txt`) в `utils/test results/`.

- **Лаборатория ТСПУ, IP-пулов и сетевых ограничений**
  - Поддержка **A/B сравнения** (*Без Zapret* vs *С текущим Zapret*).
  - **ТСПУ / DPI**: тест TCP 16–20 КБ freeze (`dpi-checkers` + встроенный fallback, с изоляцией от системного прокси `--noproxy *`), классификатор блокировок (`OK`, `TSPU_16KB_FREEZE`, `DPI_SNI_RST`, `DPI_SNI_DROP`, `IP_BLACKHOLE`, `DNS_HIJACK_OR_MITM`, `GEO_BLOCK`), оценка дистанции до ТСПУ (TTL) и проверка Discord Voice (RFC 5389 UDP STUN + QUIC UDP/443).
  - **Матрица IP-пулов**: проверка Cloudflare, AWS / CloudFront / GameLift (включая выборку из `ipset-amazon.txt`), Dead by Daylight (BHVR), Discord, Google/YouTube, Hetzner, OVH и пользовательских IP/доменов с точным разделением на **ТСПУ (устраняется Zapret)**, **жёсткий IP-бан (нужен VPN)** и **геоблок (403/451)**.
  - **Сетевые ограничения**: детектор подмены DNS (Системный DNS vs DoH Cloudflare/Google), проверка UDP/53, DoT/853, DoH/443, Path MTU, IPv6, тест шейпинга скорости и матрица портов.

- **Инспектор и конструктор стратегий**
  - Разбор `.bat` файлов по секциям `--new` с отображением `--name`, `--payload`, фильтров L7, методов `--lua-desync` / `--dpi-desync` и диагностикой синтаксических ошибок.
  - Клонирование и создание пользовательских `.bat` стратегий.

- **Автообновление с GitHub**
  - Проверка новых релизов `Flowseal/zapret-discord-youtube` при запуске и безопасная установка прямо в папку Zapret с сохранением `gui\`, `ZapretGUI.exe`, пользовательских списков (`*-user.txt`), `Game Filter`, `YouTube WS` и кастомных `.bat`.

---

## Архитектура

```mermaid
flowchart LR
    subgraph Desktop["Native Windows Shell"]
        TRAY["Win32 Tray + Edge --app Window"]
        UI["React 18 + TypeScript + Tailwind UI (embedded)"]
        TRAY --> UI
    end

    subgraph Backend["Rust Core (Tokio + Axum, 127.0.0.1)"]
        API["REST API + WebSocket (Session Token)"]
        ZAP["zapret/ (bat_parser, service, settings, updater)"]
        SP["smart_picker/ (Baseline -> Screening -> Deep -> Fake Tune)"]
        LAB["diagnostics/ (TSPU 16-20KB, STUN/QUIC, IP Pools, DNS/MTU)"]
        API --> ZAP
        API --> SP
        API --> LAB
    end

    UI <-->|"HTTP + WS"| API
    ZAP -->|"sc.exe / Registry / winws2.exe"| SYS["C:\Users\...\Zapret (bin, lua, lists, *.bat)"]
    SP --> ZAP
    SP --> LAB
```

### Стек технологий

| Слой | Технологии |
| :--- | :--- |
| **Backend** | Rust (`x86_64-pc-windows-gnu`), Tokio, Axum + WebSocket, Reqwest (`native-tls` / Schannel), `rust-embed`, `windows-sys` |
| **Frontend** | React 18, TypeScript, Vite, Tailwind CSS, Lucide Icons |
| **Desktop & Tray** | Нативное окно Microsoft Edge (`--app`) + Win32 `Shell_NotifyIconW` (трей), встроенные PE-иконки (`windres`) |

---

## Сборка из исходников

### Требования
- **Windows 10 / 11 (x64)**
- **Node.js 20+** (`npm`)
- **Rust** (`stable-x86_64-pc-windows-gnu` или `msvc`) + `windres.exe` (при сборке через `x86_64-pc-windows-gnu` — из `WinLibs MinGW-w64`)

### Быстрая сборка

Поместите папку проекта как `gui\` внутри вашей директории Zapret (рядом с `bin\`, `lists\`, `lua\`, `service.bat`) и выполните:

```powershell
cd gui
.\build.ps1
```

Скрипт соберёт фронтенд (`frontend/dist`), прогонит юнит-тесты `cargo test`, скомпилирует оптимизированный `ZapretGUI.exe` (с встроенным фронтендом и иконками) и скопирует его в корень папки Zapret.

### Ручная сборка

```powershell
# 1. Сборка UI
cd frontend
npm install
npm run build

# 2. Тесты и сборка Rust-бинарника
cd ..
cargo test
cargo build --release
```

---

## Структура проекта

```text
gui/
├── assets/                 # Мастер-иконка, .ico ресурсы (app + tray) и app.rc
├── frontend/               # React + TypeScript + Tailwind UI
│   ├── public/             # Favicon, PNG-иконки и manifest.webmanifest
│   └── src/
│       ├── api/            # Типизированный REST и WebSocket клиент
│       ├── components/     # Layout, статус-индикаторы
│       ├── pages/          # Dashboard, SmartPicker, NetworkLab, Strategies, Settings
│       └── styles/         # Графитовая система дизайн-токенов
├── src/
│   ├── diagnostics/        # ТСПУ/DPI (16-20КБ, STUN, QUIC, TTL), IP-пулы, ограничения сети
│   ├── smart_picker/       # Движок многоэтапного подбора и оценки стратегий
│   ├── zapret/             # Парсер winws2/winws .bat, служба Windows, настройки, автообновление
│   ├── api.rs              # HTTP + WebSocket роутер с защитой X-Session-Token
│   ├── models.rs           # Общие DTO и события WebSocket
│   ├── tray.rs             # Системный трей Win32 и запуск окна Edge --app
│   └── main.rs             # Точка входа, миграция службы и автопроверка обновлений
├── build.rs                # Встраивание PE-ресурсов иконок через windres.exe
├── build.ps1               # Скрипт полной сборки и деплоя
├── Cargo.toml
└── LICENSE
```

---

## Лицензия

Распространяется под лицензией [MIT](LICENSE).
