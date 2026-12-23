// The mock network's control port (crates/mock-network, "The control port"
// in docs/plans/network-contract.md), and its standalone host, which keeps
// the mock's world while the shell is closed.
import { spawn } from 'node:child_process'
import { setTimeout as delay } from 'node:timers/promises'

/** A client of the control port at 127.0.0.1:`port`. */
export class Control {
  constructor(port) {
    this.port = port
  }

  /** `POST /<path>` with `body`; answers the `ok` value or throws the `error`. */
  async post(path, body = {}, { timeout = 60_000 } = {}) {
    const deadline = Date.now() + 10_000
    for (;;) {
      let response
      try {
        response = await fetch(`http://127.0.0.1:${this.port}/${path}`, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify(body),
          signal: AbortSignal.timeout(timeout),
        })
      } catch (error) {
        // The port moves between the shell and the host: try again briefly.
        if (Date.now() < deadline) {
          await delay(150)
          continue
        }
        throw new Error(`the mock's control port does not answer ${path}: ${error.message}`)
      }
      const reply = await response.json().catch(() => ({}))
      if (!response.ok) {
        throw new Error(`mock ${path}: ${reply.error ?? response.status}`)
      }
      return reply.ok
    }
  }

  world(op, body) {
    return this.post(`world/${op}`, body)
  }

  /** `who`: `b`, `elsewhere` or `c`. */
  peer(who, op, body) {
    return this.post(`peer/${who}/${op}`, body)
  }

  async up() {
    return fetch(`http://127.0.0.1:${this.port}/`).then(
      response => response.ok,
      () => false,
    )
  }
}

/**
 * The standalone host (`crm-chat-mock-network --root <root> --port <port>`):
 * started while the shell is closed, shut down before it starts again.
 */
export class Host {
  constructor(binary, root, port) {
    this.binary = binary
    this.root = root
    this.port = port
    this.control = new Control(port)
  }

  async start() {
    // Unoptimised, it works for some 5 s before it listens, and a busy
    // machine makes several times that of it.
    const deadline = Date.now() + 60_000
    for (;;) {
      this.log = ''
      this.child = spawn(this.binary, ['--root', this.root, '--port', String(this.port)], {
        stdio: ['ignore', 'ignore', 'pipe'],
      })
      this.child.stderr.on('data', chunk => {
        this.log += String(chunk)
      })
      const exited = new Promise(resolve => this.child.once('exit', code => resolve(code)))
      for (;;) {
        if (this.log.includes('control on')) return
        const code = await Promise.race([exited, delay(50).then(() => undefined)])
        if (code !== undefined) break
        if (Date.now() >= deadline) throw new Error(`the mock host did not start: ${this.log.slice(-300)}`)
      }
      // The port was still the shell's: try again.
      if (Date.now() >= deadline) throw new Error(`the mock host could not listen: ${this.log.slice(-300)}`)
      await delay(200)
    }
  }

  async stop() {
    if (this.child === undefined || this.child.exitCode !== null) return
    const exited = new Promise(resolve => this.child.once('exit', resolve))
    await this.control.world('shutdown').catch(() => undefined)
    await Promise.race([exited, delay(5_000)])
    if (this.child.exitCode === null) {
      this.child.kill('SIGKILL')
      await exited
    }
    this.child = undefined
  }
}
