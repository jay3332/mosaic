import { createSignal } from 'solid-js';

export default function App() {
  const [count, setCount] = createSignal(0);
  return (
    <main class="counter">
      <p id="count" aria-live="polite">{count()}</p>
      <div class="buttons">
        <button type="button" id="less" disabled={count() === 0} onClick={() => setCount(count => count - 1)}>Less</button>
        <button type="button" id="more" onClick={() => setCount(count => count + 1)}>More</button>
      </div>
    </main>
  );
}
