// Puente mínimo con la app de escritorio (Tauri). En el navegador todo esto es inactivo.

export interface DesktopWindowHandle {
  label: string
  minimize(): Promise<void>
  toggleMaximize(): Promise<void>
  isMaximized(): Promise<boolean>
  close(): Promise<void>
  startResizeDragging(direction: string): Promise<void>
}

export interface DesktopState {
  quitOnClose: boolean
  trayIcon: 'auto' | 'light' | 'dark'
  mode: string | null
}

/** Tauri inyecta `__TAURI__` en todas las páginas cuando la app corre como escritorio. */
export function isDesktop(): boolean {
  if (typeof window === 'undefined') return false
  return Boolean((window as unknown as { __TAURI__?: unknown }).__TAURI__)
}

/** Ventana principal de escritorio; `null` en el navegador o en la ventana de captura rápida. */
export function mainDesktopWindow(): DesktopWindowHandle | null {
  if (!isDesktop()) return null
  const tauri = (window as unknown as { __TAURI__?: { window?: { getCurrentWindow?: () => DesktopWindowHandle } } }).__TAURI__
  const win = tauri?.window?.getCurrentWindow?.()
  return win && win.label === 'main' ? win : null
}

export async function desktopInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const tauri = (window as unknown as { __TAURI__?: { core?: { invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<T> } } }).__TAURI__
  if (!tauri?.core?.invoke) throw new Error('No disponible fuera de la app de escritorio')
  return tauri.core.invoke(cmd, args)
}
