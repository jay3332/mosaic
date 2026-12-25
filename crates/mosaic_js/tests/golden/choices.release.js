const main_next = light => light === 0 ? 2 : light === 2 ? 1 : 0;

const main_area = shape => {
  if (shape._tag === 0) return 0;
  if (shape._tag === 1) {
    const r = shape._0;
    return 3.14159 * r * r;
  }
  if (shape._tag === 2 && shape._0 === shape._1) {
    const w = shape._0;
    return w * w;
  }
  return shape._0 * shape._1;
};

const main_port = text => {
  const self = split(text, ':'), t = self[self.length - 1];
  if (t === undefined) return { _tag: 1, _0: 'empty' };
  const t2 = parseInt32(t);
  return t2 === undefined ? { _tag: 1, _0: `\`${t}\` isn't a number` } : t2 < 0 || t2 > 65535 ? { _tag: 1, _0: t2 + ' is no port' } : { _tag: 0, _0: t2 };
};

const main_name = (first, last) => first === undefined ? 'nobody' : last !== undefined ? first + ' ' + last : first;

export { main_next, main_area, main_port, main_name };
