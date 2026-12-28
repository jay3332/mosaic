import { join } from 'node:path';
import * as vscode from 'vscode';
import { firstFolder, mosaicProgram } from './server';

/** What only Cursor has, by its documentation of December 2026. Extensions for VS Code don't reach the agent in it. */
interface Cursor {
  readonly plugins?: { registerPath(path: string): void; unregisterPath(path: string): void };
  readonly mcp?: {
    registerServer(server: { name: string; server: { command: string; args: string[]; env: Record<string, string> } }): void;
    unregisterServer(name: string): void;
  };
}

const NAME = 'mosaic';

/**
 * Offers `mosaic mcp` to the agent in the editor, so that nobody has to write a file for it. The guides are in `agents/`,
 * where package.json names them.
 */
export class Agents implements vscode.Disposable {
  readonly #changed = new vscode.EventEmitter<void>();
  readonly #subscriptions: vscode.Disposable[];
  readonly #cursor = (vscode as { cursor?: Cursor }).cursor;
  #isRegistered = false;

  constructor(extension: string) {
    const change = () => {
      this.#changed.fire();
      this.#tellCursor();
    };
    this.#subscriptions = [
      this.#changed,
      vscode.lm.registerMcpServerDefinitionProvider(NAME, {
        onDidChangeMcpServerDefinitions: this.#changed.event,
        provideMcpServerDefinitions: () => {
          const server = served();
          return server ? [new vscode.McpStdioServerDefinition('Mosaic', server.command, server.args)] : [];
        },
      }),
      vscode.workspace.onDidChangeConfiguration(event => {
        if (event.affectsConfiguration('mosaic.path') || event.affectsConfiguration('mosaic.agents')) change();
      }),
      vscode.workspace.onDidChangeWorkspaceFolders(change),
      // Trust decides whether the folder may name the program.
      vscode.workspace.onDidGrantWorkspaceTrust(change),
    ];
    const plugins = this.#cursor?.plugins;
    if (plugins) {
      const folder = join(extension, 'agents');
      plugins.registerPath(folder);
      this.#subscriptions.push({ dispose: () => plugins.unregisterPath(folder) });
    }
    this.#tellCursor();
  }

  dispose(): void {
    if (this.#isRegistered) this.#cursor?.mcp?.unregisterServer(NAME);
    vscode.Disposable.from(...this.#subscriptions).dispose();
  }

  #tellCursor(): void {
    const mcp = this.#cursor?.mcp;
    if (!mcp) return;
    if (this.#isRegistered) mcp.unregisterServer(NAME);
    const server = served();
    this.#isRegistered = server !== undefined;
    if (server) mcp.registerServer({ name: NAME, server: { ...server, env: {} } });
  }
}

/** The program with the folder that it serves, or nothing without one of them. */
function served(): { command: string; args: string[] } | undefined {
  if (!vscode.workspace.getConfiguration('mosaic').get('agents.enabled', true)) return undefined;
  const [command, folder] = [mosaicProgram(), firstFolder()];
  return command && folder ? { command, args: ['mcp', folder] } : undefined;
}
