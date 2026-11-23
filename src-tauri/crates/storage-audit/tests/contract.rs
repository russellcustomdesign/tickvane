use storage_audit::*;

#[test]
fn sha256_known_vectors() {
    // FIPS 180-4 / NIST examples
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(sha256_hex(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    // streaming in odd chunks equals one-shot
    let data: Vec<u8> = (0..10_000u32).map(|i| (i * 31 % 251) as u8).collect();
    let mut h = Sha256::new();
    for c in data.chunks(37) { h.update(c); }
    let streamed: String = h.finish().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(streamed, sha256_hex(&data));
}

#[test]
fn redaction_hides_secrets_but_keeps_useful_data() {
    let cases = [
        (r#"{"api_key":"organizations/x/apiKeys/123","side":"BUY"}"#, r#"{"api_key":"[REDACTED]","side":"BUY"}"#),
        (r#"{"apiSecret": "abc\"def", "size":"0.1"}"#, r#"{"apiSecret": "[REDACTED]", "size":"0.1"}"#),
        ("password=hunter2&user=bob", "password=[REDACTED]&user=bob"),
        ("Authorization: Bearer abc.def.ghi", "Authorization: [REDACTED]"),
        ("header Bearer sk-12345 sent", "header Bearer [REDACTED] sent"),
        ("jwt eyJhbGciOiJFUzI1NiJ9.eyJzdWIiOiJ4In0.c2lnbmF0dXJlLXZhbHVl end", "jwt [REDACTED] end"),
        ("k=-----BEGIN EC PRIVATE KEY-----\nMHcCAQ\n-----END EC PRIVATE KEY----- ok", "k=[REDACTED] ok"),
        (r#"{"seed_phrase":"word word word"}"#, r#"{"seed_phrase":"[REDACTED]"}"#),
    ];
    for (input, want) in cases {
        assert_eq!(redact(input), want, "input: {input}");
    }
    // must NOT redact
    let tx = "tx 0x5c504ed432cb51138bcf09aa5e8a410dd4a1e204ef84bfed1be16dfba1b22060 confirmed";
    assert_eq!(redact(tx), tx);
    let order = r#"{"product_id":"BTC-USD","client_order_id":"cli_01JD3V7Q8M","price":"65000.01"}"#;
    assert_eq!(redact(order), order);
    assert_eq!(redact("Русский текст без секретов"), "Русский текст без секретов");
}

fn sample_log() -> AuditLog<MemorySink> {
    let mut log = AuditLog::open(MemorySink::default()).unwrap();
    log.append(1, "user", "risk.limits.changed", r#"{"max_order_usd":"500"}"#).unwrap();
    log.append(2, "ai", "strategy.draft.created", "{\"note\":\"line1\\nline2 \\\"q\\\"\"}").unwrap();
    log.append(3, "strategy:stv_01JD", "order.intent.created", r#"{"token":"should-hide","side":"BUY"}"#).unwrap();
    log
}

#[test]
fn audit_chain_appends_verifies_and_redacts() {
    let log = sample_log();
    let recs = log.records().unwrap();
    assert_eq!(recs.len(), 3);
    assert_eq!(recs[0].prev_hash, GENESIS);
    assert_eq!(recs[1].prev_hash, recs[0].hash);
    assert!(recs[2].payload.contains("[REDACTED]") && !recs[2].payload.contains("should-hide"));
    assert_eq!(log.query("strategy.").unwrap().len(), 1);
    // line format roundtrips exactly, including escapes
    for r in &recs { assert_eq!(AuditRecord::from_line(&r.to_line()).as_ref(), Some(r)); }
}

#[test]
fn audit_detects_edit_delete_reorder_and_truncation() {
    let lines = sample_log().sink().lines.clone();

    let mut edited = lines.clone();
    edited[0] = edited[0].replace("500", "900");
    assert!(matches!(verify_lines(&edited), Err(AuditError::Broken { seq: 1, reason: "content hash" })));

    let mut deleted = lines.clone();
    deleted.remove(1);
    assert!(matches!(verify_lines(&deleted), Err(AuditError::Broken { seq: 3, reason: "sequence" })));

    let mut reordered = lines.clone();
    reordered.swap(1, 2);
    assert!(verify_lines(&reordered).is_err());

    let mut truncated = lines.clone();
    let l = truncated[2].len();
    truncated[2].truncate(l - 5);
    assert!(matches!(verify_lines(&truncated), Err(AuditError::Malformed { line: 3 })));

    // a tampered log refuses to open for further writing
    assert!(AuditLog::open(MemorySink { lines: edited }).is_err());
}

#[test]
fn file_sink_survives_restart_and_continues_chain() {
    let dir = std::env::temp_dir().join(format!("ctt-audit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("audit.log");
    let _ = std::fs::remove_file(&path);
    {
        let mut log = AuditLog::open(FileSink::new(&path)).unwrap();
        log.append(10, "system", "app.started", "{}").unwrap();
        log.append(11, "user", "settings.changed", r#"{"key":"app.locale","value":"ru-RU"}"#).unwrap();
    }
    let mut log = AuditLog::open(FileSink::new(&path)).unwrap();
    let r = log.append(12, "system", "app.stopped", "{}").unwrap();
    assert_eq!(r.seq, 3);
    assert_eq!(log.records().unwrap().len(), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[derive(Default)]
struct FakeDb { applied: Vec<(String, String)>, backups: Vec<String>, fail_on: Option<&'static str> }

impl SqlExec for FakeDb {
    fn applied(&mut self) -> Result<Vec<(String, String)>, String> { Ok(self.applied.clone()) }
    fn apply(&mut self, id: &str, sum: &str, _sql: &str) -> Result<(), String> {
        if self.fail_on == Some(id) { return Err(format!("sql error in {id}")); }
        self.applied.push((id.into(), sum.into()));
        Ok(())
    }
    fn backup(&mut self, label: &str) -> Result<(), String> { self.backups.push(label.into()); Ok(()) }
}

const M: [Migration; 3] = [
    Migration { id: "storage-audit/0001_init", sql: "CREATE TABLE meta(k TEXT PRIMARY KEY, v TEXT);" },
    Migration { id: "settings/0001_init", sql: "CREATE TABLE settings(k TEXT PRIMARY KEY, v TEXT);" },
    Migration { id: "storage-audit/0002_index", sql: "CREATE INDEX meta_v ON meta(v);" },
];

#[test]
fn migrations_run_in_order_once_with_backup() {
    let mut db = FakeDb::default();
    assert_eq!(migrate(&mut db, &M[..2], "v0.1").unwrap(), vec!["storage-audit/0001_init", "settings/0001_init"]);
    assert!(db.backups.is_empty(), "fresh database needs no backup");
    assert_eq!(migrate(&mut db, &M, "v0.2").unwrap(), vec!["storage-audit/0002_index"]);
    assert_eq!(db.backups, vec!["v0.2"]);
    assert!(migrate(&mut db, &M, "v0.2").unwrap().is_empty(), "idempotent");
}

#[test]
fn migrations_refuse_unsafe_states() {
    let mut db = FakeDb::default();
    migrate(&mut db, &M, "a").unwrap();
    let edited = [M[0].clone(), M[1].clone(), Migration { id: "storage-audit/0002_index", sql: "CREATE INDEX other ON meta(k);" }];
    assert_eq!(migrate(&mut db, &edited, "b"), Err(MigrateError::ChecksumChanged("storage-audit/0002_index".into())));
    assert_eq!(migrate(&mut db, &M[..2], "c"), Err(MigrateError::UnknownApplied("storage-audit/0002_index".into())));
    let gap = [Migration { id: "x/0002_a", sql: "" }];
    assert_eq!(validate(&gap), Err(MigrateError::OutOfOrder("x/0002_a".into())));
    let bad = [Migration { id: "noslash", sql: "" }];
    assert!(matches!(validate(&bad), Err(MigrateError::BadId(_))));
    let mut failing = FakeDb { fail_on: Some("settings/0001_init"), ..Default::default() };
    assert!(matches!(migrate(&mut failing, &M, "d"), Err(MigrateError::Exec(_))));
    assert_eq!(failing.applied.len(), 1, "stops at the failing migration");
}
