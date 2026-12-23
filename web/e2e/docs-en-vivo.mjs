// Prueba e2e «docs-en-vivo»: Docs colaborativos con dos navegadores y un agente por la API; también sin conexión.
// Uso: node docs-en-vivo.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh docs-en-vivo)
import { spawn } from 'node:child_process'
import { writeFileSync, rmSync } from 'node:fs'
const [base, out, token] = process.argv.slice(2)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const J = JSON.stringify
const results = []; const check = (n, ok, x = '') => results.push(`${ok ? '✓' : '✗'} ${n}${x ? ' — ' + x : ''}`)
const chromes = []
const errors = []
process.on('uncaughtException', (e) => { console.log(results.join('\n')); console.log('FALLO: ' + e.message.slice(0, 500)); console.log(errors.join('\n')); chromes.forEach((c) => c.kill()); process.exit(1) })
const api = async (path, opts = {}) => (await fetch(base + '/api/v1' + path, { ...opts, headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json', ...(opts.headers ?? {}) } })).json()

async function browser(name, port) {
  rmSync(`${out}/chrome-${name}`, { recursive: true, force: true })
  const chrome = spawn('google-chrome', ['--headless=new', `--remote-debugging-port=${port}`, '--window-size=1280,860', `--user-data-dir=${out}/chrome-${name}`, '--no-first-run', 'about:blank'], { stdio: 'ignore' })
  chromes.push(chrome)
  let targets
  for (let i = 0; i < 50; i++) { try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); break } catch { await sleep(200) } }
  const ws = new WebSocket(targets.find((t) => t.type === 'page').webSocketDebuggerUrl)
  await new Promise((r) => ws.addEventListener('open', r))
  let id = 0; const pending = new Map()
  ws.addEventListener('message', (m) => {
    const d = JSON.parse(m.data)
    if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id) }
    if (d.method === 'Runtime.exceptionThrown') errors.push(name + ' EXC ' + JSON.stringify(d.params.exceptionDetails).slice(0, 400))
    if (d.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(d.params.type)) errors.push(name + ' ' + d.params.type + ' ' + JSON.stringify(d.params.args).slice(0, 300))
  })
  const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })) })
  const ev = async (expr) => { const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }); if (r.result?.exceptionDetails) throw new Error(name + ': ' + expr.slice(0, 100) + ' ' + JSON.stringify(r.result.exceptionDetails.exception?.description)); return r.result?.result?.value }
  const shot = async (n) => { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(`${out}/${n}.png`, Buffer.from(r.result.data, 'base64')) }
  await send('Runtime.enable'); await send('Network.enable')
  await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
  await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
  await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1500)
  const b = {
    send, ev, shot,
    // Texto sin las etiquetas de los cursores ajenos
    text: () => ev(`(() => { const c = document.querySelector('.ProseMirror')?.cloneNode(true); if (!c) return ''; c.querySelectorAll('.collaboration-carets__caret, label').forEach((e) => e.remove()); document.body.append(c); const t = c.innerText.replace(/\\s+/g, ' ').trim(); c.remove(); return t })()`),
    html: () => ev(`document.querySelector('.ProseMirror')?.innerHTML ?? ''`),
    state: () => ev(`document.querySelector('.save-state')?.textContent.trim() ?? ''`),
    // Cursor al final del párrafo n (0 = primero) y escribe
    typeAt: async (sel, t) => {
      await ev(`(() => { const el = document.querySelector('.ProseMirror ' + ${J(sel)}); const r = document.createRange(); r.selectNodeContents(el); r.collapse(false); const s = getSelection(); s.removeAllRanges(); s.addRange(r); document.querySelector('.ProseMirror').focus() })()`)
      await sleep(150)
      await send('Input.insertText', { text: t })
    },
    offline: (off) => send('Network.emulateNetworkConditions', { offline: off, latency: 0, downloadThroughput: -1, uploadThroughput: -1 }),
  }
  return b
}
const until = async (fn, ms = 4000) => { const t0 = Date.now(); while (Date.now() - t0 < ms) { if (await fn()) return true; await sleep(150) } return false }

await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
const A = await browser('a', 9361)
const B = await browser('b', 9362)
for (const x of [A, B]) { await x.send('Page.navigate', { url: base + '/d/1' }); }
await sleep(2000)
check('A en vivo', (await A.state()) === 'Guardado', await A.state())
check('B en vivo', (await B.state()) === 'Guardado', await B.state())
check('contenido inicial con mención', (await A.html()).includes('data-task-id="1"') && (await A.text()).includes('# Plan') === false && (await A.text()).includes('Plan'), await A.html())
check('B ve que hay otra persona', await until(async () => (await B.ev(`document.querySelector('header .collab-state')?.textContent ?? ''`)).includes('Wilbert')))

await A.typeAt('p', ' Lo escribe A.')
check('lo de A llega a B', await until(async () => (await B.text()).includes('Lo escribe A.')), await B.text())
check('B ve el cursor de A', await until(async () => (await B.ev(`document.querySelector('.collaboration-carets__label')?.textContent ?? ''`)) === 'Wilbert'))

// Los dos a la vez en sitios distintos
await Promise.all([A.typeAt('h1', ' (borrador)'), B.typeAt('p', ' Y B añade esto.')])
check('convergen tras escribir a la vez', await until(async () => (await A.text()) === (await B.text()) && (await A.text()).includes('(borrador)') && (await A.text()).includes('Y B añade esto.')), J([await A.text(), await B.text()]))

// Formato desde la barra
await A.ev(`(() => { const e = document.querySelector('.ProseMirror').editor; const end = e.state.doc.firstChild.nodeSize + e.state.doc.child(1).nodeSize - 2; e.commands.setTextSelection({ from: end - 5, to: end - 1 }); e.commands.focus() })()`)
await sleep(150)
await A.ev(`document.querySelector('.editor-toolbar [title^="Negrita"]').click()`)
check('la negrita llega a B', await until(async () => (await B.html()).includes('<strong>')), await B.html())

// El servidor guarda y los agentes lo leen en Markdown
await sleep(1600)
let md = (await api('/docs/1')).markdown
check('el servidor tiene lo escrito (Markdown)', md.includes('# Plan (borrador)') && md.includes('Lo escribe A.') && md.includes('Y B añade **est**o.') && /\*\*\S[^*]*\S\*\*/.test(md), J(md))
check('mención conservada en Markdown', md.includes('[@Preparar propuesta](elyptia://task/1)'), J(md))

// Un agente escribe por la API mientras están abiertos
await api('/docs/1', { method: 'PATCH', body: J({ append_markdown: '- [ ] Punto del agente' }) })
check('lo del agente aparece en A', await until(async () => (await A.text()).includes('Punto del agente')))
check('lo del agente aparece en B', await until(async () => (await B.text()).includes('Punto del agente')))
check('lista de tareas como casilla', (await B.html()).includes('data-type="taskList"'), await B.html())
check('cabecera «vía»', await until(async () => (await A.ev(`document.querySelector('.doc-meta')?.textContent ?? ''`)).includes('vía Claude Code'), 6000), await A.ev(`document.querySelector('.doc-meta')?.textContent ?? ''`))
await A.shot('collab-1-dos-editores')
await B.shot('collab-2-otro')

// Deshacer solo deshace lo propio
await B.ev(`document.querySelector('.ProseMirror').focus()`)
await B.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'z', code: 'KeyZ', modifiers: 2, windowsVirtualKeyCode: 90 }); await B.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'z', code: 'KeyZ', modifiers: 2 })
check('Ctrl+Z en B quita lo de B y no lo de A ni del agente', await until(async () => { const t = await A.text(); return !t.includes('Y B añade esto.') && t.includes('Lo escribe A.') && t.includes('Punto del agente') }), await A.text())

// A pierde la conexión y sigue escribiendo
await A.offline(true)
await A.ev(`window.dispatchEvent(new Event('offline'))`)
await sleep(500)
check('A muestra que se guarda en el dispositivo', (await A.state()).includes('guardado en este dispositivo'), await A.state())
await A.typeAt('h1', ' sin red')
await sleep(1000)
await A.offline(false)
await A.ev(`window.dispatchEvent(new Event('online'))`)
check('al volver, B recibe lo escrito sin red', await until(async () => (await B.text()).includes('sin red'), 15000), await B.text())
check('A vuelve a «Guardado»', await until(async () => (await A.state()) === 'Guardado', 8000), await A.state())

// B recarga sin conexión: lo guardado en solo lectura
await sleep(1500)
await B.send('Page.navigate', { url: base + '/d/1' }); await sleep(2500)
await B.offline(true)
await B.send('Page.reload'); await sleep(3000)
check('B sin conexión: editable con lo guardado', (await B.state()).includes('guardado en este dispositivo'), await B.state())
check('B sin conexión ve el texto guardado', (await B.text()).includes('Punto del agente'), await B.text())
check('B sin conexión puede editar', (await B.ev(`document.querySelector('.ProseMirror').contentEditable`)) === 'true')
await B.shot('collab-3-sin-conexion')
await B.offline(false)

await sleep(1500)
md = (await api('/docs/1')).markdown
check('sin párrafos vacíos de más al final', !/\n\s*$/.test(md) && !md.includes('\n\n\n'), J(md))
console.log('MARKDOWN FINAL:', J(md))

console.log(results.join('\n'))
console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`)
const relevant = errors.filter((e) => !e.includes('ERR_INTERNET_DISCONNECTED') && !e.includes('WebSocket connection'))
console.log(relevant.length ? 'CONSOLA:\n' + relevant.join('\n') : 'sin errores de consola')
chromes.forEach((c) => c.kill())
process.exit(0)
