// Panel de introducción: se muestra una vez por usuario (se recuerda en el servidor, así no se
// repite en otro dispositivo) y se puede volver a abrir desde la paleta o los ajustes.
import { ref } from 'vue'
import { api } from '@/lib/api'

export const onboardingOpen = ref(false)

export function openOnboarding() {
  onboardingOpen.value = true
}

/** Lo abre si el usuario aún no lo ha visto. */
export async function maybeShowOnboarding() {
  try {
    const s = await api.settings()
    if (!s.onboarding_done) onboardingOpen.value = true
  } catch {
    // Sin conexión: se intentará en el próximo inicio.
  }
}

/** Cierra y recuerda que ya se vio (al terminar o al saltarlo). */
export async function finishOnboarding() {
  onboardingOpen.value = false
  try {
    await api.updateSettings({ onboarding_done: true })
  } catch {
    // Si falla, volverá a aparecer la próxima vez; no es grave.
  }
}
