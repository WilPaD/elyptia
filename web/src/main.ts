import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { router } from './router'
import { setupPwa } from './composables/pwa'
import './styles.css'
import './styles-advanced.css'

createApp(App).use(createPinia()).use(router).mount('#app')
setupPwa()
