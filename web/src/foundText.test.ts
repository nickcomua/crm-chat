import { expect, test } from 'vitest'

import { foundIn } from './foundText'

test('the words looked for are found whatever their case', () => {
  expect(foundIn('The Red umbrella', 'the red')).toEqual([
    '',
    'The Red',
    ' umbrella',
  ])
  expect(foundIn('Червона парасоля', 'ПАРА')).toEqual([
    'Червона ',
    'пара',
    'соля',
  ])
})

test('where the words stand apart, the first that is there', () => {
  expect(foundIn('a red big umbrella', 'red umbrella')).toEqual([
    'a ',
    'red',
    ' big umbrella',
  ])
})

test('a match far in is brought into the line, from a word of it', () => {
  expect(
    foundIn('one two three four five six seven eight nine ten', 'nine'),
  ).toEqual(['…five six seven eight ', 'nine', ' ten'])
})

test('what the text has not, or cannot be counted in, is not marked', () => {
  expect(foundIn('hello', 'bye')).toEqual(['hello', '', ''])
  expect(foundIn('hello', '  ')).toEqual(['hello', '', ''])
  expect(foundIn('İstanbul now', 'now')).toEqual(['İstanbul now', '', ''])
})
