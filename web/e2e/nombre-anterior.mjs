// Prueba e2e «nombre-anterior»: lo que guardó el navegador cuando el proyecto se llamaba «Orbita»
// (preferencias, cola sin conexión y copias de los docs) pasa al nombre actual sin perder nada.
// Uso: node nombre-anterior.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh nombre-anterior)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-nombre', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9356', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-nombre', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9356/json')).json(); break } catch { await sleep(200) } }
const ws = new WebSocket(targets.find((t) => t.type === 'page').webSocketDebuggerUrl)
await new Promise((r) => ws.addEventListener('open', r))
let id = 0; const pending = new Map(); const errors = []
ws.addEventListener('message', (m) => {
  const d = JSON.parse(m.data)
  if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id) }
  if (d.method === 'Runtime.exceptionThrown') errors.push('EXC ' + JSON.stringify(d.params.exceptionDetails).slice(0, 300))
  if (d.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(d.params.type)) errors.push(d.params.type + ' ' + JSON.stringify(d.params.args).slice(0, 300))
})
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })) })
const ev = async (expr) => { const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }); if (r.result?.exceptionDetails) throw new Error(expr + ' ' + JSON.stringify(r.result.exceptionDetails.exception?.description)); return r.result?.result?.value }
const shot = async (name) => { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(`${out}/${name}.png`, Buffer.from(r.result.data, 'base64')) }
const J = JSON.stringify
const results = []; const check = (n, ok, x = '') => results.push(`${ok ? '✓' : '✗'} ${n}${x ? ' — ' + x : ''}`)
process.on('uncaughtException', (e) => { console.log(results.join('\n')); console.log('FALLO: ' + e.message.slice(0, 500)); console.log(errors.join('\n')); chrome.kill(); process.exit(1) })
const api = async (path, opts = {}) => (await fetch(base + '/api/v1' + path, { ...opts, headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json', ...(opts.headers ?? {}) } })).json()
const clickText = (sel, text) => ev(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(e => e.textContent.includes(${J(text)})); if (!e) throw new Error('no ' + ${J(text)}); e.click() })()`)
const rows = () => ev(`[...document.querySelectorAll('.task-row')].map(r => r.querySelector('.name')?.textContent.trim())`)
const dbNames = () => ev(`indexedDB.databases().then(l => l.map(d => d.name).sort())`)
const TITLE = 'Tarea de la cola antigua'

// Volcado y restauración de IndexedDB y localStorage (los Uint8Array de Yjs, como listas).
const HELPERS = `
  const done = (r) => new Promise((ok, ko) => { r.onsuccess = () => ok(r.result); r.onerror = () => ko(r.error) })
  const enc = (v) => v instanceof Uint8Array ? { __u8: Array.from(v) } : Array.isArray(v) ? v.map(enc) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, enc(x)])) : v
  const dec = (v) => v && typeof v === 'object' && '__u8' in v ? new Uint8Array(v.__u8) : Array.isArray(v) ? v.map(dec) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, dec(x)])) : v`
const DUMP = `(async () => { ${HELPERS}
  const out = { ls: { ...localStorage }, dbs: [] }
  for (const { name } of await indexedDB.databases()) {
    if (!name.startsWith('elyptia-')) continue
    const db = await done(indexedDB.open(name))
    const stores = []
    for (const s of db.objectStoreNames) {
      const os = () => db.transaction(s).objectStore(s)
      stores.push({ name: s, keyPath: os().keyPath, autoIncrement: os().autoIncrement, keys: enc(await done(os().getAllKeys())), values: enc(await done(os().getAll())) })
    }
    out.dbs.push({ name, version: db.version, stores }); db.close()
  }
  return JSON.stringify(out)
})()`
const RESTORE = (dump) => `(async () => { ${HELPERS}
  const data = ${dump}
  for (const [k, v] of Object.entries(data.ls)) localStorage.setItem(k, v)
  for (const d of data.dbs) {
    const req = indexedDB.open(d.name, d.version)
    req.onupgradeneeded = () => { for (const s of d.stores) req.result.createObjectStore(s.name, { keyPath: s.keyPath ?? undefined, autoIncrement: s.autoIncrement }) }
    const db = await done(req)
    for (const s of d.stores) {
      const tx = db.transaction(s.name, 'readwrite')
      s.keys.forEach((k, i) => s.keyPath === null ? tx.objectStore(s.name).put(dec(s.values[i]), dec(k)) : tx.objectStore(s.name).put(dec(s.values[i])))
      await new Promise((ok) => { tx.oncomplete = ok })
    }
    db.close()
  }
  return true
})()`

await send('Runtime.enable'); await send('Network.enable'); await send('Storage.enable').catch(() => {})
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1500)

// 1. Uso normal: tema oscuro y un doc abierto (queda su copia)
await ev(`localStorage.setItem('elyptia.theme', 'dark')`)
await send('Page.navigate', { url: base + '/d/1' }); await sleep(2500)
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(1500)
await ev(`navigator.serviceWorker.ready.then(() => true)`)

// 2. Lo guardado pasa a los nombres de «Orbita», como en una instalación anterior al cambio, con
// una tarea creada sin conexión aún en la cola (el mismo formato que guarda la app).
const dump = await ev(DUMP)
const before = JSON.parse(dump)
check('antes: base sin conexión y copia del doc', before.dbs.some((d) => d.name === 'elyptia-offline') && before.dbs.some((d) => d.name.startsWith('elyptia-ydoc-1-')), J(before.dbs.map((d) => d.name)))
const meta = before.dbs.find((d) => d.name === 'elyptia-offline').stores.find((s) => s.name === 'meta')
meta.keys.push('outbox')
meta.values.push([{ at: Date.now(), method: 'POST', path: '/tasks', body: { list_id: 1, title: TITLE }, label: `crear «${TITLE}»`, key: 'cola-antigua-1', temp: -1 }])
await send('Page.navigate', { url: 'about:blank' }); await sleep(300)
// Sin pasar por el service worker: si no, serviría la app.
await send('Network.setBypassServiceWorker', { bypass: true })
await send('Storage.clearDataForOrigin', { origin: base, storageTypes: 'all' }); await sleep(1000)
await send('Page.navigate', { url: base + '/api/v1/health' }); await sleep(800)
check('aún no ha llegado al servidor', (await api('/tasks?q=' + encodeURIComponent(TITLE))).length === 0)
const old = JSON.parse(J(before).replaceAll('elyptia-ydoc-', 'orbita-ydoc-').replaceAll('elyptia-offline', 'orbita-offline'))
old.ls = Object.fromEntries(Object.entries(old.ls).map(([k, v]) => [k.replace(/^elyptia([.-])/, 'orbita$1'), v]))
await ev(RESTORE(J(old)))
await ev(`fetch('/api/v1/auth/login', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Requested-With': 'elyptia' }, body: ${J(J({ username: 'wilbert', password: 'contraseña-segura' }))} }).then(r => r.status)`)
const seeded = await dbNames()
check('simulado: solo hay bases «orbita-»', seeded.length > 0 && seeded.every((n) => n.startsWith('orbita-')), J(seeded))

// 3. Arranca la versión nueva
await send('Network.setBypassServiceWorker', { bypass: false })
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(3000)
const after = await dbNames()
check('las bases pasan a «elyptia-» y no queda ninguna «orbita-»', after.includes('elyptia-offline') && after.some((n) => n.startsWith('elyptia-ydoc-1-')) && !after.some((n) => n.startsWith('orbita-')), J(after))
const ls = await ev(`Object.keys(localStorage)`)
check('preferencias migradas', (await ev(`localStorage.getItem('elyptia.theme')`)) === 'dark' && !ls.some((k) => k.startsWith('orbita')), J(ls))
check('el tema oscuro se aplica', (await ev(`document.documentElement.dataset.theme`)) === 'dark')
const ydocs = await ev(`new Promise(r => { const q = indexedDB.open('elyptia-offline'); q.onsuccess = () => { const t = q.result.transaction('meta').objectStore('meta').get('ydocs'); t.onsuccess = () => r(t.result) } })`)
check('la lista de copias de docs usa el nombre nuevo', Array.isArray(ydocs) && ydocs.length > 0 && ydocs.every((n) => n.startsWith('elyptia-ydoc-')), J(ydocs))
let synced = []
for (let i = 0; i < 20 && synced.length === 0; i++) { await sleep(500); synced = await api('/tasks?q=' + encodeURIComponent(TITLE)) }
check('la tarea de la cola antigua llega al servidor una sola vez', synced.length === 1, String(synced.length))
check('y se ve en la lista', (await rows()).includes(TITLE), J(await rows()))
await send('Page.navigate', { url: base + '/d/1' }); await sleep(2500)
check('el doc abre con su contenido', (await ev(`document.querySelector('.ProseMirror')?.textContent ?? ''`)).includes('Preparar propuesta'))
await shot('nombre-anterior')

console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
