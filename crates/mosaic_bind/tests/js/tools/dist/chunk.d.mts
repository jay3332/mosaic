import type { ListOf } from './shared.mjs';
/**
 * Lists of `size` values.
 *
 * @example
 * chunk(['a', 'b', 'c'], 2)
 */
export default function chunk<T>(values: ListOf<T>, size?: number): T[][];
export { chunk };
