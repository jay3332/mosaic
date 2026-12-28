// What a page has from `mosaic run --target web`, and not when it is finished: it follows the source, and shows what is wrong with it.
{
  const own = document.currentScript.dataset;
  let seen = +own.version;
  let sheet;
  const show = text => {
    sheet?.remove();
    sheet = undefined;
    if (!text) return;
    sheet = document.createElement('div');
    const root = sheet.attachShadow({ mode: 'open' });
    root.innerHTML = `<style>
      :host { position: fixed; inset: 0; z-index: 2147483647; display: grid; place-items: end stretch; background: #0006 }
      section { max-height: 80vh; overflow: auto; padding: 20px 24px; background: #16161a; color: #ececf0; border-top: 3px solid #ff6369 }
      pre { margin: 0; font: 13px/1.5 ui-monospace, Menlo, Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere }
    </style><section role=alert tabindex=0><pre></pre></section>`;
    root.querySelector('pre').textContent = text;
    document.documentElement.append(sheet);
  };
  const changes = new EventSource('/.mosaic/changes');
  changes.onmessage = event => {
    const now = JSON.parse(event.data);
    if (now.run !== own.run || now.script > seen) {
      // The program writes down its state, and the changed one goes on with it.
      dispatchEvent(new Event('mosaic:leave'));
      return location.reload();
    }
    show(now.wrong);
    if (now.version > seen) {
      seen = now.version;
      for (const link of document.querySelectorAll('link[rel=stylesheet]')) {
        // The old one stays until the new one is there, so that nothing is without a style in between.
        const next = link.cloneNode();
        const at = new URL(link.href);
        at.search = '?' + now.version;
        next.href = at.href;
        next.onload = () => link.remove();
        link.after(next);
      }
    }
  };
}
