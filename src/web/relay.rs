//! 60ms First-Frame-Immediate SSE `StreamCoalescer` (inspired by `paseo`) and
//! optional zero-dependency `#offer=` + `Noise_NK` E2EE outbound relay (RFC 7748
//! X25519 + RFC 8439 ChaCha20-Poly1305 + BLAKE3 + RFC 6455 WebSocket ping/frame).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::control::broadcast_sse_raw;
use super::WebState;

const COALESCE_WINDOW: Duration = Duration::from_millis(60);

struct SidStreamBuf {
    last_flush: Instant,
    frames: Vec<Value>,
    buffered_since: Option<Instant>,
}

/// First-frame-immediate (0ms TTFT) + 60ms arrival-ordered tail coalescer for streaming
/// `model.delta`, `model.reasoning`, and `tool.output` SSE events. Preserves exact arrival
/// order and `child_sid` / `id` metadata, flushing synchronously before any structural event.
#[derive(Default)]
pub(super) struct StreamCoalescer {
    by_sid: HashMap<String, SidStreamBuf>,
}

impl StreamCoalescer {
    pub(super) fn ingest(&mut self, ev: &Value) -> Vec<Value> {
        let kind = ev["ev"].as_str().unwrap_or("");
        let sid = ev["sid"].as_str().unwrap_or("");
        if sid.is_empty() {
            return vec![ev.clone()];
        }
        let now = Instant::now();
        if kind == "model.delta" || kind == "model.reasoning" || kind == "tool.output" {
            let text = ev["text"]
                .as_str()
                .or_else(|| ev["chunk"].as_str())
                .unwrap_or("");
            if text.is_empty() {
                return Vec::new();
            }
            let entry = self.by_sid.entry(sid.to_owned()).or_insert_with(|| SidStreamBuf {
                last_flush: now.checked_sub(COALESCE_WINDOW * 2).unwrap_or(now),
                frames: Vec::new(),
                buffered_since: None,
            });
            let idle = entry.frames.is_empty()
                && now.duration_since(entry.last_flush) >= COALESCE_WINDOW;
            if idle {
                entry.last_flush = now;
                return vec![ev.clone()];
            }
            let ev_id = ev.get("id").and_then(Value::as_str);
            let ev_child = ev.get("child_sid").and_then(Value::as_str);
            let merged = if let Some(last) = entry.frames.last_mut() {
                let same_kind = last.get("ev").and_then(Value::as_str) == Some(kind);
                let same_id = last.get("id").and_then(Value::as_str) == ev_id;
                let same_child = last.get("child_sid").and_then(Value::as_str) == ev_child;
                let cur_len = last
                    .get("text")
                    .or_else(|| last.get("chunk"))
                    .and_then(Value::as_str)
                    .map_or(0, str::len);
                if same_kind && same_id && same_child && cur_len < 65_536 {
                    let prev = last
                        .get("text")
                        .or_else(|| last.get("chunk"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let mut combined = String::with_capacity(prev.len() + text.len());
                    combined.push_str(prev);
                    combined.push_str(text);
                    if let Some(obj) = last.as_object_mut() {
                        obj.remove("chunk");
                        obj.insert("text".into(), json!(combined));
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if !merged {
                let mut cloned = ev.clone();
                if let Some(obj) = cloned.as_object_mut() {
                    if !obj.contains_key("text") {
                        obj.insert("text".into(), json!(text));
                    }
                }
                entry.frames.push(cloned);
            }
            if entry.buffered_since.is_none() {
                entry.buffered_since = Some(now);
            }
            if entry
                .buffered_since
                .is_some_and(|t| now.duration_since(t) >= COALESCE_WINDOW)
            {
                return self.flush_sid(sid, now);
            }
            return Vec::new();
        }
        let mut out = self.flush_sid(sid, now);
        if matches!(kind, "session.settled" | "turn.completed") {
            self.by_sid.remove(sid);
        }
        out.push(ev.clone());
        out
    }

    pub(super) fn flush_sid(&mut self, sid: &str, now: Instant) -> Vec<Value> {
        let mut out = Vec::new();
        if let Some(entry) = self.by_sid.get_mut(sid) {
            if !entry.frames.is_empty() {
                out = std::mem::take(&mut entry.frames);
                entry.last_flush = now;
                entry.buffered_since = None;
            }
        }
        out
    }

    pub(super) fn drain_due(&mut self) -> Vec<Value> {
        let now = Instant::now();
        let due_sids: Vec<String> = self
            .by_sid
            .iter()
            .filter(|(_, b)| b.buffered_since.is_some_and(|t| now.duration_since(t) >= COALESCE_WINDOW))
            .map(|(sid, _)| sid.clone())
            .collect();
        let mut out = Vec::new();
        for sid in due_sids {
            out.extend(self.flush_sid(&sid, now));
        }
        out
    }
}

pub(super) fn spawn_coalescer_ticker(state: Arc<WebState>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(30));
        // Hold `coalescer` lock across `broadcast_sse_raw` (strict order: coalescer -> ring -> sse_clients)
        // so ticker flushes can never overtake synchronous `turn.completed` / `session.settled` frames.
        if let Ok(mut coal) = state.coalescer.lock() {
            for ev in coal.drain_due() {
                broadcast_sse_raw(&state, &ev);
            }
        }
    });
}

// ============================================================================
// Pure-Rust RFC 7748 X25519 + RFC 8439 ChaCha20-Poly1305 + Noise_NK + #offer=
// ============================================================================

#[derive(Clone, Copy)]
struct Fe([i64; 16]);

impl Fe {
    const ZERO: Fe = Fe([0; 16]);
    const ONE: Fe = Fe([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    const A24: Fe = Fe([0xdb41, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    fn from_bytes(b: &[u8; 32]) -> Fe {
        let mut o = [0i64; 16];
        for i in 0..16 {
            o[i] = (b[2 * i] as i64) + ((b[2 * i + 1] as i64) << 8);
        }
        o[15] &= 0x7fff;
        Fe(o)
    }

    fn carry(mut self) -> Fe {
        for i in 0..16 {
            let c = self.0[i] >> 16;
            self.0[i] -= c << 16;
            if i < 15 {
                self.0[i + 1] += c;
            } else {
                self.0[0] += c * 38;
            }
        }
        self
    }

    fn add(self, b: Fe) -> Fe {
        let mut o = [0i64; 16];
        for i in 0..16 {
            o[i] = self.0[i] + b.0[i];
        }
        Fe(o)
    }

    fn sub(self, b: Fe) -> Fe {
        let mut o = [0i64; 16];
        for i in 0..16 {
            o[i] = self.0[i] - b.0[i];
        }
        Fe(o)
    }

    fn mul(self, b: Fe) -> Fe {
        let mut t = [0i64; 31];
        for i in 0..16 {
            for j in 0..16 {
                t[i + j] += self.0[i] * b.0[j];
            }
        }
        for i in 0..15 {
            t[i] += 38 * t[i + 16];
        }
        let mut o = [0i64; 16];
        o.copy_from_slice(&t[..16]);
        Fe(o).carry().carry()
    }

    fn inv(self) -> Fe {
        let mut c = self;
        for a in (0..=253).rev() {
            c = c.mul(c);
            if a != 2 && a != 4 {
                c = c.mul(self);
            }
        }
        c
    }

    fn cswap(a: &mut Fe, b: &mut Fe, bit: u8) {
        let mask = -((bit & 1) as i64);
        for i in 0..16 {
            let t = mask & (a.0[i] ^ b.0[i]);
            a.0[i] ^= t;
            b.0[i] ^= t;
        }
    }

    fn to_bytes(self) -> [u8; 32] {
        let mut t = self.carry().carry().carry();
        let mut m = [0i64; 16];
        for _ in 0..2 {
            m[0] = t.0[0] - 0xffed;
            for i in 1..15 {
                m[i] = t.0[i] - 0xffff - ((m[i - 1] >> 16) & 1);
                m[i - 1] &= 0xffff;
            }
            m[15] = t.0[15] - 0x7fff - ((m[14] >> 16) & 1);
            let b = ((m[15] >> 16) & 1) as u8;
            m[14] &= 0xffff;
            let mut mf = Fe(m);
            Self::cswap(&mut t, &mut mf, 1 - b);
        }
        let mut out = [0u8; 32];
        for i in 0..16 {
            out[2 * i] = (t.0[i] & 0xff) as u8;
            out[2 * i + 1] = ((t.0[i] >> 8) & 0xff) as u8;
        }
        out
    }
}

/// RFC 7748 X25519 scalar multiplication.
pub(super) fn x25519(scalar: &[u8; 32], u_coord: &[u8; 32]) -> [u8; 32] {
    let mut k = *scalar;
    k[0] &= 248;
    k[31] &= 127;
    k[31] |= 64;
    let x1 = Fe::from_bytes(u_coord);
    let mut x2 = Fe::ONE;
    let mut z2 = Fe::ZERO;
    let mut x3 = x1;
    let mut z3 = Fe::ONE;
    let mut swap = 0u8;
    for t in (0..255).rev() {
        let kt = (k[t / 8] >> (t & 7)) & 1;
        swap ^= kt;
        Fe::cswap(&mut x2, &mut x3, swap);
        Fe::cswap(&mut z2, &mut z3, swap);
        swap = kt;
        let a = x2.add(z2);
        let aa = a.mul(a);
        let b = x2.sub(z2);
        let bb = b.mul(b);
        let e = aa.sub(bb);
        let c = x3.add(z3);
        let d = x3.sub(z3);
        let da = d.mul(a);
        let cb = c.mul(b);
        let s1 = da.add(cb);
        let s2 = da.sub(cb);
        x3 = s1.mul(s1);
        z3 = x1.mul(s2.mul(s2));
        x2 = aa.mul(bb);
        z2 = e.mul(aa.add(Fe::A24.mul(e)));
    }
    Fe::cswap(&mut x2, &mut x3, swap);
    Fe::cswap(&mut z2, &mut z3, swap);
    x2.mul(z2.inv()).to_bytes()
}

pub(super) fn x25519_public(secret: &[u8; 32]) -> [u8; 32] {
    let mut base = [0u8; 32];
    base[0] = 9;
    x25519(secret, &base)
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let rd = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let init = [
        0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574,
        rd(&key[0..4]), rd(&key[4..8]), rd(&key[8..12]), rd(&key[12..16]),
        rd(&key[16..20]), rd(&key[20..24]), rd(&key[24..28]), rd(&key[28..32]),
        counter, rd(&nonce[0..4]), rd(&nonce[4..8]), rd(&nonce[8..12]),
    ];
    let mut s = init;
    let qr = |s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize| {
        s[a] = s[a].wrapping_add(s[b]); s[d] ^= s[a]; s[d] = s[d].rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]); s[b] ^= s[c]; s[b] = s[b].rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]); s[d] ^= s[a]; s[d] = s[d].rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]); s[b] ^= s[c]; s[b] = s[b].rotate_left(7);
    };
    for _ in 0..10 {
        qr(&mut s, 0, 4, 8, 12); qr(&mut s, 1, 5, 9, 13); qr(&mut s, 2, 6, 10, 14); qr(&mut s, 3, 7, 11, 15);
        qr(&mut s, 0, 5, 10, 15); qr(&mut s, 1, 6, 11, 12); qr(&mut s, 2, 7, 8, 13); qr(&mut s, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&s[i].wrapping_add(init[i]).to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], mut counter: u32, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(64) {
        let ks = chacha20_block(key, counter, nonce);
        counter = counter.wrapping_add(1);
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ ks[i]);
        }
    }
    out
}

fn poly1305_mac(otk: &[u8; 32], msg: &[u8]) -> [u8; 16] {
    let mut r = [0u8; 16];
    r.copy_from_slice(&otk[..16]);
    r[3] &= 15; r[7] &= 15; r[11] &= 15; r[15] &= 15;
    r[4] &= 252; r[8] &= 252; r[12] &= 252;
    let rd = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64;
    let r0 = rd(&r[0..4]) & 0x3ff_ffff;
    let r1 = (rd(&r[3..7]) >> 2) & 0x3ff_ff03;
    let r2 = (rd(&r[6..10]) >> 4) & 0x3ff_c0ff;
    let r3 = (rd(&r[9..13]) >> 6) & 0x3f0_3fff;
    let r4 = (rd(&r[12..16]) >> 8) & 0x00f_ffff;
    let (s1, s2, s3, s4) = (r1 * 5, r2 * 5, r3 * 5, r4 * 5);
    let (mut h0, mut h1, mut h2, mut h3, mut h4) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for chunk in msg.chunks(16) {
        let mut blk = [0u8; 17];
        blk[..chunk.len()].copy_from_slice(chunk);
        blk[chunk.len()] = 1;
        let t0 = rd(&blk[0..4]);
        let t1 = rd(&blk[3..7]) >> 2;
        let t2 = rd(&blk[6..10]) >> 4;
        let t3 = rd(&blk[9..13]) >> 6;
        let t4 = (rd(&blk[12..16]) >> 8) | ((blk[16] as u64) << 24);
        h0 += t0 & 0x3ff_ffff;
        h1 += t1 & 0x3ff_ffff;
        h2 += t2 & 0x3ff_ffff;
        h3 += t3 & 0x3ff_ffff;
        h4 += t4;
        let d0 = (h0 as u128 * r0 as u128) + (h1 as u128 * s4 as u128) + (h2 as u128 * s3 as u128) + (h3 as u128 * s2 as u128) + (h4 as u128 * s1 as u128);
        let mut d1 = (h0 as u128 * r1 as u128) + (h1 as u128 * r0 as u128) + (h2 as u128 * s4 as u128) + (h3 as u128 * s3 as u128) + (h4 as u128 * s2 as u128);
        let mut d2 = (h0 as u128 * r2 as u128) + (h1 as u128 * r1 as u128) + (h2 as u128 * r0 as u128) + (h3 as u128 * s4 as u128) + (h4 as u128 * s3 as u128);
        let mut d3 = (h0 as u128 * r3 as u128) + (h1 as u128 * r2 as u128) + (h2 as u128 * r1 as u128) + (h3 as u128 * r0 as u128) + (h4 as u128 * s4 as u128);
        let mut d4 = (h0 as u128 * r4 as u128) + (h1 as u128 * r3 as u128) + (h2 as u128 * r2 as u128) + (h3 as u128 * r1 as u128) + (h4 as u128 * r0 as u128);
        let mut c = (d0 >> 26) as u64; h0 = (d0 as u64) & 0x3ff_ffff;
        d1 += c as u128; c = (d1 >> 26) as u64; h1 = (d1 as u64) & 0x3ff_ffff;
        d2 += c as u128; c = (d2 >> 26) as u64; h2 = (d2 as u64) & 0x3ff_ffff;
        d3 += c as u128; c = (d3 >> 26) as u64; h3 = (d3 as u64) & 0x3ff_ffff;
        d4 += c as u128; c = (d4 >> 26) as u64; h4 = (d4 as u64) & 0x3ff_ffff;
        h0 += c * 5; c = h0 >> 26; h0 &= 0x3ff_ffff; h1 += c;
    }
    let mut c = h1 >> 26; h1 &= 0x3ff_ffff;
    h2 += c; c = h2 >> 26; h2 &= 0x3ff_ffff;
    h3 += c; c = h3 >> 26; h3 &= 0x3ff_ffff;
    h4 += c; c = h4 >> 26; h4 &= 0x3ff_ffff;
    h0 += c * 5; c = h0 >> 26; h0 &= 0x3ff_ffff; h1 += c;
    let mut g0 = h0.wrapping_add(5); c = g0 >> 26; g0 &= 0x3ff_ffff;
    let mut g1 = h1.wrapping_add(c); c = g1 >> 26; g1 &= 0x3ff_ffff;
    let mut g2 = h2.wrapping_add(c); c = g2 >> 26; g2 &= 0x3ff_ffff;
    let mut g3 = h3.wrapping_add(c); c = g3 >> 26; g3 &= 0x3ff_ffff;
    let g4 = h4.wrapping_add(c).wrapping_sub(1 << 26);
    let mask = (g4 >> 63).wrapping_sub(1);
    h0 = (h0 & !mask) | (g0 & mask);
    h1 = (h1 & !mask) | (g1 & mask);
    h2 = (h2 & !mask) | (g2 & mask);
    h3 = (h3 & !mask) | (g3 & mask);
    h4 = (h4 & !mask) | (g4 & mask);
    let f0 = ((h0) | (h1 << 26)) as u32 as u64 + rd(&otk[16..20]);
    let f1 = ((h1 >> 6) | (h2 << 20)) as u32 as u64 + rd(&otk[20..24]) + (f0 >> 32);
    let f2 = ((h2 >> 12) | (h3 << 14)) as u32 as u64 + rd(&otk[24..28]) + (f1 >> 32);
    let f3 = ((h3 >> 18) | (h4 << 8)) as u32 as u64 + rd(&otk[28..32]) + (f2 >> 32);
    let mut tag = [0u8; 16];
    tag[0..4].copy_from_slice(&(f0 as u32).to_le_bytes());
    tag[4..8].copy_from_slice(&(f1 as u32).to_le_bytes());
    tag[8..12].copy_from_slice(&(f2 as u32).to_le_bytes());
    tag[12..16].copy_from_slice(&(f3 as u32).to_le_bytes());
    tag
}

/// RFC 8439 ChaCha20-Poly1305 AEAD seal (`ciphertext || 16-byte tag`).
pub(super) fn aead_seal(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], pt: &[u8]) -> Vec<u8> {
    let block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[..32]);
    let ct = chacha20_xor(key, 1, nonce, pt);
    let mut mac_in = Vec::with_capacity(aad.len() + ct.len() + 48);
    mac_in.extend_from_slice(aad);
    while mac_in.len() % 16 != 0 { mac_in.push(0); }
    mac_in.extend_from_slice(&ct);
    while mac_in.len() % 16 != 0 { mac_in.push(0); }
    mac_in.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    mac_in.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    let tag = poly1305_mac(&otk, &mac_in);
    let mut out = ct;
    out.extend_from_slice(&tag);
    out
}

/// RFC 8439 ChaCha20-Poly1305 AEAD open (constant-time tag check).
pub(super) fn aead_open(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], ct_tag: &[u8]) -> Result<Vec<u8>, String> {
    if ct_tag.len() < 16 {
        return Err("ciphertext too short".into());
    }
    let (ct, tag) = ct_tag.split_at(ct_tag.len() - 16);
    let block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[..32]);
    let mut mac_in = Vec::with_capacity(aad.len() + ct.len() + 48);
    mac_in.extend_from_slice(aad);
    while mac_in.len() % 16 != 0 { mac_in.push(0); }
    mac_in.extend_from_slice(ct);
    while mac_in.len() % 16 != 0 { mac_in.push(0); }
    mac_in.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    mac_in.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    let expected = poly1305_mac(&otk, &mac_in);
    let diff = expected.iter().zip(tag).fold(0u8, |acc, (a, b)| acc | (a ^ b));
    if diff != 0 {
        return Err("AEAD authentication failed".into());
    }
    Ok(chacha20_xor(key, 1, nonce, ct))
}

fn b64url(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = ((c[0] as u32) << 16)
            | ((*c.get(1).unwrap_or(&0) as u32) << 8)
            | (*c.get(2).unwrap_or(&0) as u32);
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if c.len() > 1 { out.push(T[((n >> 6) & 63) as usize] as char); }
        if c.len() > 2 { out.push(T[(n & 63) as usize] as char); }
    }
    out
}

fn rand_bytes32() -> Result<[u8; 32], String> {
    let mut buf = [0u8; 32];
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("open /dev/urandom: {e}"))?;
    f.read_exact(&mut buf)
        .map_err(|e| format!("read /dev/urandom: {e}"))?;
    Ok(buf)
}

fn rand_mask4() -> [u8; 4] {
    if let Ok(b) = rand_bytes32() {
        return [b[0], b[1], b[2], b[3]];
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let h = blake3::hash(
        format!(
            "ws-mask-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        )
        .as_bytes(),
    );
    let b = h.as_bytes();
    [b[0], b[1], b[2], b[3]]
}

fn kdf2(ck: &[u8; 32], ikm: &[u8]) -> ([u8; 32], [u8; 32]) {
    let mut h1 = blake3::Hasher::new_keyed(ck);
    h1.update(b"noise-nk-ck");
    h1.update(ikm);
    let next_ck = *h1.finalize().as_bytes();
    let mut h2 = blake3::Hasher::new_keyed(&next_ck);
    h2.update(b"noise-nk-k");
    h2.update(ikm);
    let k = *h2.finalize().as_bytes();
    (next_ck, k)
}

pub(super) struct NoiseTransport {
    tx_key: [u8; 32],
    rx_key: [u8; 32],
    tx_nonce: u64,
    rx_nonce: u64,
}

impl NoiseTransport {
    fn nonce_bytes(n: u64) -> [u8; 12] {
        let mut out = [0u8; 12];
        out[4..12].copy_from_slice(&n.to_le_bytes());
        out
    }

    pub(super) fn encrypt(&mut self, pt: &[u8]) -> Vec<u8> {
        let n = Self::nonce_bytes(self.tx_nonce);
        self.tx_nonce = self.tx_nonce.checked_add(1).expect("Noise tx nonce exhausted");
        aead_seal(&self.tx_key, &n, &[], pt)
    }

    pub(super) fn decrypt(&mut self, ct: &[u8]) -> Result<Vec<u8>, String> {
        let next = self.rx_nonce.checked_add(1).ok_or("Noise rx nonce exhausted")?;
        let n = Self::nonce_bytes(self.rx_nonce);
        let pt = aead_open(&self.rx_key, &n, &[], ct)?;
        self.rx_nonce = next;
        Ok(pt)
    }
}

/// Noise_NK_25519_ChaChaPoly_BLAKE3 responder handshake:
/// client sends `e_pub (32B) || aead(k1, payload)`; responder replies `re_pub (32B) || aead(k2, "")`
/// and derives independent `(tx_key, rx_key)` transport keys.
pub(super) fn noise_nk_respond(
    responder_priv: &[u8; 32],
    client_msg: &[u8],
) -> Result<(Vec<u8>, Vec<u8>, NoiseTransport), String> {
    if client_msg.len() < 48 {
        return Err("Noise_NK client hello too short".into());
    }
    let mut e_pub = [0u8; 32];
    e_pub.copy_from_slice(&client_msg[..32]);
    let rs_pub = x25519_public(responder_priv);
    let ck0 = *blake3::hash(b"Noise_NK_25519_ChaChaPoly_BLAKE3").as_bytes();
    let es = x25519(responder_priv, &e_pub);
    if es.iter().all(|&b| b == 0) {
        return Err("Noise_NK low-order client ephemeral key rejected".into());
    }
    let (ck1, k1) = kdf2(&ck0, &es);
    let payload = aead_open(&k1, &[0u8; 12], &rs_pub, &client_msg[32..])?;

    let re_priv = rand_bytes32()?;
    let re_pub = x25519_public(&re_priv);
    let ee = x25519(&re_priv, &e_pub);
    if ee.iter().all(|&b| b == 0) {
        return Err("Noise_NK low-order ephemeral DH rejected".into());
    }
    let (ck2, k2) = kdf2(&ck1, &ee);
    let mut reply = re_pub.to_vec();
    reply.extend_from_slice(&aead_seal(&k2, &[0u8; 12], &e_pub, b"twig-ok"));
    let (rx_key, tx_key) = kdf2(&ck2, b"transport");
    Ok((
        payload,
        reply,
        NoiseTransport {
            tx_key,
            rx_key,
            tx_nonce: 0,
            rx_nonce: 0,
        },
    ))
}

#[cfg(test)]
fn noise_nk_initiate(
    responder_pub: &[u8; 32],
    payload: &[u8],
) -> (Vec<u8>, [u8; 32], [u8; 32]) {
    let e_priv = rand_bytes32().unwrap();
    let e_pub = x25519_public(&e_priv);
    let ck0 = *blake3::hash(b"Noise_NK_25519_ChaChaPoly_BLAKE3").as_bytes();
    let es = x25519(&e_priv, responder_pub);
    let (ck1, k1) = kdf2(&ck0, &es);
    let mut hello = e_pub.to_vec();
    hello.extend_from_slice(&aead_seal(&k1, &[0u8; 12], responder_pub, payload));
    (hello, e_priv, ck1)
}

#[cfg(test)]
fn noise_nk_finish_initiator(
    e_priv: &[u8; 32],
    ck1: &[u8; 32],
    reply: &[u8],
) -> Result<NoiseTransport, String> {
    if reply.len() < 48 {
        return Err("Noise_NK responder reply too short".into());
    }
    let mut re_pub = [0u8; 32];
    re_pub.copy_from_slice(&reply[..32]);
    let e_pub = x25519_public(e_priv);
    let ee = x25519(e_priv, &re_pub);
    let (ck2, k2) = kdf2(ck1, &ee);
    let _ = aead_open(&k2, &[0u8; 12], &e_pub, &reply[32..])?;
    let (tx_key, rx_key) = kdf2(&ck2, b"transport");
    Ok(NoiseTransport {
        tx_key,
        rx_key,
        tx_nonce: 0,
        rx_nonce: 0,
    })
}

pub(super) struct RelayOffer {
    pub fragment: String,
    pub room: String,
    pub priv_key: [u8; 32],
}

pub(super) fn create_relay_offer(relay_ws_url: &str) -> Result<RelayOffer, String> {
    if relay_ws_url.starts_with("wss://") {
        return Err("--relay supports ws:// (terminate TLS via local tunnel or reverse proxy)".into());
    }
    let priv_key = rand_bytes32()?;
    let pub_key = x25519_public(&priv_key);
    let room_seed = rand_bytes32()?;
    let room = b64url(&room_seed[..12]);
    let offer_json = json!({
        "v": 1,
        "protocol": "Noise_NK_25519_ChaChaPoly_BLAKE3",
        "relay": relay_ws_url,
        "room": room,
        "pubkey": b64url(&pub_key),
    })
    .to_string();
    Ok(RelayOffer {
        fragment: format!("#offer={}", b64url(offer_json.as_bytes())),
        room,
        priv_key,
    })
}

fn write_ws_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let mask = rand_mask4();
    let mut hdr = vec![0x80 | (opcode & 0x0f)];
    if payload.len() < 126 {
        hdr.push(0x80 | (payload.len() as u8));
    } else if payload.len() <= u16::MAX as usize {
        hdr.push(0x80 | 126);
        hdr.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        hdr.push(0x80 | 127);
        hdr.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    hdr.extend_from_slice(&mask);
    stream.write_all(&hdr)?;
    let masked: Vec<u8> = payload
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ mask[i & 3])
        .collect();
    stream.write_all(&masked)?;
    stream.flush()
}

fn read_ws_frame<R: Read>(stream: &mut R) -> std::io::Result<(u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    stream.read_exact(&mut h)?;
    let fin = (h[0] & 0x80) != 0;
    let opcode = h[0] & 0x0f;
    let masked = (h[1] & 0x80) != 0;
    let mut len = (h[1] & 0x7f) as u64;
    if opcode >= 0x8 && (!fin || len > 125) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid ws control frame",
        ));
    }
    if len == 126 {
        let mut b = [0u8; 2];
        stream.read_exact(&mut b)?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        stream.read_exact(&mut b)?;
        len = u64::from_be_bytes(b);
    }
    if len > 4 * 1024 * 1024 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "ws frame too large"));
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }
    let mut buf = vec![0u8; len as usize];
    stream.read_exact(&mut buf)?;
    if masked {
        for (i, b) in buf.iter_mut().enumerate() {
            *b ^= mask[i & 3];
        }
    }
    Ok((opcode, buf))
}

/// Optional outbound zero-knowledge relay worker (`twig web --relay ws://host:port/path`).
/// Connects outbound with native RFC 6455 Ping keepalives and performs Noise_NK handshake
/// per peer, dispatching authenticated JSON control calls directly to `ControlPlane`.
pub(super) fn spawn_outbound_relay(relay_ws_url: String, offer: RelayOffer, state: Arc<WebState>) {
    std::thread::spawn(move || {
        let Some(stripped) = relay_ws_url.strip_prefix("ws://") else {
            return;
        };
        let (host_port, base_path) = stripped
            .split_once('/')
            .map(|(h, p)| (h, format!("/{p}")))
            .unwrap_or((stripped, "/".to_owned()));
        let path = format!("{}/{}", base_path.trim_end_matches('/'), offer.room);
        let addr = if host_port.contains(':') {
            host_port.to_owned()
        } else {
            format!("{host_port}:80")
        };
        let active_transport: Arc<Mutex<Option<NoiseTransport>>> = Arc::new(Mutex::new(None));
        loop {
            if let Ok(mut writer) = TcpStream::connect(&addr) {
                let Ok(reader_sock) = writer.try_clone() else {
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                };
                let ws_seed = rand_bytes32().unwrap_or([7u8; 32]);
                let ws_key = b64url(&ws_seed[..16]);
                let req = format!(
                    "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
                );
                if writer.write_all(req.as_bytes()).is_ok() {
                    let _ = reader_sock.set_read_timeout(Some(Duration::from_secs(25)));
                    let mut br = BufReader::new(reader_sock);
                    let mut status = String::new();
                    let ok = br.read_line(&mut status).is_ok()
                        && status.split_whitespace().nth(1) == Some("101");
                    let mut line = String::new();
                    while ok && br.read_line(&mut line).is_ok() && !line.trim().is_empty() {
                        line.clear();
                    }
                    if ok {
                        loop {
                            match read_ws_frame(&mut br) {
                                Ok((0x9, p)) => {
                                    let _ = write_ws_frame(&mut writer, 0xA, &p);
                                }
                                Ok((0x8, _)) => break,
                                Ok((0x2, data)) => {
                                    let mut guard = active_transport.lock().ok();
                                    if let Some(ref mut slot) = guard {
                                        if slot.is_none() {
                                            if let Ok((_, reply, tr)) =
                                                noise_nk_respond(&offer.priv_key, &data)
                                            {
                                                let _ = write_ws_frame(&mut writer, 0x2, &reply);
                                                **slot = Some(tr);
                                            }
                                        } else if let Some(tr) = slot.as_mut() {
                                            if let Ok(pt) = tr.decrypt(&data) {
                                                let resp_bytes = if let Ok(req_val) =
                                                    serde_json::from_slice::<Value>(&pt)
                                                {
                                                    let req_id = req_val
                                                        .get("id")
                                                        .cloned()
                                                        .unwrap_or(Value::Null);
                                                    match super::control::dispatch_control_call(
                                                        &req_val, &state,
                                                    ) {
                                                        Ok(res) => json!({"id": req_id, "ok": true, "result": res})
                                                            .to_string()
                                                            .into_bytes(),
                                                        Err(err) => json!({"id": req_id, "ok": false, "error": err})
                                                            .to_string()
                                                            .into_bytes(),
                                                    }
                                                } else {
                                                    pt
                                                };
                                                let ack = tr.encrypt(&resp_bytes);
                                                let _ = write_ws_frame(&mut writer, 0x2, &ack);
                                            }
                                        }
                                    }
                                }
                                Ok(_) => {}
                                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                                    if write_ws_frame(&mut writer, 0x9, b"tw").is_err() {
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                    }
                }
            }
            if let Ok(mut slot) = active_transport.lock() {
                *slot = None;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_to_bytes<const N: usize>(s: &str) -> [u8; N] {
        let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let mut out = [0u8; N];
        for i in 0..N {
            out[i] = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).unwrap();
        }
        out
    }

    #[test]
    fn x25519_matches_rfc7748_section_6_1_vectors() {
        let a_priv = hex_to_bytes::<32>(
            "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
        );
        let a_pub_exp = hex_to_bytes::<32>(
            "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a",
        );
        let b_priv = hex_to_bytes::<32>(
            "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
        );
        let b_pub_exp = hex_to_bytes::<32>(
            "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f",
        );
        let shared_exp = hex_to_bytes::<32>(
            "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742",
        );
        assert_eq!(x25519_public(&a_priv), a_pub_exp);
        assert_eq!(x25519_public(&b_priv), b_pub_exp);
        assert_eq!(x25519(&a_priv, &b_pub_exp), shared_exp);
        assert_eq!(x25519(&b_priv, &a_pub_exp), shared_exp);
    }

    #[test]
    fn chacha20_poly1305_matches_rfc8439_section_2_8_2_vector() {
        let key = hex_to_bytes::<32>(
            "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
        );
        let nonce = hex_to_bytes::<12>("070000004041424344454647");
        let aad = hex_to_bytes::<12>("50515253c0c1c2c3c4c5c6c7");
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let sealed = aead_seal(&key, &nonce, &aad, pt);
        let exp_tag = hex_to_bytes::<16>("1ae10b594f09e26a7e902ecbd0600691");
        assert_eq!(&sealed[sealed.len() - 16..], &exp_tag);
        let opened = aead_open(&key, &nonce, &aad, &sealed).unwrap();
        assert_eq!(opened, pt);
        let mut tampered = sealed.clone();
        tampered[0] ^= 1;
        assert!(aead_open(&key, &nonce, &aad, &tampered).is_err());
    }

    #[test]
    fn noise_nk_handshake_and_offer_roundtrip_work() {
        let offer = create_relay_offer("ws://127.0.0.1:9001/relay").unwrap();
        assert!(create_relay_offer("wss://127.0.0.1:9001/relay").is_err());
        assert!(offer.fragment.starts_with("#offer="));
        let r_pub = x25519_public(&offer.priv_key);
        let (hello, e_priv, ck1) = noise_nk_initiate(&r_pub, b"pair-v1");
        let (got_payload, reply, mut resp_tr) = noise_nk_respond(&offer.priv_key, &hello).unwrap();
        assert_eq!(got_payload, b"pair-v1");
        let mut init_tr = noise_nk_finish_initiator(&e_priv, &ck1, &reply).unwrap();
        let ct = init_tr.encrypt(b"approve call-42");
        let mut bad_ct = ct.clone();
        bad_ct[0] ^= 0xff;
        // Tampered frame must NOT advance rx_nonce!
        assert!(resp_tr.decrypt(&bad_ct).is_err());
        assert_eq!(resp_tr.decrypt(&ct).unwrap(), b"approve call-42");
        let ct2 = resp_tr.encrypt(b"{\"ev\":\"approval.resolved\"}");
        assert_eq!(init_tr.decrypt(&ct2).unwrap(), b"{\"ev\":\"approval.resolved\"}");
    }

    #[test]
    fn stream_coalescer_flushes_first_frame_immediately_and_batches_within_60ms() {
        let mut c = StreamCoalescer::default();
        let f1 = c.ingest(&json!({"ev": "model.delta", "sid": "s1", "text": "Hello"}));
        assert_eq!(f1.len(), 1);
        assert_eq!(f1[0]["text"], "Hello");

        assert!(c.ingest(&json!({"ev": "model.delta", "sid": "s1", "child_sid": "c1", "text": " world"})).is_empty());
        assert!(c.ingest(&json!({"ev": "model.delta", "sid": "s1", "child_sid": "c1", "text": "!"})).is_empty());
        assert!(c.ingest(&json!({"ev": "model.reasoning", "sid": "s1", "text": "think"})).is_empty());

        // Structural event flushes buffered frames in exact arrival order while preserving `child_sid`.
        let flushed = c.ingest(&json!({"ev": "turn.completed", "sid": "s1", "reason": "final"}));
        assert_eq!(flushed.len(), 3);
        assert_eq!(flushed[0]["ev"], "model.delta");
        assert_eq!(flushed[0]["child_sid"], "c1");
        assert_eq!(flushed[0]["text"], " world!");
        assert_eq!(flushed[1]["ev"], "model.reasoning");
        assert_eq!(flushed[1]["text"], "think");
        assert_eq!(flushed[2]["ev"], "turn.completed");
    }
}
