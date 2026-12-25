export interface DebounceSettings {
  /** Calls at the beginning too. */
  leading?: boolean | undefined;
  maxWait?: number | undefined;
}
export interface Debounced<F extends (...args: any) => any> {
  (...args: Parameters<F>): ReturnType<F> | undefined;
  cancel(): void;
  flush(): ReturnType<F> | undefined;
}
/** Waits until nobody has called for `wait` milliseconds. */
export declare function debounce<F extends (...args: any) => any>(call: F, wait?: number, settings?: DebounceSettings): Debounced<F>;
