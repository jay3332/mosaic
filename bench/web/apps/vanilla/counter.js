const text = document.getElementById('count').firstChild;
const less = document.getElementById('less');
let count = 0;

function add(by) {
  text.data = count += by;
  less.disabled = !count;
}

less.onclick = () => add(-1);
document.getElementById('more').onclick = () => add(1);
