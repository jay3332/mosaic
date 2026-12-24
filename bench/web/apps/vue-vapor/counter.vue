<script setup vapor>
import { ref } from 'vue';

const count = ref(0);
</script>

<template>
  <main class="counter">
    <p id="count" aria-live="polite">{{ count }}</p>
    <div class="buttons">
      <button type="button" id="less" :disabled="count === 0" @click="count--">Less</button>
      <button type="button" id="more" @click="count++">More</button>
    </div>
  </main>
</template>
