// The sentences of scenarios/ui-only/contact-page.feature and
// contact-networks.feature: a contact's own page, the accounts connected to
// it by hand or taken off, what is kept about them, and where their name
// shows (web/src/contactsPage.ts, contactConnect.ts, contactShared.ts).
import { readdir } from 'node:fs/promises'
import { join } from 'node:path'

import { DEFAULT, NETWORK_NAMES, eventually, stays } from '../world.mjs'
import { accountNames, closePanel, closeSettings, contactPage, contactsOf, contactsTab, openContact, openPanel, searchFor, toList } from './contacts.mjs'

const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })
const B_ROW = { kind: 'direct' }

/** Somebody's page, from the menu's Contacts. */
const pageOf = async (w, name) => {
  await openPanel(w)
  await searchFor(w, name)
  await openContact(w, name)
}

/** Back to the chats, whatever is open. */
const toChats = async w => {
  await closeSettings(w)
  await closePanel(w)
  await w.back()
}

/** The note of what was done says it, which is when it is kept. */
const said = (w, text) => w.page.getByRole('status').filter({ hasText: text }).first().waitFor({ timeout: DEFAULT })

/** The first line of a dialog that offers to connect somebody of that name. */
const offered = (within, name) => within.getByRole('list').getByRole('button', { name: new RegExp(`^Connect ${name}, `, 'u') }).first()

const accounts = (w, count, what) =>
  eventually(DEFAULT, async () => {
    const seen = await accountNames(w)
    return seen.length === count || { seen }
  }, what)

const note = w => contactPage(w).getByRole('textbox', { name: 'Private note', exact: true })

const theirAccounts = w => w.page.locator('.tg-profile').getByRole('group', { name: 'Their accounts', exact: true })

/** The form of a contact, and in it the photos to choose from. */
const editing = async (w, name) => {
  await pageOf(w, name)
  await contactPage(w).getByRole('button', { name: 'Edit the contact', exact: true }).click()
  const form = dialog(w, 'Edit the contact')
  await form.waitFor({ timeout: DEFAULT })
  return form
}

const chosenPhoto = async form => (await form.locator('[role=radio][aria-checked=true]').evaluateAll(all => all.map(one => one.getAttribute('aria-label')))).join('|')

const matchesLine = w => contactsOf(w).getByRole('button', { name: /possible match/u })

const answerMatch = async (w, names, answer) => {
  await openPanel(w)
  await matchesLine(w).click()
  const match = contactsOf(w).getByRole('button', { name: `Open the contact ${names[1]}`, exact: true })
  await match.waitFor({ timeout: DEFAULT })
  const seen = await contactsOf(w).getByRole('button', { name: /^Open the contact /u }).count()
  if (seen !== 2) throw new Error(`${seen} people are on the page of possible matches`)
  await contactsOf(w).getByRole('button', { name: `Open the contact ${names[0]}`, exact: true }).waitFor({ timeout: DEFAULT })
  await contactsOf(w).getByRole('button', { name: answer, exact: true }).click()
  await match.waitFor({ state: 'detached', timeout: DEFAULT })
}

const listedAs = (w, name, bound = DEFAULT) =>
  eventually(bound, async () => {
    const seen = (await w.rows()).filter(row => w.ours(row)).map(({ title }) => title)
    return seen.includes(name) || { seen }
  }, `the chat with B is listed as ${name}`)

/** The pictures of the chats with B, each with its network, once all are here. */
const photosOfB = async w =>
  (await w.page.evaluate(() =>
    [...document.querySelectorAll('.chat-row')].map(row => {
      const img = row.querySelector('.tg-avatar img')
      return {
        title: row.querySelector('.min-w-0.flex-1 .truncate')?.textContent.trim() ?? '',
        network: row.querySelector('.tg-network-badge')?.getAttribute('aria-label') ?? '',
        src: (img?.naturalWidth ?? 0) > 0 && img.src.startsWith('data:') === false ? img.src : '',
      }
    }),
  )).filter(({ title }) => title === 'B')

const isOther = (w, { network }) => network !== NETWORK_NAMES[w.pose]

const photoIn = (w, place) =>
  w.page.locator(place).first().evaluate(img => ((img.naturalWidth ?? 0) > 0 ? img.src : ''), undefined, { timeout: DEFAULT })

export const contactPageSteps = [
  [
    /^the quote over "([^"]*)" is of "([^"]*)"$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const seen = (await w.thread())?.messages.find(({ text }) => text === a.text(0))?.quote
        return seen?.startsWith(a.text(1)) === true || { seen }
      }, `the quote is of ${a.text(1)}`),
  ],
  [
    /^"([^"]*)" is not among the messages loaded$/u,
    async (w, a) => {
      const seen = (await w.thread())?.messages.filter(({ text }) => text === a.text(0)) ?? []
      if (seen.length > 0) throw new Error('it is loaded: the quote could take the name from there')
    },
  ],
  [
    /^B sends a voice message in the group "([^"]*)"$/u,
    async (w, a) => w.peer('b', 'send_media', { chat: { group: a.text(0) }, kind: 'voice' }),
  ],
  [
    /^the player says "([^"]*)"$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const seen = await w.page.locator('.tg-player-title span').first().textContent()
        return seen === a.text(0) || { seen }
      }, `the player says ${a.text(0)}`),
  ],
  [
    /^the chat list says "([^"]*)" of the group "([^"]*)"$/u,
    async (w, a) => {
      await w.back()
      await eventually(a.bound(), async () => {
        const seen = (await w.row({ kind: 'group', name: a.text(1) }))?.activity
        return seen === a.text(0) || { seen }
      }, `the row says ${a.text(0)}`)
    },
  ],
  [
    /^the chats with B show two photos$/u,
    async w => {
      await toChats(w)
      await eventually(DEFAULT, async () => {
        const seen = await photosOfB(w)
        const photos = new Set(seen.map(({ src }) => src))
        w.notes.photos = seen
        return (seen.length === 2 && photos.size === 2 && !photos.has('')) || { seen }
      }, 'each chat has its own photo')
    },
  ],
  [
    /^A chooses the photo of B's second account for the contact "([^"]*)"$/u,
    async (w, a) => {
      const form = await editing(w, a.text(0))
      const second = form.getByRole('radio', { name: new RegExp(NETWORK_NAMES[w.also], 'u') })
      await second.first().click()
      await form.getByRole('button', { name: 'Save', exact: true }).click()
      await form.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the chats with B show the photo of the second account$/u,
    async w => {
      await toChats(w)
      const other = w.notes.photos.find(one => isOther(w, one))?.src
      await eventually(DEFAULT, async () => {
        const seen = await photosOfB(w)
        return (seen.length === 2 && seen.every(({ src }) => src === other)) || { seen, other }
      }, 'both chats have the chosen photo')
    },
  ],
  [
    /^the chat with B has that photo at its top$/u,
    async w => {
      const other = w.notes.photos.find(one => isOther(w, one))?.src
      await w.open(B_ROW)
      await eventually(DEFAULT, async () => {
        const seen = await photoIn(w, '.tg-open-chat header .tg-avatar img')
        return seen === other || { seen, other }
      }, 'the header has the chosen photo')
    },
  ],
  [
    /^the profile of B has the network's own photo$/u,
    async w => {
      const own = w.notes.photos.find(one => !isOther(w, one))?.src
      await w.page.getByRole('button', { name: 'Chat info', exact: true }).click()
      await eventually(DEFAULT, async () => {
        const seen = await photoIn(w, '.tg-profile .tg-avatar img')
        return seen === own || { seen, own }
      }, "the profile has the network's photo")
    },
  ],
  [
    /^A connects B's account on the page of the contact "([^"]*)"$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await contactPage(w).getByRole('button', { name: 'Connect an account', exact: true }).click()
      const choose = dialog(w, `Connect an account to ${a.text(0)}`)
      await choose.getByRole('searchbox', { name: 'Search people', exact: true }).fill('B')
      await offered(choose, 'B').click()
      await choose.waitFor({ state: 'detached', timeout: DEFAULT })
      await accounts(w, 1, "B's account is on the page")
    },
  ],
  [
    /^A connects B to the contact "([^"]*)" in the profile$/u,
    async (w, a) => {
      await toChats(w)
      await w.rowMenu(B_ROW)
      await w.choose('View profile')
      await w.page.locator('.tg-profile').getByRole('button', { name: 'Connect to contact', exact: true }).click()
      const choose = dialog(w, 'Whose account is this?')
      await choose.getByRole('searchbox', { name: 'Search contacts', exact: true }).fill(a.text(0))
      await offered(choose, a.text(0)).click()
      await choose.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^A disconnects B's account from the contact "([^"]*)"$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await contactPage(w).getByRole('list', { name: 'Accounts', exact: true }).getByRole('button', { name: /^Disconnect /u }).first().click()
      await accounts(w, 0, 'the account is off the page')
    },
  ],
  [
    /^the contact "([^"]*)" has B's account$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await accounts(w, 1, `${a.text(0)} has one account`)
      const [name] = await accountNames(w)
      if (name !== 'B') throw new Error(`the account is ${name}`)
    },
  ],
  [
    /^the contact "([^"]*)" has no account$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      const none = async () => {
        const seen = await accountNames(w)
        return seen.length === 0 || { seen }
      }
      await eventually(a.bound(), none, 'it has no account')
      await stays(2_000, none, 'it has no account')
    },
  ],
  [
    /^the contact "([^"]*)" has (\d+) accounts$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await accounts(w, a.n(1), `${a.text(0)} has ${a.n(1)} accounts`)
    },
  ],
  [
    /^the chat with B is listed as "([^"]*)"$/u,
    async (w, a) => {
      await toChats(w)
      await listedAs(w, a.text(0), a.bound())
    },
  ],
  [
    /^a search in the chats for "([^"]*)" finds the chat with B as "([^"]*)"$/u,
    async (w, a) => {
      await toChats(w)
      const search = w.page.getByRole('searchbox', { name: 'Search chats' })
      await search.fill(a.text(0))
      await listedAs(w, a.text(1))
      await search.fill('')
    },
  ],
  [
    /^A names the contact "([^"]*)" "([^"]*)"$/u,
    async (w, a) => {
      await w.ensureShell()
      await w.chatList()
      await pageOf(w, a.text(0))
      await contactPage(w).getByRole('button', { name: 'Edit the contact', exact: true }).click()
      const form = dialog(w, 'Edit the contact')
      await form.getByRole('textbox', { name: 'Name', exact: true }).fill(a.text(1))
      await form.getByRole('button', { name: 'Save', exact: true }).click()
      await form.waitFor({ state: 'detached', timeout: DEFAULT })
      await contactPage(w).getByRole('heading', { name: a.text(1), exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    /^A disconnects an account from the contact "([^"]*)"$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await contactPage(w).getByRole('list', { name: 'Accounts', exact: true }).getByRole('button', { name: /^Disconnect /u }).first().click()
      await toList(w)
      await searchFor(w, '')
    },
  ],
  [
    /^A looks at the profile of B$/u,
    async w => {
      await toChats(w)
      await w.rowMenu(B_ROW)
      await w.choose('View profile')
      const profile = w.page.locator('.tg-profile')
      await profile.getByText('b_mock').first().waitFor({ timeout: DEFAULT })
      await profile.getByRole('button', { name: 'Close profile', exact: true }).click()
    },
  ],
  [
    /^A chooses the photo of the other network for the contact "([^"]*)"$/u,
    async (w, a) => {
      const form = await editing(w, a.text(0))
      const other = form.locator('[role=radio][aria-checked=false]').first()
      w.notes.photoFrom = await other.getAttribute('aria-label')
      await other.click()
      await form.getByRole('button', { name: 'Save', exact: true }).click()
      await form.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the photo of the other network is the one chosen for the contact "([^"]*)"$/u,
    async (w, a) => {
      const form = await editing(w, a.text(0))
      await eventually(a.bound(), async () => {
        const seen = await chosenPhoto(form)
        return seen === w.notes.photoFrom || { seen }
      }, 'the choice is kept')
    },
  ],
  [/^A opens Contacts$/u, async w => openPanel(w)],
  [
    /^the chats with B on both networks are listed as "([^"]*)"$/u,
    async (w, a) => {
      await toChats(w)
      await eventually(a.bound(), async () => {
        const seen = (await w.rows()).map(({ title }) => title)
        return seen.filter(title => title === a.text(0)).length === 2 || { seen }
      }, 'both chats have the name')
    },
  ],
  [/^A opens the contact "([^"]*)"$/u, async (w, a) => pageOf(w, a.text(0))],
  [
    /^A notes "([^"]*)" about the contact "([^"]*)"$/u,
    async (w, a) => {
      await pageOf(w, a.text(1))
      await note(w).fill(a.text(0))
      // Kept as it is left.
      await note(w).evaluate(el => el.blur())
      // Whoever is only a chat has nothing kept to delete: now they have.
      await contactPage(w).getByRole('button', { name: 'Delete the contact', exact: true }).waitFor({ timeout: DEFAULT })
      await w.calm(500)
    },
  ],
  [
    /^the note about the contact "([^"]*)" is "([^"]*)"$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await eventually(a.bound(), async () => {
        const seen = await note(w).evaluate(el => el.value)
        return seen === a.text(1) || { seen }
      }, 'the note is there')
    },
  ],
  [
    /^A deletes the contact "([^"]*)"$/u,
    async (w, a) => {
      await pageOf(w, a.text(0))
      await contactPage(w).getByRole('button', { name: 'Delete the contact', exact: true }).click()
      const question = w.page.getByRole('alertdialog', { name: 'Delete the contact', exact: true })
      await question.getByRole('button', { name: 'Delete', exact: true }).click()
      await question.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the contact page shows (\d+) photos?$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const seen = await contactPage(w).locator('.tg-shared-cell').count()
        return seen === a.n(0) || { seen }
      }, 'the photos show'),
  ],
  [/^A opens the first photo on the contact page$/u, async w => contactPage(w).locator('.tg-shared-cell').first().click()],
  [
    /^the viewer shows over Contacts$/u,
    async w => {
      await dialog(w, 'Media viewer').waitFor({ timeout: DEFAULT })
      await eventually(DEFAULT, async () => {
        const seen = await w.page.evaluate(() =>
          document.elementFromPoint(innerWidth / 2, innerHeight / 2)?.closest('[role=dialog]')?.getAttribute('aria-label') ?? '')
        return seen === 'Media viewer' || { seen }
      }, 'the viewer is on top')
    },
  ],
  [
    /^the contact page lists the group "([^"]*)"$/u,
    async (w, a) =>
      contactPage(w).getByRole('list', { name: 'Groups in common', exact: true }).getByRole('button', { name: `Open ${a.text(0)}`, exact: true }).waitFor({ timeout: a.bound() }),
  ],
  [
    /^A opens the group "([^"]*)" on the contact page$/u,
    async (w, a) => contactPage(w).getByRole('button', { name: `Open ${a.text(0)}`, exact: true }).click(),
  ],
  [
    /^the group "([^"]*)" is open, and Contacts is closed$/u,
    async (w, a) => {
      await eventually(a.bound(), async () => (await w.openTitle()) === a.text(0) || { seen: await w.openTitle() }, 'the group is open')
      if ((await contactsOf(w).count()) > 0) throw new Error('Contacts is still over it')
    },
  ],
  [
    /^A saves the contacts to a file$/u,
    async w => {
      const settings = await contactsTab(w)
      await settings.getByRole('button', { name: 'Save the contacts to a file', exact: true }).click()
      const question = w.page.getByRole('dialog', { name: 'Save the contacts to a file', exact: true })
      // What is in the file is said before it is written.
      await question.getByText(/private notes/u).first().waitFor({ timeout: DEFAULT })
      await question.getByRole('button', { name: 'Save', exact: true }).click()
      await said(w, 'The contacts are saved')
      await closeSettings(w)
    },
  ],
  [
    /^A imports the file the contacts were saved to$/u,
    async w => {
      const folder = w.shell.dirs.downloads
      const file = (await readdir(folder)).find(name => name.endsWith('.json'))
      if (file === undefined) throw new Error('no file in Downloads')
      const settings = await contactsTab(w)
      await settings.locator('input[type=file][aria-label="Import contacts from a file"]').setInputFiles([join(folder, file)])
      await settings.getByRole('status').filter({ hasText: /added|taken in|No new contacts/u }).first().waitFor({ timeout: DEFAULT })
      await closeSettings(w)
    },
  ],
  [
    /^Contacts says nothing of possible matches$/u,
    async (w, a) => {
      await openPanel(w)
      await contactsOf(w).getByRole('button', { name: /^B/u }).first().waitFor({ timeout: a.bound() })
      await stays(3_000, async () => (await matchesLine(w).count()) === 0, 'no possible match is said')
    },
  ],
  [/^A connects the possible match of "([^"]*)" and "([^"]*)"$/u, async (w, a) => answerMatch(w, [a.text(0), a.text(1)], 'Connect')],
  [
    /^A says the possible match of "([^"]*)" and "([^"]*)" is not the same person$/u,
    async (w, a) => answerMatch(w, [a.text(0), a.text(1)], 'Not the same'),
  ],
  [
    /^A presses the other account in the profile$/u,
    async w => {
      const other = theirAccounts(w).locator('button:not([aria-current])').first()
      w.notes.otherAccount = await other.textContent()
      await other.click()
    },
  ],
  [
    /^the profile of B shows on the other network$/u,
    async w =>
      eventually(DEFAULT, async () => {
        const seen = await theirAccounts(w).locator('button[aria-current]').allTextContents()
        const name = await w.page.locator('.tg-profile .tg-profile-name').allTextContents()
        return (seen.length === 1 && seen[0] === w.notes.otherAccount && name.join('|') === 'B') || { seen, name }
      }, "the other account's profile shows"),
  ],
  [
    /^A shows only the contacts of the other network$/u,
    async w => {
      await openPanel(w)
      await toList(w)
      await contactsOf(w).getByRole('button', { name: NETWORK_NAMES[w.also], exact: true }).first().click()
    },
  ],
  [
    /^the Contacts list has "([^"]*)" (\d+) times$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const seen = await contactsOf(w).getByRole('list', { name: 'Contacts', exact: true }).getByRole('button', { name: new RegExp(`^${a.text(0)}(,|$)`, 'u') }).count()
        return seen === a.n(1) || { seen }
      }, 'the list has them'),
  ],
]
