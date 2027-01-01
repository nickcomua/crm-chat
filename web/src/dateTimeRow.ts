/**
 * How a date and a time sit in a dialog: side by side while both fit whole,
 * else under each other (a narrow phone, large type).
 */
const field =
  'flex-1 rounded-tg-field border-2 border-tg-border bg-transparent px-[10px] py-2 text-[16px] text-tg-text outline-none focus:border-tg-primary [color-scheme:light] night:[color-scheme:dark]'

export const dateTimeRow = 'flex flex-wrap gap-2'
export const dateField = `${field} min-w-[9.25rem]`
export const timeField = `${field} min-w-[7.75rem]`
