# Agent Development Notes

This is an Effect UI (`effect/ui`) web application. Read [`node_modules/effect/AGENTS.md`](./node_modules/effect/AGENTS.md) and the UI guides under `node_modules/effect/ai-docs/src/90_ui/` before writing any code in this project.

## Project Notes

Styling is Tailwind utilities in the views; `src/styles.css` holds the tokens for colours, corners, edges, density and motion (as Tailwind names such as `bg-tg-panel`, `rounded-tg-button`, `shadow-tg-menu`), the `night:` variant and the animations. Name what a thing is; do not write a fixed radius, shadow or `uppercase` in a view, as the styles in `src/looks/` change them (`../docs/plans/styles.md`). Plain classes like `tg-bubble`, `tg-media-fill` or `chat-row` carry no style: tests and group variants find elements by them (see the comment at the top of `styles.css`). Bubbles come from `src/bubble.ts`. To check a style change, `preview.html?screen=media` (and `talk`, `settings`, `dialog`, `message-menu`, `media-viewer`, `recording`, `saved`, `thread`, `chats`, the login screens; `&theme=night`, `&style=gallery`, `&colour=sea`, `&wallpaper=dusk`, `&text=26`) renders every state from fixtures without Telegram.

This directory is the web shell. The page logs into Telegram over direct WSS and lists real chats. Browser adapter and verification: `../docs/plans/web-telegram.md`. Vocabulary is in the repo-root `GLOSSARY.md`. Shell boot: `docs/plans/boot-shells.md`. Shared core and the fixture chat list: `docs/plans/shared-core.md`.

### Faults of Effect's virtual list (effect 4.2.0, `src/ui/kit/VirtualList.ts`)

The library is not patched. `src/threadWatch.ts` mends both in the open chat; another long list that scrolls would need the same. When the library is updated, try the steps with `WatchThread` taken off the thread's viewport in `src/threadView.ts`: if nothing stays blank, the watch can go. A list that is only slow to draw looks the same to the watch, and is told by a pixel (up to three) while a part of the screen is drawn and read already; so the watch puts the row that was read back once the list has drawn.

1. **A scroll to the place last reported is not reported.** `report()` sends nothing where the scroll is within half a pixel of the last place it sent. When a page lands above, the list moves the scroll and sends nothing either, so "the last place sent" is still the one from before the page. A scroll back to exactly that place leaves the rows of the old place drawn: the screen is blank, and no older page is asked for until the next scroll. To see it, in a chat with some 270 messages, freshly opened, in the page's console, with `t = document.querySelector('.tg-open-chat .tg-scroll')`:
   - `t.scrollTop = 100`, and wait for the older page: the list has 60 rows (`aria-setsize`) and `scrollTop` is about 1,300.
   - `t.scrollTop = 100` again. Some 770 px at the top stay blank and the list keeps its 60 rows. A scroll to another place, a few pixels off, draws the rows and asks for the next page.

   Seen each time on the mock desktop app without the watch (at 60, 100 and 140); with it the rows are there and the page comes.

2. **A scroll whose event has not come when a page's rows are drawn loses the place.** `sync()` sees that the scroll has moved and calls `onScroll()`, whose `capture()` takes its anchor from the new rows; `keepAnchor()` then has nothing to move. The scroll stays where it was, above the rows that are drawn. Where that is also the place last reported, as in fault 1, nothing is sent and the screen stays blank. The cause is read from the source and fits the traces of the stuck openings, in which the list made no scroll as the page landed. There are no steps that show it each time: throwing a freshly opened chat to its top every 16 to 60 ms, on a loaded machine, left it blank in 2 of 240 openings.

# Learning more about Effect

This repository uses the Effect Typescript library (v4, including `effect/ui`, `effect/ui/html`, `effect/ui/kit`, and `@effect/ui-devtools`).

Before writing any Effect code, first read `node_modules/effect/AGENTS.md` completely, and follow the links in the file when required.

If you need to learn more about particular Effect apis and concepts that the guide doesn't cover, search through the source code in `node_modules/effect/src`.
