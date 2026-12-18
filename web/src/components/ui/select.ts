import type { Component } from 'vue'

/** Opción de un selector propio (SelectMenu). */
export interface SelectOption {
  value: string | number
  label: string
  color?: string
  icon?: Component
  group?: string
  hint?: string
  disabled?: boolean
}
