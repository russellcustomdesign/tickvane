//! ULID identifiers (26 chars, Crockford base32, time-sortable, monotonic within a millisecond).

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ulid(u128);

impl Ulid {
    pub fn from_parts(ms: u64, random: u128) -> Ulid {
        Ulid(((ms as u128 & 0xFFFF_FFFF_FFFF) << 80) | (random & ((1u128 << 80) - 1)))
    }
    pub fn timestamp_ms(&self) -> u64 { (self.0 >> 80) as u64 }
    pub fn random(&self) -> u128 { self.0 & ((1u128 << 80) - 1) }

    pub fn parse(s: &str) -> Option<Ulid> {
        if s.len() != 26 {
            return None;
        }
        let mut v: u128 = 0;
        for (i, c) in s.bytes().enumerate() {
            let c = c.to_ascii_uppercase();
            let d = ALPHABET.iter().position(|&a| a == c)? as u128;
            if i == 0 && d > 7 {
                return None; // would overflow 128 bits
            }
            v = (v << 5) | d;
        }
        Some(Ulid(v))
    }
}

impl std::fmt::Display for Ulid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = [0u8; 26];
        let mut v = self.0;
        for i in (0..26).rev() {
            out[i] = ALPHABET[(v & 31) as usize];
            v >>= 5;
        }
        f.write_str(std::str::from_utf8(&out).unwrap())
    }
}

struct GenState {
    last_ms: u64,
    last_rand: u128,
    rng: u128,
}

static GEN: Mutex<Option<GenState>> = Mutex::new(None);

fn seed() -> u128 {
    let a = RandomState::new().build_hasher().finish() as u128;
    let mut h = RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    (a << 64) | h.finish() as u128 | 1
}

fn next_rand(state: &mut u128) -> u128 {
    // xorshift128-style step; ids need uniqueness, not cryptographic secrecy.
    let mut x = *state;
    x ^= x << 35;
    x ^= x >> 59;
    x ^= x << 13;
    *state = x;
    x
}

/// New ULID. Strictly increasing within the process, even inside one millisecond.
pub fn new_ulid() -> Ulid {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mut g = GEN.lock().unwrap_or_else(|p| p.into_inner());
    let st = g.get_or_insert_with(|| GenState { last_ms: 0, last_rand: 0, rng: seed() });
    let (ms, rand) = if now <= st.last_ms {
        (st.last_ms, st.last_rand + 1)
    } else {
        (now, next_rand(&mut st.rng) & ((1u128 << 79) - 1))
    };
    st.last_ms = ms;
    st.last_rand = rand;
    Ulid::from_parts(ms, rand)
}

macro_rules! id_type {
    ($name:ident, $prefix:literal) => {
        /// Typed identifier; text form is `prefix_ULID`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub Ulid);
        impl $name {
            pub const PREFIX: &'static str = $prefix;
            pub fn new() -> Self { $name(new_ulid()) }
            pub fn parse(s: &str) -> Option<Self> {
                s.strip_prefix(concat!($prefix, "_")).and_then(Ulid::parse).map($name)
            }
        }
        impl Default for $name {
            fn default() -> Self { Self::new() }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}_{}", $prefix, self.0) }
        }
    };
}

id_type!(IntentId, "int");
id_type!(ClientOrderId, "cli");
id_type!(StrategyVersionId, "stv");
id_type!(DatasetId, "dst");
