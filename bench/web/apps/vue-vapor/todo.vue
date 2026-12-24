<script setup vapor>
import { computed, ref, shallowRef } from 'vue';
import Item from './Item.vue';

const filters = { all: () => true, open: item => !item.done, done: item => item.done };
let lastId = 0;

const items = ref([]);
const filter = shallowRef('all');
const draft = shallowRef('');
const shown = computed(() => items.value.filter(filters[filter.value]));
const open = computed(() => items.value.filter(filters.open).length);

const submit = () => {
  const text = draft.value.trim();
  if (!text) return;
  items.value.push({ id: ++lastId, text, done: false });
  draft.value = '';
};
const remove = id => items.value = items.value.filter(item => item.id !== id);
const show = [['all', 'All'], ['open', 'Open'], ['done', 'Done']];
</script>

<template>
  <main class="todo">
    <h1>To do</h1>
    <form id="form" @submit.prevent="submit">
      <input id="new" placeholder="What needs doing?" aria-label="New item" autocomplete="off" v-model="draft">
      <button id="add" :disabled="!draft.trim()">Add</button>
    </form>
    <div id="filters">
      <button v-for="[name, title] of show" :key="name" type="button" :id="`show-${name}`" :aria-pressed="filter === name" @click="filter = name">{{ title }}</button>
    </div>
    <p id="left">{{ open }} left</p>
    <ul id="list"><Item v-for="item of shown" :key="item.id" :item="item" @remove="remove(item.id)" /></ul>
    <p v-if="!shown.length" id="empty">Nothing here</p>
    <button v-if="open < items.length" type="button" id="clear-done" @click="items = items.filter(filters.open)">Clear done</button>
  </main>
</template>
