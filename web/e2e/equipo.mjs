// Prueba e2e «equipo»: Equipo: reclamar una cuenta importada, invitación por enlace y roles (tres navegadores).
// Uso: node equipo.mjs <servidor> <carpeta de salida> <token> (mejor con ./run.sh equipo)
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
  if (name === 'a') {
    await send('Page.navigate', { url: base + '/login' }); for (let i = 0; i < 60 && !(await ev("document.querySelectorAll('form.auth-card input').length >= 2")); i++) await sleep(200)
    await ev(`(() => { const i = document.querySelectorAll('form.auth-card input'); const set = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })) }; set(i[0], 'wilbert'); set(i[1], 'contraseña-segura') })()`)
    await ev(`document.querySelector('form.auth-card button').click()`); await sleep(1500)
  }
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


const set = (b, sel, v) => b.ev(`(() => { const e = document.querySelector(${J(sel)}); e.value = ${J(v)}; e.dispatchEvent(new Event('input', { bubbles: true })) })()`)
const click = (b, sel, text) => b.ev(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(e => e.textContent.includes(${J(text)})); if (!e) throw new Error('no ' + ${J(text)}); e.click() })()`)
await api('/settings', { method: 'PATCH', body: J({ onboarding_done: true }) })
// Pedro llega de otra herramienta (persona sin acceso) con una tarea
await fetch(base + '/mcp', { method: 'POST', headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' }, body: J({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'import_tasks', arguments: { space_id: 1, tasks: [{ title: 'Revisar logística', list: 'Tareas', assignees: ['Pedro Ruiz'] }] } } }) })
const A = await browser('a', 9371)
await A.send('Page.navigate', { url: base + '/s/1/members' }); await sleep(1800)
check('Pedro aparece como persona sin acceso', (await A.ev(`document.querySelector('.page').textContent`)).includes('Pedro Ruiz'))
await click(A, 'button', 'Invitar a reclamar su cuenta'); await sleep(1000)
const claimUrl = await A.ev(`document.querySelector('.invite-link input').value`)
check('se crea el enlace para reclamar', claimUrl.includes('/invitar/inv_'), claimUrl)
await A.shot('team-1-miembros')

// Pedro, en otro navegador sin sesión
const B = await browser('b', 9372)
await B.send('Page.navigate', { url: claimUrl }); await sleep(2000)
const page = await B.ev(`document.querySelector('.auth-card').textContent`)
check('la invitación dice para quién es', page.includes('Pedro Ruiz') && page.includes('Wilbert te invita'), page)
check('el nombre viene puesto', (await B.ev(`document.querySelector('.auth-card input').value`)) === 'Pedro Ruiz')
await B.shot('team-2-invitacion')
await set(B, 'input[autocomplete="username"]', 'pedro')
await set(B, 'input[type="password"]', 'clave-de-pedro')
await click(B, '.auth-card button', 'Crear mi cuenta'); await sleep(2500)
check('entra y va al espacio', (await B.ev('location.pathname')).startsWith('/s/1'), await B.ev('location.pathname'))
const login = await fetch(base + '/api/v1/auth/login', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Requested-With': 'elyptia' }, body: J({ username: 'pedro', password: 'clave-de-pedro' }) })
check('Pedro ya puede entrar con su contraseña', login.ok)
await B.send('Page.navigate', { url: base + '/l/1/list' }); await sleep(2000)
check('ve su tarea, asignada a él', (await B.ev(`document.body.textContent`)).includes('Revisar logística'))

// Enlace general como editor, para alguien nuevo
await A.send('Page.navigate', { url: base + '/s/1/members' }); await sleep(1500)
await click(A, 'button', 'Crear enlace de invitación'); await sleep(1000)
const url2 = await A.ev(`document.querySelector('.invite-link input').value`)
check('invitación pendiente en la lista', (await A.ev(`document.querySelector('.page').textContent`)).includes('Invitaciones pendientes'))
const C = await browser('c', 9373)
await C.send('Page.navigate', { url: url2 }); await sleep(1800)
await set(C, 'input[autocomplete="name"]', 'Lucía Martín')
await set(C, 'input[autocomplete="username"]', 'lucia')
await set(C, 'input[type="password"]', 'clave-de-lucia')
await click(C, '.auth-card button', 'Crear mi cuenta'); await sleep(2500)
check('Lucía entra al espacio', (await C.ev('location.pathname')).startsWith('/s/1'))
// Wilbert ve a los dos, sube a Lucía a propietaria y quita a Pedro
await A.send('Page.reload'); await sleep(1800)
const rows = await A.ev(`[...document.querySelectorAll('.member-row')].map(r => r.textContent.trim())`)
check('miembros: Pedro (ya con acceso) y Lucía', rows.some((r) => r.includes('Pedro Ruiz') && r.includes('@pedro')) && rows.some((r) => r.includes('Lucía')), J(rows))
await A.ev(`(() => { const r = [...document.querySelectorAll('.member-row')].find(r => r.textContent.includes('Lucía')); r.querySelector('.select-trigger').click() })()`); await sleep(250)
await A.ev(`document.querySelector('.select-pop [role=option][data-value="owner"]').click()`); await sleep(1000)
const ms = await api('/spaces/1/members')
check('Lucía ahora es propietaria', ms.find((m) => m.username === 'lucia')?.role === 'owner', J(ms))
await A.ev(`[...document.querySelectorAll('.member-row')].find(r => r.textContent.includes('@pedro')).querySelector('button[title="Quitar del espacio"]').click()`); await sleep(300)
await click(A, 'dialog button', 'Eliminar'); await sleep(1200)
check('Pedro ya no está', !(await api('/spaces/1/members')).some((m) => m.username === 'pedro'))
await A.shot('team-3-final')
console.log(results.join('\n')); console.log(`${results.filter((r) => r.startsWith('✓')).length}/${results.length} correctas`)
console.log(errors.length ? 'CONSOLA: ' + errors.join('\n') : 'sin errores de consola')
chromes.forEach((c) => c.kill()); process.exit(0)
