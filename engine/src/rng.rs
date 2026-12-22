//! Counter-based randomness and integer noise.
//!
//! There is no generator state. Every draw is a pure function of
//! `(seed, year, purpose, who, whom)`, so one realm rolling an extra die never
//! shifts anyone else's luck. Two histories that share a past therefore differ
//! only through cause and effect, not through a scrambled random stream.

/// What a draw is for. Distinct purposes give independent streams.
#[derive(Clone, Copy)]
#[repr(u64)]
pub enum P {
    Terrain = 1,
    Climate,
    Tribe,
    Site,
    Found,
    Invent,
    InventPick,
    Learn,
    War,
    Battle,
    Raze,
    Peace,
    Revolt,
    RevoltWar,
    Ruler,
    Trait,
    Crisis,
    Plague,
    Spread,
    Death,
    Wonder,
    Culture,
    Name,
    Colour,
    Text,
    Forget,
    Flee,
}

/// SplitMix64 finaliser: a cheap, well-mixed 64-bit permutation.
#[inline]
pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// FNV-1a, then mixed. Turns the seed word into 64 bits.
pub fn hash_str(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in s.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    mix(h)
}

#[inline]
pub fn draw(seed: u64, year: i32, p: P, a: u64, b: u64) -> u64 {
    let h = mix(seed ^ ((year as u32 as u64) << 32) ^ p as u64);
    mix(mix(h ^ a).wrapping_add(b))
}

/// Uniform in `0..n` (multiply-shift; `n` must fit in 32 bits).
#[inline]
pub fn below(r: u64, n: u64) -> u64 {
    ((r >> 32) * n) >> 32
}

/// True with probability `ppm` in a million.
#[inline]
pub fn chance(r: u64, ppm: i64) -> bool {
    ppm > 0 && (below(r, 1_000_000) as i64) < ppm
}

/// Integer square root (floor), for non-negative input.
pub fn isqrt(n: i64) -> i64 {
    if n < 2 {
        return n.max(0);
    }
    let mut x = 1i64 << ((64 - n.leading_zeros()).div_ceil(2));
    loop {
        let y = (x + n / x) >> 1;
        if y >= x {
            return x;
        }
        x = y;
    }
}

const ONE: i64 = 1 << 16;

fn fade(t: i64) -> i64 {
    // 6t^5 - 15t^4 + 10t^3 in Q16
    let t3 = (((t * t) >> 16) * t) >> 16;
    let inner = ((t * (t * 6 - 15 * ONE)) >> 16) + 10 * ONE;
    (t3 * inner) >> 16
}

/// Gradient noise at a Q16 coordinate. Output is Q16, roughly -1..1.
pub fn noise(seed: u64, x: i64, y: i64) -> i64 {
    let (ix, iy) = (x >> 16, y >> 16);
    let (fx, fy) = (x & (ONE - 1), y & (ONE - 1));
    let corner = |cx: i64, cy: i64| -> i64 {
        let h = mix(seed ^ ((ix + cx) as u64).wrapping_mul(0x9E37_79B1) ^ (((iy + cy) as u64) << 32));
        let (dx, dy) = (fx - cx * ONE, fy - cy * ONE);
        // Eight unit-ish gradients (diagonals scaled by ~0.707 = 181/256).
        match h >> 61 {
            0 => dx,
            1 => -dx,
            2 => dy,
            3 => -dy,
            4 => ((dx + dy) * 181) >> 8,
            5 => ((dx - dy) * 181) >> 8,
            6 => ((dy - dx) * 181) >> 8,
            _ => ((-dx - dy) * 181) >> 8,
        }
    };
    let (u, v) = (fade(fx), fade(fy));
    let lerp = |a: i64, b: i64, t: i64| a + (((b - a) * t) >> 16);
    let top = lerp(corner(0, 0), corner(1, 0), u);
    let bot = lerp(corner(0, 1), corner(1, 1), u);
    (lerp(top, bot, v) * 3) >> 1
}

/// Fractal sum of `oct` octaves starting at the given Q16 coordinate.
pub fn fbm(seed: u64, x: i64, y: i64, oct: u32) -> i64 {
    let mut sum = 0;
    for o in 0..oct {
        let off = i64::from(o) * 7919 * ONE / 13;
        sum += noise(seed.wrapping_add(u64::from(o) * 101), (x << o) + off, (y << o) - off) >> o;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isqrt_is_floor() {
        for n in (0..5000).chain([i64::from(i32::MAX), 1 << 60, i64::MAX / 4]) {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "{n} -> {r}");
        }
    }

    #[test]
    fn chance_tracks_its_probability() {
        let hits = (0..100_000).filter(|&i| chance(draw(1, 2, P::War, i, 0), 250_000)).count();
        assert!((24_000..26_000).contains(&hits), "{hits}");
    }

    #[test]
    fn noise_is_bounded_and_not_flat() {
        let v: Vec<i64> = (0..20_000).map(|i| noise(9, i * 7001, i * 3301)).collect();
        assert!(v.iter().all(|n| n.abs() < 2 * ONE));
        assert!(v.iter().max().unwrap() - v.iter().min().unwrap() > ONE);
    }
}
