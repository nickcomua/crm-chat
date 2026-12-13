# Card

Stateless shadcn-style card for Effect UI. Sections are `view`, `header`, `title`, `description`, `action`, `content`, and `footer`. Pass the Effect UI `Html.H` builder last.

Styles live in `card.css` (imported by `card.ts`). Tokens use shadcn names (`--card`, `--primary`, `--muted`, `--border`, `--ring`, `--radius`) and Telegram Web K colors. `--primary` is `#3390ec`. Add `dark`, `night`, or `data-theme="dark"` on an ancestor for the dark palette.

```ts
import {
  action,
  content,
  description,
  footer,
  header,
  title,
  view,
} from './card'

view(
  { label: 'Billing question' },
  [
    header(
      {},
      [
        title({}, ['Billing question'], h),
        description({}, ['Ada asked about invoice 1042.'], h),
      ],
      h,
    ),
    content({}, ['Opened from the saved chat.'], h),
    footer({}, ['New'], h),
  ],
  h,
)
```

`demo(h)` renders the sample. `DemoComponent` is the interactive Effect UI component (the Note button sets the footer to Noted).
