use crate::fms_writer;
use crate::route;
use crate::state::{Inner, LedgerEntry, LedgerFile};
use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub rcode: String,
    pub written: Vec<LedgerFile>,
    pub warnings: Vec<String>,
    pub unresolved: usize,
    pub fms_preview: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkReport {
    pub requested: usize,
    pub imported: usize,
    pub failed: usize,
    pub total_unresolved: usize,
    pub routes_with_unresolved: usize,
    pub sample_warnings: Vec<String>,
}

/// (profile_id, folder) pairs for the selected profiles.
fn targets(inner: &Inner, profile_ids: &[String]) -> Vec<(String, String)> {
    let wanted: HashSet<&str> = profile_ids.iter().map(|s| s.as_str()).collect();
    inner
        .settings
        .profiles
        .iter()
        .filter(|p| wanted.contains(p.id.as_str()))
        .map(|p| (p.id.clone(), p.folder.clone()))
        .collect()
}

/// Render one CDR's `.fms`. Assumes navdata + airports are already loaded.
fn render_one(inner: &Inner, rcode: &str) -> Result<(String, String, usize, Vec<String>)> {
    let cdr = inner
        .find_cdr(rcode)
        .ok_or_else(|| anyhow!("route '{rcode}' not found in database"))?;
    let nav = inner.navdata.as_ref().ok_or_else(|| anyhow!("navdata not loaded"))?;
    let apts = inner.airports.as_ref().ok_or_else(|| anyhow!("airports not loaded"))?;
    let plan = route::build_plan(&cdr, nav, apts);
    let fms = fms_writer::render(&plan, inner.settings.include_procedures);
    let fname = fms_writer::filename(&plan.rcode);
    let unresolved = plan.legs.iter().filter(|l| !l.resolved).count();
    Ok((fms, fname, unresolved, plan.warnings))
}

/// Write `content` once per unique folder; return ledger entries for every requested profile.
fn write_route(targets: &[(String, String)], fname: &str, content: &str) -> Result<Vec<LedgerFile>> {
    let mut written = Vec::new();
    let mut done: HashSet<String> = HashSet::new();
    for (pid, folder) in targets {
        let dir = Path::new(folder);
        let path = dir.join(fname);
        let path_str = path.display().to_string();
        if done.insert(path_str.clone()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| anyhow!("could not create '{}': {e}", dir.display()))?;
            std::fs::write(&path, content.as_bytes())
                .map_err(|e| anyhow!("could not write '{}': {e}", path.display()))?;
        }
        written.push(LedgerFile {
            profile_id: pid.clone(),
            path: path_str,
        });
    }
    Ok(written)
}

fn ledger_put(
    inner: &mut Inner,
    rcode: &str,
    mut files: Vec<LedgerFile>,
    effective: Option<String>,
    cycle: Option<String>,
) {
    if let Some(prev) = inner.ledger.entries.get(rcode) {
        for f in &prev.files {
            if !files.iter().any(|w| w.path == f.path) {
                files.push(f.clone());
            }
        }
    }
    inner.ledger.entries.insert(
        rcode.to_string(),
        LedgerEntry {
            rcode: rcode.to_string(),
            files,
            imported_at: Utc::now().format("%Y-%m-%d %H:%M").to_string(),
            effective,
            cycle,
        },
    );
}

/// Import a single route into the selected profiles, returning a detailed report + preview.
pub fn import(inner: &mut Inner, rcode: &str, profile_ids: &[String]) -> Result<ImportReport> {
    inner.ensure_navdata()?;
    let _ = inner.airports();

    let (fms, fname, unresolved, warnings) = render_one(inner, rcode)?;
    let tgts = targets(inner, profile_ids);
    if tgts.is_empty() {
        return Err(anyhow!("no matching profiles to import into"));
    }
    let written = write_route(&tgts, &fname, &fms)?;
    let key = fname.trim_end_matches(".fms").to_string();
    let effective = crate::cdr_db::load_meta(&inner.data_dir).effective;
    let cycle = inner.navdata.as_ref().map(|n| n.cycle.clone());
    ledger_put(inner, &key, written.clone(), effective, cycle);
    inner.save_ledger()?;

    Ok(ImportReport {
        rcode: key,
        written,
        warnings,
        unresolved,
        fms_preview: fms,
    })
}

/// Import many routes into the selected profiles, reporting progress via `progress(done, total)`.
/// Ledger is saved once at the end. Each iteration's immutable render borrow ends before the
/// mutable ledger write, so no two-phase buffering is needed.
pub fn import_many(
    inner: &mut Inner,
    rcodes: &[String],
    profile_ids: &[String],
    mut progress: impl FnMut(usize, usize),
) -> Result<BulkReport> {
    inner.ensure_navdata()?;
    let _ = inner.airports();

    let tgts = targets(inner, profile_ids);
    if tgts.is_empty() {
        return Err(anyhow!("no matching profiles to import into"));
    }
    let effective = crate::cdr_db::load_meta(&inner.data_dir).effective;
    let cycle = inner.navdata.as_ref().map(|n| n.cycle.clone());
    let total = rcodes.len();
    let mut report = BulkReport {
        requested: total,
        ..Default::default()
    };

    for (i, rc) in rcodes.iter().enumerate() {
        match render_one(inner, rc) {
            Ok((fms, fname, unresolved, warnings)) => {
                let key = fname.trim_end_matches(".fms").to_string();
                match write_route(&tgts, &fname, &fms) {
                    Ok(files) => {
                        ledger_put(inner, &key, files, effective.clone(), cycle.clone());
                        report.imported += 1;
                        report.total_unresolved += unresolved;
                        if unresolved > 0 {
                            report.routes_with_unresolved += 1;
                        }
                        if !warnings.is_empty() && report.sample_warnings.len() < 10 {
                            report.sample_warnings.push(format!("{key}: {}", warnings[0]));
                        }
                    }
                    Err(_) => report.failed += 1,
                }
            }
            Err(_) => report.failed += 1,
        }
        progress(i + 1, total);
    }
    inner.save_ledger()?;
    Ok(report)
}

/// Re-import every route currently in the ledger (e.g. after a database/AIRAC update).
pub fn update_all(
    inner: &mut Inner,
    profile_ids: &[String],
    progress: impl FnMut(usize, usize),
) -> Result<BulkReport> {
    let rcodes: Vec<String> = inner.ledger.entries.keys().cloned().collect();
    if rcodes.is_empty() {
        return Ok(BulkReport::default());
    }
    // Use the requested profiles, or fall back to every profile referenced in the ledger.
    let profiles: Vec<String> = if profile_ids.is_empty() {
        let mut s: HashSet<String> = HashSet::new();
        for e in inner.ledger.entries.values() {
            for f in &e.files {
                s.insert(f.profile_id.clone());
            }
        }
        s.into_iter().collect()
    } else {
        profile_ids.to_vec()
    };
    import_many(inner, &rcodes, &profiles, progress)
}

/// Delete the `.fms` files for `rcode` (from the given profiles, or all if empty).
pub fn remove(inner: &mut Inner, rcode: &str, profile_ids: &[String]) -> Result<Vec<String>> {
    let key = rcode.trim().to_ascii_uppercase();
    let entry = inner
        .ledger
        .entries
        .get(&key)
        .cloned()
        .ok_or_else(|| anyhow!("route '{key}' is not in the import ledger"))?;

    let all = profile_ids.is_empty();
    let wanted: HashSet<&str> = profile_ids.iter().map(|s| s.as_str()).collect();

    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let mut deleted_paths: HashSet<String> = HashSet::new();
    for f in entry.files {
        if all || wanted.contains(f.profile_id.as_str()) {
            if deleted_paths.insert(f.path.clone()) {
                let _ = std::fs::remove_file(&f.path);
                removed.push(f.path);
            }
        } else {
            kept.push(f);
        }
    }
    if kept.is_empty() {
        inner.ledger.entries.remove(&key);
    } else if let Some(e) = inner.ledger.entries.get_mut(&key) {
        e.files = kept;
    }
    inner.save_ledger()?;
    Ok(removed)
}

/// Delete every imported `.fms` (optionally only for the given profiles). Returns files removed.
pub fn remove_all(inner: &mut Inner, profile_ids: &[String]) -> Result<usize> {
    let keys: Vec<String> = inner.ledger.entries.keys().cloned().collect();
    let mut count = 0;
    for k in keys {
        count += remove_silent(inner, &k, profile_ids);
    }
    inner.save_ledger()?;
    Ok(count)
}

/// Like `remove` but doesn't save the ledger each call (caller saves once).
fn remove_silent(inner: &mut Inner, rcode: &str, profile_ids: &[String]) -> usize {
    let Some(entry) = inner.ledger.entries.get(rcode).cloned() else {
        return 0;
    };
    let all = profile_ids.is_empty();
    let wanted: HashSet<&str> = profile_ids.iter().map(|s| s.as_str()).collect();
    let mut kept = Vec::new();
    let mut deleted: HashSet<String> = HashSet::new();
    let mut count = 0;
    for f in entry.files {
        if all || wanted.contains(f.profile_id.as_str()) {
            if deleted.insert(f.path.clone()) {
                let _ = std::fs::remove_file(&f.path);
                count += 1;
            }
        } else {
            kept.push(f);
        }
    }
    if kept.is_empty() {
        inner.ledger.entries.remove(rcode);
    } else if let Some(e) = inner.ledger.entries.get_mut(rcode) {
        e.files = kept;
    }
    count
}
