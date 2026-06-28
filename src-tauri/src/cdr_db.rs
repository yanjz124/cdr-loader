use crate::model::Cdr;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DB_URL: &str = "https://www.fly.faa.gov/rmt/data_file/codedswap_db.csv";
/// FAA publishes CDRs on a 56-day cycle.
const CYCLE_DAYS: i64 = 56;

/// Persisted metadata about the cached database.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DbMeta {
    /// Raw HTTP `Last-Modified` header value.
    pub last_modified: Option<String>,
    /// Effective date (== Last-Modified), `YYYY-MM-DD`.
    pub effective: Option<String>,
    /// Effective + 56 days, `YYYY-MM-DD`.
    pub expiry: Option<String>,
    pub etag: Option<String>,
    /// When we last downloaded, `YYYY-MM-DD`.
    pub downloaded: Option<String>,
    pub route_count: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DbStatus {
    /// One of: `missing`, `valid`, `expiring`, `expired`, `unknown`.
    pub state: String,
    pub effective: Option<String>,
    pub expiry: Option<String>,
    pub days_left: Option<i64>,
    pub route_count: usize,
    pub downloaded: Option<String>,
}

fn csv_path(data_dir: &Path) -> PathBuf {
    data_dir.join("codedswap_db.csv")
}
fn meta_path(data_dir: &Path) -> PathBuf {
    data_dir.join("db_meta.json")
}

pub fn load_meta(data_dir: &Path) -> DbMeta {
    std::fs::read_to_string(meta_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_meta(data_dir: &Path, meta: &DbMeta) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(meta_path(data_dir), serde_json::to_string_pretty(meta)?)?;
    Ok(())
}

/// Parse the CSV bytes into CDR records.
pub fn parse_csv(bytes: &[u8]) -> Result<Vec<Cdr>> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(bytes);
    let mut out = Vec::new();
    for rec in rdr.deserialize::<Cdr>() {
        match rec {
            Ok(c) => out.push(c),
            Err(_) => continue, // skip malformed rows rather than abort
        }
    }
    if out.is_empty() {
        return Err(anyhow!("CSV parsed to zero routes"));
    }
    Ok(out)
}

/// Load the cached CSV from disk, if present.
pub fn load_cached(data_dir: &Path) -> Option<Vec<Cdr>> {
    let bytes = std::fs::read(csv_path(data_dir)).ok()?;
    parse_csv(&bytes).ok()
}

fn parse_http_date(s: &str) -> Option<DateTime<Utc>> {
    httpdate::parse_http_date(s)
        .ok()
        .map(DateTime::<Utc>::from)
}

/// Download the current database, write it + metadata to `data_dir`, and return the parsed rows.
pub fn download(data_dir: &Path) -> Result<(Vec<Cdr>, DbMeta)> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("cdr-loader/0.1")
        .timeout(std::time::Duration::from_secs(60))
        .build()?;
    let resp = client.get(DB_URL).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("server returned HTTP {}", resp.status()));
    }
    let last_modified = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let bytes = resp.bytes()?;
    let rows = parse_csv(&bytes)?;

    std::fs::create_dir_all(data_dir)?;
    std::fs::write(csv_path(data_dir), &bytes)?;

    let effective_dt = last_modified.as_deref().and_then(parse_http_date);
    let meta = DbMeta {
        last_modified: last_modified.clone(),
        effective: effective_dt.map(|d| d.format("%Y-%m-%d").to_string()),
        expiry: effective_dt.map(|d| (d + Duration::days(CYCLE_DAYS)).format("%Y-%m-%d").to_string()),
        etag,
        downloaded: Some(Utc::now().format("%Y-%m-%d").to_string()),
        route_count: rows.len(),
    };
    save_meta(data_dir, &meta)?;
    Ok((rows, meta))
}

/// HEAD-style check: is the server's `Last-Modified` newer than our cached copy?
pub fn check_for_update(data_dir: &Path) -> Result<bool> {
    let meta = load_meta(data_dir);
    let client = reqwest::blocking::Client::builder()
        .user_agent("cdr-loader/0.1")
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    let resp = client.head(DB_URL).send()?;
    let server_lm = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_http_date);
    let local_lm = meta.last_modified.as_deref().and_then(parse_http_date);
    Ok(match (server_lm, local_lm) {
        (Some(s), Some(l)) => s > l,
        (Some(_), None) => true,
        _ => false,
    })
}

/// Compute the validity status from cached metadata + today's date.
pub fn status(data_dir: &Path, have_rows: bool) -> DbStatus {
    let meta = load_meta(data_dir);
    if !have_rows {
        return DbStatus {
            state: "missing".into(),
            effective: meta.effective.clone(),
            expiry: meta.expiry.clone(),
            days_left: None,
            route_count: 0,
            downloaded: meta.downloaded.clone(),
        };
    }
    let today = Utc::now().date_naive();
    let (state, days_left) = match meta
        .expiry
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
    {
        Some(exp) => {
            let days = (exp - today).num_days();
            let st = if days < 0 {
                "expired"
            } else if days <= 7 {
                "expiring"
            } else {
                "valid"
            };
            (st.to_string(), Some(days))
        }
        None => ("unknown".to_string(), None),
    };
    DbStatus {
        state,
        effective: meta.effective,
        expiry: meta.expiry,
        days_left,
        route_count: meta.route_count,
        downloaded: meta.downloaded,
    }
}
