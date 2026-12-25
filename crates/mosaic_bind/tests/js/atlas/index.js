export class Evented {
  on() { return { unsubscribe() {} }; }
  off() { return this; }
  once() { return this; }
  fire() { return this; }
  listens() { return false; }
}
export class LngLat {
  constructor(lng, lat) { this.lng = lng; this.lat = lat; }
  distanceTo(other) { return Math.hypot(this.lng - other.lng, this.lat - other.lat) * 111000; }
  toArray() { return [this.lng, this.lat]; }
  toString() { return `LngLat(${this.lng}, ${this.lat})`; }
  static convert(input) {
    if (input instanceof LngLat) return input;
    return Array.isArray(input) ? new LngLat(input[0], input[1]) : new LngLat(input.lng ?? input.lon, input.lat);
  }
}
export class ScrollZoomHandler {
  #isOn = true;
  enable() { this.#isOn = true; }
  disable() { this.#isOn = false; }
  isEnabled() { return this.#isOn; }
}
export class GeoJSONSource extends Evented {
  constructor(id, options) { super(); this.type = 'geojson'; this.id = id; this.data = options.data; }
  loaded() { return true; }
  setData(data) { this.data = data; return this; }
}
export class Map extends Evented {
  constructor(options) {
    super();
    this.scrollZoom = new ScrollZoomHandler;
    this.showTileBoundaries = false;
    this.version = '5.24.0';
    this.zoom = options.zoom ?? 0;
    this.center = LngLat.convert(options.center ?? [0, 0]);
    this.sources = {};
    this.listeners = [];
  }
  getZoom() { return this.zoom; }
  setZoom(zoom) { this.zoom = zoom; this.#tell('move'); return this; }
  getCenter() { return this.center; }
  setCenter(center) { this.center = LngLat.convert(center); this.#tell('move'); return this; }
  easeTo({ center, zoom, easing = t => t }) { if (easing(1) === 1) { if (center) this.setCenter(center); if (zoom != null) this.setZoom(zoom); } return this; }
  project(at) { const { lng, lat } = LngLat.convert(at); return { x: lng, y: lat }; }
  addControl(control) { control.onAdd(this); return this; }
  addSource(id, source) { this.sources[id] = new GeoJSONSource(id, source); return this; }
  getSource(id) { return this.sources[id]; }
  removeSource(id) { delete this.sources[id]; return this; }
  addLayer() { return this; }
  getStyle() { return { version: 8, sources: {}, layers: [] }; }
  async loadImage() { return { data: new Uint8Array(4), width: 1, height: 1 }; }
  updateImage(id) { throw new Error(`no ${id}`); }
  #tell(type) { for (const [kind, listener] of this.listeners) if (kind === type) listener({ type, target: this }); }
  on(type, layer, listener) {
    const entry = [type, listener ?? layer];
    this.listeners.push(entry);
    return { unsubscribe: () => { this.listeners = this.listeners.filter(it => it !== entry); } };
  }
  loaded() { return true; }
  remove() { this.listeners = []; }
  fit() {}
  resize() { return this; }
}
export class NavigationControl {
  onAdd() { return globalThis.document?.createElement('div'); }
  onRemove() {}
}
let workers = 2;
export const supported = () => true, getWorkerCount = () => workers, setWorkerCount = count => { workers = count; };
export const lengthOf = line => Array.isArray(line) ? line.length : 0;
