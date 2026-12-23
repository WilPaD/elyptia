// Prueba e2e «tokens»: Ajustes › Agentes: tokens con alcance (solo lectura, espacios, caducidad).
// Uso: node tokens.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh tokens)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out] = process.argv.slice(2)
rmSync(out + '/chrome-tok', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9351', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-tok', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9351/json')).json(); break } catch { await sleep(200) } }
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
await send('Runtime.enable')
await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1500)
await send('Page.navigate', { url: base + '/settings/agents' }); await sleep(1200)
check('lista el token del agente con acceso completo y su último uso', (await ev(`document.querySelector('.simple-table tbody').textContent`)).includes('Acceso completo'))
await ev(`(() => { const i = document.querySelector('.token-form input'); i.value = 'Lector de casa'; i.dispatchEvent(new Event('input')) })()`)
await ev(`document.querySelector('.token-form button[aria-label="Permisos"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="read"]').click()`); await sleep(250)
await ev(`document.querySelector('.token-form button[aria-label="Caduca"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="7"]').click()`); await sleep(250)
await ev(`document.querySelectorAll('.token-spaces .app-radio')[1].click()`); await sleep(200)
check('al elegir «Solo estos» aparecen los espacios', (await ev(`document.querySelectorAll('.token-spaces .app-check').length`)) === 2)
await ev(`document.querySelectorAll('.token-spaces .app-check')[1].click()`); await sleep(200)
await shot('tok-1-formulario')
await ev(`document.querySelector('.token-form button.primary').click()`); await sleep(1200)
const secret = await ev(`document.querySelector('.secret-box code')?.textContent`)
check('muestra el secreto una vez', secret?.startsWith('ely_'))
const row = await ev(`[...document.querySelectorAll('.simple-table tbody tr')].find(r => r.textContent.includes('Lector de casa'))?.textContent`)
check('la fila muestra solo lectura, el espacio y la caducidad', row?.includes('Solo lectura') && row?.includes('Personal') && (row?.match(/\d{4}, \d{2}:\d{2}/g)?.length ?? 0) >= 2, row)
// Usar el token y volver a cargar: último uso con IP y cliente
await fetch(base + '/api/v1/tree', { headers: { Authorization: 'Bearer ' + secret, 'User-Agent': 'elyptia-cli/0.1.0' } })
await send('Page.reload'); await sleep(1200)
const used = await ev(`[...document.querySelectorAll('.simple-table tbody tr')].find(r => r.textContent.includes('Lector de casa'))?.textContent`)
check('último uso con IP y cliente', used?.includes('127.0.0.1') && used?.includes('elyptia-cli'), used)
await shot('tok-2-tabla')
await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true }); await send('Page.reload'); await sleep(1200)
check('móvil: el formulario no desborda', await ev(`document.documentElement.scrollWidth <= 390`))
await shot('tok-3-movil')
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
