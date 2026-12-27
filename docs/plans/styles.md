# Styles

A style is the whole look of the app: letters, corners, lines or shadows,
room, how bubbles are shaped and grouped, and colours by day and by night.
It is picked in Settings, Appearance, and kept on the device
(`settings.look.style`). Day or night is a separate setting.

| Id | Shown as | What it is |
|---|---|---|
| `usual` | Usual | the look the app always had; the default |
| `gallery` | Gallery | large round bubbles that join in a run, own ones in a gradient, a gradient ring round unseen stories, columns that touch, white or true black |
| `reference` | Reference | hairlines, 6 px corners, compact rows, Inter, times and counts in JetBrains Mono |
| `terminal` | Terminal | a log in JetBrains Mono: no bubbles, everyone from the left edge, own lines after `>` |
| `broadsheet` | Broadsheet | Literata on paper, rules instead of boxes, own words on a tinted slip |
| `blocks` | Blocks | thick lines, unblurred offset shadows, flat loud colours, Rubik |

## How it is made

- The views name what a thing is: `rounded-tg-button`, `shadow-tg-menu`,
  `case-tg-action`, `bg-tg-panel`. The names and their usual values are in
  `web/src/styles.css`. A view never asks which style is on.
- The page's root has `data-style`. A style's values are in
  `web/src/looks/<id>.css`: shapes under `[data-style='<id>']`, colours under
  `.theme-day[data-style='<id>']` and `.theme-night[data-style='<id>']`.
- What tokens cannot say is in the same file, in
  `@scope ([data-style='<id>']) to ([data-style])`, on plain classes such as
  `tg-shape` (a bubble), `chat-row-unread` or `tg-header`. The scope ends at
  the next `data-style`, so the picker's samples do not leak into each other.
  A browser without `@scope` still gets all the tokens.
- `looks/common.css` holds what every style but the usual one shares.
- `web/src/looks.ts` lists the styles, and `stylePicker.ts` draws them.

## The story ring

A ring round a picture means stories, in every style, and nothing else.
`tg-ring` on a box round the picture draws it, with `tg-ring-seen` once all
are watched (grey). It follows the picture's shape. A style sets
`--tg-ring-width`, `--tg-ring-gap`, `--tg-round-ring`, `--tg-ring-unseen` and
`--tg-ring-seen`; for a gradient `--tg-ring-paint` with `--tg-ring-unseen:
transparent` and `--tg-ring-ground`, the colour of what is behind the picture.
`bg-tg-online` is the colour for a dot of who is online.

## To add one

1. Write `web/src/looks/<id>.css`; copying the nearest one is the easy start.
2. `@import` it in `styles.css`, before the usual values.
3. Add it to `STYLES` in `looks.ts`: its name, a line about it, the hardest
   paper the accent is written on, and whether own bubbles are filled with a
   chosen accent. Add the Ukrainian words.

`looks.test.ts` then checks that file and list agree, and that letters and
paper are 4.5:1 or more apart, by day and night, with every colour setting.

## What goes over what

From the weakest to the strongest:

1. The style's own colours.
2. **Colours** (the accent). It replaces the style's accent; outside the usual
   style it is made darker or lighter until it can be read there. Gallery and
   Blocks also fill own bubbles with it, in place of the gradient or the
   yellow. Reference, Terminal and Broadsheet keep their own bubbles.
3. **Background** is behind the messages in every style. Bubbles, lines and
   the day's name are opaque there.
4. **Text size** is the messages' size in every style.
5. A chat's theme that its network keeps goes over all of these in that chat,
   except the shapes and the letters.

## Letters

Inter, JetBrains Mono, Literata and Rubik, each under the SIL Open Font License
1.1 (`web/public/font-licences.txt`), from the `@fontsource-variable` packages,
Latin and Cyrillic only. All eight files are 252 KB in the build. The browser
fetches them only for the style in use, 49 to 118 KB, and JetBrains Mono also where another
style but the usual one shows code; the picker's samples
of other styles are set in the device's own letters for that reason.

## Rules for a new style

The desktop app is painted without the GPU: no `backdrop-filter`, no large
blurred shadows and nothing that moves all the time.
