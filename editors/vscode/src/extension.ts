import * as vscode from 'vscode';
import { Agents } from './agents';
import { Previews } from './preview';
import { Server } from './server';
import { CommandTasks } from './tasks';

let server: Server | undefined;

export function activate(context: vscode.ExtensionContext): void {
  const output = vscode.window.createOutputChannel('Mosaic', { log: true });
  const running = (server = new Server(output));
  const previews = new Previews(context, running);
  context.subscriptions.push(
    output,
    running,
    previews,
    new Agents(context.extensionPath),
    vscode.commands.registerCommand('mosaic.openPreview', (uri?: vscode.Uri) => previews.open(uri)),
    vscode.commands.registerCommand('mosaic.openAnotherPreview', (uri?: vscode.Uri) => previews.openAnother(uri)),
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
