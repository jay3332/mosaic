import { Color, CoreOptions, DeepPartial, Easing } from './options.js';
export { Easing, FontSpec, LegendItem } from './options.js';

export type GraphType = keyof Datasets;
export interface Datasets {
  line: { data: (number | null)[]; label?: string; borderColor?: Color };
  bar: { data: number[]; label?: string; borderWidth?: number };
}
export type GraphOptions = Exclude<DeepPartial<CoreOptions>, undefined>;
export interface GraphData<T extends GraphType = GraphType> {
  labels?: string[];
  datasets: Datasets[T][];
}
export interface GraphConfiguration<T extends GraphType = GraphType> {
  type: T;
  data: GraphData<T>;
  options?: GraphOptions;
}
export interface UpdateMode {
  mode?: 'none' | 'resize';
}

export type GraphItem = HTMLCanvasElement | CanvasRenderingContext2D | string;

/** A graph on a canvas. */
export declare class Graph<T extends GraphType = GraphType> {
  static readonly version: string;
  static readonly defaults: { responsive: boolean };
  static getGraph(key: string | HTMLCanvasElement): Graph | undefined;
  static register(...items: GraphComponent[]): void;
  constructor(item: GraphItem, config: GraphConfiguration<T>);
  readonly id: string;
  readonly width: number;
  /** Whether it follows the size of its element. */
  options: GraphOptions;
  get data(): GraphData<T>;
  set data(value: GraphData<T>);
  update(mode?: UpdateMode['mode']): void;
  resize(width?: number, height?: number): this;
  toBase64Image(type?: string, quality?: unknown): string;
  isPluginEnabled(id: string): boolean;
  /** Clears the canvas and forgets the graph. */
  destroy(): void;
  protected _update(): void;
  #private;
}

/** A part that graphs can use. */
export interface GraphComponent {
  id: string;
  afterRegister?(): void;
}
export declare const LineController: GraphComponent;
export declare const BarController: GraphComponent;

/** From numbers to places. */
export interface Scale<Range, Output, Unknown = never> {
  (value: number): Output | Unknown;
  domain(): number[];
  domain(domain: Iterable<number>): this;
  range(): Range[];
  range(range: Iterable<Range>): this;
  invert(value: number): number;
  ticks(count?: number): number[];
  copy(): this;
}
/** A scale that goes evenly. */
export declare function scaleLinear<Range = number, Output = Range, Unknown = never>(range?: Iterable<Range>): Scale<Range, Output, Unknown>;

export type EasingFunction = (t: number) => number;
export declare const easings: Record<Easing, EasingFunction>;
export declare function max(values: Iterable<number>): number | undefined;
export declare function max<T>(values: Iterable<T>, accessor: (it: T, index: number, all: Iterable<T>) => number | undefined | null): number | undefined;

export interface Selection {
  /** The attribute of the first element. */
  attr(name: string): string;
  attr(name: string, value: string | number | boolean | null): this;
  text(): string;
  text(value: string): this;
  on(kind: string, listener: null): this;
  on(kind: string, listener: (this: Element, event: any) => void): this;
  size(): number;
}
export declare function select(selector: string): Selection;

export default Graph;
