const main_next = light => {
  if (light === 0) return 2;
  else if (light === 2) return 1;
  else return 0;
};
const main_area = shape => {
  if (shape._tag === 0) return 0;
  else if (shape._tag === 1) {
    const r = shape._0;
    return 3.14159 * r * r;
  } else if (shape._tag === 2 && shape._0 === shape._1) {
    const w = shape._0, h = shape._1;
    return w * w;
  } else {
    const w = shape._0, h = shape._1;
    return w * h;
  }
};

const main_port = text => {
  const r = string(last_string(split(text, ':')), 'empty');
  if (r._tag === 1) return r;
  const last = r._0;
  const r2 = string2(parseInt32(last), `\`${last}\` isn't a number`);
  if (r2._tag === 1) return r2;
  const port = r2._0;
  if (port < 0 || port > 65535) return { _tag: 1, _0: port + ' is no port' };
  return { _tag: 0, _0: port };
};

const main_name = (first, last) => {
  if (first === undefined) return 'nobody';
  if (last !== undefined) return first + ' ' + last;
  return first;
};

const string = (self, error) => {
  if (self !== undefined) return { _tag: 0, _0: self };
  else return { _tag: 1, _0: error };
};
const last_string = self => self[self.length - 1];
const string2 = (self, error) => {
  if (self !== undefined) return { _tag: 0, _0: self };
  else return { _tag: 1, _0: error };
};

export { main_next, main_area, main_port, main_name };
