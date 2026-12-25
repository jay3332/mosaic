//! Checks `mosaic_ir::math`, the port of `std/core/math.mos`, against the platform's library, and the two sources against
//! each other.

#![allow(clippy::approx_constant)]

use mosaic_ir::math;

/// A small deterministic generator (splitmix64).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.next() >> 11) as f64 / (1u64 << 53) as f64)
    }
    /// Any size between `2^low` and `2^high`, any sign.
    fn wide(&mut self, low: f64, high: f64) -> f64 {
        let x = self.range(low, high).exp2();
        if self.next() & 1 == 0 { x } else { -x }
    }
}

/// Distance in units in the last place of `want`.
fn ulps(got: f64, want: f64) -> f64 {
    if got == want || (got.is_nan() && want.is_nan()) {
        return 0.0;
    }
    if !got.is_finite() || !want.is_finite() {
        return f64::INFINITY;
    }
    let size = want.abs().max(f64::MIN_POSITIVE);
    let unit = f64::from_bits(size.to_bits() + 1) - size;
    ((got - want) / unit).abs()
}

const ROUNDS: u32 = 200_000;

/// How far off the platform's library is itself. Ours gives the same results everywhere, so it is enough to compare
/// closely on Linux, where the library is nearly exact.
const THEIR_ERROR: f64 = if cfg!(target_os = "linux") { 0.0 } else { 2.0 };

fn check1(
    name: &str,
    ours: fn(f64) -> f64,
    theirs: fn(f64) -> f64,
    limit: f64,
    mut input: impl FnMut() -> f64,
) {
    let mut worst = (0.0, 0.0);
    for _ in 0..ROUNDS {
        let x = input();
        let d = ulps(ours(x), theirs(x));
        if d > worst.0 {
            worst = (d, x);
        }
    }
    assert!(
        worst.0 <= limit + THEIR_ERROR,
        "{name}({:?}) = {:?}, should be {:?}: {} ulps",
        worst.1,
        ours(worst.1),
        theirs(worst.1),
        worst.0
    );
}

#[test]
fn trigonometry() {
    let mut r = Rng(1);
    for (low, high) in [(-30.0, 1.0), (0.0, 10.0), (10.0, 30.0), (30.0, 50.0)] {
        check1("sin", math::sin, f64::sin, 1.0, || r.wide(low, high));
        check1("cos", math::cos, f64::cos, 1.0, || r.wide(low, high));
        check1("tan", math::tan, f64::tan, 2.0, || r.wide(low, high));
    }
    // Near multiples of π/2, where most digits cancel.
    for i in 1..20_000u32 {
        let x = f64::from(i) * std::f64::consts::FRAC_PI_2;
        for x in [
            x,
            f64::from_bits(x.to_bits() + 1),
            f64::from_bits(x.to_bits() - 1),
        ] {
            assert!(
                ulps(math::sin(x), x.sin()) <= 1.0 + THEIR_ERROR,
                "sin({x:?})"
            );
            assert!(
                ulps(math::cos(x), x.cos()) <= 1.0 + THEIR_ERROR,
                "cos({x:?})"
            );
        }
    }
    check1("arc", math::arc, f64::atan, 1.0, || r.wide(-30.0, 60.0));
    check1(
        "asin",
        math::asin,
        |x| x.asin().to_degrees(),
        4.0,
        || r.range(-1.0, 1.0),
    );
    check1(
        "acos",
        math::acos,
        |x| x.acos().to_degrees(),
        4.0,
        || r.range(-1.0, 1.0),
    );
    for _ in 0..ROUNDS {
        let (y, x) = (r.wide(-20.0, 20.0), r.wide(-20.0, 20.0));
        let (got, want) = (math::direction(y, x), y.atan2(x));
        assert!(
            ulps(got, want) <= 2.0 + THEIR_ERROR,
            "direction({y:?}, {x:?}) = {got:?}, should be {want:?}"
        );
    }
}

#[test]
fn exponentials() {
    let mut r = Rng(2);
    check1("exp", math::exp, f64::exp, 1.0, || r.range(-20.0, 20.0));
    check1("exp", math::exp, f64::exp, 1.0, || r.range(-745.2, 709.9));
    check1("exp", math::exp, f64::exp, 1.0, || r.wide(-60.0, 0.0));
    check1("ln", math::ln, f64::ln, 1.0, || {
        r.wide(-1074.0, 1023.9).abs()
    });
    check1("ln", math::ln, f64::ln, 1.0, || r.range(0.5, 2.0));
    check1("log2", math::log2, f64::log2, 2.0, || {
        r.wide(-40.0, 40.0).abs()
    });
    check1("log10", math::log10, f64::log10, 2.0, || {
        r.wide(-40.0, 40.0).abs()
    });
    check1("cbrt", math::cbrt, f64::cbrt, 1.0, || {
        r.wide(-1074.0, 1023.9)
    });
    let mut worst = (0.0, 0.0, 0.0);
    for i in 0..ROUNDS {
        let (x, y) = if i % 2 == 0 {
            (r.wide(-10.0, 10.0).abs(), r.range(-30.0, 30.0))
        } else {
            (r.wide(-300.0, 300.0).abs(), r.range(-3.0, 3.0))
        };
        let d = ulps(math::pow(x, y), x.powf(y));
        if d > worst.0 {
            worst = (d, x, y);
        }
        let (a, b) = (r.wide(-1060.0, 1022.0), r.wide(-1060.0, 1022.0));
        assert!(
            ulps(math::hypot(a, b), a.hypot(b)) <= 2.0,
            "hypot({a:?}, {b:?})"
        );
        let (a, b) = (r.range(-1e3, 1e3), r.range(-1e3, 1e3));
        assert!(
            ulps(math::hypot(a, b), a.hypot(b)) <= 1.0,
            "hypot({a:?}, {b:?})"
        );
    }
    assert!(
        worst.0 <= 1.0,
        "pow({:?}, {:?}): {} ulps",
        worst.1,
        worst.2,
        worst.0
    );
}

/// Large and small sides are scaled on the way, which may not round once more.
#[test]
fn diagonals_are_as_exact_at_every_size() {
    let mut r = Rng(1);
    for _ in 0..2000 {
        let (a, b) = (r.range(-4.0, 4.0), r.range(-4.0, 4.0));
        let wanted = math::hypot(a, b);
        for power in [-900, -500, 520, 1000] {
            let scale = f64::from(power).exp2();
            assert_eq!(
                math::hypot(a * scale, b * scale),
                wanted * scale,
                "{a:?} and {b:?}, times 2^{power}"
            );
        }
    }
}

#[test]
fn exact_results() {
    for i in -30..=30 {
        assert_eq!(math::pow(2.0, f64::from(i)), f64::from(i).exp2());
        assert_eq!(math::log2(f64::from(i).exp2()), f64::from(i));
    }
    for i in 0..=22 {
        let ten = 10f64.powi(i);
        assert_eq!(math::pow(10.0, f64::from(i)), ten);
        assert_eq!(math::log10(ten), f64::from(i));
    }
    for i in 0..=1000 {
        let x = f64::from(i);
        assert_eq!(math::cbrt(x * x * x), x);
        assert_eq!(math::cbrt(-x * x * x), -x);
        assert_eq!(math::pow(x * x, 0.5), x);
        assert_eq!(math::hypot(3.0 * x, 4.0 * x), 5.0 * x);
    }
    for (degrees, sin, cos) in [
        (0.0, 0.0, 1.0),
        (90.0, 1.0, 0.0),
        (180.0, 0.0, -1.0),
        (-90.0, -1.0, 0.0),
        (270.0, -1.0, 0.0),
        (36000.0, 0.0, 1.0),
    ] {
        assert_eq!(math::sin_degrees(degrees), sin);
        assert_eq!(math::cos_degrees(degrees), cos);
    }
    // Nothing is nearer: with 50 digits, they are 0.70710678118654752440… and 0.86602540378443864676….
    let sixty = 0.866_025_403_784_438_6;
    let of_eight = [0.0, 0.707_106_781_186_547_6, 1.0, 0.707_106_781_186_547_6];
    let of_twelve = [0.0, 0.5, sixty, 1.0, sixty, 0.5];
    for turn in [-720, -360, 0, 360, 3600] {
        for i in 0..8 {
            let expected = if i < 4 { of_eight[i] } else { -of_eight[i - 4] };
            let degrees = f64::from(turn) + 45.0 * i as f64;
            assert_eq!(math::sin_degrees(degrees), expected);
            assert_eq!(math::cos_degrees(degrees - 90.0), expected);
        }
        for i in 0..12 {
            let expected = if i < 6 {
                of_twelve[i]
            } else {
                -of_twelve[i - 6]
            };
            let degrees = f64::from(turn) + 30.0 * i as f64;
            assert_eq!(math::sin_degrees(degrees), expected);
            assert_eq!(math::cos_degrees(degrees - 90.0), expected);
        }
    }
    assert!((math::sin_degrees(30.0) - 0.5).abs() < 2e-16);
    // The tangent of 90° is infinite, and that of -90° is negative.
    for degrees in [-450.0, -270.0, -90.0, 90.0, 270.0, 450.0] {
        assert_eq!(math::cos_degrees(degrees).to_bits(), 0);
    }
    for (x, asin, acos) in [
        (0.0, 0.0, 90.0),
        (0.5, 30.0, 60.0),
        (-0.5, -30.0, 120.0),
        (1.0, 90.0, 0.0),
        (-1.0, -90.0, 180.0),
    ] {
        assert_eq!(math::asin(x), asin);
        assert_eq!(math::acos(x), acos);
    }
    for (y, x, angle) in [
        (0.0, 1.0, 0.0),
        (3.0, 3.0, 45.0),
        (1.0, 0.0, 90.0),
        (0.1, -0.1, 135.0),
        (0.0, -1.0, 180.0),
        (-7.0, -7.0, -135.0),
        (-1.0, 0.0, -90.0),
    ] {
        assert_eq!(math::atan2(y, x), angle);
    }
}

#[test]
fn special_values() {
    let special = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        -0.5,
        2.0,
        3.0,
        -3.0,
        1e300,
        -1e300,
        5e-324,
        -5e-324,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let same = |name: &str, got: f64, want: f64| {
        assert!(
            (got.is_nan() && want.is_nan())
                || (got == want && got.is_sign_negative() == want.is_sign_negative())
                // Next to zero, the system's own functions differ from each other.
                || (got.abs().max(want.abs()) < 1e-300 && got.is_sign_negative() == want.is_sign_negative())
                || (want.is_finite() && want != 0.0 && ulps(got, want) <= 2.0),
            "{name} = {got:?}, should be {want:?}"
        );
    };
    for x in special {
        same(&format!("exp({x:?})"), math::exp(x), x.exp());
        same(&format!("ln({x:?})"), math::ln(x), x.ln());
        same(&format!("cbrt({x:?})"), math::cbrt(x), x.cbrt());
        same(
            &format!("atan({x:?})"),
            math::atan(x),
            x.atan().to_degrees(),
        );
        same(
            &format!("asin({x:?})"),
            math::asin(x),
            x.asin().to_degrees(),
        );
        same(
            &format!("acos({x:?})"),
            math::acos(x),
            x.acos().to_degrees(),
        );
        if x.abs() < 1e15 || !x.is_finite() {
            same(&format!("sin({x:?})"), math::sin(x), x.sin());
            same(&format!("cos({x:?})"), math::cos(x), x.cos());
            same(&format!("tan({x:?})"), math::tan(x), x.tan());
        } else {
            assert!(math::sin(x).abs() <= 1.0);
        }
        for y in special {
            same(
                &format!("atan2({x:?}, {y:?})"),
                math::atan2(x, y),
                x.atan2(y).to_degrees(),
            );
            same(&format!("pow({x:?}, {y:?})"), math::pow(x, y), x.powf(y));
            same(
                &format!("hypot({x:?}, {y:?})"),
                math::hypot(x, y),
                x.hypot(y),
            );
        }
    }
}

/// Every `func name` with the decimal numbers in its body, in order.
fn numbers(source: &str, keyword: &str) -> Vec<(String, Vec<f64>)> {
    let mut out: Vec<(String, Vec<f64>)> = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with("//") {
            continue;
        }
        let code = line.strip_prefix("pub ").unwrap_or(line);
        if let Some(rest) = code.strip_prefix(keyword) {
            let name = rest.split(['(', '<']).next().unwrap_or_default().trim();
            out.push((name.to_string(), Vec::new()));
        }
        let mut word = String::new();
        for c in code.chars().chain([' ']) {
            let exponent_sign =
                c == '-' && word.ends_with('e') && word.starts_with(|c: char| c.is_ascii_digit());
            if c.is_alphanumeric() || c == '.' || c == '_' || exponent_sign {
                word.push(c);
                continue;
            }
            if word.starts_with(|c: char| c.is_ascii_digit())
                && word.contains(['.', 'e'])
                && let Ok(n) = word.parse::<f64>()
                && let Some(last) = out.last_mut()
            {
                last.1.push(n);
            }
            word.clear();
        }
    }
    out
}

/// The sine of a `float32` from 1e8 on. Whole numbers say what is left of the angle without whole turns: `math::sin` has too few digits for that.
fn sine_of_large(x: f64) -> f64 {
    // The first bits of 2/π behind the point.
    const TWO_OVER_PI: [u32; 8] = [
        0xA2F9_836E,
        0x4E44_1529,
        0xFC27_57D1,
        0xF534_DDC0,
        0xDB62_9599,
        0x3C43_9041,
        0xFE51_63AB,
        0xDEBB_C561,
    ];
    let bits = (x as f32).to_bits();
    let digits = u128::from(bits & 0x7F_FFFF | 0x80_0000);
    let exponent = (bits >> 23 & 0xFF) as usize - 150;
    // 96 bits, of which the first one counts two quarter turns.
    let part = (exponent - 2..exponent + 94).fold(0, |part, i| {
        part << 1 | u128::from(TWO_OVER_PI[i / 32] >> (31 - i % 32) & 1)
    });
    let turns = (digits * part) & ((1 << 96) - 1);
    let quarter = (turns + (1 << 93)) >> 94;
    let rest = turns as i128 - ((quarter as i128) << 94);
    let angle = rest as f64 * 2.0_f64.powi(-94) * std::f64::consts::FRAC_PI_2;
    let sine = if quarter & 1 == 0 {
        math::sin(angle)
    } else {
        math::cos(angle)
    };
    if (quarter & 2 != 0) == (x < 0.0) {
        sine
    } else {
        -sine
    }
}

/// The functions of `float32` give what the more precise ones for `float` give, rounded, except for a few arguments in a billion, where they give
/// the number beside it. More arguments with `MATH_ROUNDS`, and the counts with `--nocapture`.
#[test]
fn float32_is_rounded_right() {
    let rounds = std::env::var("MATH_ROUNDS").map_or(ROUNDS, |rounds| rounds.parse().unwrap());
    let mut r = Rng(7);
    let narrow = |x: f64| f64::from(x as f32);
    // How many arguments, and how many wrong results.
    let mut counts = [("sin", 0_u64, 0_u64), ("exp", 0, 0), ("pow", 0, 0)];
    let mut check = |which: usize, got: f64, want: f64, x: f64, y: f64| {
        let (name, tried, wrong) = &mut counts[which];
        *tried += 1;
        if got.to_bits() == narrow(want).to_bits() || got.is_nan() && want.is_nan() {
            return;
        }
        *wrong += 1;
        let apart = (got as f32).to_bits().abs_diff((want as f32).to_bits());
        assert!(apart == 1, "{name}({x:?}, {y:?}) = {got:?}, not {want:?}");
    };
    for _ in 0..rounds {
        for x in [
            r.range(-10.0, 10.0),
            r.wide(-20.0, 27.0),
            r.wide(27.0, 128.0),
            r.wide(-13.0, -9.0),
        ]
        .map(narrow)
        {
            let is_large = x.abs() >= 1e8 && x.is_finite();
            let want = if is_large { sine_of_large } else { math::sin };
            check(0, math::sin_float32(x), want(x), x, 0.0);
        }
        for x in [r.range(-5.0, 5.0), r.range(-110.0, 95.0)].map(narrow) {
            check(1, math::exp_float32(x), math::exp(x), x, 0.0);
        }
        // Halves too, because `pow` multiplies for those.
        let halves = r.range(-40.0, 40.0).floor() / 2.0;
        for (x, y) in [
            (r.range(0.0, 1.0), r.range(0.0, 3.0)),
            (r.range(0.0, 1000.0), r.range(-3.0, 3.0)),
            (r.wide(-149.0, 128.0).abs(), r.range(-30.0, 30.0)),
            (r.range(0.0, 2000.0).floor() / 16.0, halves),
        ] {
            let x = narrow(x);
            check(2, math::pow_float32(x, y), math::pow(x, y), x, y);
        }
    }
    let infinity = f64::INFINITY;
    for x in [
        0.0,
        -0.0,
        1.0,
        -1.0,
        2.0,
        -2.0,
        infinity,
        -infinity,
        f64::NAN,
    ] {
        check(0, math::sin_float32(x), math::sin(x), x, 0.0);
        check(1, math::exp_float32(x), math::exp(x), x, 0.0);
        for y in [
            0.0,
            1.0,
            -1.0,
            2.0,
            3.0,
            0.5,
            1e40,
            infinity,
            -infinity,
            f64::NAN,
        ] {
            check(2, math::pow_float32(x, y), math::pow(x, y), x, y);
        }
    }
    for (name, tried, wrong) in counts {
        println!("{name}: {wrong} of {tried} are wrong");
        assert!(
            wrong <= 1 + tried / 10_000_000,
            "{name}: {wrong} of {tried}"
        );
    }
}

#[test]
fn both_sources_have_the_same_numbers() {
    let mosaic = numbers(include_str!("../../../std/core/math.mos"), "func ");
    let rust = numbers(include_str!("../src/math.rs"), "fn ");
    let mut compared = 0;
    for (name, want) in &mosaic {
        // Methods on `deg` are thin wrappers with the same names as those on `float`; the first of each name is compared.
        if mosaic
            .iter()
            .find(|(n, _)| n == name)
            .is_none_or(|(_, first)| !std::ptr::eq(first, want))
        {
            continue;
        }
        let Some((_, got)) = rust.iter().find(|(n, _)| n == name) else {
            continue;
        };
        let clean = |v: &Vec<f64>| {
            v.iter()
                .copied()
                .filter(|n| *n != 3.141592653589793)
                .collect::<Vec<_>>()
        };
        assert_eq!(clean(got), clean(want), "numbers in `{name}`");
        compared += 1;
    }
    assert!(compared > 25, "only {compared} functions compared");
}

#[test]
fn constants_are_those_of_msun() {
    // Shortest decimal forms against the bit patterns published with the algorithms.
    for (decimal, bits) in [
        (0.6931471803691238, 0x3FE6_2E42_FEE0_0000u64),
        (1.9082149292705877e-10, 0x3DEA_39EF_3579_3C76),
        (1.4426950408889634, 0x3FF7_1547_652B_82FE),
        (0.6366197723675814, 0x3FE4_5F30_6DC9_C883),
        (1.5707963267341256, 0x3FF9_21FB_5440_0000),
        (6.077100506303966e-11, 0x3DD0_B461_1A60_0000),
        (2.0222662487111665e-21, 0x3BA3_198A_2E00_0000),
        (8.4784276603689e-32, 0x397B_839A_2520_49C1),
        (-0.16666666666666632, 0xBFC5_5555_5555_5549),
        (0.00833333333332249, 0x3F81_1111_1110_F8A6),
        (-0.0001984126982985795, 0xBF2A_01A0_19C1_61D5),
        (2.7557313707070068e-6, 0x3EC7_1DE3_57B1_FE7D),
        (-2.5050760253406863e-8, 0xBE5A_E5E6_8A2B_9CEB),
        (1.58969099521155e-10, 0x3DE5_D93A_5ACF_D57C),
        (0.0416666666666666, 0x3FA5_5555_5555_554C),
        (-0.001388888888887411, 0xBF56_C16C_16C1_5177),
        (2.480158728947673e-5, 0x3EFA_01A0_19CB_1590),
        (-2.7557314351390663e-7, 0xBE92_7E4F_809C_52AD),
        (2.087572321298175e-9, 0x3E21_EE9E_BDB4_B1C4),
        (-1.1359647557788195e-11, 0xBDA8_FAE9_BE88_38D4),
        (0.16666666666666602, 0x3FC5_5555_5555_553E),
        (-0.0027777777777015593, 0xBF66_C16C_16BE_BD93),
        (6.613756321437934e-5, 0x3F11_566A_AF25_DE2C),
        (-1.6533902205465252e-6, 0xBEBB_BD41_C5D2_6BF1),
        (4.1381367970572385e-8, 0x3E66_3769_72BE_A4D0),
        (0.6666666666666735, 0x3FE5_5555_5555_5593),
        (0.3999999999940942, 0x3FD9_9999_9997_FA04),
        (0.2857142874366239, 0x3FD2_4924_9422_9359),
        (0.22222198432149784, 0x3FCC_71C5_1D8E_78AF),
        (0.1818357216161805, 0x3FC7_4664_96CB_03DE),
        (0.15313837699209373, 0x3FC3_9A09_D078_C69F),
        (0.14798198605116586, 0x3FC2_F112_DF3E_5244),
        (0.4636476090008061, 0x3FDD_AC67_0561_BB4F),
        (2.2698777452961687e-17, 0x3C7A_2B7F_222F_65E2),
        (3.061616997868383e-17, 0x3C81_A626_3314_5C07),
        (0.982793723247329, 0x3FEF_730B_D281_F69B),
        (1.3903311031230998e-17, 0x3C70_0788_7AF0_CBBD),
        (6.123233995736766e-17, 0x3C91_A626_3314_5C07),
        (0.3333333333333293, 0x3FD5_5555_5555_550D),
        (-0.19999999999876483, 0xBFC9_9999_9998_EBC4),
        (0.14285714272503466, 0x3FC2_4924_9200_83FF),
        (-0.11111110405462356, 0xBFBC_71C6_FE23_1671),
        (0.09090887133436507, 0x3FB7_45CD_C54C_206E),
        (-0.0769187620504483, 0xBFB3_B0F2_AF74_9A6D),
        (0.06661073137387531, 0x3FB1_0D66_A0D0_3D51),
        (-0.058335701337905735, 0xBFAD_DE2D_52DE_FD9A),
        (0.049768779946159324, 0x3FA9_7B4B_2476_0DEB),
        (-0.036531572744216916, 0xBFA2_B444_2C6A_6C2F),
        (0.016285820115365782, 0x3F90_AD3A_E322_DA11),
        (0.4342944819032518, 0x3FDB_CB7B_1526_E50E),
        (0.30102999566361177, 0x3FD3_4413_509F_6000),
        (3.694239077158931e-13, 0x3D59_FEF3_11F1_2B36),
    ] {
        let d: f64 = decimal;
        assert_eq!(
            d.to_bits(),
            bits,
            "{decimal:?} should be {:?}",
            f64::from_bits(bits)
        );
    }
}
