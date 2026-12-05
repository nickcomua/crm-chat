import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlCommand } from 'effect/ui/html'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  ApplyTheme,
  Message,
  ThemeDemo,
  initialModel,
  resolvedScheme,
  themeDomPlan,
} from './theme'

test('system preference follows the operating system once it is known', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(ThemeDemo, {})
    s.given(initialModel).send(Message.UpdatedSystemScheme({ scheme: 'Dark' }))
    expect(s.model.preference).toBe('System')
    expect(s.model.maybeSystemScheme).toEqual(Option.some('Dark'))
    expect(resolvedScheme(s.model)).toBe('Dark')
    s.expectExact(
      ApplyTheme.make({
        preference: 'System',
        maybeSystemScheme: Option.some('Dark'),
      }),
    ).resolve(ApplyTheme, Message.CompletedApplyTheme())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an explicit scheme ignores a later operating-system change', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(ThemeDemo, {})
    s.given(initialModel)
      .send(Message.SelectedPreference({ preference: 'Light' }))
      .resolve(ApplyTheme, Message.CompletedApplyTheme())
      .send(Message.UpdatedSystemScheme({ scheme: 'Dark' }))
      .expectNone()
    expect(s.model.preference).toBe('Light')
    expect(resolvedScheme(s.model)).toBe('Light')
    expect(s.model.maybeSystemScheme).toEqual(Option.some('Dark'))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('arrow keys wrap and home returns to system', () => {
  const dark = UiStruct.evolve(initialModel, { preference: 'Dark' })
  Effect.gen(function* () {
    const s = yield* Story.make(ThemeDemo, {})
    s.given(dark).send(Message.PressedThemeKey({ key: 'ArrowRight' }))
    expect(s.model.preference).toBe('System')
    s.resolve(ApplyTheme, Message.CompletedApplyTheme())
      .resolve(HtmlCommand.Focus, { found: true })
      .send(Message.PressedThemeKey({ key: 'End' }))
    expect(s.model.preference).toBe('Dark')
    s.resolve(ApplyTheme, Message.CompletedApplyTheme())
      .resolve(HtmlCommand.Focus, { found: true })
      .send(Message.PressedThemeKey({ key: 'Home' }))
    expect(s.model.preference).toBe('System')
    s.resolve(ApplyTheme, Message.CompletedApplyTheme()).resolve(
      HtmlCommand.Focus,
      { found: true },
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('reading a stored dark preference applies dark without waiting for the OS', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(ThemeDemo, {})
    s.given(initialModel).send(
      Message.CompletedReadPreference({ preference: 'Dark' }),
    )
    expect(s.model.preference).toBe('Dark')
    expect(resolvedScheme(s.model)).toBe('Dark')
    s.expectExact(
      ApplyTheme.make({
        preference: 'Dark',
        maybeSystemScheme: Option.none(),
      }),
    ).resolve(ApplyTheme, Message.CompletedApplyTheme())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('clicking the current preference does not apply again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(ThemeDemo, {})
    s.given(initialModel)
      .send(Message.SelectedPreference({ preference: 'System' }))
      .expectNone()
    expect(s.model.preference).toBe('System')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('system theme leaves the OS media query in charge until the scheme is known', () => {
  expect(themeDomPlan('System', Option.none())).toEqual({
    dataTheme: 'system',
    dataPreference: 'system',
    inlineColorScheme: Option.none(),
    darkClass: false,
  })
  expect(themeDomPlan('System', Option.some('Dark'))).toEqual({
    dataTheme: 'system',
    dataPreference: 'system',
    inlineColorScheme: Option.some('dark'),
    darkClass: true,
  })
  expect(themeDomPlan('Light', Option.some('Dark'))).toEqual({
    dataTheme: 'light',
    dataPreference: 'light',
    inlineColorScheme: Option.some('light'),
    darkClass: false,
  })
  expect(themeDomPlan('Dark', Option.none())).toEqual({
    dataTheme: 'dark',
    dataPreference: 'dark',
    inlineColorScheme: Option.some('dark'),
    darkClass: true,
  })
})
