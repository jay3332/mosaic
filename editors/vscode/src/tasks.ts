import * as vscode from 'vscode';
import { mosaicProgram } from './server';

interface CommandDefinition extends vscode.TaskDefinition {
  readonly command: string;
  readonly arguments?: string[];
}

/** Offers `mosaic check` and `mosaic test` as tasks, whose problems are shown in the editor. */
export class CommandTasks implements vscode.TaskProvider {
  static readonly type = 'mosaic';

  provideTasks(): vscode.Task[] {
    const folders = vscode.workspace.workspaceFolders?.filter(f => f.uri.scheme === 'file') ?? [];
    return folders.flatMap(folder => [
      this.#task({ type: CommandTasks.type, command: 'check' }, folder, vscode.TaskGroup.Build),
      this.#task({ type: CommandTasks.type, command: 'test' }, folder, vscode.TaskGroup.Test),
    ]);
  }

  /** A task from tasks.json. It has to keep its definition to be recognized. */
  resolveTask(task: vscode.Task): vscode.Task | undefined {
    const definition = task.definition as CommandDefinition;
    if (typeof definition.command !== 'string') return undefined;
    return this.#task(definition, task.scope ?? vscode.TaskScope.Workspace, task.group);
  }

  #task(
    definition: CommandDefinition,
    scope: vscode.WorkspaceFolder | vscode.TaskScope,
    group: vscode.TaskGroup | undefined,
  ): vscode.Task {
    const words = [definition.command, ...(definition.arguments ?? [])];
    // A program that is missing gets the message of the terminal for that.
    const run = new vscode.ProcessExecution(mosaicProgram() ?? 'mosaic', words);
    const task = new vscode.Task(definition, scope, words.join(' '), 'mosaic', run, '$mosaic');
    if (group) task.group = group;
    return task;
  }
}
