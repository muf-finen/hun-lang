//! The audit log (issue #58, D74): one JSON Lines record per request.
//!
//! A record is one JSON object on one line. Every record has:
//!
//! | key         | meaning                                                   |
//! |-------------|-----------------------------------------------------------|
//! | `v`         | record format version, 1                                  |
//! | `type`      | `audit_start`, `open`, `step`, `error` or `close`         |
//! | `seq`       | record number in this session, from 0                     |
//! | `t_mono_ns` | nanoseconds since the bridge started, monotonic clock     |
//! | `wall_ms`   | milliseconds since 1970-01-01 UTC, system clock (can jump)|
//! | `prev`      | SHA-256 (hex) of the previous record's line, `null` first |
//!
//! `audit_start` adds the bridge and HUN versions, the program path as
//! given, the program's SHA-256 and the `ready` object. `open` adds the
//! seeds; `step` adds the step number, the host's `source` label (or
//! `null`), the proposals and the sensors; `error` adds the request's
//! length in bytes. Every record but `audit_start` ends with `reply`: the
//! JSON object the host was sent, unchanged. Inputs are written as
//! `name=value` text with Rust's shortest round-trip spelling of each
//! `f64`, so NaN, infinities and every bit of a value survive and
//! `parse_kv` reads them back exactly.
//!
//! A record is written with one `write_all` and flushed before the reply
//! goes to the host. If either fails, the bridge sends an `error` in place
//! of the reply and stops (exit code 3): no command leaves the bridge
//! without its record. Flushing hands the bytes to the operating system;
//! it does not wait for the disk, so a power cut can still lose the last
//! records.
//!
//! The `prev` chain shows that no line inside a session was edited,
//! removed or reordered after it was written. It cannot show that records
//! were cut from the end of a session, or that a whole session was
//! removed: what is left still chains. `--replay` names every session
//! that has no `close` record as incomplete, but a session removed whole
//! leaves no trace. The chain also does not stop someone who can write
//! the file from rewriting the whole chain: keep the log where the
//! robot's software cannot change it if that matters.

use crate::json_str;
use std::io::Write;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Where records go, plus the chain and clock state.
pub struct AuditLog {
    out: Box<dyn Write + Send>,
    seq: u64,
    prev: Option<String>,
    t0: Instant,
}

impl AuditLog {
    /// Records go to `out`. The bridge's main opens a file in append mode.
    pub fn new(out: Box<dyn Write + Send>) -> AuditLog {
        AuditLog { out, seq: 0, prev: None, t0: Instant::now() }
    }

    /// Open (or create) `path` for appending. An existing log is kept;
    /// the new session starts with its own `audit_start`.
    pub fn append_to(path: &str) -> std::io::Result<AuditLog> {
        let f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
        Ok(AuditLog::new(Box::new(f)))
    }

    /// Read both clocks. The bridge does this when a request arrives,
    /// before the round runs.
    pub fn stamp(&self) -> Stamp {
        Stamp {
            mono_ns: self.t0.elapsed().as_nanos(),
            wall_ms: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0),
        }
    }

    /// The common head of a record, up to and including `prev`, without
    /// the closing brace.
    pub(crate) fn head(&self, kind: &str, stamp: Stamp) -> String {
        let (mono, wall) = (stamp.mono_ns, stamp.wall_ms);
        let prev = self.prev.as_deref().map(json_str).unwrap_or_else(|| "null".into());
        format!(
            "{{\"v\":1,\"type\":\"{kind}\",\"seq\":{},\"t_mono_ns\":{mono},\"wall_ms\":{wall},\"prev\":{prev}",
            self.seq
        )
    }

    /// Write one complete record (a JSON object) as one line and flush.
    pub(crate) fn write(&mut self, record: &str) -> std::io::Result<()> {
        debug_assert!(!record.contains('\n'));
        let mut line = String::with_capacity(record.len() + 1);
        line.push_str(record);
        line.push('\n');
        self.out.write_all(line.as_bytes())?;
        self.out.flush()?;
        self.prev = Some(sha256_hex(record.as_bytes()));
        self.seq += 1;
        Ok(())
    }
}

/// When a request arrived, on both clocks.
#[derive(Debug, Clone, Copy)]
pub struct Stamp {
    pub mono_ns: u128,
    pub wall_ms: u128,
}

/// `name=value,...` with each value in Rust's shortest round-trip form.
pub(crate) fn kv_text(items: &[(String, f64)]) -> String {
    items.iter().map(|(k, v)| format!("{k}={v:?}")).collect::<Vec<_>>().join(",")
}

/// SHA-256 of `data` as 64 lowercase hex digits (FIPS 180-4). Std only,
/// so the bridge needs no crate for it.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (t, word) in block.chunks_exact(4).enumerate() {
            w[t] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for t in 16..64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16].wrapping_add(s0).wrapping_add(w[t - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for t in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[t]).wrapping_add(w[t]);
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
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}
