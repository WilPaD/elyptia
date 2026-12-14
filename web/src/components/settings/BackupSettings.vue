<script setup lang="ts">
import { Download } from '@lucide/vue'
import { api } from '@/lib/api'
</script>

<template>
  <section class="card-section">
    <h2>Copia de seguridad</h2>
    <p class="muted">
      Descarga una copia completa y consistente de la base de datos (todas las cuentas, espacios, tareas y
      comentarios), aunque el servidor esté en uso. Guárdala en un lugar seguro: contiene todos tus datos.
    </p>
    <a class="primary" :href="api.backupUrl" download><Download :size="14" />Descargar copia</a>

    <h3>Restaurar</h3>
    <ol class="muted steps">
      <li>Detén el servidor o la app de escritorio.</li>
      <li>Sustituye el archivo de la base de datos por la copia (renómbrala a <code>elyptia.db</code>).</li>
      <li>Borra <code>elyptia.db-wal</code> y <code>elyptia.db-shm</code> si existen, y vuelve a arrancar.</li>
    </ol>
    <p class="hint">
      Desde la terminal del servidor también puedes hacer copias programadas:
      <code>elyptia-server backup /ruta/elyptia-$(date +%F).db</code>
    </p>
  </section>
</template>
