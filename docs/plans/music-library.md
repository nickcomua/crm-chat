# The music library

Songs the person adds themselves, played by the page's player and sent to any
chat, on every shell. Nothing is added automatically, and no protected music
is downloaded or unlocked.

## What is kept, and where

The page keeps the library in IndexedDB (`crm-chat-library`,
`web/src/libraryStore.ts`), in the app's own storage or the site's:

- `songs`: what the list shows (title, artist, album, length, a small cover);
- `files`: the bytes of the songs that are files, apart, so opening the
  library reads no music;
- `playlists`: names and song ids.

One implementation serves the desktop, Android and the website. A song's
bytes are copied, so it outlives its message and its chat. The dialog's last
line says how much space it all takes. The library belongs to the device, not
to an account; logging out leaves it, removing the app's data removes it.

## Adding

- **From a message** ("Add to library" in its menu, any network): the file is
  fetched as for playing and kept. Up to 64 MB on the desktop and Android, the
  limit for files the page reads whole there.
- **From the device**: the shell's own file picker (`<input type=file>`; on
  Android the system's document picker, which needs no permission, so
  `READ_MEDIA_AUDIO` is not asked for). The desktop app also takes a folder,
  through its own dialog (`song_folder` in `desktop/src/songs.rs`); the page
  gets names and bytes, never paths.
- **A link**: YouTube, YouTube Music, Spotify, SoundCloud, Apple Music,
  Deezer, Tidal or Bandcamp, typed in or from a message's menu. Only the link,
  title, artist, length and cover are kept. The apps read those from the
  site's public data when the link is added (`crates/linkmedia/src/song.rs`);
  the website contacts Telegram only, so there a link is named by its message's
  preview or its address, and can be renamed.

Titles, artists and covers of files come from their tags, read by the page
(`web/src/songTags.ts`: ID3, MP4, FLAC and Ogg comments). The same reader
fills in music messages as they are sent.

## Playing

The page's one player (`web/src/player.ts`) plays the library as a chat of its
own (`LIBRARY_CHAT`), in the order of `queue`, with shuffle and repeat. A link
plays where `link_media_sites` knows its site (YouTube, YouTube Music, in the
apps): its sound is fetched for playing and not kept. Other links open in
their own app and are left out of the queue.

`web/src/nowPlaying.ts` tells the system what plays and takes its buttons:

- Android: `PlaybackService.kt`, a `mediaPlayback` foreground service with a
  media session and notification (lock screen, headset). It runs while the
  player is open, and the WebView is kept going when the app leaves the
  screen. No library beyond Android's own classes.
- The website and the desktop: the Media Session API.

## Sending

A song goes through the same preview as a picked file, so each network sends
it as it sends any music file; a link goes into the composer as text.

- Telegram: a music message with title, artist, length and cover.
- WhatsApp: MP3, M4A and Ogg as an audio message with its length (WhatsApp
  has no field for a title or cover there); other formats, or one with a
  caption, as a file.
- Messenger: an audio message; Instagram and Discord: an attachment.
