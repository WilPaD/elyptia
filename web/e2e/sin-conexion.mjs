// Prueba e2e «sin-conexion»: Sin conexión: tareas y comentarios en cola, recarga sin red, último cambio por campo e idempotencia.
// Uso: node sin-conexion.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh sin-conexion)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-off', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9355', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-off', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9355/json')).json(); break } catch { await sleep(200) } }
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
await send('Runtime.enable'); await send('Network.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(1500)
await ev(`navigator.serviceWorker.ready.then(() => true)`)
// Abrir la tarea 1 una vez para tenerla guardada
await send('Page.navigate', { url: base + '/l/1/list?task=1' }); await sleep(1500)
await key('Escape'); await sleep(400)

// 1. Sin conexión
await setOffline(true); await sleep(300)
await clickText('.task-row', 'Preparar propuesta'); await sleep(800)
await typeInto('.modal .title-input', 'Propuesta (editada en el tren)', 'change'); await sleep(600)
await typeInto('.composer textarea', 'Revisada sin conexión'); await clickText('.composer button', 'Enviar'); await sleep(600)
check('el comentario aparece aunque no haya conexión', (await ev(`document.querySelector('.feed').textContent`)).includes('Revisada sin conexión'))
await key('Escape'); await sleep(500)
await clickText('button.primary', 'Tarea'); await sleep(300)
await typeInto('.dlg-input', 'Comprar café offline'); await clickText('dialog button', 'Aceptar'); await sleep(900)
check('la tarea nueva se abre (con id provisional)', (await ev(`document.querySelector('.modal .title-input')?.value`)) === 'Comprar café offline')
await typeInto('.composer textarea', 'Desde el tren'); await clickText('.composer button', 'Enviar'); await sleep(600)
await key('Escape'); await sleep(500)
await ev(`[...document.querySelectorAll('.task-row')].find(r => r.textContent.includes('Revisar contrato')).querySelector('.status-dot').click()`); await sleep(800)
const p1 = await pill()
check('indicador: sin conexión y cambios pendientes', p1.startsWith('Sin conexión') && p1.includes('5 cambios pendientes'), p1)
const r1 = await rows()
check('la lista ya muestra los cambios', r1.includes('Propuesta (editada en el tren)') && r1.includes('Comprar café offline'), J(r1))
await shot('off-1-sin-conexion')

// 2. Recargar sin conexión
const reqs = []; ws.addEventListener('message', (m) => { const d = JSON.parse(m.data); if (d.method === 'Network.requestWillBeSent' && d.params.request.url.includes('/api/')) reqs.push(d.params.request.url.split('/api/v1')[1]) })
await send('Page.reload'); await sleep(2500)
const keys = await ev(`new Promise(r => { const q = indexedDB.open('elyptia-offline'); q.onsuccess = () => { const t = q.result.transaction('cache').objectStore('cache').getAllKeys(); t.onsuccess = () => r(t.result) } })`)
check('sin avisos de error al recargar sin conexión', !(await ev(`document.querySelector('#toast')?.textContent ?? ''`)), await ev(`document.querySelector('#toast')?.textContent ?? ''`))
const r2 = await rows()
check('tras recargar sin conexión, sigue todo (caché + cola)', r2.includes('Propuesta (editada en el tren)') && r2.includes('Comprar café offline'), J(r2))
check('la tarea completada sigue marcada', await ev(`[...document.querySelectorAll('.task-row')].find(r => r.textContent.includes('Revisar contrato'))?.classList.contains('done')`))
check('el indicador conserva la cola', (await pill()).includes('5 cambios pendientes'))
await shot('off-2-recargada')

// 3. Otro dispositivo cambia el título más tarde
await sleep(1100)
await api('/tasks/1', { method: 'PATCH', body: J({ title: 'Título del portátil' }) })

// 4. Vuelve la conexión
await setOffline(false)
let p3 = ''
for (let i = 0; i < 40; i++) { await sleep(500); p3 = await pill(); if (!p3.includes('pendiente') && !p3.includes('Sincronizando')) break }
check('al volver la conexión se envía todo', !p3.includes('pendiente'), p3)
await clickText('.sync-pill', ''); await sleep(300)
const notices = await ev(`document.querySelector('.sync-notices')?.textContent ?? ''`)
check('aviso del título descartado (el otro cambio era posterior)', notices.includes('no se cambió el título porque alguien lo cambió después'), notices)
await shot('off-3-sincronizado')
const t1 = await api('/tasks/1')
check('servidor: gana el título más reciente y entra el comentario', t1.title === 'Título del portátil' && t1.comments.some((c) => c.body === 'Revisada sin conexión'), t1.title)
const cafes = await api('/tasks?q=' + encodeURIComponent('Comprar café offline'))
check('servidor: la tarea nueva existe una sola vez', cafes.length === 1, String(cafes.length))
const cafe = await api('/tasks/' + cafes[0].id)
check('servidor: el comentario de la tarea nueva va a su id real', cafe.comments[0]?.body === 'Desde el tren')
check('servidor: la tarea completada', (await api('/tasks/2')).is_done === true)
check('la interfaz se recarga con los datos del servidor', (await rows()).includes('Título del portátil'))

// 5. Cerrar sesión borra lo guardado
await ev(`document.querySelector('.side-footer-row .narrow')?.click()`); await sleep(1200)
const left = await ev(`new Promise(r => { const q = indexedDB.open('elyptia-offline'); q.onsuccess = () => { const t = q.result.transaction('cache').objectStore('cache').count(); t.onsuccess = () => r(t.result) } })`)
check('al cerrar sesión no queda nada guardado', left === 0, String(left))

await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
