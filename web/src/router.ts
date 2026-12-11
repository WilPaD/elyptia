import { createRouter, createWebHistory } from 'vue-router'
import MainView from '@/views/MainView.vue'

// La tarea abierta va en la query (`?task=12`) para que el enlace se pueda compartir.
export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'home', component: MainView },
    { path: '/l/:listId(\\d+)/:view(list|board)?', name: 'list', component: MainView },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})
