/** The page in the panel: nothing but a frame with the preview, which the server renders. */
export function page(url: string, nonce: string): string {
  const origin = new URL(url).origin;
  return document(
    `<iframe src="${escape(url)}" title="Preview" allow="clipboard-read; clipboard-write; fullscreen"></iframe>`,
    nonce,
    `frame-src ${origin};`,
  );
}

/** The page when there is nothing to show. */
export function message(text: string, nonce: string): string {
  return document(`<p>${escape(text)}</p>`, nonce, '');
}

function document(body: string, nonce: string, policy: string): string {
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}'; ${policy}">
<style nonce="${nonce}">
  html, body { height: 100%; margin: 0; padding: 0; }
  iframe { display: block; width: 100%; height: 100%; border: 0; background: white; }
  p { margin: 0; padding: 24px; color: var(--vscode-descriptionForeground); }
</style>
</head>
<body>${body}</body>
</html>
`;
}

function escape(text: string): string {
  return text.replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);
}
