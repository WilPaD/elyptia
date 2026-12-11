import { ref } from 'vue'

export type ToastKind = 'info' | 'error'

export const toastMessage = ref<string | null>(null)
export const toastKind = ref<ToastKind>('info')
let timer: ReturnType<typeof setTimeout> | undefined

export function toast(message: string, kind: ToastKind = 'info') {
  toastMessage.value = message
  toastKind.value = kind
  clearTimeout(timer)
  timer = setTimeout(() => (toastMessage.value = null), 3500)
}

/** Ejecuta una acción y muestra el error, si lo hay, como aviso. */
export async function guard<T>(fn: () => Promise<T>): Promise<T | undefined> {
  try {
    return await fn()
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), 'error')
    return undefined
  }
}
