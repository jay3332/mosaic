// Colors are numbers, 0xRRGGBBAA. The same arithmetic as mosaic_ir::const_intrinsics::color, for the same bits. `degrees` and `atan2` are passed in
// by generated code, compiled from std/core/math.mos.

export const rgba = (red, green, blue, alpha) => (byte(red) << 24 | byte(green) << 16 | byte(blue) << 8 | byte(alpha)) >>> 0;
export const byte = x => x < 0 ? 0 : x > 255 ? 255 : x;
export const hex = c => '#' + (c + 0x100000000).toString(16).slice(1, (c & 255) === 255 ? 7 : 9);
export const parseColor = s => {
  if (!/^#([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/i.test(s)) return;
  s = s.slice(1);
  if (s.length < 4) s = s.replace(/./g, '$&$&');
  return parseInt(s.padEnd(8, 'f'), 16);
};
/** NaN is 0. */
export const unit = x => x > 0 ? x < 1 ? x : 1 : 0;
export const cubeRoot = value => {
  let x = value, scale = 1;
  if (!x) return 0;
  while (x < .125) x *= 8, scale *= .5;
  while (x >= 1) x *= .125, scale *= 2;
  let t = .395 + x * (.92 - x * .315);
  for (let i = 0; i < 3; i++) {
    const cube = t * t * t;
    t = t * (cube + 2 * x) / (2 * cube + x);
  }
  return t * scale;
};
/** One byte of sRGB to linear light. */
export const toLinear = b => {
  const x = b / 255;
  if (x <= .04045) return x / 12.92;
  const y = (x + .055) / 1.055, square = y * y;
  let root = 1;
  for (let i = 0; i < 12; i++) {
    const fourth = root * root * root * root;
    root = root - (root * fourth - square) / (5 * fourth);
  }
  return square * root;
};
/** Linear light to 0 to 1 in sRGB. */
export const fromLinear = x => (x = unit(x)) <= .0031308 ? 12.92 * x : 1.055 * cubeRoot(x * Math.sqrt(Math.sqrt(x))) - .055;
/** OKLab: `[lightness, a, b]`. */
export const lab = c => {
  const r = toLinear(c >>> 24), g = toLinear(c >> 16 & 255), b = toLinear(c >> 8 & 255),
    l = cubeRoot(.4122214708 * r + .5363325363 * g + .0514459929 * b),
    m = cubeRoot(.2119034982 * r + .6806995451 * g + .1073969566 * b),
    s = cubeRoot(.0883024619 * r + .2817188376 * g + .6299787005 * b);
  return [
    .2104542553 * l + .793617785 * m - .0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + .4505937099 * s,
    .0259040371 * l + .7827717662 * m - .808675766 * s,
  ];
};
/** A color from OKLab and an opacity, with less chroma when the screen can't show it. */
export const fromLab = (light, a, b, alpha) => {
  let low = 0, high = 1, rgb;
  const at = k => {
    const x = a * k, y = b * k;
    let l = light + .3963377774 * x + .2158037573 * y, m = light - .1055613458 * x - .0638541728 * y, s = light - .0894841775 * x - 1.291485548 * y;
    l = l * l * l, m = m * m * m, s = s * s * s;
    rgb = [
      4.0767416621 * l - 3.3077115913 * m + .2309699292 * s,
      -1.2684380046 * l + 2.6097574011 * m - .3413193965 * s,
      -.0041960863 * l - .7034186147 * m + 1.707614701 * s,
    ];
    return rgb.every(x => x >= -.0001 && x <= 1.0001);
  };
  if (!at(1)) {
    for (let i = 0; i < 24; i++) {
      const middle = (low + high) / 2;
      at(middle) ? low = middle : high = middle;
    }
    at(low);
  }
  return rgba(...[...rgb.map(fromLinear), unit(alpha)].map(x => Math.floor(x * 255 + .5)));
};
/** `degrees` gives `[sine, cosine]` of an angle in degrees. */
export const oklch = (light, chroma, hue, alpha, degrees) => {
  chroma = unit(chroma);
  const [sine, cosine] = degrees(Math.abs(hue) < Infinity ? hue : 0);
  return fromLab(unit(light), chroma * cosine, chroma * sine, alpha);
};
export const isGray = c => c >>> 24 === (c >> 16 & 255) && c >>> 24 === (c >> 8 & 255);
export const lightness = c => unit(lab(c)[0]);
export const chroma = c => {
  const [, a, b] = lab(c);
  return isGray(c) ? 0 : Math.sqrt(a * a + b * b);
};
export const hue = (c, atan2) => {
  const [, a, b] = lab(c), degrees = atan2(b, a) * 57.29577951308232;
  return isGray(c) ? 0 : degrees < 0 ? degrees + 360 : degrees;
};
export const mix = (from, to, amount) => {
  amount = unit(amount);
  if (!amount) return from;
  if (amount === 1) return to;
  const a1 = (from & 255) / 255 * (1 - amount), a2 = (to & 255) / 255 * amount, alpha = a1 + a2, x = lab(from), y = lab(to);
  return alpha ? fromLab(...x.map((v, i) => (v * a1 + y[i] * a2) / alpha), alpha) : 0;
};
/** `bottom.covered(top)` */
export const covered = (bottom, top) => {
  const a1 = (top & 255) / 255, a2 = (bottom & 255) / 255 * (1 - a1), alpha = a1 + a2,
    channel = shift => Math.floor(((top >> shift & 255) * a1 + (bottom >> shift & 255) * a2) / alpha + .5);
  return alpha ? rgba(channel(24), channel(16), channel(8), Math.floor(alpha * 255 + .5)) : 0;
};
export const luminance = c => .2126 * toLinear(c >>> 24) + .7152 * toLinear(c >> 16 & 255) + .0722 * toLinear(c >> 8 & 255);
export const contrast = (a, b) => {
  a = luminance(a), b = luminance(b);
  return a > b ? (a + .05) / (b + .05) : (b + .05) / (a + .05);
};
