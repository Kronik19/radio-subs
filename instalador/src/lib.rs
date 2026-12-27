//! Logica pura del instalador/actualizador de radio-subs: deteccion de VISE
//! y mods, recomendacion de via, verificacion RSA-3072 de la firma de release
//! (mismo formato que actualizar.ps1), inventario del paquete y payload de
//! extras. Sin dependencias externas ni de runtime.
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- base64 / sha256

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in s.bytes() {
        if c.is_ascii_whitespace() {
            continue;
        }
        if c == b'=' {
            break;
        }
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

// ---------------------------------------------------------------- RSA-3072 PKCS#1 v1.5

// Limbs little-endian base 2^32.
fn from_be(bytes: &[u8]) -> Vec<u32> {
    let mut out = Vec::with_capacity(bytes.len() / 4 + 1);
    let mut end = bytes.len();
    while end > 0 {
        let start = end.saturating_sub(4);
        let mut v = 0u32;
        for &b in &bytes[start..end] {
            v = (v << 8) | u32::from(b);
        }
        out.push(v);
        end = start;
    }
    while out.len() > 1 && *out.last().unwrap() == 0 {
        out.pop();
    }
    out
}

fn to_be(v: &[u32], len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    for (i, limb) in v.iter().enumerate() {
        let b = limb.to_be_bytes();
        for j in 0..4 {
            let idx = 4 * i + j;
            if idx < len {
                out[len - 1 - idx] = b[3 - j];
            }
        }
    }
    out
}

fn cmp(a: &[u32], b: &[u32]) -> std::cmp::Ordering {
    let la = a.len();
    let lb = b.len();
    if la != lb {
        return la.cmp(&lb);
    }
    for i in (0..la).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    std::cmp::Ordering::Equal
}

fn sub_in_place(a: &mut Vec<u32>, b: &[u32]) {
    let mut carry = 0i64;
    for i in 0..a.len() {
        let bv = if i < b.len() { i64::from(b[i]) } else { 0 };
        let mut v = i64::from(a[i]) - bv - carry;
        if v < 0 {
            v += 1i64 << 32;
            carry = 1;
        } else {
            carry = 0;
        }
        a[i] = v as u32;
    }
    while a.len() > 1 && *a.last().unwrap() == 0 {
        a.pop();
    }
}

fn shl1(a: &mut Vec<u32>, bit: bool) {
    let mut carry = u32::from(bit);
    for limb in a.iter_mut() {
        let next = *limb >> 31;
        *limb = (*limb << 1) | carry;
        carry = next;
    }
    if carry != 0 {
        a.push(carry);
    }
    while a.len() > 1 && *a.last().unwrap() == 0 {
        a.pop();
    }
}

fn mul_mod(a: &[u32], b: &[u32], m: &[u32]) -> Vec<u32> {
    // c = a * b (schoolbook)
    let mut c = vec![0u32; a.len() + b.len()];
    for (i, &ai) in a.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &bj) in b.iter().enumerate() {
            let idx = i + j;
            let prod = u64::from(ai) * u64::from(bj) + u64::from(c[idx]) + carry;
            c[idx] = prod as u32;
            carry = prod >> 32;
        }
        c[i + b.len()] = carry as u32;
    }
    while c.len() > 1 && *c.last().unwrap() == 0 {
        c.pop();
    }
    // remainder by binary long division (bit by bit, MSB first)
    let bits = (c.len() - 1) * 32 + (32 - c.last().unwrap().leading_zeros() as usize);
    let mut rem = vec![0u32];
    for bit_idx in (0..bits).rev() {
        let limb = c[bit_idx / 32];
        let bit = (limb >> (bit_idx % 32)) & 1 != 0;
        shl1(&mut rem, bit);
        if cmp(&rem, m) != std::cmp::Ordering::Less {
            sub_in_place(&mut rem, m);
        }
    }
    rem
}

fn pow_mod(base: &[u32], exp: &[u32], m: &[u32]) -> Vec<u32> {
    let mut one = vec![1u32];
    let eb = to_be(exp, exp.len() * 4);
    let mut started = false;
    let mut res = vec![1u32];
    for byte in eb {
        for bit in (0..8).rev() {
            if started {
                res = mul_mod(&res, &res, m);
            }
            if (byte >> bit) & 1 != 0 {
                res = mul_mod(&res, base, m);
                started = true;
            }
        }
    }
    if !started {
        one.clear();
        one.push(0);
    }
    res
}

/// Verifies RSA-3072 PKCS#1 v1.5 SHA-256 over `msg`, same as actualizar.ps1.
pub fn verify_rsa_sha256(modulus_b64: &str, exp_b64: &str, msg: &[u8], sig_b64: &str) -> bool {
    let Some(sig) = base64_decode(sig_b64.trim()) else { return false };
    if sig.len() != 384 {
        return false;
    }
    let Some(mod_bytes) = base64_decode(modulus_b64.trim()) else { return false };
    let Some(exp_bytes) = base64_decode(exp_b64.trim()) else { return false };
    if mod_bytes.len() * 8 < 2048 || exp_bytes.is_empty() {
        return false;
    }
    let n = from_be(&mod_bytes);
    let e = from_be(&exp_bytes);
    let s = from_be(&sig);
    if cmp(&s, &n) != std::cmp::Ordering::Less {
        return false;
    }
    let m = pow_mod(&s, &e, &n);
    let em = to_be(&m, 384);
    let hash = sha256(msg);
    const PREFIX: [u8; 19] = [
        0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
        0x05, 0x00, 0x04, 0x20,
    ];
    let t_len = PREFIX.len() + hash.len();
    if em.len() < t_len + 11 {
        return false;
    }
    let ps_len = em.len() - t_len - 3;
    if em[0] != 0 || em[1] != 1 {
        return false;
    }
    if !em[2..2 + ps_len].iter().all(|&b| b == 0xff) {
        return false;
    }
    if em[2 + ps_len] != 0 {
        return false;
    }
    let tail = &em[3 + ps_len..];
    tail[..PREFIX.len()] == PREFIX && tail[PREFIX.len()..] == hash
}

/// Verifies a release package signature: `radio-subs\n<tag>\n<name>\n<sha256>\n`.
pub fn verify_package_signature(
    modulus_b64: &str,
    exp_b64: &str,
    tag: &str,
    name: &str,
    sha256_hex: &str,
    sig_b64: &str,
) -> bool {
    let msg = format!("radio-subs\n{tag}\n{name}\n{sha256_hex}\n");
    verify_rsa_sha256(modulus_b64, exp_b64, msg.as_bytes(), sig_b64)
}

/// Public key (production) embedded, identical to datos/actualizar.ps1.
pub const PROD_MOD: &str = "ya6KclagVqfSSNvJRYv5mANLzs/3tUTbMWLiVE36uUpQyc0IB9s/ZOmtkK5FPAAgfFNEJiJyqm5nfYgMSziAj88pt7pihL/lXbUWQBxL9LImvCxTInrKXjzqCXeg/O4LfB4logvOhzquGahHY/wVV3hQtTdPT0JLHERMyuxqaB8SrivKkmlL56WQDf1CzpjqwWxKNTIqZ4CaVAa0KuEYn9ovgmhl7PQr+egCmNQ1QH9n7pjhVOOBBOgI+PKJ2l+dL6U0IUw5c7OXv6Z/Y5yb4cLhRHipnOXnDO5o3QMPAfLfZ0wbO9kQTLV+KdCxULCUO00JTElV7rNAJQtsqQapxiZ6I38Gm+Qyk5vnThrpZL/EClEYco4U9wW7lQrVDnxbbdnpZKucsuFMgYlOfU6EG/TEt9p8WVKrVcGg1U+3QP0+l6w+3+LXOVRHFuE5ebHfgrIMuUUCSSuyZ01Q1Lc2vMiiqDwvyucSP9V8tanXcpntXJ7I0fmI8EIfyWH1m5Kh";
pub const PROD_EXP: &str = "AQAB";

/// Reads MOD=/EXP= lines from a public-key text file (produccion/Prueba).
pub fn parse_public_key(text: &str) -> Option<(String, String)> {
    let mut modulus = None;
    let mut exp = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("MOD=") {
            modulus = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("EXP=") {
            exp = Some(v.trim().to_string());
        }
    }
    Some((modulus?, exp?))
}

// ---------------------------------------------------------------- semver

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<String>,
}

fn valid_id(id: &str, allow_numeric: bool) -> bool {
    if id.is_empty() || id.len() > 48 {
        return false;
    }
    if id.bytes().all(|c| c.is_ascii_digit()) {
        return allow_numeric && (id == "0" || !id.starts_with('0')) && id.len() <= 9;
    }
    id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

pub fn parse_version(tag: &str) -> Option<Version> {
    if tag.len() > 48 {
        return None;
    }
    let rest = tag.strip_prefix('v')?;
    if rest.contains('+') {
        return None;
    }
    let (core, pre) = match rest.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (rest, None),
    };
    let mut nums = [0u64; 3];
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || p.len() > 4 || !p.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        if p.len() > 1 && p.starts_with('0') {
            return None;
        }
        nums[i] = p.parse().ok()?;
    }
    let mut pre_vec = Vec::new();
    if let Some(p) = pre {
        if p.is_empty() {
            return None;
        }
        for id in p.split('.') {
            if !valid_id(id, true) {
                return None;
            }
            pre_vec.push(id.to_string());
        }
    }
    Some(Version { major: nums[0], minor: nums[1], patch: nums[2], pre: pre_vec })
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| compare_pre(&self.pre, &other.pre))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_pre(a: &[String], b: &[String]) -> std::cmp::Ordering {
    if a == b {
        return std::cmp::Ordering::Equal;
    }
    if a.is_empty() {
        return std::cmp::Ordering::Greater;
    }
    if b.is_empty() {
        return std::cmp::Ordering::Less;
    }
    for (x, y) in a.iter().zip(b.iter()) {
        let nx = x.bytes().all(|c| c.is_ascii_digit());
        let ny = y.bytes().all(|c| c.is_ascii_digit());
        let ord = match (nx, ny) {
            (true, true) => x.len().cmp(&y.len()).then_with(|| x.cmp(y)),
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (false, false) => x.cmp(y),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

// ---------------------------------------------------------------- JSON minimo

#[derive(Debug, Clone)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        if let Json::Obj(v) = self {
            v.iter().find(|(k, _)| k == key).map(|(_, val)| val)
        } else {
            None
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Json::Str(s) = self { Some(s) } else { None }
    }
    pub fn as_bool(&self) -> Option<bool> {
        if let Json::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        if let Json::Arr(a) = self { Some(a) } else { None }
    }
}

struct Jp<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Jp<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn lit(&mut self, s: &[u8]) -> bool {
        if self.b[self.i..].starts_with(s) {
            self.i += s.len();
            true
        } else {
            false
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'u' => {
                            let h = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            self.i += 4;
                            let code = u32::from_str_radix(h, 16).ok()?;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // UTF-8 pass-through
                    if c < 0x80 {
                        out.push(c as char);
                    } else {
                        let start = self.i - 1;
                        let len = if c >> 5 == 0b110 { 2 } else if c >> 4 == 0b1110 { 3 } else { 4 };
                        let s = std::str::from_utf8(self.b.get(start..start + len)?).ok()?;
                        self.i = start + len;
                        out.push_str(s);
                    }
                }
            }
        }
        None
    }
    fn value(&mut self) -> Option<Json> {
        self.ws();
        let c = *self.b.get(self.i)?;
        match c {
            b'"' => Some(Json::Str(self.string()?)),
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                loop {
                    self.ws();
                    if self.b.get(self.i) == Some(&b'}') {
                        self.i += 1;
                        return Some(Json::Obj(v));
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return None;
                    }
                    self.i += 1;
                    let val = self.value()?;
                    v.push((k, val));
                    self.ws();
                    match self.b.get(self.i) {
                        Some(&b',') => self.i += 1,
                        Some(&b'}') => {
                            self.i += 1;
                            return Some(Json::Obj(v));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                loop {
                    self.ws();
                    if self.b.get(self.i) == Some(&b']') {
                        self.i += 1;
                        return Some(Json::Arr(v));
                    }
                    v.push(self.value()?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(&b',') => self.i += 1,
                        Some(&b']') => {
                            self.i += 1;
                            return Some(Json::Arr(v));
                        }
                        _ => return None,
                    }
                }
            }
            b't' if self.lit(b"true") => Some(Json::Bool(true)),
            b'f' if self.lit(b"false") => Some(Json::Bool(false)),
            b'n' if self.lit(b"null") => Some(Json::Null),
            _ => {
                let start = self.i;
                while self.i < self.b.len()
                    && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.i += 1;
                }
                let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
                s.parse::<f64>().ok().map(Json::Num)
            }
        }
    }
}

pub fn parse_json(text: &str) -> Option<Json> {
    let mut p = Jp { b: text.as_bytes(), i: 0 };
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return None;
    }
    Some(v)
}

// ---------------------------------------------------------------- PE exports

fn pe_u16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn pe_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

/// Minimal PE32/PE32+ export-name lookup (enough to tell our old plugin from
/// a foreign file with the same name). Never executes or loads the file.
pub fn pe_has_export(bytes: &[u8], wanted: &str) -> bool {
    let Some(pe_off) = pe_u32(bytes, 0x3c).map(|v| v as usize) else { return false };
    if bytes.get(0..2) != Some(b"MZ") || bytes.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
        return false;
    }
    let Some(nsec) = pe_u16(bytes, pe_off + 6).map(usize::from) else { return false };
    let Some(opt_size) = pe_u16(bytes, pe_off + 20).map(usize::from) else { return false };
    let opt = pe_off + 24;
    let magic = match pe_u16(bytes, opt) {
        Some(0x10b) => 0x10b,
        Some(0x20b) => 0x20b,
        _ => return false,
    };
    let dd = opt + if magic == 0x20b { 112 } else { 96 };
    let exp_rva = match pe_u32(bytes, dd) {
        Some(v) if v != 0 => v as usize,
        _ => return false,
    };
    let exp_size = match pe_u32(bytes, dd + 4) {
        Some(v) if v != 0 => v as usize,
        _ => return false,
    };
    let sec_table = opt + opt_size;
    let mut sections = Vec::with_capacity(nsec);
    for i in 0..nsec {
        let s = sec_table + i * 40;
        if s + 40 > bytes.len() {
            return false;
        }
        let vsize = pe_u32(bytes, s + 8).unwrap_or(0) as usize;
        let va = pe_u32(bytes, s + 12).unwrap_or(0) as usize;
        let rsize = pe_u32(bytes, s + 16).unwrap_or(0) as usize;
        let ptr = pe_u32(bytes, s + 20).unwrap_or(0) as usize;
        sections.push((va, vsize.max(rsize), ptr));
    }
    let rva_to_off = |rva: usize| -> Option<usize> {
        sections.iter().find_map(|&(va, len, ptr)| {
            (rva >= va && rva < va.saturating_add(len)).then_some(ptr + (rva - va))
        })
    };
    let Some(exp_off) = rva_to_off(exp_rva) else { return false };
    if exp_off + 40 > bytes.len() || exp_size == 0 {
        return false;
    }
    let Some(names_count) = pe_u32(bytes, exp_off + 24).map(|v| v as usize) else { return false };
    let Some(names_rva) = pe_u32(bytes, exp_off + 32).map(|v| v as usize) else { return false };
    let Some(names_off) = rva_to_off(names_rva) else { return false };
    for i in 0..names_count.min(65536) {
        let Some(entry) = pe_u32(bytes, names_off + i * 4) else { break };
        let Some(name_off) = rva_to_off(entry as usize) else { continue };
        if name_off >= bytes.len() {
            continue;
        }
        let end = bytes[name_off..].iter().position(|&c| c == 0).map(|n| name_off + n).unwrap_or(bytes.len());
        if bytes.get(name_off..end) == Some(wanted.as_bytes()) {
            return true;
        }
    }
    false
}

/// Renames our old `plugins/radio-subs.asi` (only if it exports
/// `radio_subs_settings_version`) to `.antes-proxy`, with rollback on error.
pub fn migrate_old_plugin(root: &Path) -> std::io::Result<Option<PathBuf>> {
    let old = root.join("plugins").join("radio-subs.asi");
    if !old.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&old)?;
    if !pe_has_export(&bytes, "radio_subs_settings_version") {
        return Ok(None);
    }
    let bak = root.join("plugins").join("radio-subs.asi.antes-proxy");
    let prev = if bak.exists() {
        let tmp = root.join("plugins").join(format!(
            "radio-subs.asi.rs-prev-{}",
            std::process::id()
        ));
        fs::rename(&bak, &tmp)?;
        Some(tmp)
    } else {
        None
    };
    match fs::rename(&old, &bak) {
        Ok(()) => {
            if let Some(tmp) = prev {
                let _ = fs::remove_file(tmp);
            }
            Ok(Some(bak))
        }
        Err(e) => {
            if let Some(tmp) = prev {
                let _ = fs::rename(&tmp, &bak);
            }
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- entorno / vias

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    pub root: PathBuf,
    pub vise: bool,
    pub ui_kit: bool,
    pub bridge: bool,
    pub script: bool,
    pub vise_apps: bool,
    pub f4_owners: Vec<String>,
}

pub fn detect_env(root: &Path) -> Env {
    let f = |rel: &str| root.join(rel).is_file();
    let vise = f("vise.ini") || f("vise_core.dll") || f("plugins/vise-luau.asi");
    let mut f4_owners = Vec::new();
    for dir in ["mods", "plugins"] {
        scan_f4(&root.join(dir), 0, &mut f4_owners);
    }
    f4_owners.sort();
    f4_owners.dedup();
    Env {
        root: root.to_path_buf(),
        vise,
        ui_kit: f("scripts/lib/ui_kit.luau"),
        bridge: f("plugins/radio-subs-vise.asi") || f("plugins/radio-subs.asi"),
        script: f("scripts/radio_subs_settings.luau"),
        vise_apps: f("plugins/vise-mod-settings.asi"),
        f4_owners,
    }
}

fn scan_f4(dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 3 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if lower.contains("radio-subs") || lower.contains("radio_subs") {
            continue;
        }
        for (needle, label) in [
            ("vise-menu.asi", "VISE (vise-menu.asi)"),
            ("kerosene", "Kerosene"),
            ("vicex", "ViceX"),
            ("viper", "VIper"),
        ] {
            if lower.contains(needle) && !out.iter().any(|o| o == label) {
                out.push(label.to_string());
            }
        }
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && depth < 3 {
            scan_f4(&e.path(), depth + 1, out);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Auto,
    F4,
    Vise,
    ViseApps,
    Todo,
}

impl Variant {
    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::F4 => "f4",
            Self::Vise => "vise",
            Self::ViseApps => "vise-apps",
            Self::Todo => "todo",
        }
    }
    pub fn menus_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::F4 => "f4",
            Self::Vise => "f4,vise_kit",
            Self::ViseApps => "f4,vise_apps",
            Self::Todo => "f4,vise_kit,vise_apps",
        }
    }
}

pub const VARIANTS: [Variant; 5] =
    [Variant::Auto, Variant::F4, Variant::Vise, Variant::ViseApps, Variant::Todo];

/// Description shown before downloading: what differs, how it integrates in
/// the game and what it needs.
pub fn describe(v: Variant, es: bool) -> &'static str {
    match (v, es) {
        (Variant::Auto, true) => "Recomendada: menu F4 superpuesto y las vias de VISE que detecte instaladas.",
        (Variant::Auto, false) => "Recommended: F4 overlay menu plus whichever VISE routes are detected.",
        (Variant::F4, true) => "Solo menu F4 superpuesto en el juego. No necesita nada.",
        (Variant::F4, false) => "F4 overlay menu only. Needs nothing.",
        (Variant::Vise, true) => "F4 + pagina de ajustes de VISE con aspecto del juego (F6 y F10). Necesita VISE 0.6+ y su ui_kit.",
        (Variant::Vise, false) => "F4 + VISE settings page styled like the game (F6 and F10). Needs VISE 0.6+ and its ui_kit.",
        (Variant::ViseApps, true) => "F4 + pestana dentro de los Ajustes del juego. Necesita VISE 0.6+ y vise-apps 0.2.0.",
        (Variant::ViseApps, false) => "F4 + tab inside the game Settings. Needs VISE 0.6+ and vise-apps 0.2.0.",
        (Variant::Todo, true) => "Todas: F4 + pagina de VISE (F6/F10) + pestana en Ajustes. Necesita VISE y vise-apps 0.2.0.",
        (Variant::Todo, false) => "All: F4 + VISE page (F6/F10) + Settings tab. Needs VISE and vise-apps 0.2.0.",
    }
}

pub fn menus_of(conf: &str) -> Option<String> {
    for line in conf.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("menus=") {
            return Some(v.trim().to_string());
        }
    }
    None
}

pub fn normalize_menus(v: &str) -> String {
    let mut parts: Vec<String> = v
        .to_lowercase()
        .split(|c| c == ',' || c == ';' || c == ' ')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    parts.sort();
    parts.dedup();
    parts.join(",")
}

/// Recommendation: keep the installed route if still compatible; otherwise
/// the best route for the detected mods.
pub fn recommend(env: &Env, config: Option<&str>) -> Variant {
    if let Some(cfg) = config
        && let Some(cur) = menus_of(cfg)
    {
        let n = normalize_menus(&cur);
        let id = match n.as_str() {
            "f4" => Some(Variant::F4),
            "f4,vise_kit" => Some(Variant::Vise),
            "f4,vise_apps" => Some(Variant::ViseApps),
            "f4,vise_apps,vise_kit" => Some(Variant::Todo),
            _ => None,
        };
        if let Some(v) = id {
            let ok = match v {
                Variant::F4 => true,
                Variant::Vise => env.vise,
                Variant::ViseApps | Variant::Todo => env.vise && env.vise_apps,
                Variant::Auto => false,
            };
            if ok {
                return v;
            }
        }
    }
    if env.vise && env.vise_apps {
        Variant::Todo
    } else if env.vise {
        Variant::Vise
    } else if env.vise_apps {
        Variant::ViseApps
    } else {
        Variant::F4
    }
}

/// Writes `menus=` into config.ini preserving comments/other keys and line endings.
pub fn write_menus(path: &Path, value: &str) -> std::io::Result<()> {
    let txt = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let bom = txt.starts_with('\u{feff}');
    let body = if bom { &txt['\u{feff}'.len_utf8()..] } else { &txt[..] };
    let eol = if body.contains("\r\n") {
        "\r\n"
    } else if body.contains('\n') {
        "\n"
    } else {
        "\r\n"
    };
    let mut out = String::new();
    if bom {
        out.push('\u{feff}');
    }
    let mut found = false;
    for line in body.split_inclusive('\n') {
        let line_eol = if let Some(s) = line.strip_suffix("\r\n") {
            let _ = s;
            "\r\n"
        } else if line.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let core = line.trim_end_matches(['\r', '\n']);
        if core.trim_start().starts_with("menus=") {
            out.push_str("menus=");
            out.push_str(value);
            out.push_str(line_eol);
            found = true;
        } else {
            out.push_str(line);
        }
    }
    if !found {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str("menus=");
        out.push_str(value);
        out.push_str(eol);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("ini.{}.tmp", std::process::id()));
    fs::write(&tmp, out)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(&tmp, path)?;
            let _ = fs::remove_file(&tmp);
            Ok(())
        }
    }
}

// ---------------------------------------------------------------- paquete / extras

pub const MAGIC: &[u8; 16] = b"RADIOSUBSXTRAS01";

pub const PACKAGE_FILES: [&str; 8] = [
    "actualizar.cmd",
    "actualizar.ps1",
    "config.ini",
    "en.txt",
    "es.txt",
    "estilo.ini",
    "huellas.bin",
    "version.txt",
];

/// Expected exact inventory (same as old updater whitelist).
pub fn expected_inventory() -> Vec<String> {
    let mut v = vec![
        "LEEME - README.txt".to_string(),
        "radio-subs".to_string(),
        "radio-subs.asi".to_string(),
    ];
    for f in PACKAGE_FILES {
        v.push(format!("radio-subs/{f}"));
    }
    v.sort();
    v
}

pub fn extras_payload(asi: &[u8]) -> Option<&[u8]> {
    if asi.len() < 24 || &asi[asi.len() - 16..] != MAGIC {
        return None;
    }
    let len = u64::from_le_bytes(asi[asi.len() - 24..asi.len() - 16].try_into().ok()?) as usize;
    if len == 0 || len > 120 * 1024 * 1024 || asi.len() - 24 < len {
        return None;
    }
    Some(&asi[asi.len() - 24 - len..asi.len() - 24])
}

pub fn valid_extras_path(rel: &str) -> bool {
    if rel == "proxy/radio-subs-vise.asi"
        || rel == "scripts/radio_subs_settings.luau"
        || rel == "scripts/lib/ui_kit_atlas.png"
        || rel == "data/policia-textos.bin"
        || rel == "data/policia-huellas.bin"
    {
        return true;
    }
    if let Some(rest) = rel.strip_prefix("scripts/lib/ui_kit") {
        if let Some(stem) = rest.strip_suffix(".luau") {
            return stem.is_empty()
                || (stem.starts_with('_')
                    && stem[1..].bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
        }
    }
    matches!(
        rel,
        "manual/F4/LEEME.txt" | "manual/VISE/LEEME.txt" | "manual/vise-apps/LEEME.txt"
    )
}

/// Extracts the gzip payload into `dest` and validates every extracted path.
/// Uses Windows' built-in tar.exe; returns extracted relative paths.
pub fn extract_extras(asi: &[u8], dest: &Path) -> Result<Vec<String>, String> {
    let Some(payload) = extras_payload(asi) else { return Ok(Vec::new()) };
    let tmp = std::env::temp_dir().join(format!("rs-extras-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let tgz = tmp.join("extras.tgz");
    fs::write(&tgz, payload).map_err(|e| e.to_string())?;
    let out = tmp.join("x");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let status = std::process::Command::new(r"C:\Windows\System32\tar.exe")
        .args(["-xzf", tgz.to_str().unwrap_or(""), "-C", out.to_str().unwrap_or("")])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("No se pudieron extraer los extras / Could not extract extras".into());
    }
    let mut files = Vec::new();
    collect_files(&out, &out, &mut files)?;
    files.sort();
    for rel in &files {
        if !valid_extras_path(rel) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(format!("Fichero inesperado en extras: {rel}"));
        }
    }
    if dest.exists() && !dest.is_dir() {
        let _ = fs::remove_dir_all(&tmp);
        return Err("extras no es carpeta".into());
    }
    for rel in &files {
        let src = out.join(rel);
        let dst = dest.join(rel);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::copy(&src, &dst).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_dir_all(&tmp);
    Ok(files)
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let meta = fs::symlink_metadata(e.path()).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() || is_reparse(&meta) {
            return Err("Enlace en extras / Link in extras".into());
        }
        if meta.is_dir() {
            collect_files(root, &e.path(), out)?;
        } else {
            let rel = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

fn is_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures")
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn base64_roundtrip() {
        for s in [&b""[..], b"a", b"ab", b"abc", b"hola mundo!"] {
            assert_eq!(base64_decode(&base64_encode(s)).unwrap(), s);
        }
    }

    #[test]
    fn signature_verifies_with_test_public_key() {
        let key_path = PathBuf::from(
            std::env::var_os("RADIO_SUBS_TEST_KEY").expect("define RADIO_SUBS_TEST_KEY"),
        );
        assert!(key_path.is_file(), "falta la clave publica de PRUEBA: {}", key_path.display());
        let (modulus, exp) = parse_public_key(&fs::read_to_string(key_path).unwrap()).unwrap();
        let bin = fs::read(fixture_dir().join("paquete-prueba.bin")).unwrap();
        let sig = fs::read_to_string(fixture_dir().join("paquete-prueba.sig")).unwrap();
        let hash = hex(&sha256(&bin));
        assert_eq!(hash, "1f3372540cafa3af952aacdd5da3dd034fe6cb1933d3a56b03c1918962910993");
        assert!(verify_package_signature(
            &modulus,
            &exp,
            "v0.9.9-test",
            "radio-subs-0.9.9-test.rar",
            &hash,
            &sig
        ));
        // Wrong tag, wrong name, wrong hash, tampered signature and garbage fail.
        assert!(!verify_package_signature(
            &modulus,
            &exp,
            "v0.9.9-test.2",
            "radio-subs-0.9.9-test.rar",
            &hash,
            &sig
        ));
        assert!(!verify_package_signature(
            &modulus,
            &exp,
            "v0.9.9-test",
            "radio-subs-otro.rar",
            &hash,
            &sig
        ));
        assert!(!verify_package_signature(
            &modulus,
            &exp,
            "v0.9.9-test",
            "radio-subs-0.9.9-test.rar",
            &"0".repeat(64),
            &sig
        ));
        let mut raw = base64_decode(&sig).unwrap();
        raw[10] ^= 1;
        assert!(!verify_package_signature(
            &modulus,
            &exp,
            "v0.9.9-test",
            "radio-subs-0.9.9-test.rar",
            &hash,
            &base64_encode(&raw)
        ));
        assert!(!verify_rsa_sha256(&modulus, &exp, b"x", "AAAA"));
    }

    #[test]
    fn production_key_constant_is_valid_base64_384_bytes() {
        let m = base64_decode(PROD_MOD).unwrap();
        assert_eq!(m.len(), 384);
        assert_eq!(PROD_EXP, "AQAB");
    }

    #[test]
    fn version_parsing_and_ordering() {
        assert!(parse_version("v0.1.3-beta") > parse_version("v0.1.2-beta"));
        assert!(parse_version("v0.1.3") > parse_version("v0.1.3-beta"));
        assert!(parse_version("v0.1.3-beta.2") > parse_version("v0.1.3-beta"));
        assert!(parse_version("v0.1.10-beta") > parse_version("v0.1.9-beta"));
        assert_eq!(parse_version("v0.1.3-beta"), parse_version("v0.1.3-beta"));
        for bad in [
            "0.1.2", "v01.1.2", "v0.1.2-a..b", "v0.1.2-01", "v0.1.2-", "v1.2.3+b", "v1.2", "",
            "v1.2.3;calc", "v1.2.٣",
        ] {
            assert!(parse_version(bad).is_none(), "{bad}");
        }
        assert!(parse_version("v0.1.2-rc-1").is_some());
        assert!(parse_version("v0.1.2-0123456789").is_none());
    }

    #[test]
    fn json_parser_reads_release_shape() {
        let s = r#"{"tag_name":"v0.2.0","draft":false,"assets":[{"name":"radio-subs-0.2.0.rar","browser_download_url":"https://github.com/x/y/releases/download/v0.2.0/radio-subs-0.2.0.rar"}],"body":"a\nb"}"#;
        let j = parse_json(s).unwrap();
        assert_eq!(j.get("tag_name").and_then(Json::as_str), Some("v0.2.0"));
        assert_eq!(j.get("draft").and_then(Json::as_bool), Some(false));
        let assets = j.get("assets").and_then(Json::as_arr).unwrap();
        assert_eq!(assets.len(), 1);
        assert_eq!(
            assets[0].get("name").and_then(Json::as_str),
            Some("radio-subs-0.2.0.rar")
        );
        assert!(parse_json("{malo").is_none());
    }

    #[test]
    fn detect_and_recommend_routes() {
        let base = std::env::temp_dir().join(format!("rs-inst-det-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("root");
        fs::create_dir_all(root.join("mods/radio-subs")).unwrap();
        let env = detect_env(&root);
        assert!(!env.vise && !env.ui_kit && env.f4_owners.is_empty());
        assert_eq!(recommend(&env, None), Variant::F4);
        // Config keeping an installed F4 route wins when there is no VISE.
        assert_eq!(recommend(&env, Some("menus=f4\n")), Variant::F4);
        // VISE detected (but no extras yet): recommend VISE page.
        for rel in ["vise_core.dll", "plugins/vise-luau.asi", "scripts/lib/ui_kit.luau"] {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"x").unwrap();
        }
        let env = detect_env(&root);
        assert!(env.vise && env.ui_kit && !env.bridge && !env.script);
        assert_eq!(recommend(&env, None), Variant::Vise);
        assert_eq!(recommend(&env, Some("menus=f4\n")), Variant::F4);
        assert_eq!(recommend(&env, Some("menus=f4,vise_kit\n")), Variant::Vise);
        // vise-apps plugin present: recommend todo; bridge+script extras counted.
        fs::write(root.join("plugins/vise-mod-settings.asi"), b"x").unwrap();
        fs::write(root.join("plugins/radio-subs.asi"), b"x").unwrap();
        fs::write(root.join("scripts/radio_subs_settings.luau"), b"x").unwrap();
        let env = detect_env(&root);
        assert!(env.bridge && env.script && env.vise_apps);
        assert_eq!(recommend(&env, None), Variant::Todo);
        assert_eq!(recommend(&env, Some("menus=f4,vise_kit\n")), Variant::Vise);
        assert_eq!(recommend(&env, Some("menus=f4,vise_apps\n")), Variant::ViseApps);
        // Conflict owners are detected and our own files ignored.
        assert!(env.f4_owners.is_empty());
        fs::write(root.join("plugins/vise-menu.asi"), b"x").unwrap();
        assert_eq!(detect_env(&root).f4_owners, vec!["VISE (vise-menu.asi)".to_string()]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn write_menus_preserves_comments_and_line_endings() {
        let base = std::env::temp_dir().join(format!("rs-inst-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let cfg = base.join("config.ini");
        fs::write(&cfg, "; comentario\r\nidioma=en\r\nmenus=f4\r\nx=1\r\n").unwrap();
        write_menus(&cfg, "f4,vise_kit").unwrap();
        let out = fs::read_to_string(&cfg).unwrap();
        assert_eq!(out, "; comentario\r\nidioma=en\r\nmenus=f4,vise_kit\r\nx=1\r\n");
        // Missing key is appended with CRLF, other content untouched.
        fs::write(&cfg, "idioma=es\r\n").unwrap();
        write_menus(&cfg, "f4").unwrap();
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "idioma=es\r\nmenus=f4\r\n");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn extras_payload_and_path_whitelist() {
        assert!(valid_extras_path("proxy/radio-subs-vise.asi"));
        assert!(valid_extras_path("data/policia-textos.bin"));
        assert!(valid_extras_path("data/policia-huellas.bin"));
        assert!(!valid_extras_path("data/otros.bin"));
        assert!(valid_extras_path("scripts/radio_subs_settings.luau"));
        assert!(valid_extras_path("scripts/lib/ui_kit.luau"));
        assert!(valid_extras_path("scripts/lib/ui_kit_draw.luau"));
        assert!(valid_extras_path("scripts/lib/ui_kit_atlas.png"));
        assert!(valid_extras_path("manual/F4/LEEME.txt"));
        assert!(!valid_extras_path("scripts/otro.luau"));
        assert!(!valid_extras_path("../evil.txt"));
        assert!(!valid_extras_path("scripts/lib/ui_kit_X.luau"));
        // Inventory matches the old updater's exact whitelist.
        let inv = expected_inventory();
        assert_eq!(inv.len(), 11);
        assert!(inv.contains(&"radio-subs/actualizar.ps1".to_string()));
        assert!(inv.contains(&"radio-subs.asi".to_string()));
        let mut fake = b"ASI".to_vec();
        assert!(extras_payload(&fake).is_none());
        let payload = b"hola";
        fake.extend_from_slice(payload);
        fake.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        fake.extend_from_slice(MAGIC);
        assert_eq!(extras_payload(&fake), Some(&b"hola"[..]));
    }

    #[test]
    fn pe_export_parser_rejects_garbage_and_finds_export_names() {
        assert!(!pe_has_export(b"", "radio_subs_settings_version"));
        assert!(!pe_has_export(b"MZnotape", "radio_subs_settings_version"));
        // Handcrafted minimal PE32+ with one export name is exercised by the
        // PowerShell/test-updater path; here we only ensure malformed input
        // never panics and is rejected.
        let mut junk = vec![0u8; 512];
        junk[0] = b'M';
        junk[1] = b'Z';
        junk[0x3c..0x40].copy_from_slice(&(0x80u32).to_le_bytes());
        junk[0x80..0x84].copy_from_slice(b"PE\0\0");
        assert!(!pe_has_export(&junk, "radio_subs_settings_version"));
    }
}
