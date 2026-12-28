// The account's settings on its network: the sentences of
// scenarios/settings.feature, word for word the network half's
// (integration/networks/src/steps/settings.rs), and of
// scenarios/ui-only/account-settings.feature, which end logins and change
// passwords and so run only here. A works in the panel "Settings of …"
// (Settings → Accounts); B's side is the mock's.
import { DEFAULT, eventually } from '../world.mjs'
import { accountsTab } from './ui-only.mjs'

const B_ROW = { kind: 'direct' }

const NAMES = {
  Devices: 'Devices',
  Details: 'Name and username',
  Privacy: 'Privacy',
  NewChats: 'Disappearing messages in new chats',
  Blocked: 'Blocked people',
  Spam: 'Spam',
  Storage: 'Storage',
  Password: 'Password and login e-mail',
  Passkeys: 'Passkeys',
}

/** The open panel, whichever page it shows. */
const panel = w => w.page.locator('.tg-account-settings')
const button = (w, name) => panel(w).getByRole('button', { name, exact: true })
const field = (w, name) => panel(w).getByLabel(name, { exact: true })

/** Waits until the network answered. */
const settled = async w =>
  eventually(DEFAULT, async () => (await panel(w).getAttribute('aria-busy')) === 'false', 'the settings heard from the network')

const closePanel = async w => {
  if ((await panel(w).count()) > 0) {
    await button(w, 'Close account settings').click()
    await panel(w).waitFor({ state: 'detached', timeout: DEFAULT })
  }
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) > 0) await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
}

/** Opens a page of the panel afresh. */
const openPage = async (w, page) => {
  await closePanel(w)
  const settings = await accountsTab(w)
  await settings.getByRole('button', { name: /^Settings of / }).first().click()
  await panel(w).waitFor({ timeout: DEFAULT })
  await button(w, NAMES[page]).click()
  await w.page.getByRole('dialog', { name: NAMES[page], exact: true }).waitFor({ timeout: DEFAULT })
  await settled(w)
}

/** What the panel says went wrong, "" when nothing. */
const note = async w => (await panel(w).getByRole('alert').allTextContents()).join(' ')

const fine = async w => {
  await settled(w)
  const wrong = await note(w)
  if (wrong !== '') throw new Error(`the settings say ${JSON.stringify(wrong)}`)
}

/** Says yes to every question; `times` at most. */
const agree = async (w, times = 5) => {
  const question = panel(w).getByRole('alertdialog')
  for (let at = 0; at < times && (await question.count()) > 0; at += 1) {
    await question.getByRole('button').last().click()
  }
}

const seenByB = async w => w.peer('b', 'person', { user: 'a' })

const until = (w, a, check, what) => eventually(a.bound?.() ?? DEFAULT, check, what)

// Devices.

const deviceNames = async w => {
  await openPage(w, 'Devices')
  const names = await panel(w).locator('.tg-device').evaluateAll(rows => rows.map(row => row.getAttribute('aria-label')))
  return names
}

const devicesName = async (w, name, there) => {
  const names = await deviceNames(w)
  if (names.includes(name) !== there) throw new Error(`the devices are ${JSON.stringify(names)}`)
  await closePanel(w)
}

// Own details.

/** The last name, or the only one: `write` makes the new one of the old. */
const saveNames = async (w, write) => {
  await openPage(w, 'Details')
  const last = field(w, 'Last name')
  const name = (await last.count()) > 0 ? last : field(w, 'Name')
  w.notes.oldName ??= await name.inputValue()
  await name.fill(write(w.notes.oldName))
  await button(w, 'Save the name').click()
  await fine(w)
  await closePanel(w)
}

const birthday = async w => ({
  day: await field(w, 'Day').inputValue(),
  month: await field(w, 'Month').inputValue(),
  year: await field(w, 'Year (may be left out)').inputValue(),
})

// Privacy.

const openBio = async w => {
  await openPage(w, 'Privacy')
  await panel(w).getByRole('button', { name: /^Bio/ }).click()
}

const bioFor = async (w, audience) => {
  await openBio(w)
  w.notes.bioAudience ??= await field(w, 'Bio').inputValue()
  if ((await field(w, 'Bio').inputValue()) !== audience) {
    await field(w, 'Bio').selectOption(audience)
    await fine(w)
  }
}

/** Takes everyone out of a list of the open setting. */
const nameNobody = async (w, list) => {
  const people = panel(w).getByRole('list', { name: list, exact: true }).getByRole('button', { name: 'Remove', exact: true })
  while ((await people.count()) > 0) {
    await people.first().click()
    await fine(w)
  }
}

/** The switch for being seen online, where a network has one for it. */
const onlineSwitch = w => panel(w).getByRole('switch', { name: 'Show when you’re online', exact: true })
const isOn = async w => (await onlineSwitch(w).getAttribute('aria-checked')) === 'true'

const headerWords = w => w.page.locator('.tg-open-chat header').getByRole('button', { name: 'not shown: your online status is off', exact: true })

const blockedNames = async w => {
  await openPage(w, 'Blocked')
  return panel(w).getByRole('list', { name: 'Blocked people', exact: true }).getByRole('listitem').allTextContents()
}

const blockedNameB = async (w, a, there) => {
  await until(
    w,
    a,
    async () => {
      const names = await blockedNames(w)
      return names.some(name => name.startsWith('B')) === there || { seen: names }
    },
    there ? 'the blocked people name B' : 'the blocked people do not name B',
  )
  await closePanel(w)
}

// Storage.

const clear = async (w, name) => {
  await openPage(w, 'Storage')
  await button(w, name).click()
  await agree(w)
  await fine(w)
  await closePanel(w)
}

const chatB = w => panel(w).getByRole('list', { name: 'By chat', exact: true }).getByRole('button', { name: 'Clear B', exact: true })

export const settingsSteps = [
  [
    "A's devices list this app, and it cannot be ended",
    async w => {
      await openPage(w, 'Devices')
      const first = panel(w).locator('.tg-device').first()
      const text = await first.textContent()
      if (!text.includes('This app') || (await first.getByRole('button').count()) > 0) throw new Error(`the first device reads ${JSON.stringify(text)}`)
      await closePanel(w)
    },
  ],
  ["A adds {text} to A's name", async (w, a) => saveNames(w, old => `${old} ${a.text(0)}`.trim())],
  ["A's old name is put back", async w => saveNames(w, old => old)],
  [
    'B sees A by a name with {text}',
    async (w, a) =>
      until(
        w,
        a,
        async () => {
          const { name } = await seenByB(w)
          return name.includes(a.text(0)) || { seen: name }
        },
        "B sees A's new name",
      ),
  ],
  [
    'B sees A by a name without {text}',
    async (w, a) =>
      until(
        w,
        a,
        async () => {
          const { name } = await seenByB(w)
          return !name.includes(a.text(0)) || { seen: name }
        },
        "B sees A's old name",
      ),
  ],
  [
    "A changes A's birthday to 29 February",
    async w => {
      await openPage(w, 'Details')
      w.notes.birthday ??= await birthday(w)
      await field(w, 'Day').fill('29')
      await field(w, 'Month').selectOption('2')
      await field(w, 'Year (may be left out)').fill('')
      await button(w, 'Save the birthday').click()
      await fine(w)
      await closePanel(w)
    },
  ],
  [
    "A's birthday is 29 February",
    async w => {
      await openPage(w, 'Details')
      const now = await birthday(w)
      if (now.day !== '29' || now.month !== '2' || now.year !== '') throw new Error(`the birthday is ${JSON.stringify(now)}`)
      await closePanel(w)
    },
  ],
  [
    "A's old birthday is put back",
    async w => {
      const before = w.notes.birthday
      await openPage(w, 'Details')
      if (before.day === '') {
        await button(w, 'Remove the birthday').click()
      } else {
        await field(w, 'Day').fill(before.day)
        await field(w, 'Month').selectOption(before.month)
        await field(w, 'Year (may be left out)').fill(before.year)
        await button(w, 'Save the birthday').click()
      }
      await fine(w)
      await closePanel(w)
    },
  ],
  [
    "A lets nobody see A's bio",
    async w => {
      await bioFor(w, 'nobody')
      await nameNobody(w, 'Always allowed')
      await closePanel(w)
    },
  ],
  [
    "A always lets B see A's bio",
    async w => {
      await openBio(w)
      await field(w, 'Name, username or number').fill('b_mock')
      await button(w, 'Find').click()
      await settled(w)
      await button(w, 'Always allow B').click()
      await fine(w)
      await closePanel(w)
    },
  ],
  [
    "A's old privacy is put back",
    async w => {
      await bioFor(w, w.notes.bioAudience)
      await nameNobody(w, 'Always allowed')
      await closePanel(w)
    },
  ],
  [
    'A sets auto-delete in new chats to 1 day',
    async w => {
      await openPage(w, 'NewChats')
      w.notes.newChats ??= await field(w, 'Delete messages after').inputValue()
      await field(w, 'Delete messages after').selectOption({ label: '1 day' })
      await fine(w)
      await closePanel(w)
    },
  ],
  [
    "A's old timer for new chats is put back",
    async w => {
      await openPage(w, 'NewChats')
      await field(w, 'Delete messages after').selectOption(w.notes.newChats)
      await fine(w)
      await closePanel(w)
    },
  ],
  ["A's blocked people name B", async (w, a) => blockedNameB(w, a, true)],
  ["A's blocked people do not name B", async (w, a) => blockedNameB(w, a, false)],
  [
    'A unblocks B from the list',
    async w => {
      await openPage(w, 'Blocked')
      await button(w, 'Unblock B').click()
      await fine(w)
      await closePanel(w)
    },
  ],
  [
    'A clears the files of the chat with B',
    async w => {
      await openPage(w, 'Storage')
      await chatB(w).click()
      await agree(w)
      await fine(w)
      await closePanel(w)
    },
  ],
  ['A clears all files', async w => clear(w, 'Clear all files')],
  [
    "the chat with B takes no space on A's device",
    async w => {
      await openPage(w, 'Storage')
      if ((await chatB(w).count()) > 0) throw new Error(await panel(w).textContent())
      await closePanel(w)
    },
  ],
  [
    "A is told whether A's account has a password",
    async w => {
      await openPage(w, 'Password')
      const text = await panel(w).locator('.tg-password-state').textContent()
      if (!/^(The password is on|There is no password)/u.test(text)) throw new Error(text)
      await closePanel(w)
    },
  ],
]

// Only on the mock.

const newPassword = async (w, text) => {
  await field(w, 'New password').fill(text)
  await field(w, 'The same again').fill(text)
}

const passwordState = async w => {
  await openPage(w, 'Password')
  return panel(w).textContent()
}

const setPassword = async (w, text, email) => {
  await openPage(w, 'Password')
  await button(w, 'Set a password').click()
  await newPassword(w, text)
  await field(w, 'Recovery e-mail').fill(email)
  await button(w, 'Set password').click()
  await agree(w)
  await fine(w)
}

const enterRecoveryCode = async (w, code) => {
  if ((await field(w, 'Code').count()) === 0) {
    await openPage(w, 'Password')
    await button(w, 'Enter the code').click()
  }
  await field(w, 'Code').fill(code)
  await button(w, 'Confirm').click()
  await settled(w)
}

const endDevice = async (w, name, times) => {
  await openPage(w, 'Devices')
  await button(w, `Log out ${name}`).click()
  await agree(w, times)
  await settled(w)
}

const says = (w, text) =>
  eventually(
    DEFAULT,
    async () => {
      const seen = await note(w)
      return seen.includes(text) || { seen }
    },
    `the settings say ${JSON.stringify(text)}`,
  )

const spamDialog = w => w.page.getByRole('dialog', { name: 'Block and report', exact: true })

/** Presses one of the question's buttons, asked from the chat's menu. */
const reportSpam = async (w, name) => {
  // Looking at the chat list closed it.
  await w.open(B_ROW)
  await w.chatMenu()
  await w.choose('Block and report')
  await spamDialog(w).getByRole('button', { name, exact: true }).click()
}

const spamNamesB = async (w, there) => {
  await openPage(w, 'Spam')
  const rows = await panel(w).getByRole('list', { name: 'Spam', exact: true }).getByRole('listitem').allTextContents()
  if (rows.some(row => row.startsWith('B')) !== there) throw new Error(`held as spam: ${JSON.stringify(rows)}`)
  await closePanel(w)
}

export const settingsUiSteps = [
  [/^A asks to report the chat, and does not$/u, async w => {
    await reportSpam(w, 'Cancel')
    await spamDialog(w).waitFor({ state: 'detached', timeout: DEFAULT })
  }],
  [/^A reports the chat as spam$/u, async w => {
    await reportSpam(w, 'Block and report')
    await spamDialog(w).waitFor({ state: 'detached', timeout: DEFAULT })
  }],
  [/^A reports the chat as spam, which fails$/u, async w => {
    await reportSpam(w, 'Block and report')
    await spamDialog(w).getByRole('alert').waitFor({ timeout: DEFAULT })
    await spamDialog(w).getByRole('button', { name: 'Cancel', exact: true }).click()
  }],
  [/^the network refuses A's next report$/u, async w => w.world('refuse', { what: 'report_spam' })],
  [/^A's spam names B$/u, async w => spamNamesB(w, true)],
  [/^A's spam does not name B$/u, async w => spamNamesB(w, false)],
  [/^A says that B is no spam$/u, async w => {
    await openPage(w, 'Spam')
    await button(w, 'B is not spam').click()
    await fine(w)
    await closePanel(w)
  }],
  [/^A is logged in on another device "([^"]*)"$/u, async (w, a) => w.world('add_device', { name: a.text(0), app: 'Mock 1.0' })],
  [/^the network refuses A's next (device|details|privacy|password|email|proxy|storage)$/u, async (w, a) => w.world('refuse', { what: a.text(0) })],
  [/^A logs out the device "([^"]*)", saying yes only once$/u, async (w, a) => {
    await endDevice(w, a.text(0), 1)
    await panel(w).getByRole('alertdialog').getByRole('button', { name: 'Cancel', exact: true }).click()
  }],
  [/^A logs out the device "([^"]*)"$/u, async (w, a) => endDevice(w, a.text(0))],
  // Online status, for a network with one switch for it. It is all the
  // network's page has, which opens without a menu.
  [/^A turns online status off$/u, async w => {
    await closePanel(w)
    const settings = await accountsTab(w)
    await settings.getByRole('button', { name: /^Settings of / }).first().click()
    await onlineSwitch(w).waitFor({ timeout: DEFAULT })
    if (!(await isOn(w))) throw new Error('online status is off already')
    await onlineSwitch(w).click()
    await fine(w)
    if (await isOn(w)) throw new Error('online status is still on')
    await closePanel(w)
  }],
  [/^the header says that online status is off$/u, async w => {
    if (!(await w.thread()).open) await w.open(B_ROW)
    await headerWords(w).waitFor({ timeout: DEFAULT })
  }],
  [/^A turns online status on from the header$/u, async w => {
    await closePanel(w)
    await headerWords(w).click()
    await onlineSwitch(w).waitFor({ timeout: DEFAULT })
    await settled(w)
    await onlineSwitch(w).click()
    await settled(w)
    if (await isOn(w)) await closePanel(w)
  }],
  [/^online status is still off$/u, async w => {
    if (await isOn(w)) throw new Error('online status is on')
    await closePanel(w)
    await headerWords(w).waitFor({ timeout: DEFAULT })
  }],
  [/^A logs out all other devices$/u, async w => {
    await openPage(w, 'Devices')
    await button(w, 'Log out all other devices').click()
    await agree(w)
    await fine(w)
  }],
  [/^A's devices name "([^"]*)"$/u, async (w, a) => devicesName(w, a.text(0), true)],
  [/^A's devices do not name "([^"]*)"$/u, async (w, a) => devicesName(w, a.text(0), false)],
  [/^A's devices are only this app$/u, async w => {
    const names = await deviceNames(w)
    if (names.length !== 1) throw new Error(`the devices are ${JSON.stringify(names)}`)
    await closePanel(w)
  }],
  [/^the settings say the network said no$/u, async w => says(w, 'The network said no')],
  [/^the settings say "([^"]*)"$/u, async (w, a) => says(w, a.text(0))],
  [/^A changes A's username to "([^"]*)"$/u, async (w, a) => {
    await openPage(w, 'Details')
    await field(w, 'Username').fill(a.text(0))
    await button(w, 'Save the username').click()
    await settled(w)
  }],
  [/^A's username is "([^"]*)"$/u, async (w, a) => {
    await openPage(w, 'Details')
    const now = await field(w, 'Username').inputValue()
    if (now !== a.text(0)) throw new Error(`the username is ${JSON.stringify(now)}`)
    await closePanel(w)
  }],
  [/^A copies the link to A's username$/u, async w => {
    await openPage(w, 'Details')
    // A driven browser may have no clipboard to read: what the page puts there
    // is kept instead.
    await w.page.evaluate(() => {
      globalThis.copiedText = ''
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText: async text => {
            globalThis.copiedText = text
          },
        },
      })
    })
    await button(w, 'Copy link').click()
  }],
  [/^the link copied leads to "([^"]*)"$/u, async (w, a) =>
    eventually(
      DEFAULT,
      async () => {
        const seen = await w.page.evaluate(() => globalThis.copiedText)
        return (seen.startsWith('https://') && seen.endsWith(`/${a.text(0)}`)) || { seen }
      },
      'the link to the username copied',
    )],
  [/^A gives up A's username$/u, async w => {
    await openPage(w, 'Details')
    await field(w, 'Username').fill('')
    await button(w, 'Save the username').click()
    await panel(w).getByRole('alertdialog').getByRole('button', { name: 'Give it up', exact: true }).click()
    await settled(w)
  }],
  [/^A has no username, and no link to one$/u, async w => {
    await openPage(w, 'Details')
    const now = await field(w, 'Username').inputValue()
    if (now !== '') throw new Error(`the username is ${JSON.stringify(now)}`)
    if ((await button(w, 'Copy link').count()) > 0) throw new Error('there is a link to a username still')
    await closePanel(w)
  }],
  [/^A sets the password "([^"]*)" with the recovery address "([^"]*)"$/u, async (w, a) => setPassword(w, a.text(0), a.text(1))],
  [/^the password is on, and its address waits for a code$/u, async w => {
    const text = await passwordState(w)
    if (!text.includes('The password is on') || !text.includes('waits for its code')) throw new Error(text)
  }],
  [/^the password is on, and can be recovered$/u, async w => {
    const text = await passwordState(w)
    if (!text.includes('The password is on') || !text.includes('Forgot password?')) throw new Error(text)
  }],
  [/^A enters the recovery code "([^"]*)"$/u, async (w, a) => enterRecoveryCode(w, a.text(0))],
  [/^A changes the password from "([^"]*)" to "([^"]*)"$/u, async (w, a) => {
    await openPage(w, 'Password')
    await button(w, 'Change password').click()
    await field(w, 'Password now').fill(a.text(0))
    await newPassword(w, a.text(1))
    await button(w, 'Change password').click()
    await agree(w)
    await settled(w)
  }],
  [/^A turns the password "([^"]*)" off$/u, async (w, a) => {
    await openPage(w, 'Password')
    await button(w, 'Turn off').click()
    await field(w, 'Password now').fill(a.text(0))
    await button(w, 'Turn off').click()
    await agree(w)
    await fine(w)
  }],
  [/^there is no password$/u, async w => {
    const text = await passwordState(w)
    if (!text.includes('There is no password')) throw new Error(text)
    await closePanel(w)
  }],
  [/^A has the password "([^"]*)" and a recovery address$/u, async (w, a) => {
    await setPassword(w, a.text(0), 'ann@example.org')
    await enterRecoveryCode(w, '246810')
    await fine(w)
  }],
  [/^A forgot the password and sets "([^"]*)" with the code "([^"]*)"$/u, async (w, a) => {
    await openPage(w, 'Password')
    await button(w, 'Forgot password?').click()
    await agree(w)
    await settled(w)
    await field(w, 'Code').fill(a.text(1))
    await newPassword(w, a.text(0))
    await button(w, 'Set the new password').click()
    await agree(w)
    await fine(w)
  }],
  [/^A changes the login e-mail to "([^"]*)" with the code "([^"]*)"$/u, async (w, a) => {
    await openPage(w, 'Password')
    await button(w, 'Change login e-mail').click()
    await field(w, 'New login e-mail').fill(a.text(0))
    await button(w, 'Send the code').click()
    await agree(w)
    await settled(w)
    await field(w, 'Code').fill(a.text(1))
    await button(w, 'Confirm').click()
    await fine(w)
  }],
  [/^the login e-mail reads "([^"]*)"$/u, async (w, a) => {
    const text = await passwordState(w)
    if (!text.includes(a.text(0))) throw new Error(text)
    await closePanel(w)
  }],
  [/^A removes the passkey "([^"]*)"$/u, async (w, a) => {
    await openPage(w, 'Passkeys')
    await button(w, `Remove the passkey ${a.text(0)}`).click()
    await agree(w)
    await fine(w)
  }],
  [/^A has no passkeys$/u, async w => {
    await openPage(w, 'Passkeys')
    const text = await panel(w).textContent()
    if (!text.includes('no passkeys')) throw new Error(text)
    await closePanel(w)
  }],
]
