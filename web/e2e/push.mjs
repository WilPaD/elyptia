// Prueba e2e «push»: Notificaciones push web con el servicio real de Chrome (necesita Internet; puede fallar sin él).
// Uso: node push.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh push)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-push', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9354', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-push', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9354/json')).json(); break } catch { await sleep(200) } }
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
if (await ev("!!document.querySelector('form.auth-card input')")) await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
await ev(`document.querySelector('form.auth-card button')?.click()`); await sleep(1500)
await send('Page.navigate', { url: base + '/settings/data' }); await sleep(1200)

await send('Runtime.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Browser.grantPermissions', { origin: base, permissions: ['notifications'] })
let regId = null
ws.addEventListener('message', (m) => { const d = JSON.parse(m.data); if (d.method === 'ServiceWorker.workerRegistrationUpdated') for (const r of d.params.registrations) if (!r.isDeleted) regId = r.registrationId })
await send('ServiceWorker.enable')
await send('Page.navigate', { url: base + '/settings/notifications' }); await sleep(2000)
check('interruptor de push en este dispositivo', (await ev(`document.querySelector('.card-section').textContent`)).includes('Notificaciones push en este dispositivo'))
// Intento real de suscripción (en Chrome sin interfaz no hay servicio de push: debe avisar sin romperse)
await clickText('.card-section .app-switch', 'Notificaciones push'); await sleep(4000)
const toastText = await ev(`document.querySelector('#toast')?.textContent ?? ''`)
const active = await ev(`navigator.serviceWorker.getRegistration().then(r => r.pushManager.getSubscription()).then(s => !!s)`)
check('suscribirse: o funciona, o avisa con un error claro', active || toastText.length > 0, active ? 'suscrito' : toastText)
await shot('push-1-ajustes')
// El service worker recibe un aviso y lo muestra
check('service worker con id de registro', !!regId, String(regId))
await send('ServiceWorker.deliverPushMessage', { origin: base + '/', registrationId: regId, data: J({ title: 'Pagar la luz', body: 'Vence hoy', url: '/?task=3', tag: 'reminder-1' }) })
await sleep(1500)
const notes = await ev(`navigator.serviceWorker.getRegistration().then(r => r.getNotifications()).then(ns => ns.map(n => ({ title: n.title, body: n.body, url: n.data && n.data.url, icon: n.icon })))`)
check('el aviso push se muestra con título, texto y enlace', notes.length === 1 && notes[0].title === 'Pagar la luz' && notes[0].body === 'Vence hoy' && notes[0].url === '/?task=3', J(notes))
// De extremo a extremo: el servidor envía por el servicio de push real y el navegador lo muestra
if (active) {
  await ev(`navigator.serviceWorker.getRegistration().then(r => r.getNotifications()).then(ns => ns.forEach(n => n.close()))`)
  const sent = await ev(`fetch('/api/v1/settings/test-notification', { method: 'POST', headers: { 'X-Requested-With': 'elyptia' } }).then(r => r.json())`)
  check('el servidor entrega el aviso al servicio de push', sent.push_devices === 1, JSON.stringify(sent))
  let got = []
  for (let i = 0; i < 90 && !got.length; i++) { await sleep(500); got = await ev(`navigator.serviceWorker.getRegistration().then(r => r.getNotifications()).then(ns => ns.map(n => n.title + ' | ' + n.body))`) }
  check('el navegador recibe, descifra y muestra el aviso real', got.some((t) => t.startsWith('Prueba de Elyptia')), JSON.stringify(got))
  const devices = await api('/push/subscriptions')
  check('Ajustes lista el dispositivo', devices.length === 1 && devices[0].endpoint.startsWith('https://'), devices[0]?.endpoint.slice(0, 40))
}
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
