import * as vscode from 'vscode';
import { CloseAction, ErrorAction, LanguageClient, State } from 'vscode-languageclient/node';
import { findProgram, surroundings } from './program';

/** The program that `mosaic.path` names, or nothing if there is none. */
export function mosaicProgram(): string | undefined {
  const setting = vscode.workspace.getConfiguration('mosaic').get('path', 'mosaic');
  return findProgram(setting, surroundings(firstFolder()));
}

/** The folder that is open, or the first of several. */
export function firstFolder(): string | undefined {
  return vscode.workspace.workspaceFolders?.find(f => f.uri.scheme === 'file')?.uri.fsPath;
}

/** `mosaic lsp`, kept running while the extension is. */
export class Server implements vscode.Disposable {
  /** The server that runs or is about to, for {@link running}. */
  #client: LanguageClient | undefined;
  /** Starting and stopping happen one after the other. */
  #queue: Promise<void> = Promise.resolve();
  /** The value of `mosaic.path` that has been complained about, so that it happens once. */
  #complained: string | undefined;
  readonly #output: vscode.LogOutputChannel;
  readonly #status = vscode.languages.createLanguageStatusItem('mosaic.server', { language: 'mosaic' });
  readonly #started = new vscode.EventEmitter<void>();
  readonly #subscriptions: vscode.Disposable;

  /** The server is ready, for the first time or again. */
  readonly onStarted = this.#started.event;

  constructor(output: vscode.LogOutputChannel) {
    this.#output = output;
    this.#status.name = 'Mosaic language server';
    this.#subscriptions = vscode.Disposable.from(
      this.#status,
      this.#started,
      vscode.workspace.onDidChangeConfiguration(change => {
        if (change.affectsConfiguration('mosaic.path') || change.affectsConfiguration('mosaic.server')) {
          void this.restart();
        }
      }),
      // Trust decides whether the folder may name the program.
      vscode.workspace.onDidGrantWorkspaceTrust(() => this.restart()),
    );
  }

  /** The server once it is ready. Nothing when there is none, which has been explained in the editor by then. */
  async running(): Promise<LanguageClient | undefined> {
    await this.#queue;
    return this.#client?.state === State.Running ? this.#client : undefined;
  }

  /** Starts the server, after stopping the one that runs. */
  restart(): Promise<void> {
    this.#queue = this.#queue.then(async () => {
      await this.#stop();
      await this.#start();
    });
    return this.#queue;
  }

  stop(): Promise<void> {
    this.#queue = this.#queue.then(() => this.#stop());
    return this.#queue;
  }

  dispose(): void {
    this.#subscriptions.dispose();
    void this.stop();
  }

  async #stop(): Promise<void> {
    const client = this.#client;
    this.#client = undefined;
    try {
      await client?.dispose();
    } catch (error) {
      // It didn't start, or is gone already.
      this.#output.debug(`Stopping the language server: ${String(error)}`);
    }
  }

  async #start(): Promise<void> {
    const settings = vscode.workspace.getConfiguration('mosaic');
    if (!settings.get('server.enabled', true)) {
      this.#show('Off', vscode.LanguageStatusSeverity.Information, 'mosaic.server.enabled is off');
      return;
    }
    const program = mosaicProgram();
    if (!program) {
      this.#missing(settings.get('path', 'mosaic'));
      return;
    }
    this.#output.info(`Starting ${program} lsp`);
    let ran = false;
    let ends: number[] = [];
    const client = new QuietClient(
      'mosaic',
      'Mosaic',
      { command: program, args: ['lsp'] },
      {
        documentSelector: [
          { scheme: 'file', language: 'mosaic' },
          { scheme: 'untitled', language: 'mosaic' },
          // The standard library, whose texts the server gives.
          { scheme: 'mosaic-std', language: 'mosaic' },
        ],
        outputChannel: this.#output,
        // The message for this is below.
        initializationFailedHandler: () => false,
        errorHandler: {
          error: (_error, _message, count) => ({
            action: count !== undefined && count <= 3 ? ErrorAction.Continue : ErrorAction.Shutdown,
            handled: true,
          }),
          closed: () => {
            // One that never ran won't do it the next time.
            if (!ran) return { action: CloseAction.DoNotRestart, handled: true };
            const now = Date.now();
            ends = [...ends.filter(end => now - end < 180_000), now];
            if (ends.length < 5) return { action: CloseAction.Restart, handled: true };
            this.#failed(program, `The Mosaic language server ended ${ends.length} times in a short time.`);
            return { action: CloseAction.DoNotRestart, handled: true };
          },
        },
        synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher('**/{*.mos,*.mosaic,mosaic.toml,languages/*.toml}') },
      },
    );
    this.#client = client;
    client.onDidChangeState(({ newState }) => {
      if (this.#client !== client) return;
      if (newState === State.Running) {
        ran = true;
        this.#complained = undefined;
        const version = client.initializeResult?.serverInfo?.version;
        this.#show(version ? `Mosaic ${version}` : 'Running', vscode.LanguageStatusSeverity.Information, program);
        this.#started.fire();
      } else {
        const text = newState === State.Starting ? 'Starting' : 'Stopped';
        this.#show(text, vscode.LanguageStatusSeverity.Information, program);
        this.#status.busy = newState === State.Starting;
      }
    });
    try {
      await client.start();
    } catch (error) {
      this.#output.error(`${program} lsp did not start: ${String(error)}`);
      this.#show('Did not start', vscode.LanguageStatusSeverity.Error, program);
      this.#failed(program, `The Mosaic language server did not start (${program} lsp).`);
    }
  }

  #failed(program: string, message: string): void {
    this.#complain(program, message, { 'Show Output': () => this.#output.show(), 'Open Settings': openSettings });
  }

  #missing(setting: string): void {
    this.#output.warn(`No program called ${setting}`);
    this.#show('Not installed', vscode.LanguageStatusSeverity.Warning, `There is no program called ${setting}`);
    this.#complain(
      setting,
      `Mosaic could not find the program "${setting}". Colors and snippets work without it. ` +
        'For problems, completion and the preview, install it or say where it is.',
      { 'Choose File…': chooseProgram, 'Open Settings': openSettings },
    );
  }

  /** Shows a message with buttons, unless the same thing has been said. */
  #complain(about: string, message: string, actions: Record<string, () => unknown>): void {
    if (this.#complained === about) return;
    this.#complained = about;
    void vscode.window.showWarningMessage(message, ...Object.keys(actions)).then(choice => choice && actions[choice]?.());
  }

  #show(text: string, severity: vscode.LanguageStatusSeverity, detail: string): void {
    this.#status.text = text;
    this.#status.severity = severity;
    this.#status.detail = detail;
    this.#status.busy = false;
    this.#status.command = severity === vscode.LanguageStatusSeverity.Information
      ? { command: 'mosaic.restartServer', title: 'Restart' }
      : { command: 'workbench.action.openSettings', title: 'Settings', arguments: ['mosaic.path'] };
  }
}

/** Writes what goes wrong into the output, without a message about each step. What matters to people is said above. */
class QuietClient extends LanguageClient {
  override error(message: string, data?: unknown): void {
    super.error(message, data, false);
  }
}

function openSettings(): Thenable<unknown> {
  return vscode.commands.executeCommand('workbench.action.openSettings', 'mosaic.path');
}

async function chooseProgram(): Promise<void> {
  const files = await vscode.window.showOpenDialog({ title: 'The mosaic program', openLabel: 'Use' });
  if (!files?.[0]) return;
  await vscode.workspace.getConfiguration('mosaic').update('path', files[0].fsPath, vscode.ConfigurationTarget.Global);
}
