// What the extension and the page in its panel say to each other. Both sides are built from here.

/** A place in a file of the program. */
export interface Place {
  /** The path of a file as the language server names it: `cards/row.mos`, or `widgets:button.mos`. */
  readonly file: string;
  /** From 1. */
  readonly line: number;
  /** UTF-16 units from the start of the text. */
  readonly from: number;
}

/** What somebody has chosen above the picture. */
export interface Chosen {
  readonly size?: 'phone' | 'tablet' | 'own';
  /** Width and height in px for `own`. */
  readonly own?: readonly [number, number];
  /** Without it, the colors are light or dark as those of the editor. */
  readonly colors?: 'light' | 'dark';
  readonly theme?: string;
  readonly locale?: string;
  /** What plays a service. */
  readonly with?: Readonly<Record<string, string>>;
  /** Values of properties, by the path of the component. */
  readonly props?: Readonly<Record<string, Readonly<Record<string, unknown>>>>;
  /** The list of what can be chosen is open. */
  readonly isOpen?: boolean;
}

/** Where the cursor was, for a panel that comes back after the editor was closed. */
export interface Spot {
  readonly uri: string;
  /** From 0. */
  readonly line: number;
  readonly character: number;
}

/** What a panel remembers when the editor is closed. */
export interface Kept {
  readonly spot: Spot;
  /** The component that the panel stays with, `null` for the app. Not there if it follows the cursor. */
  readonly stays?: string | null;
}

export type ToPage =
  | {
      readonly type: 'start';
      readonly chosen: Chosen;
      /** The panel stays with the first component that it shows. */
      readonly stays: boolean;
    }
  | {
      readonly type: 'files';
      /** Those that are new or different. */
      readonly files: readonly { readonly path: string; readonly text: string }[];
      /** Paths that aren't there any more. Without it, `files` are all there are. */
      readonly gone?: readonly string[] | undefined;
      /** What the module has to know about packages. */
      readonly packages?: unknown;
      /** The component that the cursor is in, or `null` for the app. */
      readonly component: string | null;
      /** The cursor came here by a click in this panel, which goes on with what it shows. */
      readonly isFromHere: boolean;
      readonly spot: Spot;
    }
  /** In place of `files`: why there is nothing to show. */
  | { readonly type: 'nothing'; readonly why: string };

export type ToExtension =
  /** The page is there, for the first time or again, and knows nothing. */
  | { readonly type: 'ready' }
  /** What the picture shows now. With `stays` it isn't that of the cursor, wherever that goes. */
  | { readonly type: 'shown'; readonly component: string | null; readonly stays: boolean }
  | { readonly type: 'choose'; readonly chosen: Chosen }
  | { readonly type: 'goto'; readonly place: Place };
