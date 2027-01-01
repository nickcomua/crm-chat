// serves the page and a video; says when the page has stopped answering
import { createServer } from 'node:http'; import { readFileSync, appendFileSync } from 'node:fs'
const [port, mp4, log] = process.argv.slice(2); let last = 0, n = 0
const page = readFileSync(new URL('page.html', import.meta.url)), film = readFileSync(mp4)
createServer((q, r) => { const u = new URL(q.url, 'http://x')
  if (u.pathname === '/film.mp4') return r.writeHead(200, { 'content-type': 'video/mp4', 'content-length': film.length }).end(film)
  if (u.pathname === '/beat') { last = Date.now(); n++; const m = u.searchParams.get('m'); if (m) appendFileSync(log, `${new Date().toISOString().slice(11, 23)} ${m}\n`); return r.end() }
  r.writeHead(200, { 'content-type': 'text/html' }).end(page) }).listen(Number(port), '127.0.0.1')
let said = false
setInterval(() => { if (last && Date.now() - last > 20000) { if (!said) appendFileSync(log, `${new Date().toISOString().slice(11, 23)} STILL for 20 s\n`); said = true } else said = false }, 1000)
