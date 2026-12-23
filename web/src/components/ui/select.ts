import type { Component } from 'vue'

/** Opción de un selector propio (SelectMenu). */
export interface SelectOption {
  value: string | number | null | undefined
  label: string
  /** Texto alternativo en el botón cuando la opción está elegida (el menú mantiene `label`). */
  triggerLabel?: string
  color?: string
  icon?: Component
  group?: string
  hint?: string
  disabled?: boolean
}
