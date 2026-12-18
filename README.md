# Yandex.Code

вайбкод но в я.музыке

ИИ-кодер для Яндекс Музыки: аддон PulseSync с интерфейсом в стиле Claude Code и локальный сервер на Rust, который держит провайдеров ИИ, ключи и весь сетевой доступ.

## Архитектура

```text
Яндекс Музыка + PulseSync
  [Yandex.Code Client]  (аддон, src/)
        |  HTTP только на 127.0.0.1:44983
        v
  [Yandex.Code Server]  (трей-приложение, server/)
        |  HTTPS / HTTP к провайдеру
        v
  OpenAI / DeepSeek / Ollama (127.0.0.1:11434) / любой OpenAI-compatible
```

- Клиент не знает ключей и не ходит в интернет. Его `allowedUrls` содержит только `http://127.0.0.1:44983`.
- Сервер слушает только loopback, скрывается в трей и сам вызывает провайдера, включая локальную Ollama.
- Конфиг и лог: `%APPDATA%\Yandex.Code\config.json` и `%APPDATA%\Yandex.Code\server.log`.

## Быстрый старт

1. Собери и запусти сервер:

```bash
cd server
cargo build --release
./target/release/yandex-code-server.exe
```

Появится уведомление `Y.CS запущен!` и иконка в трее. Сервер слушает `127.0.0.1:44983`.

2. Собери и установи аддон:

```bash
yarn install
yarn build:sync
```

3. Открой PulseSync и Яндекс Музыку, нажми кнопку `Yandex.Code` в панели плеера.

Для разработки аддона: `yarn dev` (сборка и автообновление в клиенте).

## Сервер

Подробности: [server/README.md](./server/README.md).

- Один процесс, одно окно в трее. Правый клик по иконке: `Открыть config.json`, `Открыть http://127.0.0.1:44983`, `Выход`. Двойной клик повторяет уведомление.
- Команда клиента типизирована: сервер определяет тип (`ping`, `status`, `config`, `models`, `chat`), выполняет ее и отвечает JSON.
- Конфиг перечитывается на каждом запросе, перезапуск после правки не нужен.
- Если порт занят, сервер показывает окно с ошибкой и завершается.

### Конфиг

Создается автоматически при первом запуске:

```json
{
  "active": "ollama",
  "providers": {
    "ollama": {
      "kind": "ollama",
      "base_url": "http://127.0.0.1:11434",
      "model": "qwen2.5-coder:7b",
      "api_key": ""
    },
    "deepseek": {
      "kind": "openai",
      "base_url": "https://api.deepseek.com/v1",
      "model": "deepseek-chat",
      "api_key": ""
    },
    "openai": {
      "kind": "openai",
      "base_url": "https://api.openai.com/v1",
      "model": "gpt-4o-mini",
      "api_key": ""
    }
  },
  "system_prompt": "Ты - Yandex.Code, ИИ-ассистент для написания кода."
}
```

`kind` бывает `ollama` (нативный `/api/chat`) и `openai` (OpenAI-compatible `/chat/completions`). Ключ нужен только для внешних провайдеров; Ollama работает без ключа.

Путь к конфигу можно переопределить переменной `YANDEX_CODE_CONFIG`.

### HTTP API

| Метод и путь | Назначение |
| --- | --- |
| `GET /health` | Проверка, что сервер жив |
| `GET /api/info` | Активный провайдер и модель без секретов |
| `POST /api/command` | Основная команда |

Тело команды:

```json
{ "type": "chat", "messages": [{ "role": "user", "content": "привет" }] }
```

Дополнительно: `provider` и `model` переопределяют провайдера и модель для одного запроса. Ответ: `{ "ok": true, "type": "chat", "result": { "content": "...", "provider": "ollama", "model": "..." } }` или `{ "ok": false, "type": "chat", "error": "..." }`.

## Клиент

- Кнопка `Yandex.Code` в панели плеера открывает темное окно в стиле Claude Code: история чата, подсветка блоков кода, индикатор сервера и модели.
- История и выбранный провайдер сохраняются в `storage` аддона.
- Команды: `/help`, `/clear`, `/ping`, `/status`, `/models`, `/provider <имя>`, `/provider reset`, `/model <имя>`, `/model reset`, `/exit`.
- Если сервер не запущен, клиент показывает баннер и подсказку запустить `Yandex.Code Server`.
- `Enter` отправляет, `Shift+Enter` переносит строку, `Esc` закрывает окно.

## Структура проекта

- `addon.config.mjs`: метаданные аддона, `allowedUrls` и параметры сборки.
- `src/main.tsx`: кнопка плеера и регистрация аддона.
- `src/CodeModal.tsx`: интерфейс клиента в стиле Claude Code.
- `src/server.ts`: HTTP-клиент к `127.0.0.1:44983`.
- `src/settings.ts`: настройки аддона.
- `server/`: Rust-сервер, трей, конфиг и провайдеры.
- `addon/`: статические файлы аддона.
- `vite.config.ts`: сборка через `@pulsesync/addon-sdk`.

## Безопасность

- Сервер биндится только на `127.0.0.1:44983` и не доступен из сети.
- Ключи API хранятся только в конфиге сервера и никогда не попадают в аддон.
- Клиент не может обращаться к провайдерам напрямую: `allowedUrls` аддона ограничен локальным сервером.

## Лицензия

Проект использует смешанное лицензирование:

- **Собственный код** - [Mozilla Public License 2.0](./LICENSE).
- **Материалы шаблона PulseSync** - PulseSync Addon Development License 1.1: [русский текст](./LICENSE.ru.md) | [English](./LICENSE.PulseSync).

Границы применения и правило разметки файлов описаны в [NOTICE](./NOTICE).

Copyright (c) 2026 itzdanti.