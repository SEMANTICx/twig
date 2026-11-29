//! Durable storage primitives: hash-chained session record, OS session lease,
//! and the append-only decision trail.
//!
//! Every record entry commits to the previous one. Rewriting or dropping
//! history breaks the chain, so an outside party can verify the record without
//! trusting the runtime.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Canonical JSON: object keys sorted at every depth, so the hash is stable
/// regardless of insertion order.
fn canonical_into(value: &Value, buf: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            buf.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    buf.push(',');
                }
                buf.push_str(&Value::String((*key).clone()).to_string());
                buf.push(':');
                canonical_into(&map[*key], buf);
            }
            buf.push('}');
        }
        Value::Array(items) => {
            buf.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    buf.push(',');
                }
                canonical_into(item, buf);
            }
            buf.push(']');
        }
        other => buf.push_str(&other.to_string()),
    }
}

pub fn hash_of(value: &Value) -> String {
    let mut buf = String::new();
    canonical_into(value, &mut buf);
    blake3::hash(buf.as_bytes()).to_hex().to_string()
}

pub struct Record {
    path: PathBuf,
    sid: String,
    prev: String,
    seq: u64,
}

impl Record {
    fn walk_verified(
        path: &Path,
        mut on_row: impl FnMut(Value),
    ) -> Result<(String, u64), (usize, String)> {
        let file = File::open(path).map_err(|e| (0, format!("open {}: {e}", path.display())))?;
        let mut prev = GENESIS.to_string();
        let mut seq = 0u64;
        let mut index = 0usize;
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|e| (index, e.to_string()))?;
            if line.trim().is_empty() {
                continue;
            }
            let mut value: Value =
                serde_json::from_str(&line).map_err(|e| (index, format!("json: {e}")))?;
            let claimed = value
                .get("hash")
                .and_then(Value::as_str)
                .ok_or((index, "missing hash".to_string()))?
                .to_string();
            let full = value.clone();
            value
                .as_object_mut()
                .ok_or((index, "not an object".to_string()))?
                .remove("hash");
            if hash_of(&value) != claimed {
                return Err((index, "hash mismatch".into()));
            }
            if value.get("prev").and_then(Value::as_str) != Some(prev.as_str()) {
                return Err((index, "chain break".into()));
            }
            prev = claimed;
            seq += 1;
            index += 1;
            on_row(full);
        }
        Ok((prev, seq))
    }

    /// Open or lazily prepare a hash-chained session record, returning any existing
    /// verified entries in a single pass without creating 0-byte files on disk.
    pub fn open_with_rows(
        path: impl Into<PathBuf>,
        sid: impl Into<String>,
    ) -> std::io::Result<(Self, Vec<Value>)> {
        let path = path.into();
        let sid = sid.into();
        let exists_nonempty = std::fs::metadata(&path)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
        if !exists_nonempty {
            return Ok((
                Self {
                    path,
                    sid,
                    prev: GENESIS.to_string(),
                    seq: 0,
                },
                Vec::new(),
            ));
        }
        let mut rows = Vec::new();
        let (prev, seq) = Self::walk_verified(&path, |row| rows.push(row)).map_err(
            |(index, why)| std::io::Error::other(format!("record corruption at {index}: {why}")),
        )?;
        Ok((
            Self {
                path,
                sid,
                prev,
                seq,
            },
            rows,
        ))
    }

    pub fn open(path: impl Into<PathBuf>, sid: impl Into<String>) -> std::io::Result<Self> {
        Self::open_with_rows(path, sid).map(|(rec, _)| rec)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> u64 {
        self.seq
    }

    pub fn is_empty(&self) -> bool {
        self.seq == 0
    }

    pub fn verify(&self) -> Result<u64, (usize, String)> {
        if self.seq == 0 && !self.path.exists() {
            return Ok(0);
        }
        Self::verify_chain(&self.path)
    }

    /// Append one entry. `extra` must be an object; its fields join the envelope.
    pub fn append(&mut self, kind: &str, extra: Value) -> std::io::Result<Value> {
        let mut map = serde_json::Map::new();
        map.insert("seq".into(), json!(self.seq));
        map.insert("ts".into(), json!(now_ms()));
        map.insert("sid".into(), json!(self.sid));
        map.insert("kind".into(), json!(kind));
        map.insert("prev".into(), json!(self.prev));
        if let Value::Object(fields) = extra {
            for (k, v) in fields {
                if !["seq", "ts", "sid", "kind", "prev", "hash"].contains(&k.as_str()) {
                    map.insert(k, v);
                }
            }
        }
        let mut body = Value::Object(map);
        let hash = hash_of(&body);
        body.as_object_mut()
            .expect("object")
            .insert("hash".into(), json!(hash));

        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let mut opts = OpenOptions::new();
        opts.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&self.path)?;
        writeln!(file, "{body}")?;
        file.sync_data()?;
        self.prev = hash;
        self.seq += 1;
        Ok(body)
    }

    pub fn tail(&self, n: usize) -> std::io::Result<Vec<Value>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let file = File::open(&self.path)?;
        let mut rows: Vec<Value> = BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
            .collect();
        let start = rows.len().saturating_sub(n);
        Ok(rows.split_off(start))
    }

    /// `Ok(entries)` when the whole chain is intact, `Err((index, reason))` otherwise.
    pub fn verify_chain(path: &Path) -> Result<u64, (usize, String)> {
        Self::walk_verified(path, |_| {}).map(|(_, count)| count)
    }

    /// Verify the BLAKE3 hash chain and return all verified rows in a single pass.
    pub fn verify_rows(path: &Path) -> Result<Vec<Value>, (usize, String)> {
        let mut rows = Vec::new();
        Self::walk_verified(path, |row| rows.push(row))?;
        Ok(rows)
    }
}

#[cfg(unix)]
fn file_matches_path_inode(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(fm), Ok(pm)) = (file.metadata(), std::fs::metadata(path)) else {
        return false;
    };
    fm.dev() == pm.dev() && fm.ino() == pm.ino()
}

/// OS-owned lock released automatically on crash; two daemons cannot append one session.
pub struct Lease {
    _file: File,
    path: PathBuf,
}

impl Lease {
    /// Non-blocking probe returning `true` if another process currently holds an active
    /// exclusive OS `Lease` on `path` (distinguishes live daemons from stale `.lock` files).
    pub fn is_locked(path: &Path) -> bool {
        #[cfg(unix)]
        {
            let Ok(file) = File::open(path) else {
                return false;
            };
            let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } != 0;
            if !locked {
                unsafe {
                    libc::flock(file.as_raw_fd(), libc::LOCK_UN);
                }
            }
            locked
        }
        #[cfg(not(unix))]
        {
            path.exists()
        }
    }

    pub fn acquire(path: &Path) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut busy_retries = 0u8;
            for _ in 0..16 {
                let file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .mode(0o600)
                    .open(path)?;
                if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                    if file_matches_path_inode(&file, path) {
                        return Ok(Self {
                            _file: file,
                            path: path.to_path_buf(),
                        });
                    }
                    // Previous owner unlinked `path` while holding `LOCK_EX` before closing;
                    // drop this orphaned inode handle and re-open the live path immediately.
                    continue;
                }
                busy_retries += 1;
                if busy_retries >= 5 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(std::io::Error::other(
                "session is already owned by another process",
            ))
        }
        #[cfg(not(unix))]
        {
            let file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path)
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::AlreadyExists {
                        std::io::Error::other("session is already owned by another process")
                    } else {
                        e
                    }
                })?;
            Ok(Self {
                _file: file,
                path: path.to_path_buf(),
            })
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let record_path = self.path.with_extension("jsonl");
        let empty_record = match std::fs::metadata(&record_path) {
            Ok(m) if m.len() == 0 => {
                let _ = std::fs::remove_file(&record_path);
                true
            }
            Ok(_) => false,
            Err(_) => true,
        };
        #[cfg(unix)]
        {
            // Unlink BEFORE releasing `LOCK_EX` (when `self._file` drops at function exit)
            // and verify our fd still matches `self.path`'s inode so a concurrent contender
            // can never acquire the unlinked inode while a third contender creates a new one.
            if empty_record && file_matches_path_inode(&self._file, &self.path) {
                let _ = std::fs::remove_file(&self.path);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = empty_record;
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The decision trail. Append-only TSV so it diffs well in review and never needs a parser.
pub struct Decisions {
    path: PathBuf,
}

impl Decisions {
    pub fn open(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        if file.metadata().map(|m| m.len() == 0).unwrap_or(true) {
            writeln!(file, "ts\tchoice\trejected\twhy")?;
        }
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// One row per judgment call. Tabs and newlines in free text are folded.
    pub fn log(&self, choice: &str, rejected: &str, why: &str) -> std::io::Result<()> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        writeln!(
            file,
            "{ts}\t{}\t{}\t{}",
            fold(choice),
            fold(rejected),
            fold(why)
        )
    }

    pub fn rows(&self) -> std::io::Result<Vec<String>> {
        Ok(std::fs::read_to_string(&self.path)?
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect())
    }
}

fn fold(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(ext: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "twig-rec-{}-{}-{}.{ext}",
            std::process::id(),
            now_ms(),
            N.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn chain_round_trip() {
        let path = tmp("jsonl");
        let mut rec = Record::open(&path, "s1").unwrap();
        rec.append("turn.started", json!({"model":"m"})).unwrap();
        rec.append("tool.result", json!({"id":"t1","output":"hi"}))
            .unwrap();
        assert_eq!(Record::verify_chain(&path).unwrap(), 2);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn tamper_is_detected() {
        let path = tmp("jsonl");
        let mut rec = Record::open(&path, "s1").unwrap();
        rec.append("a", json!({"x":1})).unwrap();
        rec.append("b", json!({"x":2})).unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        let patched = body.replace("\"x\":2", "\"x\":99");
        std::fs::write(&path, patched).unwrap();
        let err = Record::verify_chain(&path).unwrap_err();
        assert_eq!(err.0, 1);
        assert_eq!(err.1, "hash mismatch");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn resume_continues_the_chain() {
        let path = tmp("jsonl");
        {
            let mut rec = Record::open(&path, "s1").unwrap();
            rec.append("a", json!({})).unwrap();
        }
        {
            let mut rec = Record::open(&path, "s1").unwrap();
            assert_eq!(rec.len(), 1);
            rec.append("b", json!({})).unwrap();
        }
        assert_eq!(Record::verify_chain(&path).unwrap(), 2);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn key_order_does_not_change_the_hash() {
        let a = json!({"b":1,"a":2});
        let b = json!({"a":2,"b":1});
        assert_eq!(hash_of(&a), hash_of(&b));
    }

    #[test]
    fn writes_a_header_then_rows() {
        let path = tmp("tsv");
        let d = Decisions::open(&path).unwrap();
        d.log(
            "narrow the slice",
            "batch all four fixes",
            "one commit per accepted slice",
        )
        .unwrap();
        let rows = d.rows().unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].contains("narrow the slice"));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn folds_embedded_tabs() {
        let path = tmp("tsv");
        let d = Decisions::open(&path).unwrap();
        d.log("a\tb", "c", "d\ne").unwrap();
        let rows = d.rows().unwrap();
        assert_eq!(
            rows[0].split('\t').count(),
            4,
            "a stray tab must not add a column"
        );
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn lazy_open_and_lease_drop_leave_no_empty_files() {
        let jsonl = tmp("jsonl");
        let lock = jsonl.with_extension("lock");
        {
            let _lease = Lease::acquire(&lock).unwrap();
            let (rec, rows) = Record::open_with_rows(&jsonl, "s-empty").unwrap();
            assert!(rows.is_empty());
            assert_eq!(rec.verify().unwrap(), 0);
            assert!(!jsonl.exists(), "jsonl must not be created until first append");
        }
        assert!(!lock.exists(), "empty session lock must be cleaned up on drop");
        assert!(!jsonl.exists());
    }

    #[test]
    fn concurrent_lease_acquire_and_unlink_never_allows_two_holders() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Barrier};

        let lock_path = Arc::new(tmp("lock"));
        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(6));

        let mut handles = Vec::new();
        for _ in 0..6 {
            let lp = lock_path.clone();
            let act = active.clone();
            let mx = max_seen.clone();
            let bar = barrier.clone();
            handles.push(std::thread::spawn(move || {
                bar.wait();
                for _ in 0..80 {
                    if let Ok(_guard) = Lease::acquire(&lp) {
                        let cur = act.fetch_add(1, Ordering::SeqCst) + 1;
                        mx.fetch_max(cur, Ordering::SeqCst);
                        std::thread::yield_now();
                        act.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(
            max_seen.load(Ordering::SeqCst),
            1,
            "at most 1 Lease holder may ever be active across concurrent acquire/drop+unlink cycles"
        );
        let _ = std::fs::remove_file(&*lock_path);
    }
}
