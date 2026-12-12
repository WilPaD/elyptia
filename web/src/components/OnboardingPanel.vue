<script setup lang="ts">
// Introducción para quien usa Orbita por primera vez: cinco pasos cortos con lo esencial.
import { computed, nextTick, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import {
  ArrowLeft,
  ArrowRight,
  Bell,
  Bot,
  CalendarDays,
  ChartGantt,
  FileText,
  Folder,
  Inbox,
  LayoutDashboard,
  LayoutTemplate,
  List,
  ListChecks,
  Rocket,
  SquareCheck,
  SquareKanban,
  Table2,
  Zap,
} from '@lucide/vue'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import { finishOnboarding } from '@/composables/onboarding'
import { openPalette } from '@/composables/palette'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'

const router = useRouter()
const prefs = usePrefs()
const session = useSession()
const el = ref<HTMLDialogElement | null>(null)
const primary = ref<HTMLButtonElement | null>(null)

const STEPS = ['bienvenida', 'vistas', 'mas', 'agentes', 'avisos'] as const
const step = ref(0)
const last = computed(() => step.value === STEPS.length - 1)
const firstName = computed(() => session.user?.name.split(' ')[0] ?? '')

onMounted(() => {
  el.value?.showModal()
  primary.value?.focus()
})

async function go(i: number) {
  step.value = Math.max(0, Math.min(STEPS.length - 1, i))
  await nextTick()
  primary.value?.focus()
}

/** Cierra y, opcionalmente, hace algo después. El evento `close` del diálogo (también con Esc o
 *  el gesto de volver) recuerda que ya se vio. */
function close(then?: () => void) {
  el.value?.close()
  then?.()
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'ArrowRight') void go(step.value + 1)
  else if (e.key === 'ArrowLeft') void go(step.value - 1)
}

const VIEWS = [
  { icon: List, label: 'Lista' },
  { icon: SquareKanban, label: 'Tablero' },
  { icon: Table2, label: 'Tabla' },
  { icon: CalendarDays, label: 'Calendario' },
  { icon: ChartGantt, label: 'Gantt' },
]

const EXTRAS = [
  { icon: FileText, label: 'Docs', text: 'Notas y especificaciones; menciona tareas con @' },
  { icon: LayoutDashboard, label: 'Paneles', text: 'Gráficos del avance de cada espacio' },
  { icon: Rocket, label: 'Sprints', text: 'Periodos con puntos y burndown' },
  { icon: Zap, label: 'Automatizaciones', text: '«Cuando pase esto, haz aquello»' },
  { icon: LayoutTemplate, label: 'Plantillas', text: 'Reutiliza tareas y listas enteras' },
]
</script>

<template>
  <dialog ref="el" class="onboarding" aria-labelledby="ob-title" @close="finishOnboarding" @keydown="onKey">
    <div :key="step" class="ob-step">
      <!-- 1. Bienvenida -->
      <template v-if="STEPS[step] === 'bienvenida'">
        <div class="ob-art ob-tree" aria-hidden="true">
          <img :src="prefs.theme === 'dark' ? markDark : markLight" alt="" class="ob-logo" />
          <div class="ob-tree-rows">
            <span style="--d: 0"><span class="ob-badge">P</span>Espacio <em>Personal</em></span>
            <span style="--d: 1"><Folder :size="14" />Carpeta <em>Clientes</em></span>
            <span style="--d: 2"><List :size="14" />Lista <em>Acme</em></span>
            <span style="--d: 3"><SquareCheck :size="14" />Tarea <em>Enviar propuesta</em></span>
            <span style="--d: 4"><ListChecks :size="14" />Subtareas</span>
          </div>
        </div>
        <h1 id="ob-title">Te damos la bienvenida a Orbita{{ firstName ? `, ${firstName}` : '' }}</h1>
        <p>
          Tus proyectos se organizan en <strong>espacios</strong>, que contienen <strong>carpetas</strong> y
          <strong>listas</strong>. Cada lista tiene sus tareas, con estados, responsables, fechas, prioridad y subtareas.
        </p>
        <p class="muted">Crea espacios, carpetas y listas con el botón <strong>+</strong> de la barra lateral.</p>
      </template>

      <!-- 2. Vistas y paleta -->
      <template v-else-if="STEPS[step] === 'vistas'">
        <div class="ob-art ob-views" aria-hidden="true">
          <span v-for="(v, i) in VIEWS" :key="v.label" class="ob-tile" :style="{ '--d': i }"><component :is="v.icon" :size="20" />{{ v.label }}</span>
        </div>
        <h1 id="ob-title">Mira el trabajo como prefieras</h1>
        <p>
          Cada lista se ve como <strong>lista, tablero, tabla, calendario o Gantt</strong>. Filtra, ordena, agrupa y guarda la
          combinación como una vista propia. Arrastra tarjetas y barras para cambiar estados y fechas.
        </p>
        <p>
          Pulsa <kbd>Ctrl</kbd> <kbd>K</kbd> en cualquier momento para buscar, saltar a una lista o crear una tarea con una sola línea:
        </p>
        <code class="ob-example">Revisar contrato vence:viernes !alta #legal @yo</code>
      </template>

      <!-- 3. Más que tareas -->
      <template v-else-if="STEPS[step] === 'mas'">
        <ul class="ob-art ob-extras" aria-hidden="true">
          <li v-for="(x, i) in EXTRAS" :key="x.label" :style="{ '--d': i }">
            <component :is="x.icon" :size="18" /><strong>{{ x.label }}</strong><span>{{ x.text }}</span>
          </li>
        </ul>
        <h1 id="ob-title">Más que una lista de tareas</h1>
        <p>
          Cada espacio tiene su página <strong>«Panel, sprints y más»</strong> en la barra lateral, con docs, paneles, sprints,
          automatizaciones y plantillas.
        </p>
      </template>

      <!-- 4. Agentes -->
      <template v-else-if="STEPS[step] === 'agentes'">
        <div class="ob-art ob-agent" aria-hidden="true">
          <div class="ob-event" style="--d: 0"><Bot :size="16" /><span><strong>{{ firstName || 'Tú' }}</strong> <span class="via">vía Claude Code</span> creó la tarea «Corregir login»</span></div>
          <div class="ob-event" style="--d: 1"><Bot :size="16" /><span><strong>{{ firstName || 'Tú' }}</strong> <span class="via">vía Claude Code</span> comentó: «Listo, PR #42»</span></div>
          <div class="ob-event" style="--d: 2"><Bot :size="16" /><span><strong>{{ firstName || 'Tú' }}</strong> <span class="via">vía Claude Code</span> completó la tarea</span></div>
        </div>
        <h1 id="ob-title">Trabaja junto a tus agentes</h1>
        <p>
          Conecta Claude Code, OpenCode o Codex mediante <strong>MCP</strong>: pueden leer y crear tareas, comentar, registrar
          tiempo y escribir docs. Todo lo que hacen queda firmado («vía Claude Code») y te llega a la bandeja.
        </p>
        <p class="muted">Crea un token para cada agente en Ajustes › Agentes; te da el comando listo para copiar.</p>
      </template>

      <!-- 5. Avisos y escritorio -->
      <template v-else>
        <div class="ob-art ob-alerts" aria-hidden="true">
          <div class="ob-notif" style="--d: 0"><Bell :size="16" /><span><strong>Pagar impuestos</strong><br /><span class="muted">Vence hoy</span></span></div>
          <div class="ob-notif" style="--d: 1"><Inbox :size="16" /><span><strong>Bandeja</strong><br /><span class="muted">3 sin leer</span></span></div>
        </div>
        <h1 id="ob-title">Que no se te pase nada</h1>
        <p>
          Pon <strong>recordatorios</strong> en cualquier tarea. Llegan a tu bandeja y, si quieres, al móvil por ntfy o Telegram
          (Ajustes › Notificaciones).
        </p>
        <p v-if="session.local">
          En la app de escritorio llegan como notificaciones del sistema. Para apuntar algo sin abrir Orbita, usa la
          <strong>captura rápida</strong>: <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Espacio</kbd> o el comando
          <code>orbita-desktop --capture</code> en un atajo de tu sistema.
        </p>
        <p v-else class="muted">También puedes activar los avisos del navegador en Ajustes › Notificaciones.</p>
      </template>
    </div>

    <footer class="ob-footer">
      <nav class="ob-dots" aria-label="Pasos de la introducción">
        <button
          v-for="(_, i) in STEPS"
          :key="i"
          type="button"
          class="ob-dot"
          :class="{ on: i === step }"
          :aria-label="`Paso ${i + 1} de ${STEPS.length}`"
          :aria-current="i === step ? 'step' : undefined"
          @click="go(i)"
        />
      </nav>
      <div class="spacer" />
      <button v-if="!last" type="button" class="link ob-skip" @click="close()">Saltar</button>
      <button v-if="step > 0" type="button" class="ghost" @click="go(step - 1)"><ArrowLeft :size="14" />Atrás</button>
      <template v-if="STEPS[step] === 'agentes'">
        <button type="button" class="ghost" @click="close(() => router.push({ name: 'settings', params: { section: 'agents' } }))">
          <Bot :size="14" />Conectar un agente
        </button>
      </template>
      <template v-if="last">
        <button type="button" class="ghost" @click="close(() => openPalette())">Crear mi primera tarea</button>
        <button ref="primary" type="button" class="primary" @click="close()">Empezar</button>
      </template>
      <button v-else ref="primary" type="button" class="primary" @click="go(step + 1)">Siguiente<ArrowRight :size="14" /></button>
    </footer>
  </dialog>
</template>
