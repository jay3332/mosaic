<script setup vapor>
import { nextTick, shallowRef, useTemplateRef } from 'vue';

const props = defineProps(['item']);
const emit = defineEmits(['remove']);
const editing = shallowRef(false);
const editor = useTemplateRef('editor');

const edit = () => {
  editing.value = true;
  nextTick(() => editor.value.focus());
};
const commit = event => {
  const text = event.target.value.trim();
  editing.value = false;
  if (text) props.item.text = text;
  else emit('remove');
};
</script>

<template>
  <li :class="item.done ? 'item done' : 'item'">
    <input v-if="editing" ref="editor" class="editor" aria-label="Edit item" :value="item.text" @keydown.enter="commit" @keydown.escape="editing = false" @blur="editing = false">
    <template v-else>
      <label>
        <input type="checkbox" class="toggle" v-model="item.done">
        <span class="text">{{ item.text }}</span>
      </label>
      <button type="button" class="edit" @click="edit">Edit</button>
      <button type="button" class="delete" @click="emit('remove')">Delete</button>
    </template>
  </li>
</template>
