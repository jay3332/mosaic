export function debounce(call, wait = 0) {
  let timer;
  const it = (...args) => { clearTimeout(timer); timer = setTimeout(() => call(...args), wait); };
  it.cancel = () => clearTimeout(timer);
  it.flush = () => call();
  return it;
}
