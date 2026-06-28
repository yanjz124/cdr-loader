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

/// Generate the `.fms` for `rcode` and write it into each selected profile's folder.
pub fn import(inner: &mut Inner, rcode: &str, profile_ids: &[String]) -> Result<ImportReport> {
    let cdr = inner
        .find_cdr(rcode)
        .ok_or_else(|| anyhow!("route '{rcode}' not found in database"))?;
    inner.ensure_navdata()?;

    // Build plan (needs navdata + airports concurrently as shared borrows).
    let _ = inner.airports();
    let nav = inner.navdata.as_ref().unwrap();
    let apts = inner.airports.as_ref().unwrap();
    let plan = route::build_plan(&cdr, nav, apts);
    let include_proc = inner.settings.include_procedures;
    let fms = fms_writer::render(&plan, include_proc);
    let fname = fms_writer::filename(&plan.rcode);
    let unresolved = plan.legs.iter().filter(|l| !l.resolved).count();

    // Resolve target folders from the selected profiles.
    let wanted: HashSet<&str> = profile_ids.iter().map(|s| s.as_str()).collect();
    let targets: Vec<(String, String)> = inner
        .settings
        .profiles
        .iter()
        .filter(|p| wanted.contains(p.id.as_str()))
        .map(|p| (p.id.clone(), p.folder.clone()))
        .collect();
    if targets.is_empty() {
        return Err(anyhow!("no matching enabled profiles to import into"));
    }

    let mut written = Vec::new();
    for (pid, folder) in &targets {
        let dir = Path::new(folder);
        std::fs::create_dir_all(dir)
            .map_err(|e| anyhow!("could not create '{}': {e}", dir.display()))?;
        let path = dir.join(&fname);
        std::fs::write(&path, fms.as_bytes())
            .map_err(|e| anyhow!("could not write '{}': {e}", path.display()))?;
        written.push(LedgerFile {
            profile_id: pid.clone(),
            path: path.display().to_string(),
        });
    }

    // Record in the ledger (merge files across re-imports to different profiles).
    let key = plan.rcode.clone();
    let effective = crate::cdr_db::load_meta(&inner.data_dir).effective;
    let mut files = written.clone();
    if let Some(prev) = inner.ledger.entries.get(&key) {
        for f in &prev.files {
            if !files.iter().any(|w| w.path == f.path) {
                files.push(f.clone());
            }
        }
    }
    inner.ledger.entries.insert(
        key.clone(),
        LedgerEntry {
            rcode: key,
            files,
            imported_at: Utc::now().format("%Y-%m-%d %H:%M").to_string(),
            effective,
        },
    );
    inner.save_ledger()?;

    Ok(ImportReport {
        rcode: plan.rcode,
        written,
        warnings: plan.warnings,
        unresolved,
        fms_preview: fms,
    })
}

/// Delete the `.fms` files for `rcode` (from the given profiles, or all if empty) and update the ledger.
pub fn remove(inner: &mut Inner, rcode: &str, profile_ids: &[String]) -> Result<Vec<String>> {
    let key = rcode.trim().to_ascii_uppercase();
    let entry = inner
        .ledger
        .entries
        .get(&key)
        .cloned()
        .ok_or_else(|| anyhow!("route '{key}' is not in the import ledger"))?;

    let filter_all = profile_ids.is_empty();
    let wanted: HashSet<&str> = profile_ids.iter().map(|s| s.as_str()).collect();

    let mut removed = Vec::new();
    let mut kept = Vec::new();
    for f in entry.files {
        if filter_all || wanted.contains(f.profile_id.as_str()) {
            let _ = std::fs::remove_file(&f.path);
            removed.push(f.path);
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
