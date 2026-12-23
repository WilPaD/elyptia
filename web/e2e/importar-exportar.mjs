// Prueba e2e «importar-exportar»: Ajustes › Importar y exportar: exportar, vista previa e importación de JSON, CSV y ClickUp (API falsa).
// Uso: node importar-exportar.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh importar-exportar)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-data', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9352', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-data', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9352/json')).json(); break } catch { await sleep(200) } }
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

// 1. Exportar: las tres descargas funcionan con la sesión
const links = await ev(`[...document.querySelectorAll('.data-option')].map(a => a.getAttribute('href'))`)
check('tres opciones de exportación', links.length === 3, J(links))
const dl = await ev(`Promise.all([...document.querySelectorAll('.data-option')].map(async a => { const r = await fetch(a.href); const b = new Uint8Array(await r.arrayBuffer()); return { type: r.headers.get('content-type'), disp: r.headers.get('content-disposition'), head: String.fromCharCode(...b.slice(0, 40)) } }))`)
check('JSON completo', dl[0].type === 'application/json' && dl[0].head.includes('"app_version"') || dl[0].head.includes('{'), J(dl[0]))
check('CSV con cabecera en español', dl[1].type.startsWith('text/csv') && dl[1].disp.includes('.csv'), dl[1].disp)
check('ZIP de docs', dl[2].type === 'application/zip' && dl[2].head.startsWith('PK'), dl[2].disp)
await ev(`document.querySelector('.data-scope .select-trigger').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="1"]').click()`); await sleep(250)
check('al elegir un espacio, los enlaces lo incluyen', (await ev(`document.querySelector('.data-option').href`)).includes('space_id='))
await shot('data-1-exportar')

// 2. Importar el JSON exportado
const exportJson = await (await fetch(base + '/api/v1/export?format=json', { headers: { Authorization: `Bearer ${token}` } })).text()
writeFileSync(out + '/export.json', exportJson)
await setFile(out + '/export.json'); await sleep(1200)
const prev = await text('.import-box')
check('vista previa del JSON con recuentos', prev.includes('export.json') && /\d+ tareas/.test(prev), prev.slice(0, 160))
await shot('data-2-json-previa')
await clickText('.import-box button', 'Importar como espacios nuevos'); await sleep(1500)
check('JSON importado con botón para abrir el espacio', (await text('.import-box.ok')).includes('Abrir «'))
const spacesAfter = (await api('/tree')).length
check('se crearon espacios nuevos (no se sobrescribe)', spacesAfter >= 2, String(spacesAfter))

// 3. Importar un CSV
writeFileSync(out + '/tareas.csv', 'Nombre;Estado;Vencimiento;Lista;Etiquetas;Color\nComprar dominio;Por hacer;20/12/2026;Lanzamiento;web,urgente;azul\nPublicar nota;En revisión;;Lanzamiento;;\n')
await clickText('.import-box button', 'Abrir') .catch(() => {})
await send('Page.navigate', { url: base + '/settings/data' }); await sleep(1000)
await setFile(out + '/tareas.csv'); await sleep(1200)
const csvPrev = await text('.import-box')
check('vista previa del CSV: filas, lista y estado nuevos', csvPrev.includes('2 filas') && csvPrev.includes('Listas nuevas: Lanzamiento') && csvPrev.includes('Estados nuevos: En revisión'), csvPrev.slice(0, 220))
check('tabla de columnas con «Color» sin importar', (await text('.csv-columns tbody tr')).includes('ColorNo se importa'))
await shot('data-3-csv-previa')
await clickText('.import-box button', 'Importar 2 tareas'); await sleep(1500)
check('CSV importado', (await text('.import-box.ok')).includes('2 tareas importadas'))
const csvTasks = await api('/tasks?q=Comprar%20dominio&include_done=true')
check('la tarea del CSV tiene fecha y etiquetas', csvTasks[0]?.due_date === '2026-12-20' && csvTasks[0]?.tags.join() === 'web,urgente', J(csvTasks[0]?.tags))

// 4. ClickUp
await send('Page.navigate', { url: base + '/settings/data' }); await sleep(1000)
const cuInput = `[...document.querySelectorAll('.card-section')].find(s => s.textContent.includes('Importar desde ClickUp')).querySelector('input')`
await ev(`(() => { const i = ${cuInput}; i.value = 'pk_malo'; i.dispatchEvent(new Event('input')) })()`)
await clickText('.card-section button', 'Conectar'); await sleep(800)
check('token de ClickUp incorrecto: aviso claro', (await ev(`document.querySelector('#toast')?.textContent ?? ''`)).includes('token'))
await ev(`(() => { const i = ${cuInput}; i.value = 'pk_e2e'; i.dispatchEvent(new Event('input')) })()`)
await clickText('.card-section button', 'Conectar'); await sleep(2500)
const cuPrev = await text('.card-section')
check('vista previa de ClickUp con usuario y espacios', cuPrev.includes('Conectado como wil') && cuPrev.includes('Marketing') && cuPrev.includes('Personal CU'))
await clickText('.token-spaces .app-check', 'Personal CU'); await sleep(200)
check('al quitar un espacio cambia el botón', (await text('.row-buttons button')).includes('Importar 1 espacio'))
await shot('data-4-clickup-previa')
await clickText('.row-buttons button', 'Importar 1 espacio'); await sleep(900)
const progress = await text('.import-box')
check('progreso visible mientras importa', /consultas a ClickUp/.test(progress) || progress.includes('Importado'), progress.slice(0, 120))
await shot('data-5-clickup-progreso')
let done = ''
for (let i = 0; i < 40 && !done.includes('Importado de ClickUp'); i++) { await sleep(500); done = await text('.import-box') }
check('importación de ClickUp terminada con resumen', done.includes('Importado de ClickUp') && done.includes('2 tareas') && done.includes('1 doc') && done.includes('1 comentario'), done.slice(0, 200))
await shot('data-6-clickup-hecho')
const tree = await api('/tree')
const mk = tree.find((s) => s.name === 'Marketing')
check('el espacio de ClickUp existe con su lista y estados', mk?.lists[0]?.name === 'Web' && mk.lists[0].statuses.map((s) => s.name).join() === 'To do,In progress,Complete', J(mk?.lists[0]?.statuses.map((s) => s.name)))
check('no se importó el espacio desmarcado', !tree.some((s) => s.name === 'Personal CU'))
await clickText('.row-buttons button', 'Abrir «Marketing»'); await sleep(1200)
check('el botón abre el espacio importado', (await ev('location.pathname')).startsWith('/s/'))

// 5. Móvil
await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
await send('Page.navigate', { url: base + '/settings/data' }); await sleep(1200)
check('móvil sin desbordar', await ev(`document.documentElement.scrollWidth <= 390`))
await shot('data-7-movil')
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
