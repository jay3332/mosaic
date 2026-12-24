<script setup vapor>
import { shallowRef } from 'vue';
import { build } from '../../shared/data.js';

const make = (id, label) => ({ id, label: shallowRef(label) });
const rows = shallowRef([]);
const selected = shallowRef();

const run = () => rows.value = build(1000, make);
const runlots = () => rows.value = build(10000, make);
const add = () => rows.value = rows.value.concat(build(1000, make));
const update = () => {
  for (let i = 0, list = rows.value; i < list.length; i += 10) list[i].label.value += ' !!!';
};
const clear = () => rows.value = [];
const swap = () => {
  const next = rows.value.slice();
  if (next.length < 999) return;
  [next[1], next[998]] = [next[998], next[1]];
  rows.value = next;
};
const remove = id => rows.value = rows.value.filter(row => row.id !== id);
</script>

<template>
  <div class="container">
    <div class="jumbotron">
      <div class="row">
        <div class="col-md-6"><h1>Rows</h1></div>
        <div class="col-md-6">
          <div class="row">
            <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" id="run" @click="run">Create 1,000 rows</button></div>
            <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" id="runlots" @click="runlots">Create 10,000 rows</button></div>
            <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" id="add" @click="add">Append 1,000 rows</button></div>
            <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" id="update" @click="update">Update every 10th row</button></div>
            <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" id="clear" @click="clear">Clear</button></div>
            <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" id="swaprows" @click="swap">Swap Rows</button></div>
          </div>
        </div>
      </div>
    </div>
    <table class="table table-hover table-striped test-data"><tbody id="tbody">
      <tr v-for="row of rows" :key="row.id" :class="{ danger: row.id === selected }">
        <td class="col-md-1">{{ row.id }}</td>
        <td class="col-md-4"><a @click="selected = row.id">{{ row.label.value }}</a></td>
        <td class="col-md-1"><a @click="remove(row.id)"><span class="glyphicon glyphicon-remove" aria-hidden="true"></span></a></td>
        <td class="col-md-6"></td>
      </tr>
    </tbody></table>
  </div>
</template>
