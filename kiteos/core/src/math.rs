//! no_std float math (f32 for graphics, f64 for the script VM). No libm dependency.

pub const PI: f32 = 3.141_592_7;

#[inline]
pub fn absf(x: f32) -> f32 {
    if x < 0.0 {
        -x
    } else {
        x
    }
}
#[inline]
pub fn minf(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}
#[inline]
pub fn maxf(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}
#[inline]
pub fn clampf(x: f32, lo: f32, hi: f32) -> f32 {
    maxf(lo, minf(hi, x))
}
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
#[inline]
pub fn floorf(x: f32) -> f32 {
    let i = x as i32 as f32;
    if i > x {
        i - 1.0
    } else {
        i
    }
}
#[inline]
pub fn ceilf(x: f32) -> f32 {
    let i = x as i32 as f32;
    if i < x {
        i + 1.0
    } else {
        i
    }
}
#[inline]
pub fn roundf(x: f32) -> f32 {
    floorf(x + 0.5)
}
pub fn sqrtf(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits(0x1fbd_1df5u32.wrapping_add(x.to_bits() >> 1));
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y
}
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clampf((x - e0) / (e1 - e0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn sinf(x: f32) -> f32 {
    // reduce to [-pi, pi]
    let two_pi = 2.0 * PI;
    let mut a = x - floorf(x / two_pi + 0.5) * two_pi;
    // fold into [-pi/2, pi/2]
    if a > PI / 2.0 {
        a = PI - a;
    } else if a < -PI / 2.0 {
        a = -PI - a;
    }
    let a2 = a * a;
    a * (1.0 - a2 / 6.0 * (1.0 - a2 / 20.0 * (1.0 - a2 / 42.0 * (1.0 - a2 / 72.0))))
}
#[inline]
pub fn cosf(x: f32) -> f32 {
    sinf(x + PI / 2.0)
}

// ---------- f64 for the script VM ----------
pub fn floor(x: f64) -> f64 {
    if !(x > -9.0e15 && x < 9.0e15) {
        return x;
    }
    let i = x as i64 as f64;
    if i > x {
        i - 1.0
    } else {
        i
    }
}
pub fn sqrt(x: f64) -> f64 {
    if x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 || x.is_infinite() {
        return x;
    }
    let mut y = f64::from_bits(0x1ff7_a3be_a91d_9b1bu64.wrapping_add(x.to_bits() >> 1));
    for _ in 0..5 {
        y = 0.5 * (y + x / y);
    }
    y
}
const PI64: f64 = 3.141_592_653_589_793;
pub fn sin(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return f64::NAN;
    }
    let two_pi = 2.0 * PI64;
    let mut a = x - floor(x / two_pi + 0.5) * two_pi;
    if a > PI64 / 2.0 {
        a = PI64 - a;
    } else if a < -PI64 / 2.0 {
        a = -PI64 - a;
    }
    let a2 = a * a;
    let mut term = a;
    let mut sum = a;
    let mut n = 1.0;
    for _ in 0..9 {
        term *= -a2 / ((n + 1.0) * (n + 2.0));
        sum += term;
        n += 2.0;
    }
    sum
}
pub fn cos(x: f64) -> f64 {
    sin(x + PI64 / 2.0)
}
pub fn exp(x: f64) -> f64 {
    if x > 709.0 {
        return f64::INFINITY;
    }
    if x < -745.0 {
        return 0.0;
    }
    // exp(x) = 2^k * exp(r)
    let ln2 = 0.693_147_180_559_945_3;
    let k = floor(x / ln2 + 0.5);
    let r = x - k * ln2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for i in 1..18 {
        term *= r / (i as f64);
        sum += term;
    }
    let mut res = sum;
    let mut kk = k as i32;
    while kk > 0 {
        res *= 2.0;
        kk -= 1;
    }
    while kk < 0 {
        res *= 0.5;
        kk += 1;
    }
    res
}
pub fn ln(x: f64) -> f64 {
    if x < 0.0 || x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    // x = m * 2^e with m in [0.75,1.5)
    let mut m = x;
    let mut e = 0i32;
    while m >= 1.5 {
        m *= 0.5;
        e += 1;
    }
    while m < 0.75 {
        m *= 2.0;
        e -= 1;
    }
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let mut term = z;
    let mut sum = 0.0;
    let mut n = 1.0;
    for _ in 0..30 {
        sum += term / n;
        term *= z2;
        n += 2.0;
    }
    2.0 * sum + (e as f64) * 0.693_147_180_559_945_3
}
pub fn pow(x: f64, y: f64) -> f64 {
    if y == 0.0 {
        return 1.0;
    }
    if y == floor(y) && y.abs() < 1024.0 {
        let mut n = y.abs() as u32;
        let mut base = x;
        let mut r = 1.0;
        while n > 0 {
            if n & 1 == 1 {
                r *= base;
            }
            base *= base;
            n >>= 1;
        }
        return if y < 0.0 { 1.0 / r } else { r };
    }
    if x <= 0.0 {
        return f64::NAN;
    }
    exp(y * ln(x))
}
pub fn atan(x: f64) -> f64 {
    // reduce |x|>1 via atan(x)=pi/2-atan(1/x); then series with argument halving
    let neg = x < 0.0;
    let mut a = x.abs();
    let inv = a > 1.0;
    if inv {
        a = 1.0 / a;
    }
    // two halvings: atan(a) = 2*atan(a/(1+sqrt(1+a^2)))
    for _ in 0..3 {
        a = a / (1.0 + sqrt(1.0 + a * a));
    }
    let a2 = a * a;
    let mut term = a;
    let mut sum = a;
    let mut n = 1.0;
    for _ in 0..12 {
        term *= -a2;
        n += 2.0;
        sum += term / n;
    }
    let mut r = sum * 8.0;
    if inv {
        r = PI64 / 2.0 - r;
    }
    if neg {
        -r
    } else {
        r
    }
}
pub fn atan2(y: f64, x: f64) -> f64 {
    if x > 0.0 {
        atan(y / x)
    } else if x < 0.0 {
        if y >= 0.0 {
            atan(y / x) + PI64
        } else {
            atan(y / x) - PI64
        }
    } else if y > 0.0 {
        PI64 / 2.0
    } else if y < 0.0 {
        -PI64 / 2.0
    } else {
        0.0
    }
}

/// Small deterministic PRNG (xorshift64*) used by games and the script VM.
#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as u32
        }
    }
}
