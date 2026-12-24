import { randomBytes } from 'node:crypto';
import * as vscode from 'vscode';
import { ErrorCodes, RequestType, ResponseError } from 'vscode-languageclient/node';
import type { Position, TextDocumentIdentifier } from 'vscode-languageclient/node';
import { message, page } from './page';
import type { Server } from './server';

/** Asks for the address of a page that shows a file while it is edited. */
interface PreviewParams {
  readonly textDocument: TextDocumentIdentifier;
  /** The cursor, which chooses among the components of the file. */
  readonly position: Position;
}

interface PreviewResult {
  /** A page on this computer, such as `http://127.0.0.1:4100/preview/1`. */
  readonly url: string;
}

/** Nothing means that the file has nothing to show. */
const previewRequest = new RequestType<PreviewParams, PreviewResult | null, void>('mosaic/preview');

/** The panel beside the editor that shows the file being edited. */
export class Preview implements vscode.Disposable {
  #panel: vscode.WebviewPanel | undefined;
  /** What the panel shows. */
  #uri: vscode.Uri | undefined;
  /** Counts requests, so that a late answer doesn't replace a newer one. */
  #requests = 0;
  readonly #server: Server;
  readonly #subscriptions: vscode.Disposable;

  readonly #icon: vscode.Uri;

  constructor(server: Server, icon: vscode.Uri) {
    this.#server = server;
    this.#icon = icon;
    // A server that starts anew has other addresses.
    this.#subscriptions = server.onStarted(() => {
      if (this.#panel) void this.#refresh();
    });
  }

  /** Shows a file, or else the one in the active editor. */
  async open(uri: vscode.Uri | undefined): Promise<void> {
    const target = uri ?? activeMosaicFile();
    if (!target) {
      void vscode.window.showInformationMessage('Open a Mosaic file to see its preview.');
      return;
    }
    this.#uri = target;
    if (this.#panel) {
      this.#panel.reveal(undefined, true);
    } else {
      this.#panel = vscode.window.createWebviewPanel(
        'mosaic.preview',
        'Preview',
        { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
        { enableScripts: true, retainContextWhenHidden: true },
      );
      this.#panel.iconPath = this.#icon;
      this.#panel.onDidDispose(() => {
        this.#panel = undefined;
        this.#requests++;
      });
    }
    await this.#refresh();
  }

  dispose(): void {
    this.#subscriptions.dispose();
    this.#panel?.dispose();
  }

  async #refresh(): Promise<void> {
    const panel = this.#panel;
    const uri = this.#uri;
    if (!panel || !uri) return;
    const request = ++this.#requests;
    const name = vscode.workspace.asRelativePath(uri).split('/').at(-1) ?? '';
    panel.title = `Preview ${name}`;
    const nonce = randomBytes(16).toString('base64url');
    let html: string;
    try {
      const url = await this.#ask(uri);
      html = url === undefined ? message(`${name} has no component to show.`, nonce) : page(url, nonce);
    } catch (error) {
      html = message(error instanceof Error ? error.message : String(error), nonce);
    }
    if (request === this.#requests) panel.webview.html = html;
  }

  /** The address of the preview, as this editor reaches it. */
  async #ask(uri: vscode.Uri): Promise<string | undefined> {
    const client = await this.#server.running();
    if (!client) {
      throw new Error('The preview needs the mosaic program, which isn’t running. See “Mosaic: Show Output”.');
    }
    const editor = vscode.window.visibleTextEditors.find(e => e.document.uri.toString() === uri.toString());
    const position = editor?.selection.active ?? new vscode.Position(0, 0);
    try {
      const result = await client.sendRequest(previewRequest, {
        textDocument: { uri: client.code2ProtocolConverter.asUri(uri) },
        position: client.code2ProtocolConverter.asPosition(position),
      });
      return result ? await reachable(new URL(result.url)) : undefined;
    } catch (error) {
      if (!(error instanceof ResponseError)) throw error;
      throw new Error(error.code === ErrorCodes.MethodNotFound
        ? 'This version of mosaic has no preview. Install a newer one.'
        : `mosaic could not make the preview: ${error.message}`);
    }
  }
}

/**
 * The server may be on the other end of a connection, or the editor in a browser. Then another address leads to its
 * port. Only the origin goes through `Uri`, which doesn't keep queries as they are.
 */
async function reachable(url: URL): Promise<string> {
  const origin = await vscode.env.asExternalUri(vscode.Uri.parse(url.origin, true));
  return origin.toString(true).replace(/\/$/, '') + url.pathname + url.search + url.hash;
}

function activeMosaicFile(): vscode.Uri | undefined {
  const document = vscode.window.activeTextEditor?.document;
  return document?.languageId === 'mosaic' ? document.uri : undefined;
}
