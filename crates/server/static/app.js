'use strict';

const PRIORITIES = [
  { v: 0, label: 'Sin prioridad', color: '#a1a7b0' },
  { v: 1, label: 'Urgente', color: '#e5484d' },
  { v: 2, label: 'Alta', color: '#f5a524' },
  { v: 3, label: 'Normal', color: '#3b82f6' },
  { v: 4, label: 'Baja', color: '#a1a7b0' },
];
const COLORS = ['#6d5dfc', '#3b82f6', '#14b8a6', '#ec4899', '#e5484d', '#f5a524', '#22c55e', '#64748b'];

const ICONS = {
  plus: '<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>',
  x: '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/>',
  trash: '<polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  edit: '<path d="M17 3a2.85 2.85 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/>',
  calendar: '<rect x="3" y="4" width="18" height="18" rx="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/>',
  flag: '<path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/><line x1="4" y1="22" x2="4" y2="15"/>',
  tag: '<path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z"/><line x1="7" y1="7" x2="7.01" y2="7"/>',
  list: '<line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/>',
  board: '<rect x="3" y="3" width="7" height="18" rx="1"/><rect x="14" y="3" width="7" height="11" rx="1"/>',
  search: '<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>',
  chevron: '<polyline points="6 9 12 15 18 9"/>',
  subtasks: '<line x1="6" y1="3" x2="6" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>',
  check: '<polyline points="20 6 9 17 4 12"/>',
  moon: '<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>',
  sun: '<circle cx="12" cy="12" r="5"/><line x1="12" y1="1" x2="12" y2="3"/><line x1="12" y1="21" x2="12" y2="23"/><line x1="4.22" y1="4.22" x2="5.64" y2="5.64"/><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"/><line x1="1" y1="12" x2="3" y2="12"/><line x1="21" y1="12" x2="23" y2="12"/><line x1="4.22" y1="19.78" x2="5.64" y2="18.36"/><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"/>',
  text: '<line x1="17" y1="10" x2="3" y2="10"/><line x1="21" y1="6" x2="3" y2="6"/><line x1="21" y1="14" x2="3" y2="14"/><line x1="17" y1="18" x2="3" y2="18"/>',
  circle: '<circle cx="12" cy="12" r="9"/>',
  back: '<polyline points="15 18 9 12 15 6"/>',
};

function ic(name, size = 16, cls = '') {
  return `<svg class="ic ${cls}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
}

const state = {
  tree: [],
  listId: Number(localStorage.getItem('orbita.list')) || null,
  view: localStorage.getItem('orbita.view') || 'list',
  tasks: [],
  search: '',
  openTaskId: null,
  detail: null,
  rev: null,
  collapsed: new Set(JSON.parse(localStorage.getItem('orbita.collapsed') || '[]')),
  collapsedGroups: new Set(),
  showClosed: localStorage.getItem('orbita.closed') !== '0',
};
let dragId = null;

// ---------- Utilidades ----------

const $ = (sel, el = document) => el.querySelector(sel);
const $$ = (sel, el = document) => [...el.querySelectorAll(sel)];
const esc = (s) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const randomColor = () => COLORS[Math.floor(Math.random() * COLORS.length)];

function colorFor(text) {
  let h = 0;
  for (const ch of String(text)) h = (h * 31 + ch.codePointAt(0)) >>> 0;
  return COLORS[h % COLORS.length];
}

function avatar(name, color, cls = '') {
  const letter = (String(name).trim()[0] || '?').toUpperCase();
  return `<span class="avatar ${cls}" style="--c:${esc(color)}">${esc(letter)}</span>`;
}

async function api(method, path, body, { quiet = false } = {}) {
  const res = await fetch('/api' + path, {
    method,
    headers: body !== undefined ? { 'Content-Type': 'application/json' } : {},
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  if (!res.ok) {
    let msg = res.statusText;
    try { msg = (await res.json()).error || msg; } catch { /* sin cuerpo */ }
    if (!quiet) toast(msg);
    throw new Error(msg);
  }
  return res.status === 204 ? null : res.json();
}

function toast(msg) {
  const t = $('#toast');
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => (t.hidden = true), 3500);
}

function dialog({ title, message = '', value = null, okLabel = 'Aceptar', danger = false }) {
  return new Promise((resolve) => {
    const dlg = $('#dlg');
    const input = $('#dlg-input');
    $('#dlg-title').textContent = title;
    $('#dlg-msg').textContent = message;
    $('#dlg-msg').hidden = !message;
    input.hidden = value === null;
    input.value = value ?? '';
    const ok = $('#dlg-ok');
    ok.textContent = okLabel;
    ok.classList.toggle('danger', danger);
    const onKey = (e) => {
      if (e.key === 'Enter') { e.preventDefault(); dlg.close('ok'); }
    };
    input.addEventListener('keydown', onKey);
    dlg.addEventListener('close', () => {
      input.removeEventListener('keydown', onKey);
      const accepted = dlg.returnValue === 'ok';
      if (value === null) resolve(accepted);
      else resolve(accepted && input.value.trim() ? input.value.trim() : null);
    }, { once: true });
    dlg.returnValue = '';
    dlg.showModal();
    if (value !== null) { input.focus(); input.select(); } else ok.focus();
  });
}
const ask = (title, value = '') => dialog({ title, value });
const confirmDelete = (title, message) => dialog({ title, message, okLabel: 'Eliminar', danger: true });

function localToday() {
  const n = new Date();
  return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, '0')}-${String(n.getDate()).padStart(2, '0')}`;
}
function fmtDate(d) {
  const [y, m, day] = d.split('-').map(Number);
  const date = new Date(y, m - 1, day);
  const opts = { day: 'numeric', month: 'short' };
  if (y !== new Date().getFullYear()) opts.year = 'numeric';
  return date.toLocaleDateString('es', opts);
}
function fmtDateTime(s) {
  return new Date(s).toLocaleString('es', { dateStyle: 'medium', timeStyle: 'short' });
}
function dueClass(t) {
  if (t.is_done || !t.due_date) return '';
  const today = localToday();
  return t.due_date < today ? 'overdue' : t.due_date === today ? 'today' : '';
}

function currentList() {
  for (const space of state.tree) {
    for (const list of space.lists) if (list.id === state.listId) return { space, list };
  }
  return null;
}

function findList(listId) {
  for (const space of state.tree) {
    for (const list of space.lists) if (list.id === listId) return { space, list };
  }
  return null;
}

// ---------- Carga de datos ----------

async function loadTree() {
  state.tree = await api('GET', '/tree');
  if (!currentList()) {
    state.listId = state.tree.find((s) => s.lists.length)?.lists[0]?.id ?? null;
  }
}

async function loadTasks() {
  if (!state.listId) { state.tasks = []; return; }
  const p = new URLSearchParams({ list_id: state.listId, top_level: state.search ? 'false' : 'true' });
  if (state.search) p.set('q', state.search);
  state.tasks = await api('GET', '/tasks?' + p);
}

async function loadDetail() {
  if (!state.openTaskId) return;
  try {
    state.detail = await api('GET', `/tasks/${state.openTaskId}`, undefined, { quiet: true });
  } catch {
    state.openTaskId = null;
    state.detail = null;
  }
  renderDrawer();
}

async function refresh() {
  await loadTree();
  await loadTasks();
  render();
  await loadDetail();
}

async function reloadTasks() {
  await loadTasks();
  renderMain();
}

// ---------- Render: barra lateral ----------

function render() {
  renderSidebar();
  renderMain();
}

function renderSidebar() {
  $('#tree').innerHTML = state.tree.map((s) => `
    <div class="space ${state.collapsed.has(s.id) ? 'collapsed' : ''}" data-space="${s.id}">
      <div class="space-row">
        <button class="caret" data-act="toggle-space" aria-label="Plegar">${ic('chevron', 14)}</button>
        ${avatar(s.name, s.color)}
        <span class="name">${esc(s.name)}</span>
        <span class="row-actions">
          <button class="icon-btn" data-act="add-list" title="Nueva lista">${ic('plus', 14)}</button>
          <button class="icon-btn" data-act="rename-space" title="Renombrar">${ic('edit', 13)}</button>
          <button class="icon-btn danger" data-act="delete-space" title="Eliminar">${ic('trash', 13)}</button>
        </span>
      </div>
      <div class="lists">
        ${s.lists.map((l) => `
          <div class="list-row ${l.id === state.listId ? 'active' : ''}" data-list="${l.id}">
            ${ic('list', 14)}
            <span class="name">${esc(l.name)}</span>
            <span class="row-actions">
              <button class="icon-btn" data-act="rename-list" title="Renombrar">${ic('edit', 13)}</button>
              <button class="icon-btn danger" data-act="delete-list" title="Eliminar">${ic('trash', 13)}</button>
            </span>
          </div>`).join('') || '<div class="muted small" style="padding:6px 0 6px 32px">Sin listas</div>'}
      </div>
    </div>`).join('') || '<div class="muted small" style="padding:8px">Crea tu primer espacio con +</div>';

  const dark = document.documentElement.dataset.theme === 'dark';
  $('#theme').innerHTML = `${ic(dark ? 'sun' : 'moon', 15)}<span>${dark ? 'Tema claro' : 'Tema oscuro'}</span>`;
}

// ---------- Render: contenido ----------

function renderMain() {
  const cur = currentList();
  $('#crumbs').innerHTML = cur
    ? `${avatar(cur.space.name, cur.space.color)}<span class="muted">${esc(cur.space.name)}</span><span class="sep">/</span>
       <span class="list-name">${ic('list', 16)}${esc(cur.list.name)}</span>`
    : '';
  $$('#views button').forEach((b) => b.classList.toggle('active', b.dataset.view === state.view));
  // Sin lista seleccionada el botón crea una lista; con lista, crea tareas.
  $('#add-task').innerHTML = `${ic('plus', 14)}${cur ? 'Tarea' : 'Lista'}`;
  $('#show-closed').checked = state.showClosed;

  const c = $('#content');
  if (!cur) {
    c.innerHTML = `<div class="empty">
      <h2>Bienvenido a Orbita</h2>
      <p>Crea una lista para empezar a añadir tareas.</p>
      <button class="primary" data-act="create-list">${ic('plus', 14)}Nueva lista</button>
    </div>`;
    return;
  }
  c.innerHTML = state.view === 'board' ? boardHtml(cur.list) : listHtml(cur.list);
}

function visibleStatuses(list) {
  return list.statuses.filter((s) => state.showClosed || !s.is_done);
}

function tasksByStatus(statusId) {
  return state.tasks
    .filter((t) => t.status_id === statusId)
    .sort((a, b) => a.position - b.position || a.id - b.id);
}

function priorityHtml(t) {
  if (!t.priority) return '';
  const p = PRIORITIES[t.priority] ?? PRIORITIES[0];
  return `<span class="prio" style="--c:${p.color}">${ic('flag', 14, 'fill')}${p.label}</span>`;
}

function dueHtml(t) {
  return t.due_date ? `<span class="due ${dueClass(t)}">${ic('calendar', 13)}${fmtDate(t.due_date)}</span>` : '';
}

function tagsHtml(tags) {
  return tags.map((tag) => `<span class="tag" style="--c:${colorFor(tag)}">${esc(tag)}</span>`).join('');
}

const emptyCell = (icon) => `<span class="empty-cell">${ic(icon, 14)}</span>`;

function listHtml(list) {
  const groups = visibleStatuses(list).map((s) => {
    const tasks = tasksByStatus(s.id);
    const rows = tasks.map((t) => `
      <div class="row task-row ${t.is_done ? 'done' : ''}" data-task="${t.id}">
        <div class="cell-name">
          <button class="status-dot ${t.is_done ? 'on' : ''}" style="--c:${esc(s.color)}" data-act="toggle-done"
            title="${t.is_done ? 'Reabrir' : 'Completar'}">${ic('check', 10)}</button>
          <span class="name">${esc(t.title)}</span>
          ${t.subtask_count ? `<span class="sub-badge">${ic('subtasks', 12)}${t.subtask_count}</span>` : ''}
        </div>
        <div>${dueHtml(t) || emptyCell('calendar')}</div>
        <div>${priorityHtml(t) || emptyCell('flag')}</div>
        <div class="tags">${tagsHtml(t.tags) || emptyCell('tag')}</div>
      </div>`).join('');
    return `<div class="group ${state.collapsedGroups.has(s.id) ? 'collapsed' : ''}" data-status="${s.id}">
      <div class="group-head">
        <button class="caret" data-act="toggle-group" aria-label="Plegar">${ic('chevron', 14)}</button>
        <span class="pill" style="--c:${esc(s.color)}">${esc(s.name)}</span>
        <span class="count">${tasks.length}</span>
        <button class="icon-btn" data-act="quick-add" title="Añadir tarea">${ic('plus', 14)}</button>
      </div>
      <div class="group-body">
        <div class="row head"><div>Nombre</div><div>Fecha límite</div><div>Prioridad</div><div>Etiquetas</div></div>
        ${rows}
        <button class="add-inline" data-act="quick-add">${ic('plus', 14)}Añadir tarea</button>
      </div>
    </div>`;
  });
  return `<div class="listview">${groups.join('')}</div>`;
}

function boardHtml(list) {
  const columns = visibleStatuses(list).map((s) => {
    const tasks = tasksByStatus(s.id);
    return `<div class="column" data-status="${s.id}" style="--c:${esc(s.color)}">
      <div class="col-head">
        <span class="pill" style="--c:${esc(s.color)}">${esc(s.name)}</span>
        <span class="count">${tasks.length}</span>
        <span class="row-actions">
          <button class="icon-btn" data-act="edit-status" title="Renombrar estado">${ic('edit', 13)}</button>
          <button class="icon-btn danger" data-act="delete-status" title="Eliminar estado">${ic('trash', 13)}</button>
        </span>
      </div>
      <div class="col-body" data-drop="${s.id}">${tasks.map(cardHtml).join('')}</div>
      <button class="add-inline" data-act="quick-add">${ic('plus', 14)}Añadir tarea</button>
    </div>`;
  });
  return `<div class="board">${columns.join('')}
    <button class="add-column" data-act="add-status">${ic('plus', 14)}Añadir estado</button></div>`;
}

function cardHtml(t) {
  const meta = [
    dueHtml(t),
    priorityHtml(t),
    t.subtask_count ? `<span class="sub-badge">${ic('subtasks', 12)}${t.subtask_count}</span>` : '',
  ].join('');
  return `<div class="card ${t.is_done ? 'done' : ''}" draggable="true" data-task="${t.id}">
    ${t.parent_id ? '<div class="card-sub">Subtarea</div>' : ''}
    <div class="card-title">${esc(t.title)}</div>
    ${t.tags.length ? `<div class="tags">${tagsHtml(t.tags)}</div>` : ''}
    <div class="card-meta">${meta}</div>
  </div>`;
}

// ---------- Render: modal de tarea ----------

function renderDrawer() {
  const d = $('#drawer');
  const t = state.detail;
  if (!t) { d.hidden = true; d.innerHTML = ''; return; }
  const loc = findList(t.list_id);
  const status = t.statuses.find((s) => s.id === t.status_id);
  const listOptions = state.tree.map((s) => `<optgroup label="${esc(s.name)}">${s.lists.map((l) =>
    `<option value="${l.id}" ${l.id === t.list_id ? 'selected' : ''}>${esc(l.name)}</option>`).join('')}</optgroup>`).join('');

  d.hidden = false;
  d.innerHTML = `
  <div class="modal-backdrop">
    <div class="modal" role="dialog" aria-modal="true" aria-label="Tarea">
      <div class="modal-top">
        ${loc ? `<span class="crumb">${avatar(loc.space.name, loc.space.color)}${esc(loc.space.name)}</span>
                 <span class="sep">/</span><span class="crumb">${ic('list', 14)}${esc(loc.list.name)}</span>` : ''}
        ${t.parent_id ? `<span class="sep">/</span><button class="link" data-act="open-parent">${ic('back', 13)} Tarea padre</button>` : ''}
        <div class="spacer"></div>
        <span class="small">#${t.id}</span>
        <button class="icon-btn danger" data-act="delete-task" title="Eliminar tarea">${ic('trash', 15)}</button>
        <button class="icon-btn" data-act="close" title="Cerrar (Esc)">${ic('x', 16)}</button>
      </div>
      <div class="modal-body">
        <div class="modal-main">
          <div class="status-row">
            <select class="status-select" data-field="status_id" style="--c:${esc(status?.color)}" aria-label="Estado">
              ${t.statuses.map((s) => `<option value="${s.id}" ${s.id === t.status_id ? 'selected' : ''}>${esc(s.name)}</option>`).join('')}
            </select>
            <button class="ghost" data-act="complete">${ic('check', 14)}${t.is_done ? 'Reabrir' : 'Completar'}</button>
          </div>
          <textarea class="title-input" rows="1" data-field="title" aria-label="Título">${esc(t.title)}</textarea>
          <div class="fields">
            <div class="field"><span class="flabel">${ic('circle', 15)}Estado</span>
              <span><span class="pill" style="--c:${esc(status?.color)}">${esc(t.status_name)}</span></span></div>
            <div class="field"><span class="flabel">${ic('calendar', 15)}Fecha límite</span>
              <input type="date" data-field="due_date" value="${esc(t.due_date ?? '')}"></div>
            <div class="field"><span class="flabel">${ic('flag', 15)}Prioridad</span>
              <select data-field="priority">${PRIORITIES.map((p) =>
                `<option value="${p.v}" ${p.v === t.priority ? 'selected' : ''}>${p.label}</option>`).join('')}</select></div>
            <div class="field"><span class="flabel">${ic('list', 15)}Lista</span>
              <select data-field="list_id">${listOptions}</select></div>
            <div class="field"><span class="flabel">${ic('tag', 15)}Etiquetas</span>
              <input data-field="tags" placeholder="Vacío (separa con comas)" value="${esc(t.tags.join(', '))}"></div>
          </div>

          <div class="section-title">${ic('text', 16)}Descripción</div>
          <textarea class="desc" data-field="description" placeholder="Añade una descripción…">${esc(t.description)}</textarea>

          <div class="section-title">${ic('subtasks', 16)}Subtareas <span class="count">${t.subtasks.length}</span></div>
          <div class="subtasks">
            ${t.subtasks.map((s) => `
              <div class="subtask ${s.is_done ? 'done' : ''}" data-sub="${s.id}">
                <button class="status-dot ${s.is_done ? 'on' : ''}" style="--c:${esc(s.status_color)}" data-act="toggle-sub"
                  title="${s.is_done ? 'Reabrir' : 'Completar'}">${ic('check', 10)}</button>
                <span class="name" data-act="open-sub">${esc(s.title)}</span>
                <span class="pill small" style="--c:${esc(s.status_color)}">${esc(s.status_name)}</span>
              </div>`).join('')}
            <input class="quick-input" id="add-sub" placeholder="+ Añadir subtarea (Enter)">
          </div>
        </div>

        <aside class="activity">
          <div class="activity-head">Actividad</div>
          <div class="feed" id="feed">
            <div class="event">Tarea creada · ${fmtDateTime(t.created_at)}</div>
            ${t.comments.map((c) => `
              <div class="comment">
                ${avatar(c.author, colorFor(c.author), 'round')}
                <div>
                  <div class="comment-head"><strong>${esc(c.author)}</strong><span class="muted small">${fmtDateTime(c.created_at)}</span></div>
                  <div class="comment-body">${esc(c.body)}</div>
                </div>
              </div>`).join('')}
            <div class="event">Última actualización · ${fmtDateTime(t.updated_at)}</div>
          </div>
          <div class="composer">
            <textarea id="comment-input" placeholder="Escribe un comentario… (Ctrl+Enter)"></textarea>
            <button class="primary" data-act="send-comment">Comentar</button>
          </div>
        </aside>
      </div>
    </div>
  </div>`;
  const feed = $('#feed');
  feed.scrollTop = feed.scrollHeight;
}

// ---------- Acciones ----------

async function selectList(id) {
  state.listId = id;
  localStorage.setItem('orbita.list', String(id));
  state.search = '';
  $('#search').value = '';
  closeDrawer();
  await loadTasks();
  render();
}

async function createSpace() {
  const name = await ask('Nuevo espacio');
  if (!name) return;
  const space = await api('POST', '/spaces', { name, color: randomColor() });
  const list = await api('POST', '/lists', { space_id: space.id, name: 'Tareas' });
  await loadTree();
  await selectList(list.id);
}

/** Crea una lista en el primer espacio (o en un espacio "Personal" nuevo si no hay ninguno). */
async function createList() {
  const name = await ask('Nueva lista');
  if (!name) return;
  let space = state.tree[0];
  if (!space) space = await api('POST', '/spaces', { name: 'Personal', color: randomColor() });
  const created = await api('POST', '/lists', { space_id: space.id, name });
  state.collapsed.delete(space.id);
  await loadTree();
  await selectList(created.id);
}

async function createTask(statusId) {
  const title = await ask('Nueva tarea');
  if (!title) return;
  const task = await api('POST', '/tasks', { list_id: state.listId, title, status_id: statusId ?? undefined });
  await reloadTasks();
  openTask(task.id);
}

function statusFor(statuses, done) {
  return done
    ? statuses.find((s) => s.is_done) ?? statuses[statuses.length - 1]
    : statuses.find((s) => !s.is_done) ?? statuses[0];
}

async function toggleDone(task, statuses) {
  await api('PATCH', `/tasks/${task.id}`, { status_id: statusFor(statuses, !task.is_done).id });
}

function openQuickAdd(container) {
  const btn = $('.add-inline', container);
  if (!btn) return;
  const statusId = Number(container.dataset.status);
  const input = document.createElement('input');
  input.className = 'quick-input';
  input.placeholder = 'Nombre de la tarea (Enter para guardar, Esc para cancelar)';
  btn.replaceWith(input);
  input.focus();
  input.addEventListener('keydown', async (e) => {
    if (e.key === 'Escape') { input.value = ''; input.blur(); }
    if (e.key !== 'Enter' || !input.value.trim()) return;
    const title = input.value.trim();
    input.value = '';
    await api('POST', '/tasks', { list_id: state.listId, title, status_id: statusId });
    await reloadTasks();
    const again = $(`#content [data-status="${statusId}"]`);
    if (again) openQuickAdd(again);
  });
  input.addEventListener('blur', () => { if (!input.value.trim()) renderMain(); });
}

async function openTask(id) {
  state.openTaskId = id;
  await loadDetail();
}

function closeDrawer() {
  state.openTaskId = null;
  state.detail = null;
  renderDrawer();
}

// ---------- Eventos: barra lateral ----------

$('#add-space').addEventListener('click', createSpace);

$('#theme').addEventListener('click', () => {
  const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  document.documentElement.dataset.theme = next;
  localStorage.setItem('orbita.theme', next);
  renderSidebar();
});

$('#tree').addEventListener('click', async (e) => {
  const act = e.target.closest('[data-act]')?.dataset.act;
  const spaceEl = e.target.closest('[data-space]');
  const listEl = e.target.closest('[data-list]');
  const spaceId = spaceEl ? Number(spaceEl.dataset.space) : null;
  const listId = listEl ? Number(listEl.dataset.list) : null;
  const space = state.tree.find((s) => s.id === spaceId);
  const list = space?.lists.find((l) => l.id === listId);

  if (!act) {
    if (listId) return selectList(listId);
    if (spaceEl && e.target.closest('.space-row')) return toggleSpace(spaceId);
    return;
  }
  switch (act) {
    case 'toggle-space':
      return toggleSpace(spaceId);
    case 'add-list': {
      const name = await ask(`Nueva lista en ${space.name}`);
      if (!name) return;
      const created = await api('POST', '/lists', { space_id: spaceId, name });
      state.collapsed.delete(spaceId);
      await loadTree();
      return selectList(created.id);
    }
    case 'rename-space': {
      const name = await ask('Renombrar espacio', space.name);
      if (!name) return;
      await api('PATCH', `/spaces/${spaceId}`, { name });
      return refresh();
    }
    case 'delete-space':
      if (!(await confirmDelete(`¿Eliminar «${space.name}»?`, 'Se borrarán todas sus listas y tareas.'))) return;
      await api('DELETE', `/spaces/${spaceId}`);
      return refresh();
    case 'rename-list': {
      const name = await ask('Renombrar lista', list.name);
      if (!name) return;
      await api('PATCH', `/lists/${listId}`, { name });
      return refresh();
    }
    case 'delete-list':
      if (!(await confirmDelete(`¿Eliminar «${list.name}»?`, 'Se borrarán todas sus tareas.'))) return;
      await api('DELETE', `/lists/${listId}`);
      if (listId === state.listId) closeDrawer();
      return refresh();
  }
});

function toggleSpace(id) {
  if (state.collapsed.has(id)) state.collapsed.delete(id); else state.collapsed.add(id);
  localStorage.setItem('orbita.collapsed', JSON.stringify([...state.collapsed]));
  renderSidebar();
}

// ---------- Eventos: cabecera ----------

$('#views').addEventListener('click', (e) => {
  const v = e.target.closest('[data-view]')?.dataset.view;
  if (!v) return;
  state.view = v;
  localStorage.setItem('orbita.view', v);
  renderMain();
});

$('#add-task').addEventListener('click', () => (currentList() ? createTask() : createList()));

$('#show-closed').addEventListener('change', (e) => {
  state.showClosed = e.target.checked;
  localStorage.setItem('orbita.closed', state.showClosed ? '1' : '0');
  renderMain();
});

let searchTimer;
$('#search').addEventListener('input', (e) => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    state.search = e.target.value.trim();
    reloadTasks();
  }, 250);
});

// ---------- Eventos: contenido ----------

$('#content').addEventListener('click', async (e) => {
  const act = e.target.closest('[data-act]')?.dataset.act;
  const container = e.target.closest('[data-status]');
  const statusId = container ? Number(container.dataset.status) : null;
  const taskEl = e.target.closest('[data-task]');
  const statuses = currentList()?.list.statuses ?? [];

  switch (act) {
    case 'create-list':
      return createList();
    case 'toggle-group':
      if (state.collapsedGroups.has(statusId)) state.collapsedGroups.delete(statusId);
      else state.collapsedGroups.add(statusId);
      return renderMain();
    case 'quick-add':
      if (state.collapsedGroups.delete(statusId)) {
        renderMain();
        return openQuickAdd($(`#content [data-status="${statusId}"]`));
      }
      return openQuickAdd(container);
    case 'add-status': {
      const name = await ask('Nuevo estado');
      if (!name) return;
      await api('POST', `/lists/${state.listId}/statuses`, { name, color: randomColor() });
      return refresh();
    }
    case 'edit-status': {
      const s = statuses.find((x) => x.id === statusId);
      const name = await ask('Renombrar estado', s.name);
      if (!name) return;
      await api('PATCH', `/statuses/${statusId}`, { name });
      return refresh();
    }
    case 'delete-status': {
      const s = statuses.find((x) => x.id === statusId);
      if (!(await confirmDelete(`¿Eliminar el estado «${s.name}»?`, 'Sus tareas pasarán al primer estado restante.'))) return;
      await api('DELETE', `/statuses/${statusId}`);
      return refresh();
    }
    case 'toggle-done': {
      const task = state.tasks.find((t) => t.id === Number(taskEl.dataset.task));
      await toggleDone(task, statuses);
      await reloadTasks();
      return loadDetail();
    }
  }
  if (taskEl) openTask(Number(taskEl.dataset.task));
});

// Arrastrar y soltar en el tablero
$('#content').addEventListener('dragstart', (e) => {
  const card = e.target.closest('.card');
  if (!card) return;
  dragId = Number(card.dataset.task);
  e.dataTransfer.effectAllowed = 'move';
  e.dataTransfer.setData('text/plain', String(dragId));
  requestAnimationFrame(() => card.classList.add('dragging'));
});

$('#content').addEventListener('dragend', () => {
  dragId = null;
  $$('.dragging').forEach((el) => el.classList.remove('dragging'));
  $$('.drop-marker').forEach((el) => el.remove());
});

$('#content').addEventListener('dragover', (e) => {
  const body = e.target.closest('.column')?.querySelector('.col-body');
  if (!body || dragId === null) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'move';
  const after = $$('.card:not(.dragging)', body).find((c) => {
    const r = c.getBoundingClientRect();
    return e.clientY < r.top + r.height / 2;
  });
  const marker = $('.drop-marker') ?? Object.assign(document.createElement('div'), { className: 'drop-marker' });
  if (after) body.insertBefore(marker, after); else body.appendChild(marker);
});

$('#content').addEventListener('drop', async (e) => {
  const body = e.target.closest('.column')?.querySelector('.col-body');
  if (!body || dragId === null) return;
  e.preventDefault();
  const id = dragId;
  const statusId = Number(body.dataset.drop);
  const marker = $('.drop-marker', body);
  const neighbor = (el, dir) => {
    let n = el?.[dir];
    while (n && (!n.classList.contains('card') || n.classList.contains('dragging'))) n = n[dir];
    return n;
  };
  const pos = (el) => state.tasks.find((t) => t.id === Number(el.dataset.task))?.position ?? 0;
  let position;
  if (marker) {
    const prev = neighbor(marker, 'previousElementSibling');
    const next = neighbor(marker, 'nextElementSibling');
    if (prev && next) position = (pos(prev) + pos(next)) / 2;
    else if (prev) position = pos(prev) + 1024;
    else if (next) position = pos(next) - 1024;
    else position = 1024;
    marker.remove();
  }
  // Actualización optimista
  const task = state.tasks.find((t) => t.id === id);
  if (task) {
    task.status_id = statusId;
    if (position !== undefined) task.position = position;
    renderMain();
  }
  try {
    await api('PATCH', `/tasks/${id}`, { status_id: statusId, position });
  } finally {
    await reloadTasks();
    if (state.openTaskId === id) loadDetail();
  }
});

// ---------- Eventos: modal de tarea ----------

$('#drawer').addEventListener('change', async (e) => {
  const field = e.target.dataset.field;
  if (!field || !state.detail) return;
  let value = e.target.value;
  if (['status_id', 'priority', 'list_id'].includes(field)) value = Number(value);
  if (field === 'due_date') value = value || null;
  if (field === 'tags') value = value.split(',').map((s) => s.trim()).filter(Boolean);
  if (field === 'title' && !value.trim()) { e.target.value = state.detail.title; return; }
  const updated = await api('PATCH', `/tasks/${state.detail.id}`, { [field]: value });
  await reloadTasks();
  // Estado y lista cambian colores/opciones: se vuelve a pintar el modal.
  if (field === 'status_id' || field === 'list_id') await loadDetail();
  else Object.assign(state.detail, updated);
});

$('#drawer').addEventListener('keydown', async (e) => {
  if (e.target.classList.contains('title-input') && e.key === 'Enter') {
    e.preventDefault();
    e.target.blur();
  }
  if (e.target.id === 'add-sub' && e.key === 'Enter' && e.target.value.trim()) {
    const title = e.target.value.trim();
    e.target.value = '';
    await api('POST', '/tasks', { parent_id: state.detail.id, title });
    await reloadTasks();
    await loadDetail();
    $('#add-sub')?.focus();
  }
  if (e.target.id === 'comment-input' && e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    sendComment();
  }
});

async function sendComment() {
  const input = $('#comment-input');
  const body = input?.value.trim();
  if (!body) return;
  await api('POST', `/tasks/${state.detail.id}/comments`, { body });
  input.value = '';
  await loadDetail();
}

$('#drawer').addEventListener('mousedown', (e) => {
  // Clic fuera del modal lo cierra.
  if (e.target.classList.contains('modal-backdrop')) closeDrawer();
});

$('#drawer').addEventListener('click', async (e) => {
  const act = e.target.closest('[data-act]')?.dataset.act;
  const t = state.detail;
  if (!act || !t) return;
  const subId = Number(e.target.closest('[data-sub]')?.dataset.sub);
  switch (act) {
    case 'close':
      return closeDrawer();
    case 'open-parent':
      return openTask(t.parent_id);
    case 'open-sub':
      return openTask(subId);
    case 'complete':
      await toggleDone(t, t.statuses);
      await reloadTasks();
      return loadDetail();
    case 'toggle-sub': {
      const sub = t.subtasks.find((s) => s.id === subId);
      await toggleDone(sub, t.statuses);
      await reloadTasks();
      return loadDetail();
    }
    case 'send-comment':
      return sendComment();
    case 'delete-task': {
      const extra = t.subtask_count ? ` y sus ${t.subtask_count} subtareas` : '';
      if (!(await confirmDelete('¿Eliminar tarea?', `Se borrará «${t.title}»${extra}.`))) return;
      await api('DELETE', `/tasks/${t.id}`);
      const parent = t.parent_id;
      closeDrawer();
      await reloadTasks();
      if (parent) openTask(parent);
    }
  }
});

document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || $('#dlg').open || !state.openTaskId) return;
  const a = document.activeElement;
  if (a && a.closest('#drawer') && a.matches('input, textarea, select')) a.blur();
  else closeDrawer();
});

// ---------- Sincronización (cambios hechos por agentes MCP u otras ventanas) ----------

async function poll() {
  try {
    const { rev } = await api('GET', '/rev', undefined, { quiet: true });
    if (rev !== state.rev) {
      const a = document.activeElement;
      const busy = $('#dlg').open || dragId !== null ||
        (a && a.id !== 'search' && a.matches('input, textarea, select'));
      if (!busy) {
        await refresh();
        state.rev = rev;
      }
    }
  } catch { /* servidor no disponible: reintenta */ }
  setTimeout(poll, 2000);
}

$$('[data-icon]').forEach((el) => { el.outerHTML = ic(el.dataset.icon, Number(el.dataset.size) || 16); });
poll();
