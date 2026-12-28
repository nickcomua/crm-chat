# What plays

A video, music or a GIF plays where it is by one press, whether it was sent
as media or as a plain file, and whatever type its sender's app gave it.
Checked on 2026-12-27 with 53 files made with ffmpeg, on the mock network.

## How

- **What a file is** (`web/src/playable.ts`): by its type, else by its name's
  ending, else by its first bytes, read when it is pressed
  (`playFiles.ts`; `file_piece`, or `file_head` in the desktop app). A
  `.ts` file is looked at too: it may be a program's text. One that is
  nothing playable is saved, as before.
- **Links' and kept files** have negative ids that TDLib does not know;
  the Telegram client gives their pieces itself (`networks.md`, "Link media").
- **Desktop** plays through GStreamer. ASF (WMA, WMV) needs its demuxer:
  `gst-plugins-ugly`, built without its GPL plugins (LGPL-2.1+).
- **Android** (`MediaConvert.kt`): what the WebView does not play is made
  into an MP4 on the phone by Media3 Transformer 1.8.0 (Apache-2.0), with
  the phone's own decoders. Tracks an MP4 can hold are copied, but an
  AVI's picture is always encoded anew (it lacks the header an MP4 needs),
  and its pictures get their times in the order the decoder shows them.
  The phone is kept awake meanwhile. Only after
  Play, one at a time, stopped when left; the last 512 MB made are kept in
  the app's cache.
- **Web**: the browser's own player. Nothing is converted: that would take a
  decoder of tens of megabytes. A video without a player says so and can be
  saved; one with only its sound playing says that.
- **When nothing plays it**, the apps offer "Open in another app" and Save.

## Results

"Media" is sent as video, audio or GIF; "file" as a plain file with its
right name. A video counts when its time moves and frames are decoded.
Before, no plain file played in the desktop app. Plain files were not
measured on the web before.

**Android is judged from the documented formats of the WebView, Media3 and
Android's required decoders.** Run on a Pixel 9 Pro XL (2026-12-27), 12 s of
video each: MPEG-TS with H.264 (1 to 6 s), Xvid AVI (6 s) and H.264 AVI (6 s)
convert, play with sound and seek; WMV is refused after 5 s. A Short and a
reel play from their links, seek, and play again. An AVI's
B-frames had the wrong times, and the H.264 one kept only 153 of its 300
pictures. With `ShownTimes.kt` it and an Xvid AVI with B-frames keep all 300
and play evenly (same phone, 2026-12-28).

These play everywhere, both ways (desktop, files: no → yes):
`aac.aac`, `aac.m4a`, `aac.mka`, `anim.gif`, `av1.mp4`, `av1.webm`,
`flac.flac`, `h264-10bit.mp4`, `h264-444.mp4`, `h264-aac.mkv`,
`h264-ac3.mp4`, `h264-fast.mp4`, `h264-flac.mkv`, `h264-frag.mp4`,
`h264-moovlast.mp4`, `h264-mp3.mp4`, `h264-opus.mp4`, `h264-pcm.mov`,
`h264.3gp`, `h264.m4v`, `h264.mov`, `mp3.mp3`, `opus.ogg`, `opus.opus`,
`opus.weba`, `rot90.mp4`, `vorbis.ogg`, `vp8.webm`, `vp9.mp4`,
`vp9.webm`, `wav16.wav`, `wav24.wav`, `wavf32.wav`.
In Chromium `anim.gif` sent as a GIF did not open in the viewer before, and
`h264-ac3.mp4` plays without sound.

| Format | Desktop, media | Desktop, file | Chromium, media | Chromium, file | Android (judged) |
| --- | --- | --- | --- | --- | --- |
| AIFF | yes → yes | no → yes | no → no | no | no |
| M4A, ALAC | yes → yes | no → yes | no → no | no | no |
| WebP, moving | not measured → yes | no → no | yes → yes | no | yes, as a picture |
| FLV, Sorenson | yes → yes | no → yes | no → no | no | no |
| 3GP, H.263 | yes → yes | no → yes | sound only → sound only | sound only | converted |
| AVI, H.264 | yes → yes | no → yes | no → no | no | converted |
| FLV, H.264 | yes → yes | no → yes | no → no | no | converted |
| MPEG-TS, H.264 | yes → yes | no → yes | no → no | no | converted |
| MKV, HEVC and AC-3 | yes → yes | no → yes | no → no | no | converted; sound only if the phone has AC-3 |
| MPEG-TS, HEVC | yes → yes | no → yes | no → no | no | converted |
| MOV, HEVC 10-bit | yes → yes | no → yes | sound only → sound only | sound only | yes with HEVC hardware |
| MP4, HEVC (hev1) | yes → yes | no → yes | sound only → sound only | sound only | yes with HEVC hardware |
| MP4, HEVC (hvc1) | yes → yes | no → yes | sound only → sound only | sound only | yes with HEVC hardware |
| AVI, Motion JPEG | yes → yes | no → yes | no → no | no | no |
| MPEG-PS, MPEG-2 | yes → yes | no → yes | no → no | no | only if the phone has MPEG-2 |
| MP4, MPEG-4 part 2 | yes → yes | no → yes | sound only → sound only | sound only | converted |
| WebP, still | not measured → yes | no → no | yes → yes | no | yes, as a picture |
| WMA | no → yes | no → yes | no → no | no | no |
| WMV | no → yes | no → yes | no → no | no | no |
| AVI, Xvid | yes → yes | no → yes | no → no | no | converted |

A plain file plays the same with the wrong type (`application/octet-stream`),
and with the wrong type and no ending: 51 of 53 in the desktop app and 33 in
Chromium, each way.

A WebP sent as a file stays a file. HEVC in a browser depends on the computer:
this one had no hardware for it, and Chrome plays it where there is.

## Not covered

- AMR: known by its type, name and first bytes; ffmpeg here cannot make one,
  so none was played.
- Safari and Firefox.
- Protected files (DRM).

Run it again with `integration/ui/play-matrix.mjs`. The main types are in
`scenarios/ui-only/files-that-play.feature` and `link-media.feature`.
