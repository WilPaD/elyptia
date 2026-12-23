// Prueba e2e «docs-anidados»: Subpáginas, docs en listas, ruta y borrado en cascada.
// Uso: node docs-anidados.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh docs-anidados)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-docs', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9368', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-docs', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9368/json')).json(); break } catch { await sleep(200) } }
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
const sidebar = () => ev(`[...document.querySelectorAll('aside .list-row, nav .list-row')].map(r => r.textContent.trim() + '@' + parseInt(getComputedStyle(r).paddingLeft))`)
// Plan (doc 1) existe; subpágina desde la página del doc
await send('Page.navigate', { url: base + '/d/1' }); await sleep(2000)
await clickText('.doc-subpages button', 'Subpágina'); await sleep(300)
await typeInto('.dlg-input', 'Detalles técnicos'); await clickText('dialog button', 'Aceptar'); await sleep(1800)
const sub = (await api('/docs')).find((d) => d.title === 'Detalles técnicos')
check('subpágina creada', sub?.parent_id === 1, J(sub))
check('la ruta muestra el doc padre', (await ev(`document.querySelector('#crumbs').textContent`)).includes('Plan'), await ev(`document.querySelector('#crumbs').textContent`))
const rows1 = await sidebar()
const planRow = rows1.find((r) => r.startsWith('Plan@')), subRow = rows1.find((r) => r.startsWith('Detalles técnicos@'))
check('en la barra, la subpágina va debajo y con sangría', rows1.indexOf(subRow) === rows1.indexOf(planRow) + 1 && parseInt(subRow.split('@')[1]) > parseInt(planRow.split('@')[1]), J(rows1))
// Doc en una lista desde la barra lateral
await ev(`(() => { const r = [...document.querySelectorAll('.list-row')].find(r => r.textContent.trim() === 'Casa'); r.querySelector('button[title="Nuevo doc en esta lista"]').click() })()`); await sleep(300)
await typeInto('.dlg-input', 'Lista de la compra'); await clickText('dialog button', 'Aceptar'); await sleep(1800)
const compra = (await api('/docs')).find((d) => d.title === 'Lista de la compra')
check('doc creado en la lista', compra?.list_id === 2, J(compra))
const rows2 = await sidebar()
check('aparece debajo de su lista', rows2.indexOf(rows2.find((r) => r.startsWith('Lista de la compra@'))) === rows2.indexOf(rows2.find((r) => r.startsWith('Casa@'))) + 1, J(rows2))
check('la ruta muestra la lista', (await ev(`document.querySelector('#crumbs').textContent`)).includes('Casa'))
await shot('docs-1-arbol')
// Moverlo al espacio con el selector
await ev(`document.querySelector('button[aria-label="Lista del doc"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="null"]').click()`); await sleep(1000)
check('se mueve fuera de la lista', (await api('/docs/' + compra.id)).list_id === null)
// Borrar el padre avisa de la subpágina y la borra
await send('Page.navigate', { url: base + '/d/1' }); await sleep(1800)
await ev(`document.querySelector('button[title="Eliminar doc"]').click()`); await sleep(300)
check('el aviso menciona la subpágina', (await ev(`document.querySelector('dialog').textContent`)).includes('subpágina'))
await clickText('dialog button', 'Eliminar'); await sleep(1200)
const left = await api('/docs')
check('se borran el doc y su subpágina', !left.some((d) => d.title === 'Plan' || d.title === 'Detalles técnicos'), J(left.map((d) => d.title)))
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
