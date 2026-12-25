export interface GeometryObject {
  type: 'Point' | 'Polygon' | 'GeometryCollection';
}
export interface PointGeometry extends GeometryObject {
  type: 'Point';
  coordinates: number[];
}
export interface PolygonGeometry extends GeometryObject {
  type: 'Polygon';
  coordinates: number[][][];
}
export interface GeometryCollection extends GeometryObject {
  type: 'GeometryCollection';
  geometries: Geometry[];
}
export type Geometry = PointGeometry | PolygonGeometry | GeometryCollection;
export interface Feature<G = Geometry, P = { [name: string]: any } | null> {
  type: 'Feature';
  geometry: G;
  id?: string | number;
  properties: P;
}
export type GeoJSON = Geometry | Feature;
/** Length of a line, in meters. */
export declare function lengthOf(line: PointGeometry[] | GeoJSON): number;
