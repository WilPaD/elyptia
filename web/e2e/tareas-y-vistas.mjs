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

await send('Runtime.enable'); await send('DOM.enable'); await send('Page.enable')
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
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
// El campo Estado del modal abre la lista de estados y permite cambiarlo
const initialStatus = (await api('/tasks/2')).status_id
const otherStatus = initialStatus === 2 ? 3 : 2
await ev(`document.querySelector('.modal .field-status .select-trigger').click()`); await sleep(250)
check('el campo Estado abre la lista de estados', await ev(`!!document.querySelector('.select-pop [role=option][data-value="${otherStatus}"]')`))
await ev(`document.querySelector('.select-pop [role=option][data-value="${otherStatus}"]').click()`); await sleep(900)
check('cambiar el estado desde el desplegable lo guarda', (await api('/tasks/2')).status_id === otherStatus, J((await api('/tasks/2')).status_id))
await ev(`document.querySelector('.modal .field-status .select-trigger').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="${initialStatus}"]').click()`); await sleep(900)
check('el estado vuelve al original', (await api('/tasks/2')).status_id === initialStatus)
await clickText('.modal .time-cell', 'Registrar'); await sleep(300)
await typeInto('dialog .dlg-input', '1h 24m')
await clickText('dialog button', 'Aceptar'); await sleep(1000)
const timed = await api('/tasks/2')
check('registra tiempo escrito como 1h 24m', timed.time_entries?.some((e) => e.duration === 84 * 60), J(timed.time_entries))
check('el registro se muestra como 1 h 24 min', (await ev(`document.querySelector('.modal').textContent`)).includes('1 h 24 min'))
await ev(`document.querySelector('.modal .assignee-btn').click()`); await sleep(250)
check('Responsables abre un selector con buscador', await ev(`!!document.querySelector('.assignee-picker .assignee-search input')`))
await typeInto('.assignee-search input', 'responsable-inexistente')
await sleep(250)
check('el buscador de responsables no muestra falsos resultados', (await ev(`document.querySelector('.assignee-picker').textContent`)).includes('Sin resultados'))
await typeInto('.assignee-search input', 'Wilbert')
await sleep(250)
check('el buscador de responsables encuentra al miembro', (await ev(`document.querySelector('.assignee-picker').textContent`)).includes('Wilbert'))
await ev(`document.querySelector('.modal .assignee-btn').click()`); await sleep(200)
await ev(`document.querySelector('.modal button[aria-label="Repetir"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="weekly"]').click()`); await sleep(800)
await ev(`document.querySelector('.modal button[aria-label="Al completarla"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="copy"]').click()`); await sleep(800)
check('la tarea guarda la repetición con copia', (await api('/tasks/2')).recurrence?.mode === 'copy', J((await api('/tasks/2')).recurrence))
await clickText('.modal .add-inline', 'Añadir campo'); await sleep(300)
await typeInto('.stack-form input[required]', 'Contrato')
await ev(`document.querySelector('.stack-form button[aria-label="Dónde se usa"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="list"]').click()`); await sleep(250)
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

// Editar responsables directamente desde la lista
await ev(`document.querySelector('.listview .task-row[data-task-id="1"] .assignee-btn').click()`); await sleep(250)
check('la lista abre el buscador de responsables', await ev(`!!document.querySelector('.assignee-pop .assignee-search input')`))
await ev(`document.querySelector('.assignee-pop .assignee-option').click()`); await sleep(900)
check('quitar responsable desde la lista se guarda', (await api('/tasks/1')).assignees.length === 0, J((await api('/tasks/1')).assignees))
// El panel sigue abierto para marcar o desmarcar varios
await ev(`document.querySelector('.assignee-pop .assignee-option').click()`); await sleep(900)
check('agregar responsable desde la lista se guarda', (await api('/tasks/1')).assignees.some((u) => u.id === 1), J((await api('/tasks/1')).assignees))
await key('Escape'); await sleep(200)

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
// Prioridad y etiquetas también se editan desde la tabla
const newPriority = (await api('/tasks/1')).priority === 4 ? 3 : 4
await ev(`document.querySelector('.trow[data-task-id="1"] .select-menu button[aria-label="Prioridad"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="${newPriority}"]').click()`); await sleep(900)
check('la prioridad se edita desde la tabla', (await api('/tasks/1')).priority === newPriority, J((await api('/tasks/1')).priority))
await ev(`document.querySelector('.trow[data-task-id="1"] .tags-trigger').click()`); await sleep(250)
await typeInto('.tags-pop .select-search input', 'tabla')
await sleep(250)
await ev(`document.querySelector('.tags-pop [data-create]').click()`); await sleep(900)
check('las etiquetas se editan desde la tabla', (await api('/tasks/1')).tags.includes('tabla'), J((await api('/tasks/1')).tags))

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

// 8. Edición rápida en tablero y calendario, y etiquetas del Gantt
await send('Page.navigate', { url: base + '/l/1/board' }); await sleep(1500)
const boardTree = await api('/tree')
const list1Statuses = boardTree.find((s) => s.id === 1).lists.find((l) => l.id === 1).statuses
const prioBefore = (await api('/tasks/1')).priority
const prioAfter = prioBefore === 2 ? 1 : 2
await ev(`document.querySelector('.card[data-task-id="1"] .card-quick button[aria-label="Prioridad"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="${prioAfter}"]').click()`); await sleep(900)
check('la prioridad se cambia desde la tarjeta del tablero', (await api('/tasks/1')).priority === prioAfter, J((await api('/tasks/1')).priority))
const hadAssignee = (await api('/tasks/1')).assignees.some((u) => u.id === 1)
await ev(`document.querySelector('.card[data-task-id="1"] .card-quick .assignee-btn').click()`); await sleep(250)
check('la tarjeta abre el selector de responsables', await ev(`!!document.querySelector('.assignee-pop .assignee-option')`))
await ev(`document.querySelector('.assignee-pop .assignee-option').click()`); await sleep(900)
const hasAssignee = (await api('/tasks/1')).assignees.some((u) => u.id === 1)
check('cambiar responsables desde la tarjeta se guarda', hasAssignee !== hadAssignee, J((await api('/tasks/1')).assignees))
await key('Escape'); await sleep(200)
const curStatus = (await api('/tasks/1')).status_id
const nextStatus = list1Statuses.find((s) => s.id !== curStatus && !s.is_done) ?? list1Statuses.find((s) => s.id !== curStatus)
await ev(`document.querySelector('.card[data-task-id="1"] .card-quick button[aria-label="Estado"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="${nextStatus.id}"]').click()`); await sleep(1100)
check('el estado se cambia desde la tarjeta', (await api('/tasks/1')).status_id === nextStatus.id, J((await api('/tasks/1')).status_id))
await shot('men-4-tablero-rapido')

await send('Page.navigate', { url: base + '/l/1/calendar' }); await sleep(1500)
await ev(`document.querySelector('.cal-event[data-task-id="1"] .quick-edit-trigger').click()`); await sleep(250)
check('el evento del calendario abre la edición rápida', await ev(`!!document.querySelector('.quick-edit-pop')`))
const calPrio = (await api('/tasks/1')).priority
const calPrioNext = calPrio === 3 ? 4 : 3
await ev(`document.querySelector('.quick-edit-pop button[aria-label="Prioridad"]').click()`); await sleep(250)
await ev(`document.querySelector('.select-pop [role=option][data-value="${calPrioNext}"]').click()`); await sleep(900)
check('cambiar la prioridad desde el calendario se guarda', (await api('/tasks/1')).priority === calPrioNext, J((await api('/tasks/1')).priority))
check('el popover sigue abierto tras usar el desplegable anidado', await ev(`!!document.querySelector('.quick-edit-pop')`))
await clickText('.quick-edit-pop .quick-edit-open', 'Abrir tarea'); await sleep(800)
check('la edición rápida permite abrir la tarea', await ev(`!!document.querySelector('.modal')`))
await key('Escape'); await sleep(300)

const shortTask = await api('/tasks', { method: 'POST', body: J({ list_id: 1, title: 'Entrega de un día', due_date: fmtDay(now) }) })
const longTask = await api('/tasks', { method: 'POST', body: J({ list_id: 1, title: 'Proyecto de varios días', due_date: fmtDay(new Date(now.getFullYear(), now.getMonth(), now.getDate() + 5)) }) })
await api('/tasks/' + longTask.id, { method: 'PATCH', body: J({ start_date: fmtDay(now), due_date: fmtDay(new Date(now.getFullYear(), now.getMonth(), now.getDate() + 5)) }) })
await send('Page.navigate', { url: base + '/l/1/gantt' }); await sleep(1600)
const ganttLabels = await ev(`(() => {
  const info = (id) => {
    const bar = document.querySelector('.gantt-bar[data-task-id="' + id + '"]')
    const outside = bar ? [...document.querySelectorAll('.gantt-label.outside')].find((e) => bar.parentElement.contains(e) && e.textContent.trim().length) : null
    const rowOutside = bar ? [...bar.parentElement.querySelectorAll('.gantt-label.outside')][0] : null
    return { inside: !!bar?.querySelector('.gantt-label'), outside: rowOutside?.textContent.trim() ?? '' }
  }
  return { short: info(${shortTask.id}), long: info(${longTask.id}) }
})()`)
check('Gantt: la barra de un día muestra el título fuera sin recortarlo', ganttLabels.short && !ganttLabels.short.inside && ganttLabels.short.outside === 'Entrega de un día', J(ganttLabels.short))
check('Gantt: la barra larga mantiene el título dentro', ganttLabels.long && ganttLabels.long.inside && !ganttLabels.long.outside, J(ganttLabels.long))
await shot('men-5-gantt-etiquetas')

// 9. Móvil: barra compacta, scrollbars ocultas y objetivos táctiles
await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 })
await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
await send('Page.navigate', { url: base + '/l/1/list' }); await sleep(1400)
const mToolbar = await ev(`(() => {
  const tb = document.querySelector('.toolbar')
  const tools = document.querySelector('.toolbar-tools')
  const btns = [...document.querySelectorAll('.toolbar-tools .tool-btn')]
  return {
    h: tb ? Math.round(tb.getBoundingClientRect().height) : 999,
    rows: new Set(btns.map((b) => Math.round(b.getBoundingClientRect().top))).size,
    scrollable: tools ? tools.scrollWidth > tools.clientWidth : false,
    overflow: document.documentElement.scrollWidth <= 390,
    primaryH: Math.round(document.querySelector('.toolbar-primary .primary')?.getBoundingClientRect().height ?? 0),
    menu: Math.round(document.querySelector('.mobile-menu')?.getBoundingClientRect().height ?? 0),
  }
})()`)
check('móvil: barra en dos filas compactas sin desbordar', mToolbar.h <= 115 && mToolbar.rows === 1 && mToolbar.scrollable && mToolbar.overflow, J(mToolbar))
check('móvil: botones principales de 40 px', mToolbar.primaryH >= 40 && mToolbar.menu >= 40, J([mToolbar.primaryH, mToolbar.menu]))
await shot('men-6-movil-lista')
await send('Page.navigate', { url: base + '/l/1/board' }); await sleep(1200)
const boardBar = await ev(`getComputedStyle(document.querySelector('.board')).scrollbarWidth`)
check('móvil: el tablero oculta la barra de scroll horizontal', boardBar === 'none', String(boardBar))
await send('Page.navigate', { url: base + '/l/1/table' }); await sleep(1200)
const tableBar = await ev(`getComputedStyle(document.querySelector('.table-scroll')).scrollbarWidth`)
check('móvil: la tabla oculta la barra de scroll horizontal', tableBar === 'none', String(tableBar))

// 10. Captura rápida en ventana de escritorio (cabecera propia, cierre y encaje)
const capScript = await send('Page.addScriptToEvaluateOnNewDocument', {
  source: "window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'capture'}}};",
})
await send('Emulation.setTouchEmulationEnabled', { enabled: false })
await send('Emulation.setDeviceMetricsOverride', { width: 620, height: 136, deviceScaleFactor: 1, mobile: false })
await send('Page.navigate', { url: base + '/capture' })
for (let i = 0; i < 40 && !(await ev(`!!document.querySelector('.capture')`)); i++) await sleep(200)
await sleep(300)
const captureInfo = await ev(`(() => {
  const c = document.querySelector('.capture')
  const hint = document.querySelector('.capture-hint')
  return {
    cls: document.documentElement.classList.contains('is-capture'),
    chrome: !!document.querySelector('.capture-chrome .capture-close'),
    fits: c.scrollHeight <= 136 && hint.getBoundingClientRect().bottom <= 136,
    bg: getComputedStyle(document.body).backgroundColor,
  }
})()`)
check('captura de escritorio: cabecera propia y fondo transparente', captureInfo.cls && captureInfo.chrome && captureInfo.bg === 'rgba(0, 0, 0, 0)', J(captureInfo))
check('captura de escritorio: el contenido cabe en 620×136', captureInfo.fits, J(captureInfo))
await shot('men-7-captura')
await ev(`document.querySelector('.capture-close').click()`); await sleep(600)
check('cerrar la captura lleva al estado de tarea creada', await ev(`!!document.querySelector('.capture-done')`))
await send('Page.removeScriptToEvaluateOnNewDocument', { identifier: capScript.result.identifier })

// 11. Estados vacíos con acción directa y swatches de tema en la paleta
await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false })
await send('Page.navigate', { url: base + '/s/1/templates' }); await sleep(1300)
check('Plantillas vacías ofrecen una acción directa', await ev(`document.querySelector('.empty .primary')?.textContent.includes('Abrir una lista')`))
await clickText('.empty .primary', 'Abrir una lista'); await sleep(1000)
check('la acción de Plantillas lleva a una lista', (await ev('location.pathname')).startsWith('/l/'))
await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'k', code: 'KeyK', modifiers: 2, windowsVirtualKeyCode: 75 })
await send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'k', code: 'KeyK', modifiers: 2, windowsVirtualKeyCode: 75 }); await sleep(350)
check('la paleta muestra swatches reales en los temas', await ev(`document.querySelectorAll('.palette-item .palette-swatches').length === 9 && document.querySelectorAll('.palette-item .palette-swatches i').length === 27`))
await key('Escape'); await sleep(200)
const emptySpace = await api('/spaces', { method: 'POST', body: J({ name: 'Sin contenido' }) })
await send('Page.navigate', { url: base + '/s/' + emptySpace.id + '/docs' }); await sleep(1300)
check('Docs vacío ofrece crear el primer doc', await ev(`document.querySelector('.empty .primary')?.textContent.includes('Crear el primer doc')`))
await clickText('.empty .primary', 'Crear el primer doc'); await sleep(300)
check('el estado vacío de Docs abre el diálogo de creación', await ev(`!!document.querySelector('.dlg-input')`))
await key('Escape'); await sleep(200)
await send('Page.navigate', { url: base + '/s/' + emptySpace.id + '/automations' }); await sleep(1200)
check('Automatizaciones vacías ofrece crear la primera', await ev(`document.querySelector('.empty .primary')?.textContent.includes('Crear automatización')`))

console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`); console.log(errors.length ? 'CONSOLA: ' + J(errors) : 'sin errores de consola')
ws.close(); chrome.kill()
