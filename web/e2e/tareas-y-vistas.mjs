// Prueba e2e «tareas-y-vistas»: Calendario semanal, arrastrar listas a carpetas, repetición con copia y campos de una lista.
// Uso: node tareas-y-vistas.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh tareas-y-vistas)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
rmSync(out + '/chrome-men', { recursive: true, force: true })
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-port=9366', '--window-size=1440,900', '--user-data-dir=' + out + '/chrome-men', '--no-first-run', 'about:blank'], { stdio: 'ignore' })
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let targets
for (let i = 0; i < 50; i++) { try { targets = await (await fetch('http://127.0.0.1:9366/json')).json(); break } catch { await sleep(200) } }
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
await send('Page.navigate', { url: base + '/login' }); await sleep(1000)
await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1500)
await send('Page.navigate', { url: base + '/settings/data' }); await sleep(1200)

const key = async (k) => { await send('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code: k, windowsVirtualKeyCode: k === 'Escape' ? 27 : 13 }); await send('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code: k }) }
const setOffline = (off) => send('Network.emulateNetworkConditions', { offline: off, latency: 0, downloadThroughput: -1, uploadThroughput: -1 })
const typeInto = (sel, v, evt = 'input') => ev(`(() => { const e = document.querySelector(${J(sel)}); e.value = ${J(v)}; e.dispatchEvent(new Event(${J(evt)}, { bubbles: true })) })()`)
const pill = () => ev(`document.querySelector('.sync-pill')?.textContent.trim() ?? ''`)
const mouse = async (type, x, y) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, pointerType: 'mouse' })
const center = (sel, text) => ev(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(e => e.textContent.includes(${J(text)})); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
await send('Runtime.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })

// 1. Calendario semanal. Fechas relativas al lunes de esta semana para que sea estable cualquier día.
const now = new Date()
const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7))
const fmtDay = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
await api('/tasks/2', { method: 'PATCH', body: J({ due_date: fmtDay(monday) }) })
await api('/tasks/1', { method: 'PATCH', body: J({ due_date: fmtDay(new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() + 8)) }) })
await send('Page.navigate', { url: base + '/l/1/calendar' }); await sleep(1500)
await clickText('.cal-mode button', 'Semana'); await sleep(400)
check('la semana tiene 7 días', (await ev(`document.querySelectorAll('.cal-grid.week .cal-day').length`)) === 7)
check('muestra la tarea que vence esta semana', (await ev(`document.querySelector('.cal-grid.week').textContent`)).includes('Revisar contrato'))
const label1 = await ev(`document.querySelector('.cal-head h2').textContent`)
await ev(`document.querySelector('.cal-head .icon-btn[title="Semana siguiente"]').click()`); await sleep(300)
check('semana siguiente: la otra tarea', (await ev(`document.querySelector('.cal-grid.week').textContent`)).includes('Preparar propuesta'), label1 + ' → ' + await ev(`document.querySelector('.cal-head h2').textContent`))
await shot('men-1-semana')
await send('Page.reload'); await sleep(1500)
check('recuerda el modo semana', (await ev(`document.querySelectorAll('.cal-grid.week .cal-day').length`)) === 7)

// 2. Arrastrar una lista a una carpeta
const folder = await api('/folders', { method: 'POST', body: J({ space_id: 1, name: 'Clientes' }) })
await send('Page.navigate', { url: base + '/l/2/list' }); await sleep(1500)
const [x0, y0] = await center('.list-row', 'Tareas')
const [x1, y1] = await center('.folder-row', 'Clientes')
await mouse('mouseMoved', x0, y0); await mouse('mousePressed', x0, y0)
for (let i = 1; i <= 8; i++) { await mouse('mouseMoved', x0 + (x1 - x0) * i / 8, y0 + (y1 - y0) * i / 8); await sleep(30) }
check('al arrastrar se marca la carpeta de destino', await ev(`!!document.querySelector('.folder-row.drop-here')`))
await mouse('mouseReleased', x1, y1); await sleep(1200)
const tree = await api('/tree')
check('la lista pasa a la carpeta', tree[0].lists.find((l) => l.id === 1).folder_id === folder.id, J(tree[0].lists))
check('soltar no abre la lista arrastrada', (await ev('location.pathname')).startsWith('/l/2'), await ev('location.pathname'))
await shot('men-2-carpeta')
// Y de vuelta, fuera de la carpeta (sobre la cabecera del espacio)
const [x2, y2] = await center('.list-row.in-folder', 'Tareas')
const [x3, y3] = await center('.space-row', 'Personal')
await mouse('mouseMoved', x2, y2); await mouse('mousePressed', x2, y2)
for (let i = 1; i <= 8; i++) { await mouse('mouseMoved', x2 + (x3 - x2) * i / 8, y2 + (y3 - y2) * i / 8); await sleep(30) }
await mouse('mouseReleased', x3, y3); await sleep(1200)
check('y sale de la carpeta', (await api('/tree'))[0].lists.find((l) => l.id === 1).folder_id === null)

// 3. Repetición con copia, campo de una lista y comentarios, desde la tarea
await api('/tasks/2/comments', { method: 'POST', body: J({ body: 'Comentario original' }) })
await send('Page.navigate', { url: base + '/l/1/list?task=2' }); await sleep(1500)
await ev(`document.querySelector('.modal button[aria-label="Repetir"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="weekly"]').click()`); await sleep(800)
await ev(`document.querySelector('.modal button[aria-label="Al completarla"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="copy"]').click()`); await sleep(800)
check('la tarea guarda la repetición con copia', (await api('/tasks/2')).recurrence?.mode === 'copy', J((await api('/tasks/2')).recurrence))
await clickText('.modal .add-inline', 'Añadir campo'); await sleep(300)
await typeInto('.stack-form input[required]', 'Contrato')
await ev(`(() => { const s = [...document.querySelectorAll('.stack-form select')].find(s => [...s.options].some(o => o.value === 'list')); s.value = 'list'; s.dispatchEvent(new Event('change')) })()`)
await clickText('.stack-form button', 'Crear campo'); await sleep(1200)
const fields = (await api('/tree'))[0].fields
check('el campo es solo de la lista de la tarea', fields.find((f) => f.name === 'Contrato')?.list_id === 1, J(fields))
check('aparece en la tarea', (await ev(`document.querySelector('.modal').textContent`)).includes('Contrato'))
// Los comentarios van en su pestaña de chat, separados de la actividad del sistema
check('el chat no mezcla los eventos del sistema', !(await ev(`document.querySelector('.feed').textContent`)).includes('creó la tarea'))
await clickText('.activity-tabs button', 'Actividad'); await sleep(250)
const activityText = await ev(`document.querySelector('.feed').textContent`)
check('la pestaña Actividad muestra los cambios del sistema', activityText.includes('creó la tarea') && !activityText.includes('Comentario original'), activityText.slice(0, 120))
await clickText('.activity-tabs button', 'Comentarios'); await sleep(250)
// Editar y borrar un comentario propio
await ev(`document.querySelector('.modal button[aria-label="Editar comentario"]').click()`); await sleep(250)
await typeInto('.modal .comment-edit-input', 'Comentario editado')
await clickText('.modal .comment-edit-actions button', 'Guardar'); await sleep(900)
const editedComment = (await api('/tasks/2')).comments[0]
check('el comentario se edita', editedComment?.body === 'Comentario editado' && !!editedComment?.edited_at, J(editedComment))
check('se indica que está editado', (await ev(`document.querySelector('.modal .comment').textContent`)).includes('editado'))
await ev(`document.querySelector('.modal button[aria-label="Borrar comentario"]').click()`); await sleep(300)
await clickText('dialog button', 'Eliminar'); await sleep(900)
check('el comentario se borra', (await api('/tasks/2')).comments.length === 0)
await shot('men-3-tarea')
await key('Escape'); await sleep(300)
await api('/tasks/2/complete', { method: 'POST' })
const copies = await api('/tasks?q=' + encodeURIComponent('Revisar contrato') + '&include_done=true')
check('al completarla queda hecha y aparece la copia', copies.length === 2 && copies.some((t) => t.is_done) && copies.some((t) => !t.is_done), J(copies.map((t) => [t.id, t.is_done, t.due_date])))
await send('Page.navigate', { url: base + '/l/2/list?task=3' }); await sleep(1500)
check('en otra lista el campo no aparece', !(await ev(`document.querySelector('.modal').textContent`)).includes('Contrato'))

// 4. Desplegar una lista en la barra lateral para ver sus tareas
await key('Escape'); await sleep(250)
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(1400)
await ev(`document.querySelector('.list-node .list-row .caret').click()`); await sleep(900)
check('la barra lateral despliega las tareas de la lista', (await ev(`document.querySelector('.list-tasks')?.textContent ?? ''`)).includes('Preparar propuesta'))
await ev(`document.querySelector('.list-tasks .side-task').click()`); await sleep(900)
check('abre la tarea desde la barra lateral', await ev(`!!document.querySelector('.modal')`))
await key('Escape'); await sleep(250)

// 5. Menú contextual propio (sin el del sistema)
await ev(`(() => { const el = document.querySelector('.task-row'); const r = el.getBoundingClientRect(); el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 60, clientY: r.y + 12, button: 2 })) })()`); await sleep(250)
const ctxTask = await ev(`document.querySelector('.context-menu')?.textContent ?? ''`)
check('clic derecho en una tarea abre el menú de la app', ctxTask.includes('Abrir tarea') && ctxTask.includes('Copiar enlace de la tarea'), ctxTask.slice(0, 100))
await ev(`document.querySelector('.context-menu .context-item').click()`); await sleep(900)
check('el menú contextual abre la tarea', await ev(`!!document.querySelector('.modal')`))
await key('Escape'); await sleep(250)
await ev(`(() => { const el = document.querySelector('.search input'); const r = el.getBoundingClientRect(); el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 20, clientY: r.y + 10, button: 2 })) })()`); await sleep(250)
const ctxField = await ev(`document.querySelector('.context-menu')?.textContent ?? ''`)
check('clic derecho en un campo ofrece cortar, copiar y pegar', ['Cortar', 'Copiar', 'Pegar', 'Seleccionar todo'].every((t) => ctxField.includes(t)), ctxField.slice(0, 100))
await key('Escape'); await sleep(200)

// 6. Selector de fecha propio en la tabla
await send('Page.navigate', { url: base + '/l/1/table' }); await sleep(1500)
await ev(`document.querySelector('.trow[data-task-id="1"] button[aria-label="Fecha límite"]').click()`); await sleep(300)
check('el calendario propio se abre', await ev(`!!document.querySelector('.dt-pop .dt-grid .dt-day')`))
await ev(`document.querySelector('.dt-pop .dt-day.today').click()`); await sleep(900)
check('elegir un día guarda la fecha', (await api('/tasks/1')).due_date === fmtDay(now), J((await api('/tasks/1')).due_date))

// 7. Selector de temas (familias con versión clara y oscura)
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(1200)
await ev(`document.querySelector('.side-footer-row button[title="Cambiar tema"]').click()`); await sleep(250)
const themeMenu = await ev(`document.querySelector('.theme-menu')?.textContent ?? ''`)
const themeNames = ['Elyptia', 'Menta', 'Ocaso', 'Marea', 'Cerezo', 'Bosque', 'Pizarra', 'Ámbar', 'Default']
check('el menú de tema muestra los nueve temas', themeNames.every((t) => themeMenu.includes(t)), themeMenu.slice(0, 120))
const themeOrder = await ev(`[...document.querySelectorAll('.theme-choice .theme-choice-name')].map((e) => e.textContent.trim())`)
check('Default es el primer tema', themeOrder[0] === 'Default', J(themeOrder))
await ev(`[...document.querySelectorAll('.theme-mode-btn')].find(b => b.textContent.includes('Oscuro')).click()`); await sleep(250)
check('cambia a modo oscuro', (await ev(`document.documentElement.dataset.theme`)) === 'dark' && (await ev(`localStorage.getItem('elyptia.theme')`)) === 'dark')
await ev(`[...document.querySelectorAll('.theme-choice')].find(b => b.textContent.includes('Ocaso')).click()`); await sleep(300)
check('aplica Ocaso en su versión oscura', (await ev(`document.documentElement.dataset.theme`)) === 'ocaso-dark' && (await ev(`localStorage.getItem('elyptia.theme')`)) === 'ocaso-dark')
await ev(`document.querySelector('.side-footer-row button[title="Cambiar tema"]').click()`); await sleep(250)
await ev(`[...document.querySelectorAll('.theme-mode-btn')].find(b => b.textContent.includes('Claro')).click()`); await sleep(300)
check('Ocaso también tiene versión clara', (await ev(`document.documentElement.dataset.theme`)) === 'ocaso-light' && (await ev(`localStorage.getItem('elyptia.theme')`)) === 'ocaso-light')
await ev(`[...document.querySelectorAll('.theme-choice')].find(b => b.textContent.includes('Marea')).click()`); await sleep(300)
check('aplica Marea clara', (await ev(`document.documentElement.dataset.theme`)) === 'marea-light')
await ev(`document.querySelector('.side-footer-row button[title="Cambiar tema"]').click()`); await sleep(250)
await ev(`[...document.querySelectorAll('.theme-mode-btn')].find(b => b.textContent.includes('Oscuro')).click()`); await sleep(300)
check('Marea también tiene versión oscura', (await ev(`document.documentElement.dataset.theme`)) === 'marea-dark' && (await ev(`localStorage.getItem('elyptia.theme')`)) === 'marea-dark')
// El menú sigue abierto tras cambiar el modo
await ev(`[...document.querySelectorAll('.theme-choice')].find(b => b.textContent.includes('Default')).click()`); await sleep(300)
check('aplica Default en su versión oscura', (await ev(`document.documentElement.dataset.theme`)) === 'default-dark' && (await ev(`localStorage.getItem('elyptia.theme')`)) === 'default-dark')
await ev(`document.querySelector('.side-footer-row button[title="Cambiar tema"]').click()`); await sleep(250)
await ev(`[...document.querySelectorAll('.theme-mode-btn')].find(b => b.textContent.includes('Claro')).click()`); await sleep(300)
check('Default también tiene versión clara', (await ev(`document.documentElement.dataset.theme`)) === 'default-light' && (await ev(`localStorage.getItem('elyptia.theme')`)) === 'default-light')

console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
