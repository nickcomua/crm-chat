/**
 * The line under a person's name: when they were last online, where their
 * network tells. Most do not, and a guess would be a claim about them, so
 * the name of the network stands there instead.
 */
import { Presence, presenceLabel } from './chatFace'
import {
  type Network,
  type ReportedFeatures,
  canInChat,
  networkName,
  networkOfChat,
} from './networks'

export const personStatus = (
  model: {
    readonly accounts: ReadonlyArray<{
      readonly id: string
      readonly network: Network
      readonly chats: ReadonlyArray<{ readonly id: string }>
    }>
    readonly selectedAccountId: string
    readonly reportedFeatures?: ReadonlyArray<ReportedFeatures>
    readonly presence: Readonly<Record<string, Presence>>
  },
  chatId: string,
): string => {
  const told =
    model.presence[chatId] ??
    (canInChat(model, chatId, 'presence')
      ? Presence.Recently()
      : Presence.Hidden())
  const label = presenceLabel(told)
  return label === '' ? networkName[networkOfChat(model, chatId)] : label
}
