<script>
  let count = $state(0);
</script>

<main class="counter">
  <p id="count" aria-live="polite">{count}</p>
  <div class="buttons">
    <button type="button" id="less" disabled={count === 0} onclick={() => count--}>Less</button>
    <button type="button" id="more" onclick={() => count++}>More</button>
  </div>
</main>
