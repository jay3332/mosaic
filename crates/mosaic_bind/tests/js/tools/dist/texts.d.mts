export declare function pad(text: string, length: number, sign?: string): string;
export declare function match(text: string, pattern: RegExp | string): string[] | null;
declare const inner: unique symbol;
export type Brand = string & { [inner]: true };
