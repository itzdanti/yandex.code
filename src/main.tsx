/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
import { IconButton, Tooltip, defineAddon, logger, openModal } from '@pulsesync/addon-sdk'

import addonConfig from '../addon.config.mjs'
import { CodeModal } from './CodeModal'
import { settings } from './settings'
import './styles.css'

function PlayerBarButton() {
    const { enabled } = settings.use()

    if (!enabled) return null

    return (
        <Tooltip content="Yandex.Code">
            <IconButton
                icon="code"
                label="Yandex.Code"
                variant="text"
                onClick={async () => {
                    try {
                        await openModal(props => <CodeModal {...props} />)
                    } catch (error) {
                        if (error instanceof Error && error.name === 'AbortError') return
                        logger.error('Yandex.Code: окно закрыто с ошибкой', error)
                    }
                }}
            />
        </Tooltip>
    )
}

export default defineAddon({
    id: addonConfig.id,
    name: addonConfig.name,
    settings,
    slots: {
        playerBarButton: PlayerBarButton,
    },
})
