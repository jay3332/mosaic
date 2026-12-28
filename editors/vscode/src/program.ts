import { accessSync, constants, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { delimiter, isAbsolute, join, resolve } from 'node:path';

/** What {@link findProgram} looks at. */
export interface Surroundings {
  /** The folder that is open. */
  readonly folder?: string | undefined;
  readonly home: string;
  readonly path: string;
  readonly windows: boolean;
}

export function surroundings(folder: string | undefined): Surroundings {
  return { folder, home: homedir(), path: process.env.PATH ?? '', windows: process.platform === 'win32' };
}

/**
 * The file that `mosaic.path` stands for: a path, or a name that is looked up like in a terminal. Editors that aren't
 * started from a terminal may not know its `PATH`, so the folders into which `tools/install.sh`, `install.ps1` and Cargo
 * put programs are tried as well.
 */
export function findProgram(setting: string, around: Surroundings): string | undefined {
  const name = setting.trim()
    .replace(/^~(?=$|[/\\])/, () => around.home)
    .replaceAll('${workspaceFolder}', () => around.folder ?? '')
    || 'mosaic';
  const isPath = around.windows ? /[/\\]/.test(name) : name.includes('/');
  const installed = around.windows ? ['AppData', 'Local', 'Programs', 'mosaic'] : ['.local', 'bin'];
  const places = isPath
    ? [isAbsolute(name) ? name : resolve(around.folder ?? around.home, name)]
    : [
        ...around.path.split(delimiter).filter(isAbsolute),
        join(around.home, ...installed),
        join(around.home, '.cargo', 'bin'),
      ].map(p => join(p, name));
  return places
    .flatMap(p => (around.windows && !/\.exe$/i.test(p) ? [`${p}.exe`] : [p]))
    .find(isProgram);
}

function isProgram(path: string): boolean {
  try {
    accessSync(path, constants.X_OK);
    return statSync(path).isFile();
  } catch {
    return false;
  }
}
