import { reactive } from 'vue'

export interface DialogState {
  open: boolean
  title: string
  message: string
  /** `null` = diálogo de confirmación (sin campo de texto). */
  value: string | null
  okLabel: string
  danger: boolean
  resolve: ((v: string | boolean | null) => void) | null
}

export const dialogState = reactive<DialogState>({
  open: false,
  title: '',
  message: '',
  value: null,
  okLabel: 'Aceptar',
  danger: false,
  resolve: null,
})

function show(opts: Partial<DialogState>): Promise<string | boolean | null> {
  // Si había uno abierto, se cancela.
  dialogState.resolve?.(dialogState.value === null ? false : null)
  return new Promise((resolve) => {
    Object.assign(dialogState, {
      title: '',
      message: '',
      value: null,
      okLabel: 'Aceptar',
      danger: false,
      ...opts,
      open: true,
      resolve,
    })
  })
}

/** Pide un texto. Devuelve `null` si se cancela o queda vacío. */
export async function ask(title: string, value = ''): Promise<string | null> {
  return (await show({ title, value })) as string | null
}

/** Confirmación de borrado. */
export async function confirmDelete(title: string, message: string): Promise<boolean> {
  return (await show({ title, message, okLabel: 'Eliminar', danger: true })) as boolean
}

export function closeDialog(accepted: boolean, text?: string) {
  const { resolve, value } = dialogState
  dialogState.open = false
  dialogState.resolve = null
  if (!resolve) return
  if (value === null) resolve(accepted)
  else resolve(accepted && text?.trim() ? text.trim() : null)
}
