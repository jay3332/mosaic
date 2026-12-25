export class SchemaError extends Error {
  constructor(issues) { super(issues[0].message); this.issues = issues; }
}
export class Schema {
  checks = [];
  parse(value) { const it = this.safeParse(value); if (it.success) return it.data; throw it.error; }
  safeParse(value) { const failed = this.checks.find(([check]) => !check(value)); return failed ? { success: false, error: new SchemaError([{ path: [], message: failed[1] ?? 'no' }]) } : { success: true, data: value }; }
  optional() { return this; }
  maybe() { return this; }
  refine(check, message) { this.checks.push([check, message?.message ?? message]); return this; }
}
export class TextSchema extends Schema {
  min(length, message) { return this.refine(it => it.length >= length, message); }
  regex(pattern) { return this.refine(it => pattern.test(it)); }
}
export class ObjectSchema extends Schema {
  constructor(shape) { super(); this.shape = shape; }
  pick() { return this; }
}
export const text = () => new TextSchema;
export { objectOf as object };
const objectOf = shape => new ObjectSchema(shape);
