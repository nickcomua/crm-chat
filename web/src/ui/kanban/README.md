# Kanban

Case pipeline board. Columns are the case statuses `New`, `Active`, `Waiting`, and `Done`. Each case is a Card. Pointer, touch, and keyboard drags reorder a case inside a column or move it to another status.

Drag-and-drop uses Effect UI pointer/document subscriptions and `HtmlCommand.focus` (pointer threshold, touch via `touch-action: none`, and a keyboard drag). Space or Enter picks up the focused case. Arrow up and arrow down move inside the column. Tab and shift tab move across columns. Enter drops. Escape cancels. A polite live region announces pickup, the current slot, the drop, and cancellation.

`kanban.css` uses the same shadcn tokens as Card (`--background`, `--foreground`, `--primary`, `--muted`, `--border`, `--ring`, `--radius`). `--primary` is Telegram blue `#3390ec`. Dark theme: `dark`, `night`, or `data-theme="dark"` on an ancestor.

```ts
import { Kanban, demo } from './kanban'

// Gallery snapshot:
demo(h)

// Interactive Effect UI component:
// h.mount(Kanban, { id: 'case-pipeline', cases: [...] })
// OutMessage.MovedCase reports a real status or order change.
```
