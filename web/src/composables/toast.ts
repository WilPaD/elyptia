import { ref } from 'vue'

export const toastMessage = ref<string | null>(null)
let timer: ReturnType<typeof setTimeout> | undefined

export function toast(message: string) {
  toastMessage.value = message
  clearTimeout(timer)
  timer = setTimeout(() => (toastMessage.value = null), 3500)
}

/** Ejecuta una acción y muestra el error, si lo hay, como aviso. */
export async function guard<T>(fn: () => Promise<T>): Promise<T | undefined> {
  try {
    return await fn()
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e))
    return undefined
  }
}
