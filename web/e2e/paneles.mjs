// Prueba e2e «paneles»: Widgets configurables de los paneles (filtros y tamaño).
// Uso: node paneles.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh paneles)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-panel', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9369', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-panel', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9369/json')).json(); break } catch { await sleep(200) } }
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
await api('/tasks', { method: 'POST', body: J({ list_id: 1, title: 'Web urgente', priority: 1, tags: ['web'] }) })
await send('Page.navigate', { url: base + '/s/1/dashboards' }); await sleep(2000)
const card = (title) => `[...document.querySelectorAll('.wcard')].find(c => c.querySelector('.wcard-head').textContent.includes(${J(title)}))`
const before = await ev(`${card('Por estado')}.textContent`)
await ev(`${card('Por estado')}.querySelector('button[title="Configurar widget"]').click()`); await sleep(300)
await typeInto('.stack-form input[placeholder="Cualquiera"]', 'web')
await ev(`document.querySelector('.stack-form button[aria-label="Tamaño"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="md"]').click()`); await sleep(250)
await typeInto('.stack-form input:not([placeholder="Cualquiera"])', 'Estado de lo web')
await clickText('.stack-form button', 'Guardar'); await sleep(1500)
const dash = await api('/spaces/1/dashboards')
const w = dash[0]?.widgets.find((x) => x.type === 'by_status')
check('se guarda la configuración del widget', w?.tag === 'web' && w?.size === 'md' && w?.title === 'Estado de lo web', J(w))
check('el título y los filtros se ven', (await ev(`${card('Estado de lo web')}.querySelector('.wcard-head').textContent`)).includes('#web'))
check('ocupa dos columnas', await ev(`${card('Estado de lo web')}.classList.contains('size-md')`))
const after = await ev(`${card('Estado de lo web')}.textContent`)
check('solo cuenta las tareas con la etiqueta', /\b1\b/.test(after) && after !== before, after.slice(0, 200))
await shot('panel-1-filtros')
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
