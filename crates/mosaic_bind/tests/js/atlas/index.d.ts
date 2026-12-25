/** Maps that nobody sees, for the tests of what reads declarations. */
import { Evented, Listener, Subscription } from './events.js';
import type { GeoJSON } from './geo.js';

export * from './geo.js';
export { Evented };
export type { Listener, Subscription };

/** All that a place can be given as. */
export type LngLatLike = LngLat | { lng: number; lat: number } | { lon: number; lat: number } | [number, number];

/** A place on the globe. */
export declare class LngLat {
  lng: number;
  lat: number;
  constructor(lng: number, lat: number);
  /**
   * How far it is to another place.
   * @returns meters
   */
  distanceTo(other: LngLat): number;
  toArray(): [number, number];
  toString(): string;
  /** Makes a place of something like one. */
  static convert(input: LngLatLike): LngLat;
}

export interface Point {
  x: number;
  y: number;
}

/** A thing in front of the map. */
export interface Control {
  onAdd(map: Map): HTMLElement;
  onRemove(map: Map): void;
}

export type VectorSource = { type: 'vector'; url?: string; tiles?: string[]; minzoom?: number };
export type GeoJSONSourceSpecification = { type: 'geojson'; data: GeoJSON | string; cluster?: boolean };
export type SourceSpecification = VectorSource | GeoJSONSourceSpecification;
export type Expression = ['get', string] | ['all', ...Expression[]] | ['has', string] | ['!', Expression];
export type LayerSpecification =
  | { id: string; type: 'fill'; source: string; paint?: { 'fill-color'?: string }; filter?: Expression }
  | { id: string; type: 'line'; source: string; paint?: { 'line-width'?: number }; filter?: Expression }
  | { id: string; type: 'circle'; source: string; paint?: { 'circle-radius'?: number }; filter?: Expression };
export interface StyleSpecification {
  version: 8;
  name?: string;
  sources: { [id: string]: SourceSpecification };
  layers: LayerSpecification[];
}

/** What a map can be told when it is made. */
export interface MapOptions {
  /** The element for the map, or its `id`. */
  container: HTMLElement | string;
  center?: LngLatLike;
  /** The zoom at the beginning. */
  zoom?: number;
  /** Where the map can go, from the southwest to the northeast. */
  maxBounds?: [LngLatLike, LngLatLike];
  /** The style, or its address. */
  style?: StyleSpecification | string;
  /** Texts of the user interface. */
  locale?: Record<string, string>;
  interactive?: boolean;
  workerCount?: number;
  /** Changes the address of each request. */
  transformRequest?: (url: string, kind?: string) => string;
  canvasContextAttributes?: WebGLContextAttributes;
}

export interface AnimationOptions {
  /** In milliseconds. */
  duration?: number;
  easing?: (t: number) => number;
  essential?: boolean;
}
export interface CameraOptions {
  center?: LngLatLike;
  zoom?: number;
}

export interface MapEvent {
  readonly type: string;
  target: Map;
}
export interface MapMouseEvent extends MapEvent {
  /** Where the mouse is on the map. */
  lngLat: LngLat;
  point: Point;
  preventDefault(): void;
  originalEvent: MouseEvent;
}
export interface MapEventType {
  load: MapEvent;
  click: MapMouseEvent;
  /** The map has moved. */
  move: MapEvent;
}

export declare class ScrollZoomHandler {
  /** @internal */
  constructor(map: Map);
  enable(): void;
  disable(): void;
  isEnabled(): boolean;
}

/** Where the data of a map comes from. */
export interface Source {
  readonly type: string;
  readonly id: string;
  loaded(): boolean;
}
export declare class GeoJSONSource extends Evented implements Source {
  constructor(id: string, options: GeoJSONSourceSpecification, map: Map);
  type: 'geojson';
  id: string;
  loaded(): boolean;
  /** Shows other data. */
  setData(data: GeoJSON | string): this;
}

/** The map. */
export declare class Map extends Evented {
  constructor(options: MapOptions);
  scrollZoom: ScrollZoomHandler;
  showTileBoundaries: boolean;
  readonly version: string;
  getZoom(): number;
  /** Zooms at once. */
  setZoom(zoom: number, eventData?: any): this;
  getCenter(): LngLat;
  setCenter(center: LngLatLike, eventData?: any): this;
  /** Moves, and zooms on the way. */
  easeTo(options: CameraOptions & AnimationOptions, eventData?: any): this;
  project(lngLat: LngLatLike): Point;
  addControl(control: Control, position?: 'top-left' | 'top-right'): this;
  addSource(id: string, source: SourceSpecification): this;
  getSource<T extends Source>(id: string): T | undefined;
  removeSource(id: string): this;
  addLayer(layer: LayerSpecification, beforeId?: string): this;
  getStyle(): StyleSpecification;
  loadImage(url: string): Promise<{ data: Uint8Array; width: number; height: number }>;
  /** @throws if there is no image with this name */
  updateImage(id: string, image: Uint8Array): void;
  on<T extends keyof MapEventType>(type: T, layer: string, listener: (event: MapEventType[T] & Object) => void): Subscription;
  on<T extends keyof MapEventType>(type: T, listener: (event: MapEventType[T] & Object) => void): Subscription;
  on(type: string, listener: Listener): Subscription;
  once<T extends keyof MapEventType>(type: T, listener: (event: MapEventType[T] & Object) => void): this;
  off(type: string, listener: Listener): this;
  loaded(): boolean;
  /** Takes the map out of the page. */
  remove(): void;
  /** @deprecated Use `resize`. */
  fit(): void;
  resize(): this;
  /** @internal */
  _render(): void;
  private _frame;
}

export declare class NavigationControl implements Control {
  constructor(options?: { showZoom?: boolean });
  onAdd(map: Map): HTMLElement;
  onRemove(map: Map): void;
}

/** Whether a browser can show maps. */
export declare function supported(options?: { failIfMajorPerformanceCaveat?: boolean }): boolean;
/** How many workers there are. */
export declare function getWorkerCount(): number;
export declare function setWorkerCount(count: number): void;
