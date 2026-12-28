// bind: --pure area --pure js_json
import type { Elsewhere } from "./elsewhere.js";

/** Where something is. */
export type Side = "left" | "right" | "top";
/** Not every value can be the name of a case. */
export type Mode = "source-over" | "xor";

/** A point. */
export interface Point {
  x: number;
  y: number;
}

/** How a shape looks. */
export interface Look {
  /** A color, such as `red`. */
  color?: string;
  width?: number | string;
  side?: Side;
  points: readonly Point[];
  parent?: Look;
  /** Mosaic has something else for this name. */
  for?: string;
  onClick?: (event: Point) => void;
}

interface Node {
  value: string;
  next: Tree;
}
interface Tree {
  node: Node;
  pick: Elsewhere;
}

/** The version. */
export declare const version: string;
declare const secret: number;
export declare const origin: Point, count: 3;

/**
 * The area of a shape.
 *
 * @param points The corners.
 */
export declare function area(points: Point[]): number;
/** Draws a {@link Shape}, with {@link Look | a look}. */
export declare function draw(target: Shape, look?: Look | null, mode?: Mode): void;
/** A program has the name of an element, but no element. */
export declare function show(target: Shape, into: HTMLElement | string): void;
export declare function find(name: string): Shape | undefined;
/** Two forms, of which the second one works. */
export declare function parse(text: string, options: { async: true }): Promise<unknown>;
export declare function parse(text: string): Point;
export declare function largest(...values: number[]): number;
export declare function load(url: string, options?: Elsewhere): Promise<Shape>;
export declare function wait(ms: number): Promise<void>;
export declare function when(date: Date, side: Side): Date;
export declare function each(points: Point[], callback: (point: Point, index: number, all: Point[]) => boolean): void;
export declare function groups(points: Map<string, Point[]>, names: Set<string>, pair: [number, string]): Uint8Array;
export declare function same<T extends Point>(a: T, b: T): b is T;
export declare function large(value: bigint): bigint;
declare function hidden(match: string): number;
export { hidden as match };

/** What can't be said. */
export declare function anything(value: unknown): void;
export declare function several(): string | number;
export declare function maker(): () => void;
export declare function computed(key: keyof Look): void;
export declare function walk(tree: Tree): void;
export declare function other(it: Elsewhere): void;

/** A shape on the page. */
export declare class Shape {
  readonly name: string;
  private secret;
  constructor(name: string, look?: Look);
  /** Moves it. */
  moveTo(x: number, y: number): this;
  getArea(): number;
  addAll(...others: Shape[]): void;
  load(url: string): Promise<string>;
  static make(): Shape;
}

/** Makes a shape. */
export default function make(name: string): Shape;
