export type Listener = (event: any) => unknown;
export interface Subscription {
  unsubscribe(): void;
}
/** Whatever has events. */
export declare abstract class Evented {
  on(type: string, listener: Listener): Subscription;
  off(type: string, listener: Listener): this;
  once(type: string, listener: Listener): this;
  fire(event: Event | string, properties?: any): this;
  listens(type: string): boolean;
  /** @internal */
  _listeners: { [type: string]: Listener[] };
}
