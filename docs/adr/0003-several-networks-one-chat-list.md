# Several networks, one chat list

The product was a Telegram-only client. It now also holds WhatsApp, Instagram, Messenger, Discord and TikTok accounts, and their chats share the one chat list with Telegram's, each marked with its network and filterable by network. A switcher with a chat list per network was rejected: the point of the product is one place for every conversation.

A network that a browser page cannot reach (its servers refuse a foreign origin or need cookies a page cannot send) works only in the desktop and Android shells; the web shell says it is available in the app. A relay server that would hold the accounts' sessions was rejected, so no server ever holds a person's login, and the shells stay local clients.
