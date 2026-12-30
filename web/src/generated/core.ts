export type ChatId = string;

export type ChatKind = "Dialog" | "Group" | "Channel" | "Saved";

export type Chat = { id: ChatId, title: string, kind: ChatKind, };

export type Network = "telegram" | "whatsapp" | "instagram" | "messenger" | "discord" | "signal" | "googlemessages" | "googlechat" | "slack" | "linkedin" | "x" | "tiktok";

export type Reach = { 
/**
 * Without an `@`.
 */
username: string, 
/**
 * Phone numbers, as they are dialled: a phone may have two cards.
 */
numbers: Array<string>, 
/**
 * An e-mail address, or that of the account's page.
 */
address: string, };

export type Account = { id: string, title: string, network: Network, chats: Array<Chat>, 
/**
 * The network's own id of the account's user, which stays whatever they
 * rename: two accounts of one network with the same one are the same
 * account, logged in twice. "" while it is not known. It is kept with
 * the session, so it is known offline too.
 */
user: string, 
/**
 * What tells the account from another with the same title: its
 * `@username` or phone number. "" when there is nothing to add.
 * The first of what `reach` has ([`Reach::handle`]).
 */
handle: string, 
/**
 * Where others find the account: for the person's own card.
 */
reach: Reach, 
/**
 * When the account was added here, unix seconds; 0 when unknown.
 */
added: number, };
