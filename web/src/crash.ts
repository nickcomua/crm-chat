/**
 * What the last crash left (desktop/src/crash.rs), on the settings' page about
 * data: a line that it happened and a button that copies the report. It is
 * asked for when that page opens, and goes nowhere by itself.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Model } from './main'
import { Message } from './message'
import { actionRow, settingsGroup } from './settingsParts'
import { tauriInvoke } from './telegram'
import { t } from './words'

export const LoadCrashReport = Command.make('LoadCrashReport', {}, () =>
  Effect.tryPromise(async () => tauriInvoke()?.('crash_report')).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Schema.String)),
    Effect.match({
      onSuccess: report => Message.LoadedCrashReport({ report }),
      onFailure: () => Message.LoadedCrashReport({ report: '' }),
    }),
  ),
)

export const crashSettings = (model: Model, h: Html.H<Message>) =>
  model.crashReport === ''
    ? null
    : settingsGroup(
        {
          title: t('The app closed unexpectedly'),
          hint: t(
            'The report is on this device only. It names places in the app, nothing from your chats.',
          ),
        },
        [
          actionRow(
            {
              label: t('Copy the report'),
              message: Message.ClickedCopyCrashReport(),
            },
            h,
          ),
        ],
        h,
      )
