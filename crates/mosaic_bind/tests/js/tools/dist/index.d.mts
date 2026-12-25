import { Many, ListOf } from './shared.mjs';
import { Part } from './parts.mjs';
export { debounce, type DebounceSettings } from './debounce.mjs';
export { chunk as inPieces, default as chunk } from './chunk.mjs';
export * as texts from './texts.mjs';
export * from './schema.mjs';

/** The parts that `keep` says yes to. */
export declare function filter<T>(values: ListOf<T> | null | undefined, keep: (value: T, index: number) => unknown): T[];
export declare function sum(values: ListOf<number>): number;
/** Each value once. */
export declare function uniq<T>(values: ListOf<T>): T[];
export declare function sortBy<T>(values: ListOf<T>, ...by: Many<(value: T) => unknown>[]): T[];
export declare function zip<A, B>(a: A[], b: B[]): [A, B][];
export declare function groupBy<T>(values: T[], by: (value: T) => string): Record<string, T[]>;
export declare function range(start: number, end?: number, step?: number): number[];
export declare function pick<T extends object, K extends keyof T>(from: T, ...keys: Many<K>[]): Pick<T, K>;
export declare function get(from: any, path: string | readonly (string | number)[], other?: any): any;
export declare function isEmpty(value?: any): boolean;
/** @throws {RangeError} without a value */
export declare function first<T>(values: T[]): T;
export declare function parse<T extends boolean = false>(text: string, both?: T): T extends true ? { value: number; rest: string } : number;
export declare function memoize<F extends (...args: any[]) => any>(call: F): F & { cache: Map<string, any> };
export declare function once<F extends () => any>(call: F): F;
/** An identifier with `size` signs. */
export declare function identifier<Kind extends string>(size?: number): Kind;
export declare function random(bytes: number): Uint8Array;
export declare function random(target: Uint8Array): Uint8Array;
export declare function fill(text: string, buffer: Uint8Array, offset?: number): Uint8Array;
export declare function fill(text: string, buffer?: undefined, offset?: number): string;
export declare function transact<T = undefined>(work: (store: Store) => T | PromiseLike<T>): Promise<T>;
export declare function clean(text: string, settings?: CleanSettings & { asNode?: false }): string;
export declare function clean(text: string, settings: CleanSettings & { asNode: true }): Node;
/** @internal */
export declare function secret(): void;
/** Made for the types only. */
export declare function missing(): void;

export interface CleanSettings {
  /** Names of elements that stay. */
  tags?: string[];
  /** Which addresses stay. */
  addresses?: RegExp;
  hooks?: { before?: (text: string) => string };
}
export interface Store {
  get(key: string): Promise<string | undefined>;
  set(key: string, value: string): Promise<void>;
  /** How many there are. */
  readonly size: number;
}
/** @hidden */
export type Hidden = { a: 1 };
export declare const EMPTY: readonly [];
export declare const LIMITS: { readonly length: 9007199254740991; readonly pieces: 100 };
export declare const urlAlphabet: string;
export { sum as total };
export { default as halved } from "./halved.cjs";
export { part } from './parts.mjs';
export declare function grown(it: Part, by: number): Part;
