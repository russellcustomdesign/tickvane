//! Signed requests to the Coinbase Advanced Trade API (M4, owner 2026-11-25): a CDP API key signs a short JWT
//! (EdDSA / Ed25519, 120 s) for each request — header `{alg:"EdDSA",kid,nonce,typ:"JWT"}`, claims
//! `{sub:key name,iss:"cdp",nbf,exp,uri:"<METHOD> api.coinbase.com<path>"}`, sent as `Authorization: Bearer <jwt>`.
//! The key secret is the base64 text Coinbase gives for an Ed25519 key (64 bytes: seed + public key, or 32: seed).
//! ECDSA (PEM) keys are not supported here: create the key with the Ed25519 algorithm.
//!
//! std-only: SHA-512 (FIPS 180-4) and Ed25519 signing (RFC 8032) are written out here and checked against the
//! RFC's test vectors (tests/auth.rs). Signing is not constant-time; the key never leaves this computer.
#![allow(clippy::needless_range_loop)]

// ── SHA-512 ──
const K512: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc, 0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2, 0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65, 0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4, 0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df, 0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30, 0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8, 0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec, 0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178, 0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c, 0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

/// SHA-512 of the concatenated parts.
pub fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    let mut h: [u64; 8] = [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179];
    let mut msg: Vec<u8> = parts.iter().flat_map(|p| p.iter().copied()).collect();
    let bits = (msg.len() as u128) * 8;
    msg.push(0x80);
    while msg.len() % 128 != 112 { msg.push(0); }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks(128) {
        let mut w = [0u64; 80];
        for i in 0..16 { w[i] = u64::from_be_bytes(block[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8])); }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..80 {
            let s1 = v[4].rotate_right(14) ^ v[4].rotate_right(18) ^ v[4].rotate_right(41);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K512[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(28) ^ v[0].rotate_right(34) ^ v[0].rotate_right(39);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(v[i]); }
    }
    let mut out = [0u8; 64];
    for i in 0..8 { out[i * 8..i * 8 + 8].copy_from_slice(&h[i].to_be_bytes()); }
    out
}

// ── the field GF(2^255 − 19), five 51-bit limbs ──
#[derive(Clone, Copy)]
struct Fe([u64; 5]);
const MASK51: u64 = (1 << 51) - 1;

impl Fe {
    const ZERO: Fe = Fe([0; 5]);
    const ONE: Fe = Fe([1, 0, 0, 0, 0]);
    fn from_bytes(b: &[u8; 32]) -> Fe {
        let ld = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap_or([0; 8]));
        Fe([ld(0) & MASK51, (ld(6) >> 3) & MASK51, (ld(12) >> 6) & MASK51, (ld(19) >> 1) & MASK51, (ld(24) >> 12) & MASK51])
    }
    fn carry(mut self) -> Fe {
        for _ in 0..2 {
            let mut c;
            for i in 0..4 { c = self.0[i] >> 51; self.0[i] &= MASK51; self.0[i + 1] += c; }
            c = self.0[4] >> 51; self.0[4] &= MASK51; self.0[0] += c * 19;
        }
        self
    }
    fn to_bytes(self) -> [u8; 32] {
        let mut t = self.carry().0;
        // subtract p when t ≥ p
        let mut q = (t[0] + 19) >> 51;
        for limb in t.iter().skip(1) { q = (limb + q) >> 51; }
        t[0] += 19 * q;
        for i in 0..4 { let c = t[i] >> 51; t[i] &= MASK51; t[i + 1] += c; }
        t[4] &= MASK51;
        let mut out = [0u8; 32];
        let mut acc: u128 = 0;
        let mut bits = 0;
        let mut k = 0;
        for limb in t {
            acc |= (limb as u128) << bits;
            bits += 51;
            while bits >= 8 && k < 32 { out[k] = acc as u8; acc >>= 8; bits -= 8; k += 1; }
        }
        if k < 32 { out[k] = acc as u8; }
        out
    }
    fn add(self, o: Fe) -> Fe { let mut r = [0u64; 5]; for i in 0..5 { r[i] = self.0[i] + o.0[i]; } Fe(r).carry() }
    fn sub(self, o: Fe) -> Fe {
        // + 2p so no limb goes below zero
        const TWO_P: [u64; 5] = [0xfffffffffffda, 0xffffffffffffe, 0xffffffffffffe, 0xffffffffffffe, 0xffffffffffffe];
        let o = o.carry();
        let mut r = [0u64; 5];
        for i in 0..5 { r[i] = self.0[i] + TWO_P[i] - o.0[i]; }
        Fe(r).carry()
    }
    fn mul(self, o: Fe) -> Fe {
        let (a, b) = (self.carry().0, o.carry().0);
        let m = |x: u64, y: u64| (x as u128) * (y as u128);
        let b19: Vec<u64> = b.iter().map(|x| x * 19).collect();
        let mut r = [0u128; 5];
        r[0] = m(a[0], b[0]) + m(a[1], b19[4]) + m(a[2], b19[3]) + m(a[3], b19[2]) + m(a[4], b19[1]);
        r[1] = m(a[0], b[1]) + m(a[1], b[0]) + m(a[2], b19[4]) + m(a[3], b19[3]) + m(a[4], b19[2]);
        r[2] = m(a[0], b[2]) + m(a[1], b[1]) + m(a[2], b[0]) + m(a[3], b19[4]) + m(a[4], b19[3]);
        r[3] = m(a[0], b[3]) + m(a[1], b[2]) + m(a[2], b[1]) + m(a[3], b[0]) + m(a[4], b19[4]);
        r[4] = m(a[0], b[4]) + m(a[1], b[3]) + m(a[2], b[2]) + m(a[3], b[1]) + m(a[4], b[0]);
        let mut out = [0u64; 5];
        let mut c: u128 = 0;
        for i in 0..5 { let v = r[i] + c; out[i] = (v as u64) & MASK51; c = v >> 51; }
        out[0] += (c as u64) * 19;
        Fe(out).carry()
    }
    fn small(n: u64) -> Fe { Fe([n, 0, 0, 0, 0]) }
    fn invert(self) -> Fe {
        // self^(p − 2), p − 2 = 2^255 − 21
        let mut e = [0xffu8; 32];
        e[0] = 0xeb;
        e[31] = 0x7f;
        let mut r = Fe::ONE;
        for i in (0..255).rev() { r = r.mul(r); if (e[i / 8] >> (i % 8)) & 1 == 1 { r = r.mul(self); } }
        r
    }
    fn is_odd(self) -> bool { self.to_bytes()[0] & 1 == 1 }
}

// ── points of edwards25519 (extended coordinates) ──
#[derive(Clone, Copy)]
struct Pt { x: Fe, y: Fe, z: Fe, t: Fe }

fn d2() -> Fe { Fe::ZERO.sub(Fe::small(121_665)).mul(Fe::small(121_666).invert()).add(Fe::ZERO.sub(Fe::small(121_665)).mul(Fe::small(121_666).invert())) }

fn base() -> Pt {
    // x = 15112221349535400772501151409588531511454012693041857206046113283949847762202, y = 4/5
    let hx = "1ad5258f602d56c9b2a7259560c72c695cdcd6fd31e2a4c0fe536ecdd3366921";
    let hy = "5866666666666666666666666666666666666666666666666666666666666666";
    let bytes = |h: &str| { let mut b = [0u8; 32]; for i in 0..32 { b[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0); } b };
    let (x, y) = (Fe::from_bytes(&bytes(hx)), Fe::from_bytes(&bytes(hy)));
    Pt { x, y, z: Fe::ONE, t: x.mul(y) }
}

fn add(p: Pt, q: Pt, d2: Fe) -> Pt {
    let a = p.y.sub(p.x).mul(q.y.sub(q.x));
    let b = p.y.add(p.x).mul(q.y.add(q.x));
    let c = p.t.mul(d2).mul(q.t);
    let d = p.z.add(p.z).mul(q.z);
    let (e, f, g, h) = (b.sub(a), d.sub(c), d.add(c), b.add(a));
    Pt { x: e.mul(f), y: g.mul(h), z: f.mul(g), t: e.mul(h) }
}

/// scalar (32 bytes, little-endian) × the base point, encoded
fn mul_base(k: &[u8; 32]) -> [u8; 32] {
    let d2 = d2();
    let mut r = Pt { x: Fe::ZERO, y: Fe::ONE, z: Fe::ONE, t: Fe::ZERO };
    let b = base();
    for i in (0..256).rev() {
        r = add(r, r, d2);
        if (k[i / 8] >> (i % 8)) & 1 == 1 { r = add(r, b, d2); }
    }
    let zi = r.z.invert();
    let (x, y) = (r.x.mul(zi), r.y.mul(zi));
    let mut out = y.to_bytes();
    if x.is_odd() { out[31] |= 0x80; }
    out
}

// ── scalars mod L = 2^252 + 27742317777372353535851937790883648493 ──
const L: [u64; 4] = [0x5812631a5cf5d3ed, 0x14def9dea2f79cd6, 0, 0x1000000000000000];

fn ge_l(r: &[u64; 5]) -> bool {
    if r[4] != 0 { return true; }
    for i in (0..4).rev() { if r[i] != L[i] { return r[i] > L[i]; } }
    true
}
fn sub_l(r: &mut [u64; 5]) {
    let mut borrow = 0u64;
    for i in 0..5 {
        let l = if i < 4 { L[i] } else { 0 };
        let (v, b1) = r[i].overflowing_sub(l);
        let (v, b2) = v.overflowing_sub(borrow);
        r[i] = v;
        borrow = (b1 || b2) as u64;
    }
}
/// a little-endian number of up to 512 bits, mod L
fn mod_l(x: &[u64; 8]) -> [u8; 32] {
    let mut r = [0u64; 5];
    for i in (0..512).rev() {
        for j in (1..5).rev() { r[j] = (r[j] << 1) | (r[j - 1] >> 63); }
        r[0] = (r[0] << 1) | ((x[i / 64] >> (i % 64)) & 1);
        if ge_l(&r) { sub_l(&mut r); }
    }
    let mut out = [0u8; 32];
    for i in 0..4 { out[i * 8..i * 8 + 8].copy_from_slice(&r[i].to_le_bytes()); }
    out
}
fn limbs(b: &[u8]) -> [u64; 8] {
    let mut x = [0u64; 8];
    for (i, chunk) in b.chunks(8).enumerate().take(8) { let mut a = [0u8; 8]; a[..chunk.len()].copy_from_slice(chunk); x[i] = u64::from_le_bytes(a); }
    x
}
/// (r + k·a) mod L
fn muladd(k: &[u8; 32], a: &[u8; 32], r: &[u8; 32]) -> [u8; 32] {
    let (k, a, r) = (limbs(k), limbs(a), limbs(r));
    let mut p = [0u128; 9];
    for i in 0..4 { for j in 0..4 { let v = (k[i] as u128) * (a[j] as u128); p[i + j] += v & 0xffff_ffff_ffff_ffff; p[i + j + 1] += v >> 64; } }
    for i in 0..4 { p[i] += r[i] as u128; }
    let mut x = [0u64; 8];
    let mut c: u128 = 0;
    for i in 0..8 { let v = p[i] + c; x[i] = v as u64; c = v >> 64; }
    mod_l(&x)
}

/// Public key of a 32-byte Ed25519 seed.
pub fn public_key(seed: &[u8; 32]) -> [u8; 32] {
    let h = sha512(&[seed]);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[..32]);
    a[0] &= 248; a[31] &= 127; a[31] |= 64;
    mul_base(&a)
}

/// Ed25519 signature (RFC 8032) of `msg` with a 32-byte seed.
pub fn sign(seed: &[u8; 32], msg: &[u8]) -> [u8; 64] {
    let h = sha512(&[seed]);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[..32]);
    a[0] &= 248; a[31] &= 127; a[31] |= 64;
    let pk = mul_base(&a);
    let r = mod_l(&limbs(&sha512(&[&h[32..], msg])));
    let rr = mul_base(&r);
    let k = mod_l(&limbs(&sha512(&[&rr, &pk, msg])));
    let s = muladd(&k, &a, &r);
    let mut out = [0u8; 64];
    out[..32].copy_from_slice(&rr);
    out[32..].copy_from_slice(&s);
    out
}

// ── base64 ──
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => return None } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

/// base64url without padding (JWT)
pub fn b64url(b: &[u8]) -> String {
    let mut out = String::new();
    for chunk in b.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |a, (i, x)| a | ((*x as u32) << (16 - 8 * i)));
        for i in 0..chunk.len() + 1 { out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char); }
    }
    out.replace('+', "-").replace('/', "_")
}

/// The 32-byte seed of a Coinbase Ed25519 key secret (base64 of 64 bytes: seed + public key, or of the 32-byte
/// seed). Checks the public half when there is one.
pub fn seed_of(secret: &str) -> Result<[u8; 32], String> {
    if secret.contains("BEGIN EC PRIVATE KEY") || secret.contains("BEGIN PRIVATE KEY") {
        return Err("ecdsa_key: this is an ECDSA key; create the key with the Ed25519 algorithm".into());
    }
    let b = b64_decode(secret.trim()).ok_or("bad_secret: the secret is not base64")?;
    if b.len() != 64 && b.len() != 32 { return Err(format!("bad_secret: {} bytes, expected 64", b.len())); }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&b[..32]);
    if b.len() == 64 && public_key(&seed)[..] != b[32..] { return Err("bad_secret: the key does not match its public half".into()); }
    Ok(seed)
}

/// The Bearer token for one request (valid 120 s from `now_s`).
pub fn jwt(key_name: &str, seed: &[u8; 32], method: &str, path: &str, now_s: i64, nonce: &str) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let path = path.split('?').next().unwrap_or(path);
    let header = format!("{{\"alg\":\"EdDSA\",\"kid\":\"{}\",\"nonce\":\"{}\",\"typ\":\"JWT\"}}", esc(key_name), esc(nonce));
    let claims = format!("{{\"sub\":\"{}\",\"iss\":\"cdp\",\"nbf\":{},\"exp\":{},\"uri\":\"{} api.coinbase.com{}\"}}", esc(key_name), now_s, now_s + 120, method.to_uppercase(), esc(path));
    let signing = format!("{}.{}", b64url(header.as_bytes()), b64url(claims.as_bytes()));
    let sig = sign(seed, signing.as_bytes());
    format!("{signing}.{}", b64url(&sig))
}

/// A one-time value for the JWT header (hex of a hash of the time, the process and a counter).
pub fn nonce() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let h = sha512(&[&t.to_le_bytes(), &std::process::id().to_le_bytes(), &N.fetch_add(1, Ordering::Relaxed).to_le_bytes()]);
    h[..16].iter().map(|b| format!("{b:02x}")).collect()
}
