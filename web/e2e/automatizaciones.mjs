// Prueba e2e «automatizaciones»: Automatizaciones programadas y por fecha límite, y recordatorios relativos.
// Uso: node automatizaciones.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh automatizaciones)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-auto', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9367', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-auto', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9367/json')).json(); break } catch { await sleep(200) } }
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
await send('Runtime.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/s/1/automations' }); await sleep(1500)
await clickText('button.primary', 'Automatización'); await sleep(400)
await typeInto('#au-name', 'Revisión de los lunes')
await ev(`document.querySelector('.select-menu button[aria-label="Disparador"]').click()`); await sleep(200)
await ev(`document.querySelector('.select-pop [role=option][data-value="schedule"]').click()`); await sleep(200)
check('aparecen los días de la semana', (await ev(`document.querySelectorAll('.weekday-picker .chip').length`)) === 7)
await ev(`[...document.querySelectorAll('.weekday-picker .chip')][2].click()`); await sleep(100)
await typeInto('input[aria-label="Hora"]', '08:00')
await ev(`document.querySelector('.select-menu button[aria-label="Acción"]').click()`); await sleep(200)
await ev(`document.querySelector('.select-pop [role=option][data-value="create_task"]').click()`); await sleep(200)
await typeInto('input[aria-label="Título"]', 'Revisión semanal {fecha}')
const preview = await ev(`document.querySelector('dialog .auto-summary').textContent`)
check('la vista previa lo describe', preview === 'Cada lunes y miércoles a las 08:00: crear la tarea «Revisión semanal {fecha}» que vence ese día.', preview)
await shot('auto-1-editor')
await clickText('dialog button', 'Guardar'); await sleep(1000)
const autos = await api('/spaces/1/automations')
check('se guarda con su disparador', J(Object.fromEntries(Object.entries(autos[0]?.trigger ?? {}).sort())) === J({ at: '08:00', event: 'schedule', every: 'week', weekdays: [1, 3] }), J(autos[0]?.trigger))
check('la tarjeta la describe', (await ev(`document.querySelector('.auto-card').textContent`)).includes('Cada lunes y miércoles a las 08:00'))
await ev(`document.querySelector('.auto-card .app-switch').click()`); await sleep(900)
const autosOff = await api('/spaces/1/automations')
check('el interruptor pausa la automatización', autosOff.find((a) => a.name === 'Revisión de los lunes')?.enabled === false, J(autosOff.map((a) => [a.name, a.enabled])))
await ev(`document.querySelector('.auto-card .app-switch').click()`); await sleep(900)
const autosOn = await api('/spaces/1/automations')
check('el interruptor la vuelve a activar', autosOn.find((a) => a.name === 'Revisión de los lunes')?.enabled === true)

// Fecha límite: dispara de verdad en el servidor (a las 00:00 = ya)
await api('/spaces/1/automations', { method: 'POST', body: J({ name: 'Mañana vence', trigger: { event: 'due_date_arrives', days_before: 1, at: '00:00' }, conditions: [], actions: [{ type: 'add_tag', tag: 'vence-mañana' }] }) })
const d = new Date(Date.now() + 86400000); const tomorrow = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const t = await api('/tasks', { method: 'POST', body: J({ list_id: 1, title: 'Entregar informe', due_date: tomorrow }) })
let tags = []
for (let i = 0; i < 30 && !tags.includes('vence-mañana'); i++) { await sleep(1000); tags = (await api('/tasks/' + t.id)).tags }
check('el servidor la ejecuta (revisión periódica)', tags.includes('vence-mañana'), J(tags))

// Recordatorio relativo desde la tarea
await send('Page.navigate', { url: base + '/l/1/list?task=' + t.id }); await sleep(1500)
await clickText('.reminder-add .chip', '1 día antes'); await sleep(1000)
const rem = (await api('/tasks/' + t.id)).reminders[0]
check('recordatorio relativo guardado', rem?.before_days === 1 && rem?.at_time === '09:00', J(rem))
check('se muestra como relativo', (await ev(`document.querySelector('.reminders').textContent`)).includes('1 día antes, a las 09:00'))
await shot('auto-2-recordatorio')
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
