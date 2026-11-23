//! Append-only, hash-chained audit log (master §6: drafts, approvals, risk config, runs, decisions).
//! Each record's hash covers the previous hash, so editing, deleting or reordering any line is detected.

use crate::redact::redact;
use crate::sha256::sha256_hex;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    pub seq: u64,
    /// UTC nanoseconds, as text (i128 range).
    pub ts_ns: i128,
    /// "user", "system", "ai", "strategy:<version id>"
    pub actor: String,
    /// e.g. "risk.limits.changed", "strategy.approved", "order.intent.created"
    pub kind: String,
    /// JSON text, already redacted.
    pub payload: String,
    pub prev_hash: String,
    pub hash: String,
}

fn record_hash(seq: u64, ts_ns: i128, actor: &str, kind: &str, payload: &str, prev: &str) -> String {
    // Length-prefixed fields: no ambiguity between field boundaries.
    let mut data = Vec::new();
    for f in [prev, &seq.to_string(), &ts_ns.to_string(), actor, kind, payload] {
        data.extend_from_slice(f.len().to_string().as_bytes());
        data.push(b':');
        data.extend_from_slice(f.as_bytes());
    }
    sha256_hex(&data)
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn unesc(s: &str) -> Option<String> {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' { o.push(c); continue; }
        match it.next()? {
            '"' => o.push('"'),
            '\\' => o.push('\\'),
            'n' => o.push('\n'),
            'r' => o.push('\r'),
            't' => o.push('\t'),
            'u' => {
                let h: String = it.by_ref().take(4).collect();
                o.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(o)
}

impl AuditRecord {
    /// One line of JSON with fixed field order; payload is stored as an escaped string.
    pub fn to_line(&self) -> String {
        format!(
            "{{\"seq\":{},\"ts_ns\":\"{}\",\"actor\":\"{}\",\"kind\":\"{}\",\"payload\":\"{}\",\"prev\":\"{}\",\"hash\":\"{}\"}}",
            self.seq, self.ts_ns, esc(&self.actor), esc(&self.kind), esc(&self.payload), self.prev_hash, self.hash
        )
    }

    pub fn from_line(line: &str) -> Option<AuditRecord> {
        // Parses exactly the format written by to_line.
        fn field<'a>(line: &'a str, name: &str, quoted: bool) -> Option<(&'a str, usize)> {
            let key = format!("\"{name}\":");
            let start = line.find(&key)? + key.len();
            if quoted {
                let b = line.as_bytes();
                if b.get(start) != Some(&b'"') { return None; }
                let mut i = start + 1;
                while i < b.len() && b[i] != b'"' { if b[i] == b'\\' { i += 1; } i += 1; }
                Some((&line[start + 1..i], i + 1))
            } else {
                let end = line[start..].find([',', '}'])? + start;
                Some((&line[start..end], end))
            }
        }
        let rec = AuditRecord {
            seq: field(line, "seq", false)?.0.parse().ok()?,
            ts_ns: field(line, "ts_ns", true)?.0.parse().ok()?,
            actor: unesc(field(line, "actor", true)?.0)?,
            kind: unesc(field(line, "kind", true)?.0)?,
            payload: unesc(field(line, "payload", true)?.0)?,
            prev_hash: field(line, "prev", true)?.0.to_string(),
            hash: field(line, "hash", true)?.0.to_string(),
        };
        if rec.to_line() != line { return None; } // exact canonical form only
        Some(rec)
    }
}

/// Where records go. File sink for the app, memory sink for tests.
pub trait AuditSink {
    fn append(&mut self, line: &str) -> std::io::Result<()>;
    fn read_lines(&self) -> std::io::Result<Vec<String>>;
}

pub struct FileSink { path: PathBuf }

impl FileSink {
    pub fn new(path: impl AsRef<Path>) -> FileSink { FileSink { path: path.as_ref().to_path_buf() } }
}

impl AuditSink for FileSink {
    fn append(&mut self, line: &str) -> std::io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(&self.path)?;
        f.write_all(line.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_data()
    }
    fn read_lines(&self) -> std::io::Result<Vec<String>> {
        match File::open(&self.path) {
            Ok(f) => BufReader::new(f).lines().collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(e),
        }
    }
}

#[derive(Default)]
pub struct MemorySink { pub lines: Vec<String> }

impl AuditSink for MemorySink {
    fn append(&mut self, line: &str) -> std::io::Result<()> { self.lines.push(line.to_string()); Ok(()) }
    fn read_lines(&self) -> std::io::Result<Vec<String>> { Ok(self.lines.clone()) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditError {
    Io(String),
    /// Line could not be parsed (edited by hand or truncated).
    Malformed { line: usize },
    /// Hash does not match contents, previous link or sequence.
    Broken { seq: u64, reason: &'static str },
}

pub struct AuditLog<S: AuditSink> {
    sink: S,
    next_seq: u64,
    last_hash: String,
}

impl<S: AuditSink> AuditLog<S> {
    /// Opens the log and verifies the whole chain. A broken chain is an error: the app must show it,
    /// not silently continue writing on top of tampered history.
    pub fn open(sink: S) -> Result<AuditLog<S>, AuditError> {
        let recs = verify_lines(&sink.read_lines().map_err(|e| AuditError::Io(e.to_string()))?)?;
        let (next_seq, last_hash) = recs.last().map(|r| (r.seq + 1, r.hash.clone())).unwrap_or((1, GENESIS.to_string()));
        Ok(AuditLog { sink, next_seq, last_hash })
    }

    /// Append an event. The payload is redacted before hashing and writing.
    pub fn append(&mut self, ts_ns: i128, actor: &str, kind: &str, payload_json: &str) -> Result<AuditRecord, AuditError> {
        let payload = redact(payload_json);
        let hash = record_hash(self.next_seq, ts_ns, actor, kind, &payload, &self.last_hash);
        let rec = AuditRecord { seq: self.next_seq, ts_ns, actor: actor.into(), kind: kind.into(), payload, prev_hash: self.last_hash.clone(), hash };
        self.sink.append(&rec.to_line()).map_err(|e| AuditError::Io(e.to_string()))?;
        self.next_seq += 1;
        self.last_hash = rec.hash.clone();
        Ok(rec)
    }

    pub fn records(&self) -> Result<Vec<AuditRecord>, AuditError> {
        verify_lines(&self.sink.read_lines().map_err(|e| AuditError::Io(e.to_string()))?)
    }

    pub fn query(&self, kind_prefix: &str) -> Result<Vec<AuditRecord>, AuditError> {
        Ok(self.records()?.into_iter().filter(|r| r.kind.starts_with(kind_prefix)).collect())
    }

    pub fn sink(&self) -> &S { &self.sink }
}

pub fn verify_lines(lines: &[String]) -> Result<Vec<AuditRecord>, AuditError> {
    let mut prev = GENESIS.to_string();
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        if l.is_empty() { continue; }
        let r = AuditRecord::from_line(l).ok_or(AuditError::Malformed { line: i + 1 })?;
        let expected_seq = out.len() as u64 + 1;
        if r.seq != expected_seq { return Err(AuditError::Broken { seq: r.seq, reason: "sequence" }); }
        if r.prev_hash != prev { return Err(AuditError::Broken { seq: r.seq, reason: "previous hash" }); }
        if record_hash(r.seq, r.ts_ns, &r.actor, &r.kind, &r.payload, &r.prev_hash) != r.hash {
            return Err(AuditError::Broken { seq: r.seq, reason: "content hash" });
        }
        prev = r.hash.clone();
        out.push(r);
    }
    Ok(out)
}
