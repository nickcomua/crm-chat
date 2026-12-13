import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, Head, UiSchema, type View } from 'effect/ui'
import { Html, HtmlCommand, HtmlSubscription } from 'effect/ui/html'

// MODEL

const Preference = Schema.Literals(['System', 'Light', 'Dark'])
type Preference = typeof Preference.Type

const Scheme = Schema.Literals(['Light', 'Dark'])
type Scheme = typeof Scheme.Type

const ThemeKey = Schema.Literals([
  'ArrowLeft',
  'ArrowRight',
  'ArrowUp',
  'ArrowDown',
  'Home',
  'End',
])
type ThemeKey = typeof ThemeKey.Type

export const Model = Schema.Struct({
  preference: Preference,
  maybeSystemScheme: Schema.Option(Scheme),
})
export type Model = typeof Model.Type

const preferences: ReadonlyArray<Preference> = ['System', 'Light', 'Dark']

export const themeStorageKey = 'crm-chat.theme'
const themeLabelId = 'crm-theme-label'

export const initialModel: Model = {
  preference: 'System',
  maybeSystemScheme: Option.none(),
}

export const resolvedScheme = (model: Model): Scheme => {
  if (model.preference !== 'System') {
    return model.preference
  }
  return Option.match(model.maybeSystemScheme, {
    onNone: () => 'Light',
    onSome: scheme => scheme,
  })
}

const preferenceAt = (index: number, fallback: Preference): Preference => {
  const preference = preferences[index]
  if (preference === undefined) {
    return fallback
  }
  return preference
}

const movePreference = (current: Preference, key: ThemeKey): Preference => {
  if (key === 'Home') {
    return preferenceAt(0, current)
  }
  if (key === 'End') {
    return preferenceAt(preferences.length - 1, current)
  }
  const index = preferences.indexOf(current)
  const delta = key === 'ArrowRight' || key === 'ArrowDown' ? 1 : -1
  const next = (index + delta + preferences.length) % preferences.length
  return preferenceAt(next, current)
}

const themeAttribute = (
  preference: Preference,
): 'system' | 'light' | 'dark' => {
  if (preference === 'Light') {
    return 'light'
  }
  if (preference === 'Dark') {
    return 'dark'
  }
  return 'system'
}

export type ThemeDomPlan = {
  readonly dataTheme: 'system' | 'light' | 'dark'
  readonly dataPreference: 'system' | 'light' | 'dark'
  readonly inlineColorScheme: Option.Option<'light' | 'dark'>
  readonly darkClass: boolean
}

// System with an unknown OS scheme leaves color-scheme and `.dark` to CSS,
// so a default of Light cannot paint over `prefers-color-scheme: dark`.
export const themeDomPlan = (
  preference: Preference,
  maybeSystemScheme: Option.Option<Scheme>,
): ThemeDomPlan => {
  const dataPreference = themeAttribute(preference)
  if (preference === 'Light' || preference === 'Dark') {
    return {
      dataTheme: dataPreference,
      dataPreference,
      inlineColorScheme: Option.some(preference === 'Dark' ? 'dark' : 'light'),
      darkClass: preference === 'Dark',
    }
  }
  return Option.match(maybeSystemScheme, {
    onNone: () => ({
      dataTheme: 'system',
      dataPreference,
      inlineColorScheme: Option.none(),
      darkClass: false,
    }),
    onSome: scheme => ({
      dataTheme: 'system',
      dataPreference,
      inlineColorScheme: Option.some(scheme === 'Dark' ? 'dark' : 'light'),
      darkClass: scheme === 'Dark',
    }),
  })
}

const optionDomId = (preference: Preference): string => {
  if (preference === 'Light') {
    return 'crm-theme-option-light'
  }
  if (preference === 'Dark') {
    return 'crm-theme-option-dark'
  }
  return 'crm-theme-option-system'
}

const ThemeOptionRef = Html.ref('ThemeOption', 'button')

const storedPreference = (value: string | null): Preference => {
  if (value === 'Light' || value === 'Dark' || value === 'System') {
    return value
  }
  return 'System'
}

const readStoredPreference = (): Preference => {
  try {
    return storedPreference(localStorage.getItem(themeStorageKey))
  } catch {
    return 'System'
  }
}

const writeTheme = (preference: Preference, plan: ThemeDomPlan): void => {
  const root = document.documentElement
  root.setAttribute('data-theme', plan.dataTheme)
  root.setAttribute('data-preference', plan.dataPreference)
  Option.match(plan.inlineColorScheme, {
    onNone: () => {
      root.style.removeProperty('color-scheme')
    },
    onSome: colorScheme => {
      root.style.colorScheme = colorScheme
    },
  })
  root.classList.toggle('dark', plan.darkClass)
  localStorage.setItem(themeStorageKey, preference)
}

const applyThemeBestEffort = (
  preference: Preference,
  maybeSystemScheme: Option.Option<Scheme>,
): void => {
  try {
    writeTheme(preference, themeDomPlan(preference, maybeSystemScheme))
  } catch {
    return
  }
}

// MESSAGE

export const Message = UiSchema.TaggedEnum({
  SelectedPreference: { preference: Preference },
  PressedThemeKey: { key: ThemeKey },
  CompletedReadPreference: { preference: Preference },
  UpdatedSystemScheme: { scheme: Scheme },
  CompletedApplyTheme: {},
  CompletedFocusThemeOption: {},
})
export type Message = typeof Message.Type

// COMMAND

export const ReadStoredPreference = Command.make(
  'ReadStoredPreference',
  {},
  () =>
    Effect.sync(() =>
      Message.CompletedReadPreference({ preference: readStoredPreference() }),
    ),
)

export const ApplyTheme = Command.make(
  'ApplyTheme',
  {
    args: {
      preference: Preference,
      maybeSystemScheme: Schema.Option(Scheme),
    },
  },
  ({ preference, maybeSystemScheme }) =>
    Effect.sync(() => {
      applyThemeBestEffort(preference, maybeSystemScheme)
      return Message.CompletedApplyTheme()
    }),
)

const focusThemeOption = (preference: Preference) =>
  HtmlCommand.focus(
    ThemeOptionRef.at(preference),
    () => Message.CompletedFocusThemeOption(),
    { preventScroll: true },
  )

type Step = Component.Step<Model, Message, never>

const applyCurrent = ($: Step) =>
  $.run(
    ApplyTheme.make({
      preference: $.model.preference,
      maybeSystemScheme: $.model.maybeSystemScheme,
    }),
  )

const selectPreference = ($: Step, preference: Preference, focus: boolean) => {
  if (preference === $.model.preference) {
    return focus ? $.run(focusThemeOption(preference)) : $
  }
  const next = $.evolve({ preference })
  const apply = ApplyTheme.make({
    preference,
    maybeSystemScheme: next.model.maybeSystemScheme,
  })
  return focus ? next.run(apply, focusThemeOption(preference)) : next.run(apply)
}

// UPDATE

const updateHandlers = {
  SelectedPreference: (
    $: Step,
    { preference }: { readonly preference: Preference },
  ) => selectPreference($, preference, false),
  PressedThemeKey: ($: Step, { key }: { readonly key: ThemeKey }) =>
    selectPreference($, movePreference($.model.preference, key), true),
  CompletedReadPreference: (
    $: Step,
    { preference }: { readonly preference: Preference },
  ) => applyCurrent($.evolve({ preference })),
  UpdatedSystemScheme: ($: Step, { scheme }: { readonly scheme: Scheme }) => {
    const next = $.evolve({ maybeSystemScheme: Option.some(scheme) })
    if ($.model.preference !== 'System') {
      return next
    }
    return applyCurrent(next)
  },
  CompletedApplyTheme: ($: Step) => $,
  CompletedFocusThemeOption: ($: Step) => $,
}

// VIEW

const optionView = (
  model: Model,
  preference: Preference,
  h: Html.H<Message>,
): View.Content<Message> => {
  const selected = model.preference === preference
  return h.button
    .key(preference)
    .ref(ThemeOptionRef.at(preference))
    .id(optionDomId(preference))
    .class('ui-theme-option')
    .attrs({
      type: 'button',
      role: 'radio',
      'aria-checked': selected ? 'true' : 'false',
      tabindex: selected ? '0' : '-1',
    })
    .on('click', Message.SelectedPreference({ preference }))
    .on(
      'keydown',
      ({ key }) => {
        if (
          key === 'ArrowLeft' ||
          key === 'ArrowRight' ||
          key === 'ArrowUp' ||
          key === 'ArrowDown' ||
          key === 'Home' ||
          key === 'End'
        ) {
          return Message.PressedThemeKey({ key })
        }
        return undefined
      },
      { preventDefault: true },
    )
    .children(preference)
}

export const switcherView = (
  model: Model,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.div.class('ui-theme').children(
    h.span.id(themeLabelId).class('ui-theme-label').children('Theme'),
    h.div
      .class('ui-theme-switcher')
      .attrs({
        role: 'radiogroup',
        'aria-labelledby': themeLabelId,
        'aria-orientation': 'horizontal',
      })
      .children(
        ...preferences.map(preference => optionView(model, preference, h)),
      ),
  )

type Swatch = {
  readonly id: string
  readonly label: string
  readonly background: string
  readonly foreground: string
}

const swatches: ReadonlyArray<Swatch> = [
  {
    id: 'background',
    label: 'Background',
    background: 'var(--background)',
    foreground: 'var(--foreground)',
  },
  {
    id: 'primary',
    label: 'Primary',
    background: 'var(--primary)',
    foreground: 'var(--primary-foreground)',
  },
  {
    id: 'muted',
    label: 'Muted',
    background: 'var(--muted)',
    foreground: 'var(--muted-foreground)',
  },
  {
    id: 'outgoing',
    label: 'Outgoing',
    background: 'var(--telegram-message-out)',
    foreground: 'var(--telegram-message-out-foreground)',
  },
  {
    id: 'incoming',
    label: 'Incoming',
    background: 'var(--telegram-message-in)',
    foreground: 'var(--telegram-message-in-foreground)',
  },
]

const swatchView = (
  swatch: Swatch,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.div
    .key(swatch.id)
    .class('ui-theme-swatch')
    .children(
      h.span
        .class('ui-theme-swatch-chip')
        .style({
          backgroundColor: swatch.background,
          color: swatch.foreground,
        })
        .attr('aria-hidden', 'true')
        .children('Aa'),
      h.span.children(swatch.label),
    )

const resolvedLabel = (model: Model): string => {
  const preference =
    model.preference === 'System'
      ? 'system'
      : model.preference === 'Light'
        ? 'light'
        : 'dark'
  const scheme = resolvedScheme(model) === 'Dark' ? 'dark' : 'light'
  return `Preference ${preference}, resolved ${scheme}.`
}

export const view = (h: Html.H<Message>, model: Model): View.Content<Message> =>
  h.section
    .class('ui-theme-demo')
    .attr('aria-label', 'Theme demo')
    .children(
      switcherView(model, h),
      h.p.class('ui-theme-resolved').children(resolvedLabel(model)),
      h.div
        .class('ui-theme-swatches')
        .children(...swatches.map(swatch => swatchView(swatch, h))),
    )

// SUBSCRIPTIONS

export const subscriptions = () => [
  HtmlSubscription.onMediaQuery('(prefers-color-scheme: dark)', isDark =>
    Message.UpdatedSystemScheme({ scheme: isDark ? 'Dark' : 'Light' }),
  ),
]

export const ThemeDemo = Html.component({
  name: 'ThemeDemo',
  model: Model,
  message: Message,
}).make({
  init: $ => $.set(initialModel).run(ReadStoredPreference.make()),
  update: updateHandlers,
  view,
  head: () => [Head.title('Theme')],
  subscriptions,
})

export const demo = () => ThemeDemo
