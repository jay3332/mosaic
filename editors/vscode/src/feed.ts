import type { Spot, ToPage } from './messages';

/** What the language server says to `mosaic/preview`: the files of the package, and which component the cursor is in. */
export interface Program {
  readonly revision: number;
  readonly package: string | null;
  readonly packages?: unknown;
  readonly files: readonly { readonly path: string; readonly uri: string; readonly text: string }[];
  readonly gone?: readonly string[];
  readonly component: string | null;
}

/** Asks the language server. `have` is the revision of the last answer, and nothing if all files are needed. */
export type Ask = (spot: Spot, have: number | undefined) => Promise<Program | null>;

/**
 * Keeps a panel up to date: one question at a time, and of those that came meanwhile only the newest. No answer is left
 * out, because each one has only what is different from the one before.
 */
export class Feed {
  readonly #ask: Ask;
  readonly #tell: (message: ToPage) => void;
  readonly #nothing: (spot: Spot) => string;
  /** Not asked yet. */
  #next: Spot | undefined;
  #isAsking = false;
  /** Grows when the answers from before are of no use any more. */
  #age = 0;
  #have: number | undefined;
  readonly #uris = new Map<string, string>();
  #package: string | null = null;
  /** A click in the panel has moved the cursor, into this component as soon as that is known. Until it is in another one. */
  #arrival: { component?: string | null } | undefined;

  /**
   * @param nothing The sentence for a file that has nothing to show.
   */
  constructor(ask: Ask, tell: (message: ToPage) => void, nothing: (spot: Spot) => string) {
    this.#ask = ask;
    this.#tell = tell;
    this.#nothing = nothing;
  }

  /** Something may be different: a text, or where the cursor is. */
  want(spot: Spot): void {
    this.#next = spot;
    if (!this.#isAsking) void this.#go();
  }

  /** The page or the server is another one and knows nothing: the next answer has to have everything. */
  forget(): void {
    this.#age++;
    this.#have = undefined;
    this.#uris.clear();
  }

  /** The name of the package that is shown, if it has one. */
  get package(): string | null {
    return this.#package;
  }

  /** The address of a file that the page knows by its path. */
  uri(path: string): string | undefined {
    return this.#uris.get(path);
  }

  /** A click in the panel moves the cursor to this place, which is no reason to show something else. */
  arrive(spot: Spot): void {
    this.#arrival = {};
    this.want(spot);
  }

  async #go(): Promise<void> {
    this.#isAsking = true;
    for (let spot; (spot = this.#next); ) {
      this.#next = undefined;
      const age = this.#age;
      const arrival = this.#arrival;
      try {
        const program = await this.#ask(spot, this.#have);
        if (age === this.#age) this.#answer(spot, program, arrival);
      } catch (error) {
        if (age === this.#age) this.#tell({ type: 'nothing', why: error instanceof Error ? error.message : String(error) });
      }
    }
    this.#isAsking = false;
  }

  /** @param arrival What it was when the question was asked. */
  #answer(spot: Spot, program: Program | null, arrival: object | undefined): void {
    if (!program) return this.#tell({ type: 'nothing', why: this.#nothing(spot) });
    const { revision, files, gone, packages, component } = program;
    this.#have = revision;
    this.#package = program.package;
    if (!gone) this.#uris.clear();
    for (const path of gone ?? []) this.#uris.delete(path);
    for (const { path, uri } of files) this.#uris.set(path, uri);
    this.#tell({
      type: 'files',
      files: files.map(({ path, text }) => ({ path, text })),
      gone,
      packages,
      component,
      isFromHere: this.#isFromHere(component, arrival === this.#arrival),
      spot,
    });
  }

  #isFromHere(component: string | null, isAskedAfter: boolean): boolean {
    const arrival = this.#arrival;
    if (!arrival) return false;
    if (isAskedAfter && arrival.component === undefined) arrival.component = component;
    if (arrival.component === undefined || arrival.component === component) return true;
    this.#arrival = undefined;
    return false;
  }
}
