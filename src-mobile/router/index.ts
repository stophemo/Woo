import { createRouter, createWebHashHistory } from 'vue-router'
import Home from '../views/Home.vue'

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    {
      path: '/',
      name: 'home',
      component: Home,
    },
    {
      path: '/drafts',
      name: 'drafts',
      component: () => import('../views/Drafts.vue'),
    },
    {
      path: '/note/:id',
      name: 'note-editor',
      component: () => import('../views/Editor.vue'),
    },
    {
      path: '/search',
      name: 'search',
      component: () => import('../views/Search.vue'),
    },
    {
      path: '/trash',
      name: 'trash',
      component: () => import('../views/Trash.vue'),
    },
    {
      path: '/versions/:id',
      name: 'versions',
      component: () => import('../views/Versions.vue'),
    },
    {
      path: '/settings',
      name: 'settings',
      component: () => import('../views/Settings.vue'),
    },
    {
      path: '/sync-space',
      name: 'sync-space',
      component: () => import('../views/SyncSpace.vue'),
    },
    {
      path: '/markdown',
      name: 'markdown-vault',
      component: () => import('../views/Markdown.vue'),
    },
    {
      path: '/font',
      name: 'font-settings',
      component: () => import('../views/FontSettings.vue'),
    },
  ],
})

export default router
