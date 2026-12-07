# Agent Development Notes

This is an Effect UI (`effect/ui`) web application. Read [`node_modules/effect/AGENTS.md`](./node_modules/effect/AGENTS.md) and the UI guides under `node_modules/effect/ai-docs/src/90_ui/` before writing any code in this project.

## Project Notes

Styling is Tailwind utilities in the views; `src/styles.css` holds only the day and night colour tokens (as Tailwind colours such as `bg-tg-panel`), the `night:` variant and the animations. Plain classes like `tg-bubble`, `tg-media-fill` or `chat-row` carry no style: tests and group variants find elements by them (see the comment at the top of `styles.css`). Bubbles come from `src/bubble.ts`. To check a style change, `preview.html?screen=media` (and `media-viewer`, `recording`, `saved`, `thread`, `chats`, the login screens; `&theme=night`) renders every state from fixtures without Telegram.

This directory is the web shell. The page logs into Telegram over direct WSS and lists real chats. Browser adapter and verification: `../docs/plans/web-telegram.md`. Vocabulary is in the repo-root `GLOSSARY.md`. Shell boot: `docs/plans/boot-shells.md`. Shared core and the fixture chat list: `docs/plans/shared-core.md`.

# Learning more about Effect

This repository uses the Effect Typescript library (v4, including `effect/ui`, `effect/ui/html`, `effect/ui/kit`, and `@effect/ui-devtools`).

Before writing any Effect code, first read `node_modules/effect/AGENTS.md` completely, and follow the links in the file when required.

If you need to learn more about particular Effect apis and concepts that the guide doesn't cover, search through the source code in `node_modules/effect/src`.
