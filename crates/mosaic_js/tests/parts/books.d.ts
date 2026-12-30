// `mosaic build` has written this.

/** `<books-review>` */
export interface BooksReview extends HTMLElement {
  /** `string` */
  title: string;
  /** `int` */
  stars?: number;
  addEventListener<K extends keyof BooksReviewEventMap>(type: K, listener: (this: BooksReview, event: BooksReviewEventMap[K]) => void, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof BooksReviewEventMap>(type: K, listener: (this: BooksReview, event: BooksReviewEventMap[K]) => void, options?: boolean | EventListenerOptions): void;
  removeEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | EventListenerOptions): void;
}

export interface BooksReviewEventMap extends Omit<HTMLElementEventMap, "rate" | "error"> {
  "rate": CustomEvent<number>;
  /** The program has stopped, and what is shown stays as it is. */
  error: CustomEvent<{ code: string; message: string }>;
}

/** `<book-list>` */
export interface BookList extends HTMLElement {
  /** `List<Book>` */
  books?: readonly Book[];
  /** `bool` */
  isNew?: boolean;
  /** `Size` */
  size?: "small" | "large";
  /** `Share` */
  share?: number;
  /** `Duration`, in milliseconds */
  wait?: number;
  /** `int64` */
  copies?: bigint;
  /** `string?` */
  note?: string | null;
  /** `Set<string>` */
  tags?: ReadonlySet<string>;
  /** `Map<string, float>` */
  prices?: ReadonlyMap<string, number>;
  /** `(int, string)` */
  place?: readonly [number, string];
  /** `int` */
  count?: number;
  addEventListener<K extends keyof BookListEventMap>(type: K, listener: (this: BookList, event: BookListEventMap[K]) => void, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof BookListEventMap>(type: K, listener: (this: BookList, event: BookListEventMap[K]) => void, options?: boolean | EventListenerOptions): void;
  removeEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | EventListenerOptions): void;
}

export interface BookListEventMap extends Omit<HTMLElementEventMap, "choose" | "click" | "play-all" | "tell" | "error"> {
  "choose": CustomEvent<{ book: Book; at: number; }>;
  "click": CustomEvent<null>;
  "play-all": CustomEvent<null>;
  "tell": CustomEvent<string | null>;
  /** The program has stopped, and what is shown stays as it is. */
  error: CustomEvent<{ code: string; message: string }>;
}

/** `<books-note>` */
export interface BooksNote extends HTMLElement {
  addEventListener<K extends keyof BooksNoteEventMap>(type: K, listener: (this: BooksNote, event: BooksNoteEventMap[K]) => void, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof BooksNoteEventMap>(type: K, listener: (this: BooksNote, event: BooksNoteEventMap[K]) => void, options?: boolean | EventListenerOptions): void;
  removeEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | EventListenerOptions): void;
}

export interface BooksNoteEventMap extends Omit<HTMLElementEventMap, "error"> {
  /** The program has stopped, and what is shown stays as it is. */
  error: CustomEvent<{ code: string; message: string }>;
}

/** `<books-pick>` */
export interface BooksPick extends HTMLElement {
  /** `int` */
  at?: number;
  addEventListener<K extends keyof BooksPickEventMap>(type: K, listener: (this: BooksPick, event: BooksPickEventMap[K]) => void, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof BooksPickEventMap>(type: K, listener: (this: BooksPick, event: BooksPickEventMap[K]) => void, options?: boolean | EventListenerOptions): void;
  removeEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | EventListenerOptions): void;
}

export interface BooksPickEventMap extends Omit<HTMLElementEventMap, "error"> {
  /** The program has stopped, and what is shown stays as it is. */
  error: CustomEvent<{ code: string; message: string }>;
}

/** `<books-inside>` */
export interface BooksInside extends HTMLElement {
  addEventListener<K extends keyof BooksInsideEventMap>(type: K, listener: (this: BooksInside, event: BooksInsideEventMap[K]) => void, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof BooksInsideEventMap>(type: K, listener: (this: BooksInside, event: BooksInsideEventMap[K]) => void, options?: boolean | EventListenerOptions): void;
  removeEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | EventListenerOptions): void;
}

export interface BooksInsideEventMap extends Omit<HTMLElementEventMap, "error"> {
  /** The program has stopped, and what is shown stays as it is. */
  error: CustomEvent<{ code: string; message: string }>;
}

export interface Book {
  readonly name: string;
  readonly pages?: number | null;
}

declare global {
  interface HTMLElementTagNameMap {
    "books-review": BooksReview;
    "book-list": BookList;
    "books-note": BooksNote;
    "books-pick": BooksPick;
    "books-inside": BooksInside;
  }
}
