export type Issue = { path: (string | number)[]; message: string };
export type Result<T> = { success: true; data: T } | { success: false; error: SchemaError };
export declare class SchemaError extends Error {
  constructor(issues: Issue[]);
  issues: Issue[];
}
export declare abstract class Schema<Output = any, Input = Output> {
  readonly _output: Output;
  parse(value: unknown): Output;
  safeParse(value: unknown): Result<Output>;
  optional(): Schema<Output | undefined>;
  /** Another word for `optional`. */
  maybe: Schema<Output>['optional'];
  refine(check: (value: Output) => boolean, message?: string | { message: string }): this;
}
export declare class TextSchema extends Schema<string> {
  /** At least `length` signs. */
  min(length: number, message?: string): TextSchema;
  regex(pattern: RegExp): TextSchema;
}
export declare class ObjectSchema<Shape extends Record<string, Schema>> extends Schema<{ [K in keyof Shape]: Shape[K]['_output'] }> {
  constructor(shape: Shape);
  shape: Shape;
  pick<K extends keyof Shape>(keys: { [key in K]?: true }): ObjectSchema<Pick<Shape, K>>;
}
export declare const text: (message?: string) => TextSchema;
declare function objectOf<Shape extends Record<string, Schema>>(shape: Shape): ObjectSchema<Shape>;
export { objectOf as object };
