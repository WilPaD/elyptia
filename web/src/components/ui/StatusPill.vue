<script setup lang="ts">
defineProps<{ name: string; color: string; small?: boolean }>()
</script>

<template>
  <span class="pill" :class="{ small }" :style="{ '--c': color }">{{ name }}</span>
</template>
