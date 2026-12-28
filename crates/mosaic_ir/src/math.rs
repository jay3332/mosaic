//! Reference port of `std/core/math.mos`, line by line.
//!
//! The standard library computes `sin`, `pow` and the rest in Mosaic from `+ - * /`, `%`, `sqrt` and `floored`, so that
//! every target gives the same bits. This is the same code in Rust: color functions use it, and tests compare it with the
//! Mosaic version and with the platform's library. Change both files together, and keep the order of operations.
//!
//! The polynomials and the way ranges are reduced come from FreeBSD's msun (Copyright 1993 Sun Microsystems, freely
//! usable).

// `x - x` is how the source makes a NaN. The names and shapes follow the Mosaic source, and constants are written with the digits used there.
#![allow(clippy::excessive_precision, clippy::approx_constant, clippy::eq_op)]

const INFINITY: f64 = f64::INFINITY;

/// Sine of an angle in radians.
pub fn sin(x: f64) -> f64 {
    if !finite(x) {
        return x - x;
    }
    let (quadrant, a, b) = quarter_turns(x);
    sin_of_quadrant(quadrant, a, b)
}
/// Cosine of an angle in radians.
pub fn cos(x: f64) -> f64 {
    if !finite(x) {
        return x - x;
    }
    let (quadrant, a, b) = quarter_turns(x);
    sin_of_quadrant(quadrant + 1, a, b)
}
/// Tangent of an angle in radians.
pub fn tan(x: f64) -> f64 {
    if !finite(x) {
        return x - x;
    }
    let (quadrant, a, b) = quarter_turns(x);
    sin_of_quadrant(quadrant, a, b) / sin_of_quadrant(quadrant + 1, a, b)
}
/// The angle in degrees between -90 and 90 whose sine this is.
pub fn asin(x: f64) -> f64 {
    if abs(x) == 0.5 {
        60_f64 * x
    } else {
        degrees(direction(x, ((1.0 - x) * (1.0 + x)).sqrt()))
    }
}
/// The angle in degrees between 0 and 180 whose cosine this is.
pub fn acos(x: f64) -> f64 {
    if abs(x) == 0.5 {
        90_f64 - 60_f64 * x
    } else {
        degrees(direction(((1.0 - x) * (1.0 + x)).sqrt(), x))
    }
}
/// The angle in degrees between -90 and 90 whose tangent this is.
pub fn atan(x: f64) -> f64 {
    degrees(arc(x))
}
/// The direction from the origin to the point (`x`, `y`) in degrees, between -180 and 180.
pub fn atan2(y: f64, x: f64) -> f64 {
    degrees(direction(y, x))
}
/// `deg.radians`, as a number of degrees.
fn degrees(radians: f64) -> f64 {
    radians * 57.29577951308232
}
/// The angle between -π/2 and π/2 whose tangent this is, in radians.
pub fn arc(v: f64) -> f64 {
    if v.is_nan() {
        return v;
    }
    let x = abs(v);
    let result = if x < 0.4375 {
        x - x * atan_tail(x)
    } else if x < 0.6875 {
        atan_near(
            (2.0 * x - 1.0) / (2.0 + x),
            0.4636476090008061,
            2.2698777452961687e-17,
        )
    } else if x < 1.1875 {
        atan_near(
            (x - 1.0) / (x + 1.0),
            0.7853981633974483,
            3.061616997868383e-17,
        )
    } else if x < 2.4375 {
        atan_near(
            (x - 1.5) / (1.0 + 1.5 * x),
            0.982793723247329,
            1.3903311031230998e-17,
        )
    } else {
        atan_near(-1.0 / x, 1.5707963267948966, 6.123233995736766e-17)
    };
    if is_negative(v) { -result } else { result }
}
/// The direction from the origin to the point (`x`, `y`), between -π and π.
pub fn direction(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    let up = !is_negative(y);
    let ahead = !is_negative(x);
    let angle = if y == 0.0 {
        0.0
    } else if x == 0.0 {
        1.5707963267948966
    } else if abs(x) == INFINITY {
        if abs(y) == INFINITY {
            0.7853981633974483
        } else {
            0.0
        }
    } else if abs(y) == INFINITY {
        1.5707963267948966
    } else {
        arc(abs(y / x))
    };
    let result = if ahead || angle == 1.5707963267948966 {
        angle
    } else {
        3.141592653589793 - (angle - 1.2246467991473532e-16)
    };
    if up { result } else { -result }
}

/// e to this power.
pub fn exp(x: f64) -> f64 {
    exp_sum(x, 0.0)
}
/// Natural logarithm.
pub fn ln(x: f64) -> f64 {
    if x.is_nan() || x <= 0.0 {
        return if x == 0.0 { -INFINITY } else { (x - x) / 0.0 };
    }
    if x == INFINITY {
        return x;
    }
    let (m, k) = split_exponent(x);
    let n = f64::from(k);
    let f = m - 1.0;
    let s = f / (2.0 + f);
    let half = 0.5 * f * f;
    n * 0.6931471803691238 - ((half - (s * (half + ln_tail(s)) + n * 1.9082149292705877e-10)) - f)
}
/// Logarithm to base 2.
pub fn log2(x: f64) -> f64 {
    if !(x > 0.0 && x < INFINITY) {
        return ln(x);
    }
    let (m, k) = split_exponent(x);
    f64::from(k) + ln(m) * 1.4426950408889634
}
/// Logarithm to base 10.
pub fn log10(x: f64) -> f64 {
    if !(x > 0.0 && x < INFINITY) {
        return ln(x);
    }
    let (m, k) = split_exponent(x);
    let n = f64::from(k);
    n * 0.30102999566361177 + (n * 3.694239077158931e-13 + 0.4342944819032518 * ln(m))
}
/// `v` to the power `y`.
pub fn pow(v: f64, y: f64) -> f64 {
    if y == 0.0 || v == 1.0 {
        return 1.0;
    }
    if v.is_nan() || y.is_nan() {
        return v + y;
    }
    if y == 1.0 {
        return v;
    }
    if y == 2.0 {
        return v * v;
    }
    let x = abs(v);
    let whole = abs(y) >= 9007199254740992.0 || y.floor() == y;
    let odd = whole && abs(y) < 9007199254740992.0 && (y % 2.0) != 0.0;
    let sign = if odd && is_negative(v) { -1.0 } else { 1.0 };
    if x == 0.0 || x == INFINITY {
        return if (x == 0.0) == (y > 0.0) {
            sign * 0.0
        } else {
            sign * INFINITY
        };
    }
    if v < 0.0 && !whole {
        return (v - v) / 0.0;
    }
    if x == 1.0 {
        return sign;
    }
    if abs(y) == INFINITY {
        return if (x > 1.0) == (y > 0.0) {
            INFINITY
        } else {
            0.0
        };
    }
    let (high, low) = ln_pair(x);
    let rough = y * high;
    if rough > 710.0 {
        return sign * INFINITY;
    }
    if rough < -746.0 {
        return sign * 0.0;
    }
    let (product, lost) = times(y, high);
    sign * exp_sum(product, lost + y * low)
}
/// Cube root, also of negative numbers.
pub fn cbrt(v: f64) -> f64 {
    let x = abs(v);
    if x == 0.0 || !finite(x) {
        return v;
    }
    let (m, k) = split_exponent(x);
    let part = k.rem_euclid(3);
    let a = m * power_of_two(part);
    let mut t = 0.655 + a * (0.354 - a * 0.0273);
    for _ in 0..2 {
        let cube = t * t * t;
        t = t * (cube + 2.0 * a) / (2.0 * cube + a);
    }
    let (square, square_low) = times(t, t);
    let (cube, cube_low) = times(square, t);
    let error = (cube - a) + (cube_low + square_low * t);
    let root = (t - error / (3.0 * square)) * power_of_two((k - part) / 3);
    if v < 0.0 { -root } else { root }
}
/// Length of the diagonal of a box with these sides.
pub fn hypot(v: f64, other: f64) -> f64 {
    let x = abs(v);
    let y = abs(other);
    if x == INFINITY || y == INFINITY {
        return INFINITY;
    }
    let long = if x < y { y } else { x };
    if long > 1e150 {
        let scale = power_of_two(-600);
        let (a, b) = (x * scale, y * scale);
        return (a * a + b * b).sqrt() * power_of_two(600);
    }
    if long < 1e-140 {
        let scale = power_of_two(600);
        let (a, b) = (x * scale, y * scale);
        return (a * a + b * b).sqrt() * power_of_two(-600);
    }
    (x * x + y * y).sqrt()
}

/// `float32.sin`. The argument and the result are numbers that a `float32` has.
pub fn sin_float32(x: f64) -> f64 {
    if abs(x) < 0.0004 {
        return x;
    }
    let mut count = (x * 0.6366197723675814 + 0.5).floor();
    let mut a = (x - count * 1.5707963109016418) - count * 1.5893254773528196e-8;
    if x.is_nan() || abs(x) >= 100000000.0 {
        let (a1, b1) = plus(
            x * 0.6366197727620602 % 4.0,
            x * -3.9447882200366324e-10 % 4.0,
        );
        let (a2, b2) = pair_plus(a1, b1, x * -3.2607514111347406e-19 % 4.0);
        let (a3, b3) = pair_plus(a2, b2, x * 2.2665978068126013e-28 % 4.0);
        let (a4, b4) = pair_plus(a3, b3, x * -1.8556067867791066e-37 % 4.0);
        let (a5, b5) = pair_plus(a4, b4, x * -7.031438860769249e-47 % 4.0);
        count = (a5 + 0.5).floor();
        a = ((a5 - count) + b5) * 1.5707963267948966;
    }
    let quadrant = count - (count * 0.25).floor() * 4.0;
    let z = a * a;
    let w = z * z;
    let value = if quadrant == 0.0 || quadrant == 2.0 {
        let r = 0.00833333333332249
            + z * (-0.0001984126982985795 + z * 2.7557313707070068e-6)
            + z * w * (-2.5050760253406863e-8 + z * 1.58969099521155e-10);
        a + z * a * (-0.16666666666666632 + z * r)
    } else {
        let r = z * (0.0416666666666666 + z * (-0.001388888888887411 + z * 2.480158728947673e-5))
            + w * w
                * (-2.7557314351390663e-7
                    + z * (2.087572321298175e-9 + z * -1.1359647557788195e-11));
        1.0 - 0.5 * z + z * r
    };
    narrow(if quadrant >= 2.0 { -value } else { value })
}
/// `float32.exp`. The argument and the result are numbers that a `float32` has.
pub fn exp_float32(x: f64) -> f64 {
    narrow(exp_narrow(x))
}
/// `float32.pow`. `x` and the result are numbers that a `float32` has.
pub fn pow_float32(x: f64, exponent: f64) -> f64 {
    if x > 0.0 && x < INFINITY && abs(exponent) < 1e30 {
        let twice = exponent * 2.0;
        if (0.0..=32.0).contains(&twice) && twice.floor() == twice {
            let mut result = 1.0;
            let mut base = x.sqrt();
            let mut left = twice as i32;
            if left % 2 == 1 {
                result = base;
            }
            base = x;
            left /= 2;
            while left > 0 {
                if left % 2 == 1 {
                    result *= base;
                }
                left /= 2;
                if left > 0 {
                    base *= base;
                }
            }
            return narrow(result);
        }
        let power = exponent * ln_narrow(x);
        if power > 89.0 {
            return INFINITY;
        }
        if power > -86.0 {
            return narrow(exp_narrow(power));
        }
    }
    narrow(pow(x, exponent))
}

/// Sine of an angle in degrees; the nearest number for multiples of 30 and 45.
pub fn sin_degrees(degrees: f64) -> f64 {
    let (quadrant, rest) = quarter_degrees(degrees);
    sin_of_degrees(quadrant, rest)
}
/// Cosine of an angle in degrees; the nearest number for multiples of 30 and 45.
pub fn cos_degrees(degrees: f64) -> f64 {
    let (quadrant, rest) = quarter_degrees(degrees);
    // -0.0 becomes 0.0, for the tangent.
    sin_of_degrees(quadrant + 1, rest) + 0.0
}
/// Sine and cosine of a hue. Every runtime has this in its colors, where multiples of 30 are nothing special.
pub(crate) fn turn_of_hue(degrees: f64) -> (f64, f64) {
    let (quadrant, rest) = quarter_degrees(degrees);
    let radians = rest * 0.017453292519943295;
    (
        sin_of_quadrant(quadrant, radians, 0.0),
        sin_of_quadrant(quadrant + 1, radians, 0.0),
    )
}

/// The nearest `float32`.
fn narrow(x: f64) -> f64 {
    f64::from(x as f32)
}
fn finite(x: f64) -> bool {
    abs(x) < INFINITY
}
/// `float.abs` as written in `numbers.mos`.
fn abs(x: f64) -> f64 {
    if x < 0.0 {
        -x
    } else if x == 0.0 {
        0.0
    } else {
        x
    }
}
fn is_negative(x: f64) -> bool {
    x < 0.0 || (x == 0.0 && 1.0 / x < 0.0)
}

fn plus(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let part = sum - a;
    (sum, (a - (sum - part)) + (b - part))
}
fn times(a: f64, b: f64) -> (f64, f64) {
    let product = a * b;
    let p = a * 134217729.0;
    let a1 = p - (p - a);
    let a2 = a - a1;
    let q = b * 134217729.0;
    let b1 = q - (q - b);
    let b2 = b - b1;
    (product, ((a1 * b1 - product) + a1 * b2 + a2 * b1) + a2 * b2)
}
fn pair_plus(high: f64, low: f64, b: f64) -> (f64, f64) {
    let (sum, lost) = plus(high, b);
    plus(sum, lost + low)
}
fn pairs_plus(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (sum, lost) = plus(a.0, b.0);
    plus(sum, lost + (a.1 + b.1))
}
fn pairs_times(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (product, lost) = times(a.0, b.0);
    plus(product, lost + (a.0 * b.1 + a.1 * b.0))
}

fn power_of_two(k: i32) -> f64 {
    let mut result = 1.0;
    let mut base = if k < 0 { 0.5 } else { 2.0 };
    let mut left = k.abs();
    while left > 0 {
        if left % 2 == 1 {
            result *= base;
        }
        left /= 2;
        if left > 0 {
            base *= base;
        }
    }
    result
}
fn scaled(x: f64, k: i32) -> f64 {
    if k > 1023 {
        return x * power_of_two(1023) * power_of_two((k - 1023).min(1023));
    }
    if k < -1022 {
        return x * power_of_two((k + 200).max(-1022)) * power_of_two(-200);
    }
    x * power_of_two(k)
}
fn split_exponent(x: f64) -> (f64, i32) {
    let mut m = x;
    let mut k = 0;
    if m < 2.2250738585072014e-308 {
        m *= 18014398509481984.0;
        k = -54;
    }
    let mut step = 512;
    let mut size: f64 = 1.3407807929942597e154;
    while step > 0 {
        if m >= size {
            m /= size;
            k += step;
        } else if m * size < 2.0 {
            m *= size;
            k -= step;
        }
        step /= 2;
        size = size.sqrt();
    }
    if m > 1.4142135623730951 {
        return (m / 2.0, k + 1);
    }
    if m < 0.7071067811865476 {
        return (m * 2.0, k - 1);
    }
    (m, k)
}

fn quarter_turns(x: f64) -> (i32, f64, f64) {
    if abs(x) < 0.7853981633974483 {
        return (0, x, 0.0);
    }
    let mut high = x;
    let mut low = 0.0;
    loop {
        let mut size = 1.0;
        while abs(high) / size > 1000000.0 {
            size *= 1024.0;
        }
        let count = (high / size * 0.6366197723675814 + 0.5).floor();
        let turns = count * size;
        let (a1, b1) = pair_plus(high, low, -(turns * 1.5707963267341256));
        let (a2, b2) = pair_plus(a1, b1, -(turns * 6.077100506303966e-11));
        let (a3, b3) = pair_plus(a2, b2, -(turns * 2.0222662487111665e-21));
        let (a4, b4) = pair_plus(a3, b3, -(turns * 8.4784276603689e-32));
        high = a4;
        low = b4;
        if size == 1.0 {
            return ((count as i32).rem_euclid(4), high, low);
        }
    }
}
fn quarter_degrees(degrees: f64) -> (i32, f64) {
    if !finite(degrees) {
        return (0, degrees - degrees);
    }
    let turn = degrees % 360.0;
    let count = (turn / 90.0 + 0.5).floor();
    ((count as i32).rem_euclid(4), turn - 90.0 * count)
}
fn sin_of_degrees(quadrant: i32, rest: f64) -> f64 {
    let size = abs(rest);
    if size != 30.0 && size != 45.0 {
        return sin_of_quadrant(quadrant, rest * 0.017453292519943295, 0.0);
    }
    let q = quadrant % 4;
    let value = if size == 45.0 {
        0.7071067811865476
    } else if q % 2 == 0 {
        0.5
    } else {
        0.8660254037844386
    };
    if (q >= 2) != (q % 2 == 0 && rest < 0.0) {
        -value
    } else {
        value
    }
}
fn sin_of_quadrant(quadrant: i32, a: f64, b: f64) -> f64 {
    let q = quadrant % 4;
    let value = if q % 2 == 0 {
        small_sin(a, b)
    } else {
        small_cos(a, b)
    };
    if q >= 2 { -value } else { value }
}
fn small_sin(x: f64, y: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = 0.00833333333332249
        + z * (-0.0001984126982985795 + z * 2.7557313707070068e-6)
        + z * w * (-2.5050760253406863e-8 + z * 1.58969099521155e-10);
    let v = z * x;
    x - ((z * (0.5 * y - v * r) - y) - v * -0.16666666666666632)
}
fn small_cos(x: f64, y: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = z * (0.0416666666666666 + z * (-0.001388888888887411 + z * 2.480158728947673e-5))
        + w * w
            * (-2.7557314351390663e-7 + z * (2.087572321298175e-9 + z * -1.1359647557788195e-11));
    let half = 0.5 * z;
    let rest = 1.0 - half;
    rest + (((1.0 - rest) - half) + (z * r - x * y))
}

fn atan_tail(x: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let odd = z
        * (0.3333333333333293
            + w * (0.14285714272503466
                + w * (0.09090887133436507
                    + w * (0.06661073137387531
                        + w * (0.049768779946159324 + w * 0.016285820115365782)))));
    let even = w
        * (-0.19999999999876483
            + w * (-0.11111110405462356
                + w * (-0.0769187620504483
                    + w * (-0.058335701337905735 + w * -0.036531572744216916))));
    odd + even
}
fn atan_near(x: f64, high: f64, low: f64) -> f64 {
    high - ((x * atan_tail(x) - low) - x)
}

fn ln_tail(s: f64) -> f64 {
    let z = s * s;
    let w = z * z;
    let even = w * (0.3999999999940942 + w * (0.22222198432149784 + w * 0.15313837699209373));
    let odd = z
        * (0.6666666666666735
            + w * (0.2857142874366239 + w * (0.1818357216161805 + w * 0.14798198605116586)));
    odd + even
}
fn ln_pair(x: f64) -> (f64, f64) {
    let (m, k) = split_exponent(x);
    let n = f64::from(k);
    let below = plus(m, 1.0);
    let above = m - 1.0;
    let s1 = above / below.0;
    let (p, e) = times(s1, below.0);
    let s = plus(s1, (((above - p) - e) - s1 * below.1) / below.0);
    let z = pairs_times(s, s);
    let c = z.0;
    let tail = 0.1111111111111111
        + c * (0.09090909090909091
            + c * (0.07692307692307693
                + c * (0.06666666666666667
                    + c * (0.058823529411764705
                        + c * (0.05263157894736842
                            + c * (0.047619047619047616
                                + c * (0.043478260869565216
                                    + c * (0.04
                                        + c * (0.037037037037037035
                                            + c * 0.034482758620689655)))))))));
    let r7 = pairs_plus((0.14285714285714285, 7.93016446160826e-18), times(c, tail));
    let r5 = pairs_plus((0.2, -1.1102230246251566e-17), pairs_times(z, r7));
    let r3 = pairs_plus(
        (0.3333333333333333, 1.850371707708594e-17),
        pairs_times(z, r5),
    );
    let cubic = pairs_times(pairs_times(s, z), r3);
    let half = pairs_plus(s, cubic);
    let whole = pairs_plus(
        (n * 0.6931471803691238, 0.0),
        times(n, 1.9082149292705877e-10),
    );
    pairs_plus(whole, (2.0 * half.0, 2.0 * half.1))
}
fn exp_sum(x: f64, y: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.782712893384 {
        return INFINITY;
    }
    if x < -745.1332191019411 {
        return 0.0;
    }
    let k = (x * 1.4426950408889634 + 0.5).floor();
    let high = x - k * 0.6931471803691238;
    let low = k * 1.9082149292705877e-10 - y;
    let r = high - low;
    let t = r * r;
    let c = r - t
        * (0.16666666666666602
            + t * (-0.0027777777777015593
                + t * (6.613756321437934e-5
                    + t * (-1.6533902205465252e-6 + t * 4.1381367970572385e-8))));
    scaled(1.0 - ((low - (r * c) / (2.0 - c)) - high), k as i32)
}

fn exp_narrow(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 89.0 {
        return INFINITY;
    }
    if x < -104.0 {
        return 0.0;
    }
    let k = (x * 1.4426950408889634 + 0.5).floor();
    let r = (x - k * 0.6931471803691238) - k * 1.9082149292705877e-10;
    let t = r * r;
    let c = r - t
        * (0.16666666666666602
            + t * (-0.0027777777777015593
                + t * (6.613756321437934e-5
                    + t * (-1.6533902205465252e-6 + t * 4.1381367970572385e-8))));
    (1.0 + (r + r * c / (2.0 - c))) * power_of_two(k as i32)
}
fn ln_narrow(x: f64) -> f64 {
    let mut m = x;
    let mut k = 0;
    if m < 5.421010862427522e-20 {
        m *= 7.922816251426434e28;
        k = -96;
    }
    let mut step = 64;
    let mut size: f64 = 18446744073709551616.0;
    while step > 0 {
        if m >= size {
            m /= size;
            k += step;
        } else if m * size < 2.0 {
            m *= size;
            k -= step;
        }
        step /= 2;
        size = size.sqrt();
    }
    if m > 1.4142135623730951 {
        m /= 2.0;
        k += 1;
    } else if m < 0.7071067811865476 {
        m *= 2.0;
        k -= 1;
    }
    let n = f64::from(k);
    let f = m - 1.0;
    let s = f / (2.0 + f);
    let half = 0.5 * f * f;
    n * 0.6931471803691238 - ((half - (s * (half + ln_tail(s)) + n * 1.9082149292705877e-10)) - f)
}
