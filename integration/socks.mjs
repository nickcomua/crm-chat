// A SOCKS5 proxy on this machine for one app under test, without a password.
// Once the app goes through it, `cut()` takes the network from that app and
// from nothing else; `mend()` gives it back on the same port.
import { connect, createServer } from 'node:net'

export const socksProxy = async () => {
  const sockets = new Set()
  let served = 0
  const keep = socket => {
    sockets.add(socket)
    socket.on('error', () => socket.destroy())
    socket.on('close', () => sockets.delete(socket))
    return socket
  }
  const read = async (socket, size) => {
    for (;;) {
      const chunk = socket.read(size)
      if (chunk !== null && chunk.length === size) return chunk
      if (socket.destroyed || socket.readableEnded) throw new Error('closed')
      await new Promise(resolve => {
        const done = () => {
          for (const name of ['readable', 'end', 'close']) socket.off(name, done)
          resolve()
        }
        for (const name of ['readable', 'end', 'close']) socket.on(name, done)
      })
    }
  }
  const serve = async client => {
    const [, methods] = await read(client, 2)
    await read(client, methods)
    client.write(Buffer.from([5, 0]))
    const [, command, , kind] = await read(client, 4)
    const host =
      kind === 1
        ? [...(await read(client, 4))].join('.')
        : kind === 3
          ? String(await read(client, (await read(client, 1))[0]))
          : (await read(client, 16)).toString('hex').match(/.{4}/g).join(':')
    const port = (await read(client, 2)).readUInt16BE()
    if (command !== 1) {
      client.end(Buffer.from([5, 7, 0, 1, 0, 0, 0, 0, 0, 0]))
      return
    }
    const target = keep(connect({ host, port }))
    target.on('close', () => client.destroy())
    client.on('close', () => target.destroy())
    target.on('connect', () => {
      served += 1
      client.write(Buffer.from([5, 0, 0, 1, 0, 0, 0, 0, 0, 0]))
      client.pipe(target)
      target.pipe(client)
    })
  }
  let server
  const listen = port =>
    new Promise((resolve, reject) => {
      server = createServer(socket => {
        serve(keep(socket)).catch(() => socket.destroy())
      })
      server.once('error', reject)
      server.listen(port, '127.0.0.1', () => resolve(server.address().port))
    })
  const port = await listen(0)
  return {
    port,
    /** How many connections it made for the app so far. */
    served: () => served,
    open: () => sockets.size,
    cut: async () => {
      const closed = new Promise(resolve => server.close(resolve))
      for (const socket of sockets) socket.destroy()
      await closed
    },
    mend: () => listen(port),
  }
}
