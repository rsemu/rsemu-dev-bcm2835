//! A small QR Code model 2 writer and reader for the SeedSigner tests:
//! enough to hold a code in front of the camera and to read back the one
//! the application draws. Versions 1 to 13, error correction level L.
//! The writer uses byte mode and mask 0. The reader takes any mask and the
//! numeric, alphanumeric and byte modes, and rejects a picture whose
//! Reed-Solomon syndromes are not zero rather than correcting it: the
//! glass is either showing a whole code or is part-way through a redraw.
//! Written from ISO/IEC 18004:2015: §7.3 placement, §7.4 data encoding,
//! §7.5 and Table 9 error correction blocks, §7.8 masks, §7.9 format
//! information, §7.10 version information, Annex E alignment patterns.

/// Error correction codewords per block and number of blocks at level L,
/// versions 1 to 13 (Table 9).
const BLOCKS: [(usize, usize); 13] = [
    (7, 1),
    (10, 1),
    (15, 1),
    (20, 1),
    (26, 1),
    (18, 2),
    (20, 2),
    (24, 2),
    (30, 2),
    (18, 4),
    (20, 4),
    (24, 4),
    (26, 4),
];

const ALPHANUMERIC: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// A square of modules, `true` dark, without the quiet zone.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Code {
    pub(crate) n: usize,
    pub(crate) dark: Vec<bool>,
}

struct Gf {
    exp: [u8; 510],
    log: [u8; 256],
}

/// GF(2^8) over x^8 + x^4 + x^3 + x^2 + 1.
fn gf() -> Gf {
    let mut g = Gf {
        exp: [0; 510],
        log: [0; 256],
    };
    let mut x = 1u16;
    for i in 0..255 {
        g.exp[i] = x as u8;
        g.exp[i + 255] = x as u8;
        g.log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11d;
        }
    }
    g
}

impl Gf {
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }

    /// The remainder of `data * x^ec` by the generator with roots
    /// alpha^0 .. alpha^(ec-1).
    fn remainder(&self, data: &[u8], ec: usize) -> Vec<u8> {
        let mut generator = vec![1u8];
        for i in 0..ec {
            let mut next = vec![0u8; generator.len() + 1];
            for (j, &c) in generator.iter().enumerate() {
                next[j] ^= c;
                next[j + 1] ^= self.mul(c, self.exp[i]);
            }
            generator = next;
        }
        let mut rem = vec![0u8; ec];
        for &d in data {
            let factor = d ^ rem[0];
            rem.rotate_left(1);
            rem[ec - 1] = 0;
            for (r, &c) in rem.iter_mut().zip(&generator[1..]) {
                *r ^= self.mul(c, factor);
            }
        }
        rem
    }

    /// Whether a block (data then error correction) is a codeword.
    fn clean(&self, block: &[u8], ec: usize) -> bool {
        (0..ec).all(|i| {
            block
                .iter()
                .fold(0u8, |acc, &c| self.mul(acc, self.exp[i]) ^ c)
                == 0
        })
    }
}

fn bch(value: u32, bits: u32, generator: u32) -> u32 {
    let degree = 31 - generator.leading_zeros();
    let mut rem = value << degree;
    for i in (degree..degree + bits).rev() {
        if rem >> i & 1 != 0 {
            rem ^= generator << (i - degree);
        }
    }
    value << degree | rem
}

fn format_bits(mask: u32) -> u32 {
    // Level L is 01.
    bch(1 << 3 | mask, 5, 0x537) ^ 0x5412
}

/// Where the fifteen format bits go, least significant first: the copy
/// around the top-left finder, as (row, column).
fn format_places() -> [(usize, usize); 15] {
    core::array::from_fn(|i| match i {
        0..=5 => (i, 8),
        6 => (7, 8),
        7 => (8, 8),
        8 => (8, 7),
        _ => (8, 14 - i),
    })
}

fn masked(mask: u32, r: usize, c: usize) -> bool {
    let n = match mask {
        0 => r + c,
        1 => r,
        2 => c % 3,
        3 => (r + c) % 3,
        4 => r / 2 + c / 3,
        5 => r * c % 2 + r * c % 3,
        6 => r * c % 2 + r * c % 3,
        _ => (r + c) % 2 + r * c % 3,
    };
    match mask {
        2 | 3 | 5 => n == 0,
        _ => n.is_multiple_of(2),
    }
}

/// The function patterns of a version: which modules they own, and their
/// colours (format and version information left light).
fn frame(version: usize) -> (Code, Vec<bool>) {
    let n = 17 + 4 * version;
    let mut code = Code {
        n,
        dark: vec![false; n * n],
    };
    let mut owned = vec![false; n * n];
    let mut put = |r: usize, c: usize, dark: bool| {
        code.dark[r * n + c] = dark;
        owned[r * n + c] = true;
    };
    for (r0, c0) in [(0, 0), (0, n - 7), (n - 7, 0)] {
        // The finder with its separator and the format strip beside it.
        for r in r0.saturating_sub(1)..(r0 + 9).min(n) {
            for c in c0.saturating_sub(1)..(c0 + 9).min(n) {
                let inside = (r0..r0 + 7).contains(&r) && (c0..c0 + 7).contains(&c);
                let (y, x) = (r.wrapping_sub(r0), c.wrapping_sub(c0));
                let ring = inside && (y == 0 || y == 6 || x == 0 || x == 6);
                let eye = inside && (2..5).contains(&y) && (2..5).contains(&x);
                put(r, c, ring || eye);
            }
        }
    }
    for i in 8..n - 8 {
        put(6, i, i % 2 == 0);
        put(i, 6, i % 2 == 0);
    }
    put(n - 8, 8, true);
    let centres: &[usize] = match version {
        1 => &[],
        2..=6 => &[6, 4 * version + 10],
        _ => &[6, 2 * version + 8, 4 * version + 10],
    };
    for &y in centres {
        for &x in centres {
            let finder = (y == 6 && (x == 6 || x == n - 7)) || (x == 6 && y == n - 7);
            if finder {
                continue;
            }
            for r in y - 2..=y + 2 {
                for c in x - 2..=x + 2 {
                    put(r, c, r.abs_diff(y).max(c.abs_diff(x)) != 1);
                }
            }
        }
    }
    if version >= 7 {
        let bits = bch(version as u32, 6, 0x1f25);
        for i in 0..18 {
            let (a, b) = (n - 11 + i % 3, i / 3);
            put(b, a, bits >> i & 1 != 0);
            put(a, b, bits >> i & 1 != 0);
        }
    }
    (code, owned)
}

/// The data modules in placement order (§7.7.3): column pairs from the
/// right, alternately upwards and downwards, skipping the timing column.
fn path(n: usize, owned: &[bool]) -> Vec<usize> {
    let mut order = Vec::new();
    let mut right = n - 1;
    let mut upward = true;
    loop {
        if right == 6 {
            right -= 1;
        }
        for i in 0..n {
            let r = if upward { n - 1 - i } else { i };
            for c in [right, right - 1] {
                if !owned[r * n + c] {
                    order.push(r * n + c);
                }
            }
        }
        upward = !upward;
        if right < 2 {
            return order;
        }
        right -= 2;
    }
}

/// Data codewords per block: the short blocks first.
fn block_sizes(version: usize, codewords: usize) -> (usize, Vec<usize>) {
    let (ec, blocks) = BLOCKS[version - 1];
    let data = codewords - ec * blocks;
    let sizes = (0..blocks)
        .map(|b| data / blocks + usize::from(b >= blocks - data % blocks))
        .collect();
    (ec, sizes)
}

/// The smallest code holding `text` in byte mode.
pub(crate) fn encode(text: &[u8]) -> Code {
    let gf = gf();
    for version in 1..=BLOCKS.len() {
        let (mut code, owned) = frame(version);
        let order = path(code.n, &owned);
        let (ec, sizes) = block_sizes(version, order.len() / 8);
        let capacity: usize = sizes.iter().sum();
        let count_bits = if version < 10 { 8 } else { 16 };
        if 4 + count_bits + 8 * text.len() > 8 * capacity {
            continue;
        }
        let mut bits: Vec<bool> = Vec::new();
        let mut push = |value: usize, width: usize| {
            bits.extend((0..width).rev().map(|i| value >> i & 1 != 0));
        };
        push(4, 4);
        push(text.len(), count_bits);
        for &b in text {
            push(b as usize, 8);
        }
        // The terminator, then to a byte boundary, then the pad codewords.
        bits.resize(
            (bits.len() + 4).min(8 * capacity).next_multiple_of(8),
            false,
        );
        let mut data: Vec<u8> = bits
            .chunks(8)
            .map(|byte| byte.iter().fold(0, |acc, &b| acc << 1 | u8::from(b)))
            .collect();
        for pad in [0xec, 0x11].into_iter().cycle() {
            if data.len() == capacity {
                break;
            }
            data.push(pad);
        }
        let mut blocks = Vec::new();
        let mut at = 0;
        for &size in &sizes {
            let d = &data[at..at + size];
            blocks.push((d, gf.remainder(d, ec)));
            at += size;
        }
        let longest = *sizes.last().unwrap();
        let mut stream = Vec::new();
        for i in 0..longest {
            stream.extend(blocks.iter().filter_map(|(d, _)| d.get(i)));
        }
        for i in 0..ec {
            stream.extend(blocks.iter().map(|(_, e)| e[i]));
        }
        let n = code.n;
        for (k, &at) in order.iter().enumerate() {
            let bit = stream.get(k / 8).is_some_and(|b| b >> (7 - k % 8) & 1 != 0);
            code.dark[at] = bit ^ masked(0, at / n, at % n);
        }
        let format = format_bits(0);
        for (i, (r, c)) in format_places().into_iter().enumerate() {
            let bit = format >> i & 1 != 0;
            code.dark[r * n + c] = bit;
            // The second copy: along the top-right, then up the bottom-left.
            let second = if i < 8 {
                8 * n + n - 1 - i
            } else {
                (n - 15 + i) * n + 8
            };
            code.dark[second] = bit;
        }
        return code;
    }
    panic!("{} bytes do not fit a version 13 code", text.len());
}

/// The text of a code, or `None` if it is not a whole level L code.
pub(crate) fn decode(code: &Code) -> Option<Vec<u8>> {
    let n = code.n;
    let version = n.checked_sub(17).filter(|v| v % 4 == 0)? / 4;
    if !(1..=BLOCKS.len()).contains(&version) {
        return None;
    }
    let (pattern, owned) = frame(version);
    let places = format_places();
    let fixed = |at: usize| owned[at] && !places.contains(&(at / n, at % n));
    // The second format copy and the version blocks are owned too; of the
    // fixed patterns only what `frame` coloured is compared.
    let second = |at: usize| {
        let (r, c) = (at / n, at % n);
        (r == 8 && c >= n - 8) || (c == 8 && r >= n - 7)
    };
    if (0..n * n).any(|at| fixed(at) && !second(at) && pattern.dark[at] != code.dark[at]) {
        return None;
    }
    let format = places.iter().enumerate().fold(0, |acc, (i, &(r, c))| {
        acc | u32::from(code.dark[r * n + c]) << i
    });
    let mask = (0..8).find(|&m| format_bits(m) == format)?;
    let order = path(n, &owned);
    let (ec, sizes) = block_sizes(version, order.len() / 8);
    let mut stream = vec![0u8; order.len() / 8];
    for (k, &at) in order.iter().enumerate().take(stream.len() * 8) {
        let bit = code.dark[at] ^ masked(mask, at / n, at % n);
        stream[k / 8] |= u8::from(bit) << (7 - k % 8);
    }
    let mut blocks: Vec<Vec<u8>> = sizes.iter().map(|_| Vec::new()).collect();
    let mut codewords = stream.iter();
    for i in 0..*sizes.last().unwrap() {
        for (b, block) in blocks.iter_mut().enumerate() {
            if i < sizes[b] {
                block.push(*codewords.next()?);
            }
        }
    }
    let mut check: Vec<Vec<u8>> = blocks.clone();
    for _ in 0..ec {
        for block in &mut check {
            block.push(*codewords.next()?);
        }
    }
    let gf = gf();
    if !check.iter().all(|block| gf.clean(block, ec)) {
        return None;
    }
    let data: Vec<u8> = blocks.concat();
    let mut at = 0;
    let mut take = |width: usize| -> Option<usize> {
        let mut value = 0;
        for _ in 0..width {
            value = value << 1 | usize::from(*data.get(at / 8)? >> (7 - at % 8) & 1);
            at += 1;
        }
        Some(value)
    };
    let wide = version >= 10;
    let mut text = Vec::new();
    loop {
        match take(4) {
            None | Some(0) => return Some(text),
            Some(1) => {
                let mut left = take(if wide { 12 } else { 10 })?;
                while left > 0 {
                    let digits = left.min(3);
                    let value = take([4, 7, 10][digits - 1])?;
                    text.extend(format!("{value:0digits$}").bytes());
                    left -= digits;
                }
            }
            Some(2) => {
                let mut left = take(if wide { 11 } else { 9 })?;
                while left > 1 {
                    let pair = take(11)?;
                    text.push(*ALPHANUMERIC.get(pair / 45)?);
                    text.push(ALPHANUMERIC[pair % 45]);
                    left -= 2;
                }
                if left == 1 {
                    text.push(*ALPHANUMERIC.get(take(6)?)?);
                }
            }
            Some(4) => {
                for _ in 0..take(if wide { 16 } else { 8 })? {
                    text.push(take(8)? as u8);
                }
            }
            Some(_) => return None,
        }
    }
}

/// The code as a `side`-pixel RGB888 square, black on white, with the
/// four-module quiet zone.
pub(crate) fn picture(code: &Code, side: u32) -> Vec<u8> {
    let modules = code.n as u32 + 8;
    let scale = side / modules;
    let margin = (side - scale * modules) / 2 + 4 * scale;
    let mut rgb = vec![255u8; (side * side * 3) as usize];
    for y in 0..code.n as u32 * scale {
        for x in 0..code.n as u32 * scale {
            if code.dark[(y / scale) as usize * code.n + (x / scale) as usize] {
                let at = (((margin + y) * side + margin + x) * 3) as usize;
                rgb[at..at + 3].fill(0);
            }
        }
    }
    rgb
}

/// Reads a code that fills a square `side`-pixel picture but for `border`
/// modules of quiet zone, as the application draws one on its display.
/// `dark(x, y)` tells a dark pixel.
pub(crate) fn read(side: u32, border: usize, dark: impl Fn(u32, u32) -> bool) -> Option<Vec<u8>> {
    (1..=BLOCKS.len()).find_map(|version| {
        let n = 17 + 4 * version;
        let pitch = f64::from(side) / (n + 2 * border) as f64;
        let centre = |i: usize| ((border + i) as f64 * pitch + pitch / 2.0) as u32;
        let code = Code {
            n,
            dark: (0..n * n)
                .map(|at| dark(centre(at % n), centre(at / n)))
                .collect(),
        };
        decode(&code)
    })
}
