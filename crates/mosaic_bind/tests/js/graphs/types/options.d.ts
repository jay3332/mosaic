export type DeepPartial<T> = T extends Function
  ? T
  : T extends Array<infer U>
    ? _DeepPartialArray<U>
    : T extends object
      ? _DeepPartialObject<T>
      : T | undefined;
type _DeepPartialArray<T> = Array<DeepPartial<T>>;
type _DeepPartialObject<T> = { [P in keyof T]?: DeepPartial<T[P]> };

export type Color = string | CanvasGradient | CanvasPattern;
export interface ScriptableContext {
  dataIndex: number;
  active: boolean;
}
export type Scriptable<T, C> = T | ((context: C) => T | undefined);
export type Easing = 'linear' | 'easeInQuad' | 'easeOutQuad';

export interface AnimationOptions {
  /** In milliseconds. */
  duration: number;
  easing: Easing;
  loop: Scriptable<boolean, ScriptableContext>;
}
export interface FontSpec {
  family: string;
  size: number;
  /** @default 1.2 */
  lineHeight: number | string;
}
export interface LegendItem {
  text: string;
  hidden?: boolean;
}
export interface ScaleOptions {
  type: 'linear' | 'time';
  min: number;
  grid: { color: Scriptable<Color, ScriptableContext>; display: boolean };
}
export interface CoreOptions {
  responsive: boolean;
  /** No animation with `false`. */
  animation: false | AnimationOptions;
  font: FontSpec;
  devicePixelRatio: number;
  /** Which events of the browser count. */
  events: ('click' | 'mousemove')[];
  onResize(graph: import('./index.js').Graph, size: { width: number; height: number }): void;
  scales: { [name: string]: ScaleOptions };
  plugins: { legend: { display: boolean; labels: { filter(item: LegendItem): boolean } } };
}
