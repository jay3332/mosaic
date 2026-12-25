import * as vscode from 'vscode';
import { Agents } from './agents';
import { Preview } from './preview';
import { Server } from './server';
import { CommandTasks } from './tasks';

let server: Server | undefined;

export function activate(context: vscode.ExtensionContext): void {
  const output = vscode.window.createOutputChannel('Mosaic', { log: true });
  const running = (server = new Server(output));
  const preview = new Preview(running, vscode.Uri.joinPath(context.extensionUri, 'assets', 'icon.png'));
  context.subscriptions.push(
    output,
    running,
    preview,
    new Agents(context.extensionPath),
    vscode.commands.registerCommand('mosaic.openPreview', (uri?: vscode.Uri) => preview.open(uri)),
    vscode.commands.registerCommand('mosaic.restartServer', () => running.restart()),
    vscode.commands.registerCommand('mosaic.showOutput', () => output.show()),
    vscode.tasks.registerTaskProvider(CommandTasks.type, new CommandTasks()),
  );
  void running.restart();
}

/** Lets the server end in an orderly way before the editor closes. */
export function deactivate(): Promise<void> | undefined {
  return server?.stop();
}
