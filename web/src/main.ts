import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { router } from './router'
import { setupPwa } from './composables/pwa'
import { migrateLegacyStorage } from './lib/legacyStorage'
import './styles.css'
import './styles-advanced.css'
import './redesign.css'

// Ya mismo: el service worker se registra en el evento «load», que no espera a la migración.
setupPwa()
// Antes de montar la app: las preferencias y los datos sin conexión guardados con el nombre anterior.
migrateLegacyStorage().finally(() => {
  createApp(App).use(createPinia()).use(router).mount('#app')
})
