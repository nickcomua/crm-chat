import { expect, test } from 'vitest'

import { contactOf, fromHtml, placeOf, wordsOf } from './sharedText'

test('HTML becomes the marks of the network it goes to', () => {
  const html =
    '<style>p{}</style><p>Read <b>this</b> <a href="https://a.example/x">page</a></p><ul><li>one</li><li><i>two</i></li></ul><script>alert(1)</script>'
  expect(fromHtml(html, 'telegram')).toEqual({
    text: 'Read **this** [page](https://a.example/x)\n\n• one\n\n• __two__',
    styled: true,
  })
  expect(fromHtml(html, 'whatsapp').text).toContain(
    'Read *this* page (https://a.example/x)',
  )
  expect(fromHtml('<p>plain</p>', 'telegram')).toEqual({
    text: 'plain',
    styled: false,
  })
})

test('a link that is its own text is not written twice', () => {
  expect(
    fromHtml('<a href="https://a.example/">https://a.example/</a>', 'telegram')
      .text,
  ).toBe('https://a.example/')
  // Nor does a script's address come along.
  expect(fromHtml('<a href="javascript:x()">go</a>', 'telegram').text).toBe(
    'go',
  )
})

test('a title goes above the text unless it is in it', () => {
  const shared = { text: 'https://a.example', html: '', title: 'A page' }
  expect(wordsOf(shared, 'plain')).toBe('A page\nhttps://a.example')
  expect(
    wordsOf({ ...shared, text: 'A page https://a.example' }, 'plain'),
  ).toBe('A page https://a.example')
  // A file's name is no message.
  expect(wordsOf({ ...shared, text: '' }, 'plain')).toBe('')
  // The plain text stays where the HTML has no looks.
  expect(
    wordsOf({ text: 'a\n\n\nb', html: '<p>a</p><p>b</p>', title: '' }, 'plain'),
  ).toBe('a\n\n\nb')
})

test('a geo: address is a place, a maps link stays a link', () => {
  expect(placeOf('geo:50.45,30.52')).toEqual({
    latitude: 50.45,
    longitude: 30.52,
    title: '',
  })
  expect(placeOf('geo:0,0?q=50.45,30.52(Golden+Gate)')).toEqual({
    latitude: 50.45,
    longitude: 30.52,
    title: 'Golden Gate',
  })
  expect(placeOf('Meet here\ngeo:-1.5,30?z=11')).toEqual({
    latitude: -1.5,
    longitude: 30,
    title: 'Meet here',
  })
  expect(placeOf('geo:0,0?q=1+Main+Street')).toBeUndefined()
  expect(placeOf('geo:95,30')).toBeUndefined()
  expect(placeOf('https://maps.app.goo.gl/x')).toBeUndefined()
})

test('a card with one contact is that contact', () => {
  expect(
    contactOf(
      'BEGIN:VCARD\r\nVERSION:3.0\r\nN:Doe;Jane;;;\r\nFN:Jane\\, Doe\r\nitem1.TEL;TYPE=CELL:+1 555\r\n  0100\r\nTEL:+1 555 0100\r\nEND:VCARD\r\n',
    ),
  ).toEqual({ name: 'Jane, Doe', phones: ['+1 555 0100'] })
  // As phones of old write names.
  expect(
    contactOf(
      'BEGIN:VCARD\nVERSION:2.1\nN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:;=D0=90=\n=D0=BD=D0=BD=D0=B0;;;\nTEL;CELL:555\nPHOTO;ENCODING=BASE64:AAA=\n\nEND:VCARD\n',
    ),
  ).toEqual({ name: 'Анна', phones: ['555'] })
})

test('a card of several, or without a number, goes as a file', () => {
  const one = 'BEGIN:VCARD\nFN:A\nTEL:1\nEND:VCARD\n'
  expect(contactOf(one + one)).toBeUndefined()
  expect(contactOf('BEGIN:VCARD\nFN:A\nEND:VCARD\n')).toBeUndefined()
  expect(contactOf('not a card')).toBeUndefined()
})
