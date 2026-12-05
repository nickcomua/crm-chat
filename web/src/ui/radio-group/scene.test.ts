import * as Effect from 'effect/Effect'
import { HtmlCommand } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { OutMessage, demo } from './radioGroup'

const themeHiddenInput = Locator.and(
  Locator.tag('input'),
  Locator.attr('name', 'theme'),
)

test('arrows skip disabled options, wrap, and select', () => {
  const program = demo()
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(program.component, program.props)
    s.expect(HtmlLocator.role('radiogroup', { name: 'Theme' }))
      .toHaveAttribute('aria-orientation', 'vertical')
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toHaveAttribute('tabindex', '0')
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toHaveAttribute('aria-describedby', 'ui-radio-demo-option-0-description')
      .expect(Locator.attr('id', 'ui-radio-demo-option-0-description'))
      .toHaveText('Bright background')
      .expect(HtmlLocator.role('radio', { name: 'System' }))
      .toBeDisabled()
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toHaveAttribute('tabindex', '-1')
      .expect(themeHiddenInput)
      .toBeAbsent()
      .keydown(HtmlLocator.role('radio', { name: 'Light' }), 'ArrowDown')
      .emitted(OutMessage.Selected({ value: 'dark', index: 2 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked()
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeChecked(false)
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toHaveAttribute('tabindex', '0')
      .expect(themeHiddenInput)
      .toHaveValue('dark')
      .keydown(HtmlLocator.role('radio', { name: 'Dark' }), 'ArrowDown')
      .emitted(OutMessage.Selected({ value: 'light', index: 0 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('radio', { name: 'Light' }), 'End')
      .emitted(OutMessage.Selected({ value: 'dark', index: 2 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('radio', { name: 'Dark' }), 'Home')
      .emitted(OutMessage.Selected({ value: 'light', index: 0 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('radio', { name: 'Light' }), 'ArrowUp')
      .emitted(OutMessage.Selected({ value: 'dark', index: 2 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('radio', { name: 'Dark' }), 'Enter')
      .expectIgnored()
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('radio', { name: 'Dark' }), ' ')
      .emitted(OutMessage.Selected({ value: 'dark', index: 2 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .click(HtmlLocator.role('radio', { name: 'Light' }))
      .emitted(OutMessage.Selected({ value: 'light', index: 0 }))
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeChecked()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('read-only arrows move focus without selecting', () => {
  const program = demo({
    orientation: 'Vertical',
    isDisabled: false,
    isReadOnly: true,
  })
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(program.component, program.props)
    s.expect(HtmlLocator.role('radiogroup', { name: 'Theme' }))
      .toHaveAttribute('aria-readonly', 'true')
      .keydown(HtmlLocator.role('radio', { name: 'Light' }), 'ArrowDown')
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toHaveAttribute('tabindex', '0')
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toHaveAttribute('tabindex', '-1')
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked(false)
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeChecked(false)
      .expect(themeHiddenInput)
      .toBeAbsent()
      .keydown(HtmlLocator.role('radio', { name: 'Dark' }), ' ')
      .expectIgnored()
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked(false)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a disabled group exposes disabled radios', () => {
  const program = demo({
    orientation: 'Vertical',
    isDisabled: true,
    isReadOnly: false,
  })
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(program.component, program.props)
    s.expect(HtmlLocator.role('radiogroup', { name: 'Theme' }))
      .toHaveAttribute('aria-disabled', 'true')
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeDisabled()
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeDisabled()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('horizontal groups use left and right arrows', () => {
  const program = demo({
    orientation: 'Horizontal',
    isDisabled: false,
    isReadOnly: false,
  })
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(program.component, program.props)
    s.expect(HtmlLocator.role('radiogroup', { name: 'Theme' }))
      .toHaveAttribute('data-orientation', 'horizontal')
      .keydown(HtmlLocator.role('radio', { name: 'Light' }), 'ArrowRight')
      .emitted(OutMessage.Selected({ value: 'dark', index: 2 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Dark' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('radio', { name: 'Dark' }), 'ArrowLeft')
      .emitted(OutMessage.Selected({ value: 'light', index: 0 }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('radio', { name: 'Light' }))
      .toBeChecked()
  }).pipe(Effect.scoped, Effect.runSync)
})
