/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
import { net } from '@pulsesync/addon-sdk'

export const SERVER_ORIGIN = 'http://127.0.0.1:44983'

export interface ProviderInfo {
    name: string
    kind: string
    base_url: string
    model: string
    has_key: boolean
    active: boolean
}

export interface StatusResult {
    name: string
    version: string
    listen: string
    uptime_secs: number
    active: string
    model: string
    config_path: string
    providers: ProviderInfo[]
}

export interface ChatResult {
    content: string
    provider: string
    model: string
}

export interface ModelsResult {
    provider: string
    models: string[]
}

export interface PingResult {
    pong: boolean
    time: number
}

export interface HealthResult {
    ok: boolean
    name: string
    version: string
}

export interface ChatMessagePayload {
    role: 'user' | 'assistant' | 'system'
    content: string
}

export interface CommandRequest {
    type: string
    messages?: ChatMessagePayload[]
    prompt?: string
    provider?: string
    model?: string
}

interface CommandEnvelope<T> {
    ok: boolean
    type: string
    result?: T
    error?: string
}

const CHAT_TIMEOUT_MS = 320000

export class ServerUnavailableError extends Error {
    constructor() {
        super('Сервер Yandex.Code недоступен (127.0.0.1:44983). Запусти Yandex.Code Server.')
        this.name = 'ServerUnavailableError'
    }
}

export async function command<T>(request: CommandRequest, signal?: AbortSignal): Promise<T> {
    let response: Response
    try {
        response = await net.fetch(`${SERVER_ORIGIN}/api/command`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(request),
            timeoutMs: CHAT_TIMEOUT_MS,
            signal,
        })
    } catch (error) {
        if (error instanceof Error && error.name === 'AbortError') throw error
        throw new ServerUnavailableError()
    }
    const text = await response.text()
    let envelope: CommandEnvelope<T> | null = null
    try {
        envelope = JSON.parse(text) as CommandEnvelope<T>
    } catch {
        envelope = null
    }
    if (!response.ok || !envelope?.ok) {
        throw new Error(envelope?.error ?? `HTTP ${response.status}`)
    }
    return envelope.result as T
}

export const serverApi = {
    async health(signal?: AbortSignal): Promise<HealthResult> {
        try {
            return await net.json<HealthResult>(`${SERVER_ORIGIN}/health`, { timeoutMs: 4000, signal })
        } catch (error) {
            if (error instanceof Error && error.name === 'AbortError') throw error
            throw new ServerUnavailableError()
        }
    },
    ping(signal?: AbortSignal) {
        return command<PingResult>({ type: 'ping' }, signal)
    },
    status(signal?: AbortSignal) {
        return command<StatusResult>({ type: 'status' }, signal)
    },
    models(provider?: string, signal?: AbortSignal) {
        return command<ModelsResult>({ type: 'models', provider }, signal)
    },
    chat(payload: { messages: ChatMessagePayload[]; provider?: string; model?: string }, signal?: AbortSignal) {
        return command<ChatResult>({ type: 'chat', ...payload }, signal)
    },
}
