#!/usr/bin/env node
// A static host like GitHub Pages: serves ROOT under BASE (for example
// /crm-chat/) and nothing else, so there is no credentials route.
//
//   static-serve.mjs ROOT PORT BASE
import { createReadStream, statSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join, resolve, sep } from 'node:path'

const [rootArg, portArg, base = '/'] = process.argv.slice(2)
if (rootArg === undefined || portArg === undefined || !base.endsWith('/')) {
  console.error('usage: static-serve.mjs ROOT PORT BASE/')
  process.exit(2)
}
const root = resolve(rootArg)
const types = {
  '.css': 'text/css',
  '.html': 'text/html; charset=utf-8',
  '.ico': 'image/x-icon',
  '.js': 'text/javascript',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.wasm': 'application/wasm',
}

// The file a request path names under ROOT, or undefined.
const lookup = path => {
  const target = resolve(root, `.${path}`)
  if (target !== root && !target.startsWith(root + sep)) {
    return undefined
  }
  try {
    return statSync(target).isDirectory()
      ? lookup(`${path.replace(/\/?$/, '/')}index.html`)
      : target
  } catch {
    return undefined
  }
}

createServer((request, response) => {
  const path = decodeURIComponent(new URL(request.url ?? '/', 'http://host').pathname)
  if (`${path}/` === base) {
    response.writeHead(301, { Location: base }).end()
    return
  }
  const file = path.startsWith(base) ? lookup(`/${path.slice(base.length)}`) : undefined
  if (file === undefined) {
    response.writeHead(404, { 'Content-Type': 'text/plain' }).end('not found')
    return
  }
  response.writeHead(200, {
    'Content-Type': types[extname(file)] ?? 'application/octet-stream',
  })
  createReadStream(file).pipe(response)
}).listen(Number(portArg), '127.0.0.1')
