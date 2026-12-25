import { randomBytes } from 'node:crypto';
import * as vscode from 'vscode';
import { ErrorCodes, NotificationType0, RequestType, ResponseError } from 'vscode-languageclient/node';
import type { Position, TextDocumentIdentifier } from 'vscode-languageclient/node';
import { Feed } from './feed';
import type { Program } from './feed';
import type { Chosen, Kept, Place, Spot, ToExtension, ToPage } from './messages';
import { page } from './page';
import type { Server } from './server';

interface PreviewParams {
  readonly textDocument: TextDocumentIdentifier;
  /** The cursor, which chooses among the components of the file. */
  readonly position: Position;
  /** The revision of the last answer, so that this one only has what is different. */
  readonly have?: number | undefined;
}

/** Nothing means that the file has nothing to show. */
const previewRequest = new RequestType<PreviewParams, Program | null, void>('mosaic/preview');
/** A file that a preview may need has changed on the disk. */
const previewChanged = new NotificationType0('mosaic/previewChanged');

const VIEW = 'mosaic.preview';
/** Where the choices are kept, for this folder. */
const CHOSEN = 'mosaic.preview.chosen';

/** The panels that show programs while they are written. Nothing is loaded for them before there is one. */
export class Previews implements vscode.Disposable, vscode.WebviewPanelSerializer<Kept> {
  readonly #context: vscode.ExtensionContext;
  readonly #server: Server;
  readonly #panels = new Set<Panel>();
  readonly #subscriptions: vscode.Disposable;
  #notifications: vscode.Disposable | undefined;

  constructor(context: vscode.ExtensionContext, server: Server) {
    this.#context = context;
    this.#server = server;
    const moved = (editor: vscode.TextEditor | undefined) => {
      if (editor?.document.languageId === 'mosaic') this.#each(panel => panel.follow(spotOf(editor), editor.viewColumn));
    };
    this.#subscriptions = vscode.Disposable.from(
      vscode.window.registerWebviewPanelSerializer(VIEW, this),
      vscode.window.onDidChangeActiveTextEditor(moved),
      vscode.window.onDidChangeTextEditorSelection(({ textEditor }) => {
        if (textEditor === vscode.window.activeTextEditor) moved(textEditor);
      }),
      // The server knows which files matter, and has nothing new to say about the others.
      vscode.workspace.onDidChangeTextDocument(({ document, contentChanges }) => {
        if (contentChanges.length && isPart(document)) this.#each(panel => panel.refresh());
      }),
      // What wasn't saved is gone.
      vscode.workspace.onDidCloseTextDocument(document => {
        if (isPart(document)) this.#each(panel => panel.refresh());
      }),
      server.onStarted(() => void this.#started()),
    );
  }

  /** Shows a file, or else the one in the active editor, in the panel that follows the cursor. */
  open(uri: vscode.Uri | undefined): void {
    const spot = this.#spot(uri);
    if (!spot) return;
    for (const panel of this.#panels) {
      if (!panel.stays) return panel.reveal(spot);
    }
    this.#create(spot, false);
  }

  /** Shows the component that the cursor is in, in a panel of its own that stays with it. */
  openAnother(uri: vscode.Uri | undefined): void {
    const spot = this.#spot(uri);
    if (spot) this.#create(spot, true);
  }

  /** Panels that were there when the editor was closed. */
  async deserializeWebviewPanel(webview: vscode.WebviewPanel, kept: Kept | undefined): Promise<void> {
    const editor = vscode.window.activeTextEditor;
    const spot = kept?.spot ?? (editor?.document.languageId === 'mosaic' ? spotOf(editor) : undefined);
    if (spot) this.#add(webview, spot, kept?.stays !== undefined);
    // It was closed before it had shown anything.
    else webview.dispose();
  }

  dispose(): void {
    this.#subscriptions.dispose();
    this.#notifications?.dispose();
    this.#each(panel => panel.dispose());
  }

  #each(act: (panel: Panel) => void): void {
    for (const panel of this.#panels) act(panel);
  }

  #spot(uri: vscode.Uri | undefined): Spot | undefined {
    const active = vscode.window.activeTextEditor;
    const editor = uri
      ? vscode.window.visibleTextEditors.find(e => e.document.uri.toString() === uri.toString())
      : active?.document.languageId === 'mosaic' ? active : undefined;
    if (editor) return spotOf(editor);
    if (uri) return { uri: uri.toString(), line: 0, character: 0 };
    void vscode.window.showInformationMessage('Open a Mosaic file to see its preview.');
    return undefined;
  }

  #create(spot: Spot, stays: boolean): void {
    const webview = vscode.window.createWebviewPanel(
      VIEW,
      'Preview',
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      // The program keeps its state behind another tab.
      { retainContextWhenHidden: true },
    );
    this.#add(webview, spot, stays);
  }

  #add(webview: vscode.WebviewPanel, spot: Spot, stays: boolean): void {
    const panel = new Panel(webview, this.#context, (at, have) => this.#ask(at, have), spot, stays);
    this.#panels.add(panel);
    webview.onDidDispose(() => this.#panels.delete(panel));
  }

  /** The server is new, and has never heard of the panels. */
  async #started(): Promise<void> {
    this.#each(panel => panel.restart());
    const client = await this.#server.running();
    this.#notifications?.dispose();
    this.#notifications = client?.onNotification(previewChanged, () => this.#each(panel => panel.refresh()));
  }

  async #ask({ uri, line, character }: Spot, have: number | undefined): Promise<Program | null> {
    const client = await this.#server.running();
    if (!client) {
      throw new Error('The preview needs the mosaic program, which isn’t running. “Mosaic: Show Output” says why.');
    }
    try {
      return await client.sendRequest(previewRequest, {
        textDocument: { uri: client.code2ProtocolConverter.asUri(vscode.Uri.parse(uri)) },
        position: { line, character },
        have,
      });
    } catch (error) {
      if (!(error instanceof ResponseError)) throw error;
      throw new Error(error.code === ErrorCodes.MethodNotFound
        ? 'This version of mosaic is too old for the preview. Install a newer one.'
        : `mosaic could not say what to show: ${error.message}`);
    }
  }
}

class Panel implements vscode.Disposable {
  readonly #webview: vscode.WebviewPanel;
  readonly #context: vscode.ExtensionContext;
  readonly #feed: Feed;
  #spot: Spot;
  #stays: boolean;
  /** The page is there and listens. */
  #isReady = false;
  /** Something has changed while the panel couldn't be seen. */
  #isBehind = false;
  /** Where the source is. */
  #column: vscode.ViewColumn | undefined;

  constructor(
    webview: vscode.WebviewPanel,
    context: vscode.ExtensionContext,
    ask: (spot: Spot, have: number | undefined) => Promise<Program | null>,
    spot: Spot,
    stays: boolean,
  ) {
    this.#webview = webview;
    this.#context = context;
    this.#spot = spot;
    this.#stays = stays;
    this.#column = vscode.window.activeTextEditor?.viewColumn;
    this.#feed = new Feed(ask, message => this.#tell(message), ({ uri }) => `${nameOf(uri)} has nothing to show.`);
    const folder = vscode.Uri.joinPath(context.extensionUri, 'dist');
    webview.iconPath = vscode.Uri.joinPath(context.extensionUri, 'assets', 'icon.png');
    webview.webview.options = { enableScripts: true, localResourceRoots: [folder] };
    webview.webview.onDidReceiveMessage((message: ToExtension) => this.#hear(message));
    webview.onDidChangeViewState(() => {
      if (webview.visible && this.#isBehind) this.refresh();
    });
    const address = (name: string) => webview.webview.asWebviewUri(vscode.Uri.joinPath(folder, name)).toString();
    webview.webview.html = page(
      { script: address('panel.js'), style: address('panel.css'), module: address('show.wasm'), all: webview.webview.cspSource },
      randomBytes(16).toString('base64url'),
    );
  }

  /** Whether it shows the same component wherever the cursor is. */
  get stays(): boolean {
    return this.#stays;
  }

  /** The cursor is there now. */
  follow(spot: Spot, column: vscode.ViewColumn | undefined): void {
    this.#column = column;
    if (this.#stays) return;
    this.#spot = spot;
    this.refresh();
  }

  /** Something may be different. What can't be seen waits until somebody looks. */
  refresh(): void {
    this.#isBehind = !this.#isReady || !this.#webview.visible;
    if (!this.#isBehind) this.#feed.want(this.#spot);
  }

  /** The server knows nothing of what this panel has. */
  restart(): void {
    this.#feed.forget();
    this.refresh();
  }

  reveal(spot: Spot): void {
    this.#webview.reveal(undefined, true);
    this.follow(spot, this.#column);
  }

  dispose(): void {
    this.#webview.dispose();
  }

  #tell(message: ToPage): void {
    void this.#webview.webview.postMessage(message);
  }

  #hear(message: ToExtension): void {
    switch (message.type) {
      case 'ready':
        this.#isReady = true;
        this.#tell({ type: 'start', chosen: this.#context.workspaceState.get<Chosen>(CHOSEN, {}), stays: this.#stays });
        this.restart();
        break;
      case 'shown': {
        const name = message.component?.split('.').at(-1) ?? this.#feed.package ?? nameOf(this.#spot.uri);
        this.#webview.title = `Preview ${name}`;
        const follows = this.#stays && !message.stays;
        this.#stays = message.stays;
        const editor = vscode.window.visibleTextEditors.find(e => e.viewColumn === this.#column);
        if (follows && editor?.document.languageId === 'mosaic') this.follow(spotOf(editor), this.#column);
        break;
      }
      case 'choose':
        void this.#context.workspaceState.update(CHOSEN, message.chosen);
        break;
      case 'goto':
        void this.#goto(message.place);
        break;
    }
  }

  async #goto({ file, line, from }: Place): Promise<void> {
    const uri = this.#feed.uri(file);
    if (uri === undefined) return;
    const document = await vscode.workspace.openTextDocument(vscode.Uri.parse(uri));
    // Somebody may have typed since then.
    const position = from <= document.getText().length ? document.positionAt(from) : new vscode.Position(line - 1, 0);
    if (!this.#stays) {
      this.#spot = { uri: document.uri.toString(), line: position.line, character: position.character };
      this.#feed.arrive(this.#spot);
    }
    const open = vscode.window.visibleTextEditors.find(e => e.document === document);
    await vscode.window.showTextDocument(document, {
      viewColumn: open?.viewColumn ?? this.#column ?? vscode.ViewColumn.One,
      selection: new vscode.Range(position, position),
    });
  }
}

/** Whether a program can change with this text: a source, or something about the package, such as its translations. */
function isPart(document: vscode.TextDocument): boolean {
  return document.languageId === 'mosaic' || document.uri.path.endsWith('.toml');
}

function spotOf({ document, selection }: vscode.TextEditor): Spot {
  const { line, character } = selection.active;
  return { uri: document.uri.toString(), line, character };
}

function nameOf(uri: string): string {
  return vscode.Uri.parse(uri).path.split('/').at(-1) ?? '';
}
