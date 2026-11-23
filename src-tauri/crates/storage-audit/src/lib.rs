//! Block `storage-audit` — contract v1. See docs/blocks/storage-audit/PROMPT.md.
//! std-only (ADR 0002): audit chain, redaction, migration runner. SQLite backend comes with rusqlite.

pub mod audit;
pub mod disk;
pub mod journal_files;
pub mod migrate;
pub mod redact;
pub mod recorder;
pub mod settings_file;
pub mod sha256;

pub use audit::{verify_lines, AuditError, AuditLog, AuditRecord, AuditSink, FileSink, MemorySink, GENESIS};
pub use migrate::{migrate, validate, MigrateError, Migration, SqlExec};
pub use redact::{redact, MASK};
pub use journal_files::JournalFiles;
pub use recorder::{RecordedDay, TradeRecorder};
pub use settings_file::SettingsFile;
pub use sha256::{sha256_hex, Sha256};

pub const CONTRACT_VERSION: u32 = 1;
