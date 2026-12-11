use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::Connection;
use serde::Deserialize;

use crate::catalog::open_readonly_direct;

const DEFAULT_PROFILE_TOML: &str = include_str!("../../schemas/lrcat_default.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct SchemaProfile {
    pub name: String,
    pub description: String,
    pub compatibility: CompatibilitySpec,
    pub queries: QuerySpec,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompatibilitySpec {
    pub required_tables: Vec<String>,
    pub optional_tables: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuerySpec {
    pub db_version: String,
    pub root_folders: String,
    pub folders: String,
    pub collections: String,
    pub collection_images: String,
    pub photos: String,
    pub keywords: String,
    pub photo_keywords: String,
}

impl SchemaProfile {
    pub fn default_bundled() -> Result<Self> {
        toml::from_str(DEFAULT_PROFILE_TOML)
            .context("Failed to parse bundled schemas/lrcat_default.toml")
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read schema profile: {}", path.display()))?;
        toml::from_str(&content)
            .with_context(|| format!("Failed to parse schema profile: {}", path.display()))
    }
}

#[derive(Debug, Clone)]
pub struct InspectionReport {
    pub db_version: String,
    pub sqlite_version: String,
    pub total_tables: usize,
    pub missing_required_tables: Vec<String>,
    pub missing_optional_tables: Vec<String>,
    pub query_checks: Vec<(String, Result<usize, String>)>,
    pub table_columns: Vec<(String, Vec<String>)>,
}

/// Strictly read-only diagnostic check for verifying compatibility with any Lightroom Classic `.lrcat`.
pub fn inspect_catalog(catalog_path: &Path, profile: &SchemaProfile) -> Result<InspectionReport> {
    let conn = open_readonly_direct(catalog_path)?;

    let sqlite_version: String = conn
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .unwrap_or_else(|_| "unknown".into());

    let db_version: String = conn
        .query_row(&profile.queries.db_version, [], |r| r.get(0))
        .unwrap_or_else(|_| "unknown".into());

    let existing_tables = list_tables(&conn)?;

    let missing_required_tables = profile
        .compatibility
        .required_tables
        .iter()
        .filter(|t| !existing_tables.contains(*t))
        .cloned()
        .collect();

    let missing_optional_tables = profile
        .compatibility
        .optional_tables
        .iter()
        .filter(|t| !existing_tables.contains(*t))
        .cloned()
        .collect();

    let mut table_columns = Vec::new();
    for table in profile
        .compatibility
        .required_tables
        .iter()
        .chain(profile.compatibility.optional_tables.iter())
    {
        if existing_tables.contains(table) {
            let cols = list_columns(&conn, table)?;
            table_columns.push((table.clone(), cols));
        }
    }

    let checks: [(&str, &str); 7] = [
        ("root_folders", &profile.queries.root_folders),
        ("folders", &profile.queries.folders),
        ("collections", &profile.queries.collections),
        ("collection_images", &profile.queries.collection_images),
        ("photos", &profile.queries.photos),
        ("keywords", &profile.queries.keywords),
        ("photo_keywords", &profile.queries.photo_keywords),
    ];

    let mut query_checks = Vec::new();
    for (name, sql) in checks {
        let outcome = check_query_count(&conn, sql);
        query_checks.push((name.to_string(), outcome));
    }

    Ok(InspectionReport {
        db_version,
        sqlite_version,
        total_tables: existing_tables.len(),
        missing_required_tables,
        missing_optional_tables,
        query_checks,
        table_columns,
    })
}

fn list_tables(conn: &Connection) -> Result<BTreeSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut set = BTreeSet::new();
    for name in rows {
        set.insert(name?);
    }
    Ok(set)
}

fn list_columns(conn: &Connection, table: &str) -> Result<Vec<String>> {
    // Table names come from sqlite_master / trusted TOML spec.
    let sql = format!("PRAGMA table_info(\"{}\")", table.replace('"', "\"\""));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading PRAGMA table_info")
}

fn check_query_count(conn: &Connection, sql: &str) -> Result<usize, String> {
    let wrapped = format!("SELECT COUNT(*) FROM ({sql})");
    conn.query_row(&wrapped, [], |r| r.get::<_, i64>(0))
        .map(|n| n.max(0) as usize)
        .map_err(|e| e.to_string())
}
