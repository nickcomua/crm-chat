export type ChatId = string

export type ChatKind = 'Dialog' | 'Group' | 'Channel' | 'Saved'

export type Chat = { id: ChatId; title: string; kind: ChatKind }

export type Network =
  | 'telegram'
  | 'whatsapp'
  | 'instagram'
  | 'messenger'
  | 'discord'
  | 'signal'
  | 'googlemessages'
  | 'googlechat'
  | 'slack'
  | 'linkedin'
  | 'x'
  | 'tiktok'

export type Account = {
  id: string
  title: string
  network: Network
  chats: Array<Chat>
}
