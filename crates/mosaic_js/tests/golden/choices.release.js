const main_next = light => light === 0 ? 2 : light === 2 ? 1 : 0;
const main_area = shape => {
  if (shape._tag === 0) return 0;
  else if (shape._tag === 1) {
    const r = shape._0;
    return 3.14159 * r * r;
  } else if (shape._tag === 2 && shape._0 === shape._1) {
    const w = shape._0;
    return w * w;
  } else return shape._0 * shape._1;
};

const main_port = text => {
  const self = split(text, ':'), t = self[self.length - 1], r = t !== undefined ? { _tag: 0, _0: t } : { _tag: 1, _0: 'empty' };
  if (r._tag === 1) return r;
  const last = r._0, t2 = parseInt32(last), r2 = t2 !== undefined ? { _tag: 0, _0: t2 } : { _tag: 1, _0: `\`${last}\` isn't a number` };
  if (r2._tag === 1) return r2;
  const port = r2._0;
  return port < 0 || port > 65535 ? { _tag: 1, _0: port + ' is no port' } : { _tag: 0, _0: port };
};

const main_name = (first, last) => first === undefined ? 'nobody' : last !== undefined ? first + ' ' + last : first;

export { main_next, main_area, main_port, main_name };
