import type { Html } from 'effect/ui/html'

import { type Country, type FlagMark } from './countries'

const band = <Message>(
  h: Html.H<Message>,
  axis: 'x' | 'y',
  index: number,
  count: number,
  color: string,
) => {
  if (axis === 'x') {
    const width = 20 / count
    return h.rect.attrs({
      x: String(index * width),
      y: '0',
      width: String(width),
      height: '14',
      fill: color,
    })
  }
  const height = 14 / count
  return h.rect.attrs({
    x: '0',
    y: String(index * height),
    width: '20',
    height: String(height),
    fill: color,
  })
}

const nordic = <Message>(
  h: Html.H<Message>,
  mark: Extract<FlagMark, { kind: 'nordic' }>,
) => {
  const cross = [
    h.rect.attrs({
      x: '6',
      y: '0',
      width: '3',
      height: '14',
      fill: mark.cross,
    }),
    h.rect.attrs({
      x: '0',
      y: '5.5',
      width: '20',
      height: '3',
      fill: mark.cross,
    }),
  ]
  if (mark.outline === undefined) {
    return [
      h.rect.attrs({ width: '20', height: '14', fill: mark.field }),
      ...cross,
    ]
  }
  return [
    h.rect.attrs({ width: '20', height: '14', fill: mark.field }),
    h.rect.attrs({
      x: '5',
      y: '0',
      width: '5',
      height: '14',
      fill: mark.outline,
    }),
    h.rect.attrs({
      x: '0',
      y: '4.5',
      width: '20',
      height: '5',
      fill: mark.outline,
    }),
    ...cross,
  ]
}

const stripes = <Message>(
  h: Html.H<Message>,
  mark: Extract<FlagMark, { kind: 'canton' }>,
) => [
  ...[0, 1, 2, 3, 4, 5, 6].map(index =>
    h.rect.attrs({
      x: '0',
      y: String(index * 2),
      width: '20',
      height: '2',
      fill: index % 2 === 0 ? mark.stripe : mark.gap,
    }),
  ),
  h.rect.attrs({
    x: '0',
    y: '0',
    width: '8',
    height: '7',
    fill: mark.canton,
  }),
]

const draw = <Message>(h: Html.H<Message>, mark: FlagMark) => {
  if (mark.kind === 'bands') {
    return mark.colors.map((color, index) =>
      band(h, mark.axis, index, mark.colors.length, color),
    )
  }
  if (mark.kind === 'cross') {
    return [
      h.rect.attrs({ width: '20', height: '14', fill: mark.field }),
      h.rect.attrs({
        x: '8',
        y: '0',
        width: '4',
        height: '14',
        fill: mark.cross,
      }),
      h.rect.attrs({
        x: '0',
        y: '5',
        width: '20',
        height: '4',
        fill: mark.cross,
      }),
    ]
  }
  if (mark.kind === 'nordic') {
    return nordic(h, mark)
  }
  if (mark.kind === 'disc') {
    return [
      h.rect.attrs({ width: '20', height: '14', fill: mark.field }),
      h.circle.attrs({ cx: '10', cy: '7', r: '3.4', fill: mark.disc }),
    ]
  }
  if (mark.kind === 'canton') {
    return stripes(h, mark)
  }
  return [
    h.rect.attrs({ width: '20', height: '14', fill: '#012169' }),
    h.path.attrs({
      d: 'M0 0 L20 14 M20 0 L0 14',
      stroke: '#FFFFFF',
      'stroke-width': '2.4',
    }),
    h.path.attrs({
      d: 'M0 0 L20 14 M20 0 L0 14',
      stroke: '#C8102E',
      'stroke-width': '1.2',
    }),
    h.rect.attrs({
      x: '8.4',
      y: '0',
      width: '3.2',
      height: '14',
      fill: '#FFFFFF',
    }),
    h.rect.attrs({
      x: '0',
      y: '5.4',
      width: '20',
      height: '3.2',
      fill: '#FFFFFF',
    }),
    h.rect.attrs({
      x: '9.1',
      y: '0',
      width: '1.8',
      height: '14',
      fill: '#C8102E',
    }),
    h.rect.attrs({
      x: '0',
      y: '6.1',
      width: '20',
      height: '1.8',
      fill: '#C8102E',
    }),
  ]
}

export const countryFlag = <Message>(h: Html.H<Message>, country: Country) =>
  h.svg
    .class('h-3.5 w-5 shrink-0 overflow-hidden rounded-[2px]')
    .attrs({
      viewBox: '0 0 20 14',
      'aria-hidden': 'true',
    })
    .children(draw(h, country.flag))
