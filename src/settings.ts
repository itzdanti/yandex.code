import { SettingType, defineAddonSettings } from '@pulsesync/addon-sdk'

export const settings = defineAddonSettings([
    {
        title: 'Основные',
        items: {
            enabled: {
                type: SettingType.BOOLEAN,
                name: 'Показывать кнопку Yandex.Code',
                description: 'Кнопка в панели плеера открывает клиент Yandex.Code.',
                default: true,
            },
        },
    },
])
