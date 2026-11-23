//! Forward-only migration runner (master §10.8). Each block owns migrations under its own namespace.
//! The SQL engine is behind `SqlExec`; the SQLite implementation is added with rusqlite.

use crate::sha256::sha256_hex;

#[derive(Debug, Clone)]
pub struct Migration {
    /// "<block-id>/<NNNN>_<name>", e.g. "settings/0001_init"
    pub id: &'static str,
    pub sql: &'static str,
}

impl Migration {
    pub fn checksum(&self) -> String { sha256_hex(self.sql.as_bytes()) }
    fn block(&self) -> &str { self.id.split('/').next().unwrap_or("") }
    fn number(&self) -> Option<u32> { self.id.split('/').nth(1)?.get(..4)?.parse().ok() }
}

pub trait SqlExec {
    /// (id, checksum) of migrations already applied, in order.
    fn applied(&mut self) -> Result<Vec<(String, String)>, String>;
    /// Apply one migration and record it atomically.
    fn apply(&mut self, id: &str, checksum: &str, sql: &str) -> Result<(), String>;
    /// Copy the database before the first pending migration runs.
    fn backup(&mut self, label: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrateError {
    BadId(String),
    OutOfOrder(String),
    Duplicate(String),
    /// A migration that already ran was edited afterwards.
    ChecksumChanged(String),
    /// The database has a migration this app does not know (newer app version wrote it).
    UnknownApplied(String),
    Exec(String),
}

pub fn validate(migrations: &[Migration]) -> Result<(), MigrateError> {
    let mut last: std::collections::HashMap<&str, u32> = Default::default();
    let mut seen = std::collections::HashSet::new();
    for m in migrations {
        let n = m.number().ok_or_else(|| MigrateError::BadId(m.id.into()))?;
        if m.block().is_empty() { return Err(MigrateError::BadId(m.id.into())); }
        if !seen.insert(m.id) { return Err(MigrateError::Duplicate(m.id.into())); }
        let prev = last.get(m.block()).copied().unwrap_or(0);
        if n != prev + 1 { return Err(MigrateError::OutOfOrder(m.id.into())); }
        last.insert(m.block(), n);
    }
    Ok(())
}

/// Runs pending migrations; returns the ids it applied.
pub fn migrate(db: &mut dyn SqlExec, migrations: &[Migration], backup_label: &str) -> Result<Vec<String>, MigrateError> {
    validate(migrations)?;
    let applied = db.applied().map_err(MigrateError::Exec)?;
    for (id, sum) in &applied {
        match migrations.iter().find(|m| m.id == id) {
            None => return Err(MigrateError::UnknownApplied(id.clone())),
            Some(m) if &m.checksum() != sum => return Err(MigrateError::ChecksumChanged(id.clone())),
            _ => {}
        }
    }
    let pending: Vec<&Migration> = migrations.iter().filter(|m| !applied.iter().any(|(id, _)| id == m.id)).collect();
    if pending.is_empty() { return Ok(vec![]); }
    if !applied.is_empty() {
        db.backup(backup_label).map_err(MigrateError::Exec)?;
    }
    let mut done = vec![];
    for m in pending {
        db.apply(m.id, &m.checksum(), m.sql).map_err(MigrateError::Exec)?;
        done.push(m.id.to_string());
    }
    Ok(done)
}
