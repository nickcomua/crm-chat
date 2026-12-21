// What the scenarios rely on in the browser shells of driver.mjs, on pages
// made for it: node --test integration/driver.test.mjs, with CHROMIUM set to
// a browser.
import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after, before, describe, test } from 'node:test'
import { setTimeout as delay } from 'node:timers/promises'

import { openShell } from './driver.mjs'

const PAGE = `<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1">
<style>body { margin: 0; font: 16px sans-serif } button, input, textarea, [contenteditable] { margin: 8px } </style>
<div id="root"></div>
<script>
  globalThis.log = []
  const note = text => log.push(text)
  const show = html => { log.length = 0; document.getElementById('root').innerHTML = html }
</script>`
const WORKER = `console.error('from the worker'); setTimeout(() => { throw new Error('the worker failed') }, 0)`

// The two side by side, each browser's own tests in turn.
describe('the browser shells', { concurrency: 2 }, () => {
  for (const phone of [false, true]) {
    describe(phone ? "a phone's screen and finger" : 'a computer', { concurrency: 1 }, () => {
      let server
      let shell
      let dir
      const show = html => shell.evaluate(text => show(text), html)
      const log = () => shell.evaluate(() => log)
      const within = (ms, options = {}) => ({ timeout: ms, ...options })

      before(async () => {
        dir = await mkdtemp(join(tmpdir(), 'crm-driver-'))
        server = createServer((request, response) => {
          const worker = request.url === '/worker.js'
          response.writeHead(request.url === '/none' ? 404 : 200, { 'content-type': worker ? 'text/javascript' : 'text/html' })
          response.end(worker ? WORKER : PAGE)
        })
        await new Promise(done => server.listen(0, '127.0.0.1', done))
        shell = await openShell('web', {
          url: `http://127.0.0.1:${server.address().port}/`,
          profile: join(dir, 'profile'),
          executable: process.env.CHROMIUM,
          args: ['--use-fake-device-for-media-stream'],
          permissions: ['microphone'],
          phone,
        })
      })
      after(async () => {
        await shell?.close()
        server?.close()
        await rm(dir, { recursive: true, force: true })
      })

      test('a click is a real one, on the only match', async () => {
        await show(`<button onclick="note('one ' + event.isTrusted)">One</button><button onclick="note('two')">Two</button>`)
        await shell.getByRole('button', { name: 'One' }).click()
        assert.deepEqual(await log(), ['one true'])
        await assert.rejects(shell.getByRole('button').click(within(2_000)), /strict mode violation: 2 elements/)
        await assert.rejects(shell.getByRole('button', { name: 'Three' }).click(within(300)), /timed out after 300ms: no element matches/)
      })

      test('a click waits for a covered element, a disabled one and a moving one', async () => {
        await show(`<button id="b" onclick="note('hit')">Go</button><div id="cover" style="position:fixed;inset:0" onclick="note('cover')"></div>`)
        const go = shell.getByRole('button', { name: 'Go' })
        await assert.rejects(go.click(within(500)), /another element would receive the click: <div id="cover"/)
        assert.deepEqual(await log(), [])
        await shell.evaluate(() => { setTimeout(() => document.getElementById('cover').remove(), 300) })
        await go.click()
        assert.deepEqual(await log(), ['hit'])

        await show(`<button id="b" disabled onclick="note('hit')">Go</button>`)
        await assert.rejects(go.click(within(300)), /not visible and enabled/)
        await show(`<div aria-disabled="true"><button id="b" onclick="note('hit')">Go</button></div>`)
        await assert.rejects(go.click(within(300)), /not visible and enabled/)

        await show(`<style>@keyframes slide { to { transform: translateX(200px) } }</style>
          <button id="b" style="animation: slide 600ms linear forwards" onclick="note(b.getAnimations()[0]?.playState ?? 'none')">Go</button>`)
        await go.click()
        assert.deepEqual(await log(), ['finished'])
      })

      test('a press that lands on another element is stopped, and tried again', async () => {
        // The button jumps away as the pointer first comes near, once, after
        // the driver has looked: the other one takes its place.
        await show(`<button id="b" style="position:absolute;top:100px;left:0;width:100px;height:40px" onclick="note('right')">Right</button>
          <button id="o" style="position:absolute;top:300px;left:0;width:100px;height:40px" onclick="note('wrong')" onmousedown="note('wrong down')" ontouchstart="note('wrong touch')">Other</button>`)
        await shell.evaluate(() => {
          const add = EventTarget.prototype.addEventListener
          // The driver's watch goes on right after it has aimed.
          globalThis.addEventListener = function (type, ...rest) {
            if (type === 'contextmenu') {
              delete globalThis.addEventListener
              b.style.top = '300px'
              o.style.top = '100px'
            }
            return add.call(globalThis, type, ...rest)
          }
        })
        await shell.getByRole('button', { name: 'Right' }).click()
        assert.deepEqual(await log(), ['right'])
      })

      test('a finger lifted from a row that has moved presses no other row', async () => {
        // The finger's click is aimed again after it lifts: rows that trade
        // places in between must not hand it to the wrong one.
        await show(`<div id="b" role="listitem" style="position:absolute;top:100px;width:200px;height:60px" onclick="note('right')">Right</div>
          <div id="o" style="position:absolute;top:300px;width:200px;height:60px" onclick="note('wrong')">Other</div>`)
        await shell.evaluate(() => {
          b.addEventListener('pointerup', () => {
            b.style.top = '300px'
            o.style.top = '100px'
          }, { once: true })
        })
        await shell.getByRole('listitem').click()
        assert.equal((await log()).includes('wrong'), false)
        assert.equal((await log()).includes('right'), true)
      })

      test('a row that moves while it is pressed is pressed again', async () => {
        // The mouse goes down on it and up on another: that is no click.
        await show(`<div id="b" role="listitem" style="position:absolute;top:100px;width:200px;height:60px" onclick="note('right')">Right</div>
          <div id="o" style="position:absolute;top:300px;width:200px;height:60px" onclick="note('wrong')">Other</div>`)
        await shell.evaluate(() => {
          b.addEventListener('pointerdown', () => {
            b.style.top = '300px'
            o.style.top = '100px'
          }, { once: true })
        })
        await shell.getByRole('listitem').click()
        assert.deepEqual((await log()).filter(line => line === 'wrong'), [])
        assert.equal((await log()).includes('right'), true)
      })

      test('a section with a name is a region, and one without is not', async () => {
        await show('<section aria-label="Login">in</section><section>out</section>')
        const regions = shell.getByRole('region')
        assert.equal(await regions.count(), 1)
        assert.equal(await shell.getByRole('region', { name: 'Login', exact: true }).textContent(), 'in')
      })

      test('a right click opens the context menu', async () => {
        await show(`<div role="listitem" style="width:200px;height:60px" oncontextmenu="note('menu'); event.preventDefault()" onclick="note('click')">Row</div>`)
        await shell.getByRole('listitem').rightClick()
        assert.deepEqual(await log(), ['menu'])
      })

      test('a link over two lines is pressed on its text, and scrolled into view', async () => {
        await show(`<div style="height:3000px"></div><p style="width:200px">some words before it <a href="#x" onclick="note('link')">a link that goes on</a> after</p>`)
        await shell.getByRole('link').click()
        assert.deepEqual(await log(), ['link'])
      })

      test('fill replaces the text of every kind of field', async () => {
        await show(`<input aria-label="Name" value="old" oninput="note('input')"><textarea aria-label="Note">old</textarea>
          <div role="textbox" aria-label="Message" contenteditable>old <b>text</b></div><input aria-label="Fixed" readonly value="x">`)
        const values = () => shell.evaluate(() => [
          document.querySelector('input').value, document.querySelector('textarea').value, document.querySelector('[contenteditable]').innerText.trim(),
        ])
        for (const label of ['Name', 'Note', 'Message']) await shell.getByLabel(label).fill('a *new* one 👍')
        assert.deepEqual(await values(), ['a *new* one 👍', 'a *new* one 👍', 'a *new* one 👍'])
        assert.ok((await log()).includes('input'))
        for (const label of ['Name', 'Note', 'Message']) await shell.getByLabel(label).fill('')
        assert.deepEqual(await values(), ['', '', ''])
        await assert.rejects(shell.getByLabel('Fixed').fill('y', within(300)), /read-only/)
      })

      test('keys and chords', async () => {
        await show(`<input aria-label="Name" value="text" onkeydown="note([event.key, event.ctrlKey, event.isTrusted].join(' '))">`)
        await shell.getByLabel('Name').click()
        await shell.press('Escape')
        await shell.press('Control+a')
        await shell.press('x')
        assert.deepEqual(await log(), ['Escape false true', 'Control true true', 'a true true', 'x false true'])
        assert.equal(await shell.getByLabel('Name').evaluate(el => el.value), 'x')
      })

      test('files are picked by path, and a path to nothing is an error', async () => {
        const [one, two] = [join(dir, 'one.txt'), join(dir, 'two.png')]
        await writeFile(one, 'first')
        await writeFile(two, 'second')
        await show(`<label>Files<input type="file" multiple hidden onchange="Promise.all([...this.files].map(async f => note(f.name + ' ' + f.type + ' ' + await f.text())))"></label>
          <input id="single" type="file">`)
        await shell.locator('input[multiple]').setInputFiles([one, two])
        await delay(100)
        assert.deepEqual((await log()).sort(), ['one.txt text/plain first', 'two.png image/png second'])
        await assert.rejects(shell.locator('#single').setInputFiles([one, two]), /takes one file/)
        await assert.rejects(shell.locator('#single').setInputFiles(join(dir, 'none')), /ENOENT/)
        // As a page on another machine gets them.
        await show(`<input type="file" onchange="this.files[0].text().then(text => note(this.files[0].name + ' ' + this.files[0].type + ' ' + text))">`)
        await shell.sendFiles([{ k: 'css', sel: 'input' }], one, 2_000)
        await delay(100)
        assert.deepEqual(await log(), ['one.txt text/plain first'])
      })

      test('values come back as they were', async () => {
        assert.deepEqual(await shell.evaluate(arg => ({ arg, none: undefined, nan: NaN, list: [undefined, -Infinity, null] }), 'x'), {
          arg: 'x', none: undefined, nan: NaN, list: [undefined, -Infinity, null],
        })
        assert.equal(await shell.evaluate(() => undefined), undefined)
        await assert.rejects(shell.evaluate(() => { throw new TypeError('no') }), /TypeError: no/)
      })

      test("a page's and a worker's errors are heard, and its dialogs dismissed", async () => {
        await show('')
        const from = shell.events.length
        await shell.evaluate(() => {
          console.warn('careful', 3)
          setTimeout(() => { throw new RangeError('from the page') }, 0)
          Promise.reject(new Error('unhandled'))
          new Worker('/worker.js')
          void fetch('/none')
          setTimeout(() => note(String(confirm('sure?'))), 0)
        })
        await delay(700)
        const events = (await shell.problems()).slice(from).map(event => `${event.kind} ${event.type} ${event.text.split('\n')[0]}`)
        for (const wanted of [/^console warning careful 3$/, /^pageerror error RangeError \| .*from the page/, /^pageerror error .*unhandled/,
          /^console error from the worker$/, /^pageerror error .*the worker failed/, /^console error Failed to load resource.*404/]) {
          assert.ok(events.some(event => wanted.test(event)), `${wanted} in ${JSON.stringify(events)}`)
        }
        assert.deepEqual(await log(), ['false'])
      })

      test('a download is counted once it is whole', async () => {
        await show(`<a download="big.bin" href="">Save</a>`)
        await shell.evaluate(() => { document.querySelector('a').href = URL.createObjectURL(new Blob([new Uint8Array(3_000_000)])) })
        assert.equal(await shell.download(() => shell.getByRole('link').click(), 10_000), 3_000_000)
        await assert.rejects(shell.download(async () => undefined, 200), /no download finished within 200ms/)
      })

      test('the wheel, with Ctrl too, and a double click', async () => {
        await show(`<div style="width:300px;height:300px" onwheel="note('wheel ' + Math.sign(event.deltaY) + ' ' + event.ctrlKey)" ondblclick="note('double')"></div>`)
        await shell.wheelAt(100, 100, -300)
        await shell.wheelAt(100, 100, 300, { ctrl: true })
        await delay(100)
        assert.deepEqual([...new Set(await log())], ['wheel -1 false', 'wheel 1 true'])
        await show(`<div style="width:300px;height:300px" ondblclick="note('double')"></div>`)
        await shell.dblclickAt(100, 100)
        assert.deepEqual(await log(), ['double'])
      })

      test('a pointer held and moved, and two fingers', async () => {
        await show(`<div style="width:300px;height:300px;touch-action:none;background:#eee"></div>`)
        await shell.evaluate(() => {
          for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
            document.querySelector('#root div').addEventListener(type, event => note(`${type} ${event.pointerType} ${event.buttons}`))
          }
          document.querySelector('#root div').addEventListener('touchmove', event => note(`fingers ${event.touches.length}`))
        })
        for (const kind of ['mouse', 'touch']) {
          const pointer = await shell.pointer(kind)
          await pointer.down(50, 50)
          await pointer.move(150, 150, 4)
          assert.ok((await log()).includes(`pointermove ${kind} 1`), kind)
          assert.ok(!(await log()).some(line => line.startsWith(`pointerup ${kind}`)))
          await pointer.up()
          await pointer.close()
          assert.ok((await log()).includes(`pointerup ${kind} 0`), kind)
        }
        let during
        await shell.pinch(150, 150, 40, 200, { hold: async () => { during = await log() } })
        assert.ok(during.includes('fingers 2'))
      })

      test('the microphone is a made-up one, already allowed', async () => {
        assert.match(await shell.evaluate(async () => (await navigator.mediaDevices.getUserMedia({ audio: true })).getAudioTracks()[0].label), /fake/i)
      })

      test('pictures of the page and of an element', async () => {
        await show(`<div id="d" style="width:50px;height:30px;background:red"></div><div style="height:2000px"></div>`)
        const size = async path => {
          const png = await readFile(path)
          return [png.readUInt32BE(16), png.readUInt32BE(20)]
        }
        const scale = phone ? 2.625 : 1
        await shell.locator('#d').screenshot({ path: join(dir, 'd.png') })
        const [width, height] = await size(join(dir, 'd.png'))
        assert.ok(Math.abs(width - 50 * scale) <= 1 && Math.abs(height - 30 * scale) <= 1, `${width}x${height}`)
        await shell.screenshot(join(dir, 'page.png'))
        assert.ok((await size(join(dir, 'page.png')))[1] >= 2000 * scale)
      })

      test('what the page keeps lasts through a reload and a new browser', async () => {
        await shell.evaluate(() => { localStorage.setItem('kept', 'yes'); globalThis.before = true })
        await shell.reload()
        assert.deepEqual(await shell.evaluate(() => [localStorage.getItem('kept'), globalThis.before, globalThis.__revoked.length]), ['yes', undefined, 0])
        await shell.restart()
        assert.equal(await shell.evaluate(() => localStorage.getItem('kept')), 'yes')
        assert.deepEqual(await shell.viewport(), phone ? { width: 412, height: 915 } : { width: 1440, height: 900 })
      })
    })
  }
})
