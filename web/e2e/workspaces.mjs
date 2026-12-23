// Prueba e2e «workspaces»: selector de espacio de trabajo, crear/cambiar, y Ajustes del workspace.
// Uso: node workspaces.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh workspaces)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-ws', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9375', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-ws', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9375/json')).json(); break } catch { await sleep(200) } }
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
const typeInto = (sel, v) => ev(`(() => { const e = document.querySelector(${J(sel)}); e.value = ${J(v)}; e.dispatchEvent(new Event('input', { bubbles: true })) })()`)
const wsName = () => ev(`document.querySelector('.ws-current')?.textContent.trim() ?? ''`)

await send('Runtime.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1800)

check('abre en el workspace inicial', (await wsName()) === 'Mi espacio de trabajo', await wsName())
await ev(`document.querySelector('.ws-switch').click()`); await sleep(300)
check('el menú del selector muestra las acciones', (await ev(`document.querySelector('.ws-menu').textContent`)).includes('Crear espacio de trabajo'))
await clickText('.ws-menu .menu-item', 'Crear espacio de trabajo'); await sleep(300)
await typeInto('.dlg-input', 'Equipo Prueba'); await clickText('dialog button', 'Aceptar'); await sleep(1600)
check('crea y cambia al nuevo workspace', (await wsName()) === 'Equipo Prueba', await wsName())
const workspaces = await api('/workspaces')
check('la API tiene los dos workspaces', workspaces.length === 2, J(workspaces.map((w) => w.name)))
const nuevo = workspaces.find((w) => w.name === 'Equipo Prueba')

await send('Page.navigate', { url: base + '/settings/workspace' }); await sleep(1400)
const tabs = await ev(`[...document.querySelectorAll('.tabs button')].map(b => b.textContent.trim()).join(' | ')`)
check('Ajustes del workspace tiene sus secciones', ['General', 'Miembros', 'Grupos', 'Roles y permisos', 'Espacios', 'Zona peligrosa'].every((t) => tabs.includes(t)), tabs)
await clickText('.tabs button', 'Grupos'); await sleep(300)
await ev(`(() => { const c = [...document.querySelectorAll('.ws-access .app-check')].find((e) => e.textContent.includes('Wilbert')); if (!c) throw new Error('checkbox de miembro'); c.click() })()`); await sleep(200)
await typeInto('input[placeholder^="Nombre del grupo"]', 'Desarrollo'); await clickText('button', 'Crear grupo'); await sleep(1200)
check('crea el grupo Desarrollo', (await ev(`document.querySelector('.page').textContent`)).includes('Desarrollo'))
const grupos = await api(`/workspaces/${nuevo.id}/groups`)
check('el grupo queda guardado en su workspace', grupos.length === 1 && grupos[0].name === 'Desarrollo', J(grupos))
check('el grupo incluye al miembro marcado', grupos[0]?.members.some((m) => m.name === 'Wilbert'), J(grupos[0]?.members))
await ev(`(() => { const c = [...document.querySelectorAll('.member-row .ws-access .app-check')].find((e) => e.textContent.includes('Wilbert')); if (!c) throw new Error('checkbox del grupo'); c.click() })()`); await sleep(1000)
const gruposSin = await api(`/workspaces/${nuevo.id}/groups`)
check('desmarcar un miembro del grupo se guarda', gruposSin[0]?.members.length === 0, J(gruposSin[0]?.members))
await clickText('.tabs button', 'Roles y permisos'); await sleep(300)
const permisos = await ev(`document.querySelector('.page').textContent`)
check('muestra roles y permisos concedibles', permisos.includes('Roles del espacio de trabajo') && permisos.includes('Permisos concedibles') && permisos.includes('Crear espacios'))
await shot('workspaces-1-ajustes')

await ev(`document.querySelector('.ws-switch').click()`); await sleep(300)
await clickText('.ws-menu .ws-item', 'Mi espacio de trabajo'); await sleep(1500)
check('vuelve al workspace inicial', (await wsName()) === 'Mi espacio de trabajo', await wsName())
await send('Page.navigate', { url: base + '/s/1/settings' }); await sleep(1200)
check('el espacio tiene la pestaña Ajustes', (await ev(`document.querySelector('#content').textContent`)).includes('Instrucciones para agentes'))
await shot('workspaces-2-espacio')
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
