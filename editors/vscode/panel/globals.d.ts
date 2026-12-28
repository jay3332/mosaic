/** What the editor gives to the page of a panel. It can be asked for once. */
declare function acquireVsCodeApi(): {
  postMessage(message: import('../src/messages').ToExtension): void;
  getState(): import('../src/messages').Kept | undefined;
  setState(state: import('../src/messages').Kept): void;
};

/** `playground/compiler/player.js` as one text without imports. `esbuild.mjs` puts it there. */
declare module 'thread:player' {
  const text: string;
  export default text;
}
