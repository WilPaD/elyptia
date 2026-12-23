// Prueba e2e «sin-conexion-todo»: Sin conexión, de todo: espacio, lista, tarea y docs nuevos, doc existente editado, recarga y sincronización.
// Uso: node sin-conexion-todo.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh sin-conexion-todo)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-offall', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9365', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-offall', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9365/json')).json(); break } catch { await sleep(200) } }
const ws = new WebSocket(targets.find((t) => t.type === 'page').webSocketDebuggerUrl)
await new Promise((r) => ws.addEventListener('open', r))
let id = 0; const pending = new Map(); const errors = []
ws.addEventListener('message', (m) => {
  const d = JSON.parse(m.data)
  if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id) }
  if (d.method === 'Runtime.exceptionThrown') errors.push('EXC ' + JSON.stringify(d.params.exceptionDetails).slice(0, 300))
  if (d.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(d.params.type)) errors.push(d.params.type + ' ' + JSON.stringify(d.params.args).slice(0, 3000))
})
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })) })
const ev = async (expr) => { const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }); if (r.result?.exceptionDetails) throw new Error(expr + ' ' + JSON.stringify(r.result.exceptionDetails.exception?.description)); return r.result?.result?.value }
const shot = async (name) => { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(`${out}/${name}.png`, Buffer.from(r.result.data, 'base64')) }
const J = JSON.stringify
const results = []; const check = (n, ok, x = '') => results.push(`${ok ? '✓' : '✗'} ${n}${x ? ' — ' + x : ''}`)
process.on('uncaughtException', (e) => { console.log(results.join('\n')); console.log('FALLO: ' + e.message.slice(0, 500)); console.log(errors.join('\n')); chrome.kill(); process.exit(1) })
const api = async (path, opts = {}) => (await fetch(base + '/api/v1' + path, { ...opts, headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json', ...(opts.headers ?? {}) } })).json()
const clickText = (sel, text) => ev(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(e => e.textContent.includes(${J(text)})); if (!e) throw new Error('no ' + ${J(text)}); e.click() })()`)
const setFile = async (path) => {
  const doc = await send('DOM.getDocument', {})
  const node = await send('DOM.querySelector', { nodeId: doc.result.root.nodeId, selector: 'input[type=file]' })
  await send('DOM.setFileInputFiles', { nodeId: node.result.nodeId, files: [path] })
}
const text = (sel) => ev(`[...document.querySelectorAll(${J(sel)})].map(e => e.textContent).join(' | ')`)

await send('Runtime.enable'); await send('DOM.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1500)
await send('Page.navigate', { url: base + '/settings/data' }); await sleep(1200)

const key = async (k) => { await send('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code: k, windowsVirtualKeyCode: k === 'Escape' ? 27 : 13 }); await send('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code: k }) }
const setOffline = (off) => send('Network.emulateNetworkConditions', { offline: off, latency: 0, downloadThroughput: -1, uploadThroughput: -1 })
const typeInto = (sel, v, evt = 'input') => ev(`(() => { const e = document.querySelector(${J(sel)}); e.value = ${J(v)}; e.dispatchEvent(new Event(${J(evt)}, { bubbles: true })) })()`)
const pill = () => ev(`document.querySelector('.sync-pill')?.textContent.trim() ?? ''`)
const rows = () => ev(`[...document.querySelectorAll('.task-row')].map(r => r.querySelector('.name')?.textContent.trim())`)
const docState = () => ev(`document.querySelector('.save-state')?.textContent.trim() ?? ''`)
const goOffline = async (off) => { await setOffline(off); await ev(`window.dispatchEvent(new Event(${J(off ? 'offline' : 'online')}))`); await sleep(300) }
const typeInDoc = async (t) => {
  await ev(`(() => { const el = document.querySelector('.ProseMirror'); const r = document.createRange(); r.selectNodeContents(el); r.collapse(false); const s = getSelection(); s.removeAllRanges(); s.addRange(r); el.focus() })()`)
  await sleep(150); await send('Input.insertText', { text: t }); await sleep(400)
}
const docText = () => ev(`document.querySelector('.ProseMirror')?.innerText ?? ''`)
const cacheKeys = () => ev(`new Promise(r => { const q = indexedDB.open('elyptia-offline'); q.onsuccess = () => { const t = q.result.transaction('cache').objectStore('cache').getAllKeys(); t.onsuccess = () => r(t.result) } })`)

await send('Runtime.enable'); await send('Network.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(1500)
await ev(`navigator.serviceWorker.ready.then(() => true)`)
// Precarga en segundo plano (a los 3 s)
await sleep(6000)
const keys0 = await cacheKeys()
const activeKeys = await ev(`Object.keys(localStorage).filter(k => k.startsWith('elyptia.workspace.')).map(k => JSON.parse(localStorage.getItem(k)))`)
const wsPrefix = activeKeys.length ? `ws:${activeKeys[0]}:` : ''
const cacheKeyFor = (path) => wsPrefix + path
check(
  'precarga: el doc «Plan» (nunca abierto) y las tareas de las listas quedan guardados',
  (keys0.includes(cacheKeyFor('/docs/1')) || keys0.includes('/docs/1')) &&
    keys0.some((k) => k.startsWith(cacheKeyFor('/tasks?list_id=2')) || k.startsWith('/tasks?list_id=2')),
  J(keys0),
)

// 1. Sin conexión: espacio nuevo (con su lista «Tareas»), tarea y completarla
await goOffline(true)
await ev(`document.querySelector('button[title="Nuevo espacio"]').click()`); await sleep(300)
await typeInto('.dlg-input', 'Viaje'); await clickText('dialog button', 'Aceptar'); await sleep(1200)
const url1 = await ev('location.pathname')
check('el espacio nuevo abre su lista (id provisional)', /^\/l\/-\d+/.test(url1), url1)
check('la barra lateral muestra el espacio nuevo', (await ev(`document.querySelector('nav, aside')?.textContent ?? document.body.textContent`)).includes('Viaje'))
await clickText('button.primary', 'Tarea'); await sleep(300)
await typeInto('.dlg-input', 'Reservar hotel'); await clickText('dialog button', 'Aceptar'); await sleep(900)
await key('Escape'); await sleep(500)
check('la tarea aparece en la lista nueva (y solo ahí)', J(await rows()) === J(['Reservar hotel']), J(await rows()))
await ev(`[...document.querySelectorAll('.task-row')].find(r => r.textContent.includes('Reservar hotel')).querySelector('.status-dot').click()`); await sleep(800)
check('y se puede completar (estado de la lista nueva)', await ev(`[...document.querySelectorAll('.task-row')].find(r => r.textContent.includes('Reservar hotel'))?.classList.contains('done')`))

// 2. Doc nuevo sin conexión en el espacio nuevo
await ev(`(() => { const row = [...document.querySelectorAll('.space-row')].find(r => r.textContent.includes('Viaje')); row.querySelector('button[title="Añadir"]').click() })()`); await sleep(300)
await clickText('.menu-item', 'Nuevo doc'); await sleep(300)
await typeInto('.dlg-input', 'Itinerario'); await clickText('dialog button', 'Aceptar'); await sleep(1500)
const url2 = await ev('location.pathname')
check('el doc nuevo se abre (id provisional)', /^\/d\/-\d+/.test(url2), url2)
await typeInDoc('Día 1: llegar a Lisboa')
check('se puede escribir en el doc nuevo', (await docText()).includes('Día 1: llegar a Lisboa'), await docText())
check('estado: guardado en este dispositivo', (await docState()).includes('guardado en este dispositivo'), await docState())

// 3. Doc existente que nunca se abrió en este dispositivo
await send('Page.navigate', { url: base + '/d/1' }); await sleep(2500)
check('el doc existente se puede editar sin conexión', (await ev(`document.querySelector('.ProseMirror')?.contentEditable`)) === 'true', await docState())
await typeInDoc(' Editado sin red.')
check('lo escrito se ve', (await docText()).includes('Editado sin red.'))
const p1 = await pill()
check('indicador: sin conexión y cambios pendientes', p1.startsWith('Sin conexión') && /\d+ cambios pendientes/.test(p1), p1)
await shot('offall-1-sin-conexion')

// 4. Recargar sin conexión: todo sigue ahí
await send('Page.reload'); await sleep(3000)
check('tras recargar, el doc conserva lo escrito sin conexión', (await docText()).includes('Editado sin red.'), await docText())
check('…y sigue editable', (await ev(`document.querySelector('.ProseMirror')?.contentEditable`)) === 'true')
check('la barra lateral sigue mostrando el espacio y el doc nuevos', await ev(`document.body.textContent.includes('Viaje') && document.body.textContent.includes('Itinerario')`))
// Ir al doc nuevo (id provisional) para ver que la dirección cambia al sincronizar
await ev(`[...document.querySelectorAll('a')].find(a => a.textContent.trim() === 'Itinerario').click()`); await sleep(1500)
check('el doc nuevo conserva su texto tras recargar', (await docText()).includes('Día 1: llegar a Lisboa'), await docText())
await typeInDoc(' Día 2: Sintra.')
await shot('offall-2-recargada')

// 5. Vuelve la conexión
await goOffline(false)
let p2 = ''
for (let i = 0; i < 60; i++) { await sleep(500); p2 = await pill(); if (!p2.includes('pendiente') && !p2.includes('Sincronizando') && !p2.startsWith('Sin conexión')) break }
check('al volver la conexión se envía todo', !p2.includes('pendiente'), p2)
await sleep(4000)
const url3 = await ev('location.pathname')
check('la dirección del doc nuevo pasa a su id real', /^\/d\/\d+$/.test(url3), url3)
const tree = await api('/tree')
const viajes = tree.filter((s) => s.name === 'Viaje')
check('servidor: el espacio existe una vez, con su lista', viajes.length === 1 && viajes[0].lists.map((l) => l.name).join() === 'Tareas', J(viajes.map((v) => v.lists.map((l) => l.name))))
const hotel = await api(`/tasks?list_id=${viajes[0]?.lists[0]?.id}&include_done=true`)
check('servidor: la tarea, completada', hotel.length === 1 && hotel[0].is_done, J(hotel.map((t) => [t.title, t.status_name])))
const docs = await api('/docs')
const itin = docs.filter((d) => d.title === 'Itinerario')
check('servidor: el doc nuevo existe una vez, en el espacio nuevo', itin.length === 1 && itin[0].space_id === viajes[0]?.id, J(itin))
const itinDoc = itin[0] ? await api(`/docs/${itin[0].id}`) : {}
check('servidor: con todo lo escrito (antes y después de recargar), sin duplicar', itinDoc.markdown === 'Día 1: llegar a Lisboa Día 2: Sintra.', J(itinDoc.markdown))
const plan = await api('/docs/1')
const count = (s, sub) => s.split(sub).length - 1
check('servidor: el doc existente une lo escrito sin conexión, sin duplicar', count(plan.markdown, 'Editado sin red.') === 1 && count(plan.markdown, 'Empezar por') === 1, J(plan.markdown))
await shot('offall-3-sincronizado')

// 6. Borrar sin conexión algo creado sin conexión no deja rastro
await goOffline(true)
await ev(`document.querySelector('button[title="Nuevo espacio"]').click()`); await sleep(300)
await typeInto('.dlg-input', 'Efímero'); await clickText('dialog button', 'Aceptar'); await sleep(1000)
await ev(`(() => { const row = [...document.querySelectorAll('.space-row')].find(r => r.textContent.includes('Efímero')); row.querySelector('button[title="Eliminar"]').click() })()`); await sleep(400)
await clickText('dialog button', 'Eliminar'); await sleep(800)
check('crear y borrar sin conexión se anulan', !(await pill()).includes('pendiente'), await pill())
await goOffline(false); await sleep(2000)
check('servidor: no existe «Efímero»', !(await api('/tree')).some((s) => s.name === 'Efímero'))

console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + errors.join('\n') : 'sin errores de consola')
ws.close(); chrome.kill()
