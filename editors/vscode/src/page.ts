/** Where the page gets its files from, as addresses that the panel can load. */
export interface Sources {
  readonly script: string;
  readonly style: string;
  /** `show.wasm`. */
  readonly module: string;
  /** What the editor calls all addresses of the extension: `webview.cspSource`. */
  readonly all: string;
}

/**
 * The page in the panel. Nothing of a program is in it: `panel/main.ts` puts that there, and only ever as text.
 *
 * Its rules allow one script, one style, the module, and threads out of the script itself. Pages of extensions can't begin
 * threads from files.
 */
export function page({ script, style, module, all }: Sources, nonce: string): string {
  const rules = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}' 'wasm-unsafe-eval'`,
    `style-src 'nonce-${nonce}'`,
    `connect-src ${all}`,
    'worker-src blob:',
  ];
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<meta http-equiv="Content-Security-Policy" content="${escape(rules.join('; '))}">
<title>Mosaic</title>
<link rel="stylesheet" nonce="${nonce}" href="${escape(style)}">
</head>
<body data-module="${escape(module)}">
<header>
  <div class="group" id="which" hidden>
    <select id="component" aria-label="What is shown"></select>
    <button id="stay" type="button" aria-pressed="false" title="Stay with this one instead of following the cursor">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M9.5 1.5l5 5M10.5 2.5L7 6l-3.5.5 6 6L10 9l3.5-3.5M6.5 9.5l-5 5"/></svg>
    </button>
  </div>
  <div class="group" id="how">
    <select id="size" aria-label="Size">
      <option value="">Full</option>
      <option value="phone">Phone</option>
      <option value="tablet">Tablet</option>
      <option value="own">Own size</option>
    </select>
    <span id="own" hidden><input id="wide" type="number" min="1" max="9999" aria-label="Width in px"> × <input id="high" type="number" min="1" max="9999" aria-label="Height in px"></span>
    <output id="zoom" for="size"></output>
    <select id="colors" aria-label="Colors">
      <option value="">As the editor</option>
      <option value="light">Light</option>
      <option value="dark">Dark</option>
    </select>
    <button id="more" type="button" aria-expanded="false" aria-controls="choices" title="Properties, theme and language" hidden>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.5 4.5h7m4 0h2m-13 7h2m4 0h7"/><circle cx="10.5" cy="4.5" r="2"/><circle cx="5.5" cy="11.5" r="2"/></svg>
    </button>
  </div>
</header>
<form id="choices" hidden></form>
<main id="view">
  <div id="window"></div>
  <div id="mark" hidden></div>
  <p id="empty"></p>
  <div id="over"></div>
</main>
<footer>
  <p id="around" hidden></p>
  <details id="printed" hidden><summary><span></span></summary><ol tabindex="0" aria-label="What the program prints"></ol></details>
</footer>
<script type="module" nonce="${nonce}" src="${escape(script)}"></script>
</body>
</html>
`;
}

function escape(text: string): string {
  return text.replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);
}
