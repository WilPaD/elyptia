// Panel flotante para selectores y etiquetas: se coloca junto a su botón, dentro del viewport,
// y se cierra con Escape, clic fuera o al hacer scroll fuera de él.
import { nextTick, onBeforeUnmount, ref, watch, type Ref } from 'vue'

interface FloatingOptions {
  minWidth?: number
  gap?: number
  /** Selector de paneles anidados cuyos clics/scroll no deben cerrar este panel. */
  ignore?: string
}

export function useFloatingMenu(
  open: Ref<boolean>,
  trigger: Ref<HTMLElement | null>,
  panel: Ref<HTMLElement | null>,
  opts: FloatingOptions = {},
) {
  const style = ref<Record<string, string>>({})
  const gap = opts.gap ?? 6
  let bound = false

  function place() {
    const t = trigger.value
    if (!t) return
    const r = t.getBoundingClientRect()
    const margin = 8
    const minW = opts.minWidth ?? 210
    const maxW = Math.max(200, window.innerWidth - margin * 2)
    const width = Math.min(Math.max(r.width, minW), maxW)
    let left = r.left
    if (left + width > window.innerWidth - margin) left = r.right - width
    left = Math.max(margin, Math.min(left, window.innerWidth - margin - width))
    const height = panel.value?.offsetHeight ?? 0
    const below = window.innerHeight - r.bottom - gap - margin
    const above = r.top - gap - margin
    const openAbove = height > 0 && below < height && above > below
    const top = openAbove ? Math.max(margin, r.top - gap - height) : r.bottom + gap
    const maxHeight = Math.max(120, openAbove ? above : below)
    style.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(top)}px`,
      width: `${Math.round(width)}px`,
      maxHeight: `${Math.round(maxHeight)}px`,
    }
  }

  function isInIgnored(target: EventTarget | null): boolean {
    return !!opts.ignore && target instanceof Element && !!target.closest(opts.ignore)
  }
  function onPointer(e: MouseEvent) {
    const node = e.target as Node | null
    if (node && (trigger.value?.contains(node) || panel.value?.contains(node))) return
    if (isInIgnored(e.target)) return
    open.value = false
  }
  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !open.value) return
    if (isInIgnored(e.target)) return
    e.preventDefault()
    e.stopPropagation()
    open.value = false
    trigger.value?.focus()
  }
  function onResize() {
    if (open.value) open.value = false
  }
  function onScroll(e: Event) {
    if (!open.value) return
    const target = e.target
    if (target instanceof Node && panel.value?.contains(target)) return
    if (isInIgnored(target as EventTarget | null)) return
    open.value = false
  }
  function bind() {
    if (bound || !open.value) return
    bound = true
    document.addEventListener('mousedown', onPointer, true)
    document.addEventListener('keydown', onKey, true)
    window.addEventListener('resize', onResize)
    window.addEventListener('scroll', onScroll, true)
  }
  function unbind() {
    if (!bound) return
    bound = false
    document.removeEventListener('mousedown', onPointer, true)
    document.removeEventListener('keydown', onKey, true)
    window.removeEventListener('resize', onResize)
    window.removeEventListener('scroll', onScroll, true)
  }

  watch(open, async (isOpen) => {
    if (isOpen) {
      await nextTick()
      place()
      window.setTimeout(bind, 0)
    } else {
      unbind()
    }
  })
  watch([trigger, panel], async () => {
    if (!open.value) return
    await nextTick()
    place()
  })
  onBeforeUnmount(unbind)

  return { style, place }
}
