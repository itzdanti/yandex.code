/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import type { ChangeEvent, KeyboardEvent as ReactKeyboardEvent } from 'react'
import { logger, storage, type RenderModalProps } from '@pulsesync/addon-sdk'

import { SERVER_ORIGIN, serverApi, type ChatMessagePayload, type StatusResult } from './server'

type MessageKind = 'error' | 'info'

interface UiMessage {
    id: string
    role: 'user' | 'assistant'
    content: string
    kind?: MessageKind
    provider?: string
    model?: string
}

const HISTORY_KEY = 'yandex-code:history'
const PROVIDER_KEY = 'yandex-code:provider'
const MODEL_KEY = 'yandex-code:model'
const MAX_HISTORY = 100
const MAX_CONTEXT_MESSAGES = 40

const HELP_TEXT = [
    'Команды:',
    '  /help            - показать этот список',
    '  /clear           - очистить историю чата',
    '  /ping            - проверить связь с сервером',
    '  /status          - состояние сервера, провайдер и модель',
    '  /models          - список моделей активного провайдера',
    '  /provider        - показать провайдеров',
    '  /provider <имя>  - выбрать провайдера (ollama, deepseek, openai)',
    '  /provider reset  - вернуть провайдера из config.json',
    '  /model <имя>     - переопределить модель для запросов',
    '  /model reset     - вернуть модель из config.json',
    '  /exit            - закрыть окно',
    '',
    'Enter - отправить, Shift+Enter - новая строка.',
].join('\n')

function newId() {
    return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`
}

function formatUptime(totalSeconds: number) {
    const hours = Math.floor(totalSeconds / 3600)
    const minutes = Math.floor((totalSeconds % 3600) / 60)
    const seconds = totalSeconds % 60
    if (hours > 0) return `${hours}ч ${minutes}м ${seconds}с`
    if (minutes > 0) return `${minutes}м ${seconds}с`
    return `${seconds}с`
}

function formatStatus(status: StatusResult, providerOverride: string, modelOverride: string) {
    const lines = [
        `${status.name} v${status.version}`,
        `Слушает: ${status.listen}`,
        `Аптайм: ${formatUptime(status.uptime_secs)}`,
        `Активный провайдер: ${status.active} (${status.model})`,
        `Переопределения клиента: провайдер=${providerOverride || '-'}, модель=${modelOverride || '-'}`,
        `Конфиг: ${status.config_path}`,
        '',
        'Провайдеры:',
        ...status.providers.map(
            provider =>
                `  ${provider.name}${provider.active ? ' [active]' : ''} - ${provider.kind}, ${provider.model}, ключ: ${
                    provider.has_key ? 'есть' : 'нет'
                }, ${provider.base_url}`,
        ),
    ]
    return lines.join('\n')
}

function renderContent(content: string) {
    const blocks = content.split('```')
    return blocks.map((block, index) => {
        if (index % 2 === 0) {
            if (!block) return null
            return (
                <div key={index} className="yc-text">
                    {block}
                </div>
            )
        }
        const withoutLanguage = block.replace(/^[A-Za-z0-9_+-]*\r?\n/, '')
        return (
            <pre key={index} className="yc-code">
                <code>{withoutLanguage.replace(/\r?\n$/, '')}</code>
            </pre>
        )
    })
}

export function CodeModal({ controller }: RenderModalProps) {
    const [messages, setMessages] = useState<UiMessage[]>([])
    const [input, setInput] = useState('')
    const [busy, setBusy] = useState(false)
    const [loaded, setLoaded] = useState(false)
    const [online, setOnline] = useState<boolean | null>(null)
    const [status, setStatus] = useState<StatusResult | null>(null)
    const [providerOverride, setProviderOverride] = useState('')
    const [modelOverride, setModelOverride] = useState('')
    const [thinkingDots, setThinkingDots] = useState(1)

    const listRef = useRef<HTMLDivElement>(null)
    const inputRef = useRef<HTMLTextAreaElement>(null)
    const providerRef = useRef('')
    const modelRef = useRef('')

    providerRef.current = providerOverride
    modelRef.current = modelOverride

    const persistMessages = useCallback((next: UiMessage[]) => {
        const trimmed = next.slice(-MAX_HISTORY)
        void storage
            .set(
                HISTORY_KEY,
                trimmed.map(message => ({
                    id: message.id,
                    role: message.role,
                    content: message.content,
                    ...(message.kind ? { kind: message.kind } : {}),
                    ...(message.provider ? { provider: message.provider } : {}),
                    ...(message.model ? { model: message.model } : {}),
                })),
            )
            .catch(error => logger.warn('Yandex.Code: не удалось сохранить историю', error))
    }, [])

    const updateMessages = useCallback(
        (updater: (current: UiMessage[]) => UiMessage[]) => {
            setMessages(current => {
                const next = updater(current).slice(-MAX_HISTORY)
                persistMessages(next)
                return next
            })
        },
        [persistMessages],
    )

    const pushMessage = useCallback(
        (message: Omit<UiMessage, 'id'>) => {
            updateMessages(current => [...current, { ...message, id: newId() }])
        },
        [updateMessages],
    )

    const refreshStatus = useCallback(async (signal?: AbortSignal) => {
        try {
            const result = await serverApi.status(signal)
            setStatus(result)
            setOnline(true)
            return result
        } catch (error) {
            if (error instanceof Error && error.name === 'AbortError') return null
            setOnline(false)
            return null
        }
    }, [])

    useEffect(() => {
        let cancelled = false
        const signal = controller.signal

        async function boot() {
            try {
                const [savedHistory, savedProvider, savedModel] = await Promise.all([
                    storage.get<UiMessage[]>(HISTORY_KEY),
                    storage.get<string>(PROVIDER_KEY),
                    storage.get<string>(MODEL_KEY),
                ])
                if (cancelled) return
                if (Array.isArray(savedHistory)) {
                    setMessages(
                        savedHistory.filter(
                            item =>
                                item &&
                                typeof item.id === 'string' &&
                                (item.role === 'user' || item.role === 'assistant') &&
                                typeof item.content === 'string',
                        ),
                    )
                }
                if (typeof savedProvider === 'string') {
                    setProviderOverride(savedProvider)
                    providerRef.current = savedProvider
                }
                if (typeof savedModel === 'string') {
                    setModelOverride(savedModel)
                    modelRef.current = savedModel
                }
            } catch (error) {
                logger.warn('Yandex.Code: не удалось загрузить историю', error)
            } finally {
                if (!cancelled) setLoaded(true)
            }
            if (!cancelled) await refreshStatus(signal)
        }

        void boot()
        return () => {
            cancelled = true
        }
    }, [controller, refreshStatus])

    useEffect(() => {
        const element = listRef.current
        if (element) element.scrollTop = element.scrollHeight
    }, [messages, busy])

    useEffect(() => {
        inputRef.current?.focus()
    }, [])

    useEffect(() => {
        if (!busy) {
            setThinkingDots(1)
            return
        }
        const timer = window.setInterval(() => setThinkingDots(dots => (dots % 3) + 1), 400)
        return () => window.clearInterval(timer)
    }, [busy])

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key === 'Escape') controller.close(false)
        }
        window.addEventListener('keydown', onKeyDown)
        return () => window.removeEventListener('keydown', onKeyDown)
    }, [controller])

    const setProvider = useCallback(async (value: string) => {
        setProviderOverride(value)
        providerRef.current = value
        if (value) await storage.set(PROVIDER_KEY, value)
        else await storage.remove(PROVIDER_KEY)
    }, [])

    const setModel = useCallback(async (value: string) => {
        setModelOverride(value)
        modelRef.current = value
        if (value) await storage.set(MODEL_KEY, value)
        else await storage.remove(MODEL_KEY)
    }, [])

    const handleSlash = useCallback(
        async (commandLine: string) => {
            const [rawCommand, ...rest] = commandLine.slice(1).trim().split(/\s+/)
            const commandName = rawCommand.toLowerCase()
            const argument = rest.join(' ').trim()

            try {
                switch (commandName) {
                    case 'help':
                        pushMessage({ role: 'assistant', content: HELP_TEXT, kind: 'info' })
                        return
                    case 'clear':
                        setMessages([])
                        void storage.remove(HISTORY_KEY)
                        return
                    case 'exit':
                    case 'quit':
                        controller.close(false)
                        return
                    case 'ping': {
                        const result = await serverApi.ping(controller.signal)
                        setOnline(true)
                        pushMessage({
                            role: 'assistant',
                            content: `pong (${new Date(result.time).toLocaleTimeString()})`,
                            kind: 'info',
                        })
                        return
                    }
                    case 'status': {
                        const result = await serverApi.status(controller.signal)
                        setStatus(result)
                        setOnline(true)
                        pushMessage({
                            role: 'assistant',
                            content: formatStatus(result, providerRef.current, modelRef.current),
                            kind: 'info',
                        })
                        return
                    }
                    case 'models': {
                        const result = await serverApi.models(providerRef.current || undefined, controller.signal)
                        setOnline(true)
                        pushMessage({
                            role: 'assistant',
                            content: result.models.length
                                ? `Модели ${result.provider}:\n${result.models.map(model => `  ${model}`).join('\n')}`
                                : `Провайдер ${result.provider} не вернул моделей`,
                            kind: 'info',
                        })
                        return
                    }
                    case 'provider': {
                        if (!argument) {
                            const current = status ?? (await refreshStatus(controller.signal))
                            if (!current) {
                                pushMessage({
                                    role: 'assistant',
                                    content: 'Сервер Yandex.Code недоступен (127.0.0.1:44983).',
                                    kind: 'error',
                                })
                                return
                            }
                            const lines = [
                                `Провайдер в config.json: ${current.active}`,
                                `Переопределение клиента: ${providerRef.current || '-'}`,
                                '',
                                'Доступные провайдеры:',
                                ...current.providers.map(
                                    provider => `  ${provider.name} - ${provider.kind}, ${provider.model}${provider.active ? ' [active]' : ''}`,
                                ),
                                '',
                                'Использование: /provider <имя> или /provider reset',
                            ]
                            pushMessage({ role: 'assistant', content: lines.join('\n'), kind: 'info' })
                            return
                        }
                        if (argument === 'reset' || argument === 'default') {
                            await setProvider('')
                            pushMessage({ role: 'assistant', content: 'Провайдер сброшен на значение из config.json', kind: 'info' })
                            return
                        }
                        const current = status ?? (await refreshStatus(controller.signal))
                        if (current && !current.providers.some(provider => provider.name === argument)) {
                            pushMessage({
                                role: 'assistant',
                                content: `Неизвестный провайдер: ${argument}. Доступны: ${current.providers
                                    .map(provider => provider.name)
                                    .join(', ')}`,
                                kind: 'error',
                            })
                            return
                        }
                        await setProvider(argument)
                        pushMessage({ role: 'assistant', content: `Провайдер: ${argument}`, kind: 'info' })
                        return
                    }
                    case 'model': {
                        if (!argument) {
                            const current = status ?? (await refreshStatus(controller.signal))
                            const lines = [
                                `Модель в config.json: ${current ? current.model : '?'}`,
                                `Переопределение клиента: ${modelRef.current || '-'}`,
                                '',
                                'Использование: /model <имя> или /model reset',
                            ]
                            pushMessage({ role: 'assistant', content: lines.join('\n'), kind: 'info' })
                            return
                        }
                        if (argument === 'reset' || argument === 'default') {
                            await setModel('')
                            pushMessage({ role: 'assistant', content: 'Модель сброшена на значение из config.json', kind: 'info' })
                            return
                        }
                        await setModel(argument)
                        pushMessage({ role: 'assistant', content: `Модель: ${argument}`, kind: 'info' })
                        return
                    }
                    default:
                        pushMessage({
                            role: 'assistant',
                            content: `Неизвестная команда: /${commandName}. Введи /help для списка команд.`,
                            kind: 'error',
                        })
                }
            } catch (error) {
                if (error instanceof Error && error.name === 'AbortError') return
                pushMessage({
                    role: 'assistant',
                    content: error instanceof Error ? error.message : String(error),
                    kind: 'error',
                })
            }
        },
        [controller, pushMessage, refreshStatus, setModel, setProvider, status],
    )

    const submit = useCallback(async () => {
        if (busy) return
        const text = input.trim()
        if (!text) return
        setInput('')
        if (inputRef.current) inputRef.current.style.height = 'auto'

        if (text.startsWith('/')) {
            await handleSlash(text)
            return
        }

        const userMessage: UiMessage = { id: newId(), role: 'user', content: text }
        const nextMessages = [...messages, userMessage].slice(-MAX_HISTORY)
        const contextMessages = nextMessages.filter(message => !message.kind)
        setMessages(nextMessages)
        persistMessages(nextMessages)
        setBusy(true)
        try {
            const payload: ChatMessagePayload[] = contextMessages
                .slice(-MAX_CONTEXT_MESSAGES)
                .map(message => ({ role: message.role, content: message.content }))
            const result = await serverApi.chat(
                {
                    messages: payload,
                    ...(providerRef.current ? { provider: providerRef.current } : {}),
                    ...(modelRef.current ? { model: modelRef.current } : {}),
                },
                controller.signal,
            )
            setOnline(true)
            pushMessage({
                role: 'assistant',
                content: result.content,
                provider: result.provider,
                model: result.model,
            })
        } catch (error) {
            if (error instanceof Error && error.name === 'AbortError') return
            if (error instanceof Error && error.name === 'ServerUnavailableError') setOnline(false)
            pushMessage({
                role: 'assistant',
                content: error instanceof Error ? error.message : String(error),
                kind: 'error',
            })
        } finally {
            setBusy(false)
            inputRef.current?.focus()
        }
    }, [busy, controller, handleSlash, input, messages, persistMessages, pushMessage])

    const onInputChange = useCallback((event: ChangeEvent<HTMLTextAreaElement>) => {
        setInput(event.target.value)
        const element = event.target
        element.style.height = 'auto'
        element.style.height = `${Math.min(element.scrollHeight, 120)}px`
    }, [])

    const onInputKeyDown = useCallback(
        (event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
            if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
                event.preventDefault()
                void submit()
            }
        },
        [submit],
    )

    const activeProvider = providerOverride || status?.active || '?'
    const activeModel = modelOverride || status?.model || '?'

    return (
        <div className="yc-root">
            <div className="yc-header">
                <div className="yc-brand">
                    <span className="yc-logo">*</span> Yandex.Code
                </div>
                <div className="yc-header-right">
                    <span className={`yc-status ${online ? 'yc-online' : online === false ? 'yc-offline' : ''}`}>
                        <span className="yc-dot" />
                        {online === null ? 'connect...' : online ? 'online' : 'offline'}
                    </span>
                    <span className="yc-chip" title={`Сервер: ${SERVER_ORIGIN}`}>
                        {activeProvider} / {activeModel}
                    </span>
                </div>
            </div>

            {online === false && (
                <div className="yc-banner">Сервер Yandex.Code не запущен. Запусти Yandex.Code Server (127.0.0.1:44983), затем введи /ping.</div>
            )}

            <div className="yc-messages" ref={listRef}>
                {loaded && messages.length === 0 && (
                    <div className="yc-welcome">
                        <div className="yc-welcome-title">Yandex.Code</div>
                        <div>ИИ-кодер в Яндекс Музыке. Клиент общается только с локальным сервером {SERVER_ORIGIN}.</div>
                        <div>Напиши задачу или введи /help.</div>
                    </div>
                )}
                {messages.map(message => (
                    <div key={message.id} className={`yc-msg yc-msg-${message.role}${message.kind ? ` yc-msg-${message.kind}` : ''}`}>
                        <div className="yc-msg-gutter">{message.role === 'user' ? '>' : message.kind === 'error' ? '!' : '*'}</div>
                        <div className="yc-msg-body">
                            <div className="yc-msg-role">
                                {message.role === 'user' ? 'you' : message.kind === 'error' ? 'error' : 'Yandex.Code'}
                                {message.provider && message.model ? ` (${message.provider}/${message.model})` : ''}
                            </div>
                            <div className="yc-msg-content">{renderContent(message.content)}</div>
                        </div>
                    </div>
                ))}
                {busy && (
                    <div className="yc-msg yc-msg-assistant">
                        <div className="yc-msg-gutter">*</div>
                        <div className="yc-msg-body">
                            <div className="yc-msg-role">Yandex.Code</div>
                            <div className="yc-msg-content">
                                <div className="yc-thinking">{`думает${'.'.repeat(thinkingDots)}`}</div>
                            </div>
                        </div>
                    </div>
                )}
            </div>

            <form
                className="yc-composer"
                onSubmit={event => {
                    event.preventDefault()
                    void submit()
                }}
            >
                <span className="yc-prompt">&gt;</span>
                <textarea
                    ref={inputRef}
                    className="yc-input"
                    value={input}
                    onChange={onInputChange}
                    onKeyDown={onInputKeyDown}
                    placeholder="Спроси Yandex.Code... (/help)"
                    rows={1}
                    spellCheck={false}
                    disabled={busy}
                />
                <button type="submit" className="yc-send" disabled={busy || !input.trim()}>
                    {busy ? '...' : 'Enter'}
                </button>
            </form>
            <div className="yc-footer">Enter - отправить | Shift+Enter - новая строка | /help - команды | Esc - закрыть</div>
        </div>
    )
}
