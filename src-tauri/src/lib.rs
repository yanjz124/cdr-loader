mod airports;
mod airways;
mod cdr_db;
mod fms_writer;
mod importer;
mod model;
mod navdata;
mod profiles;
mod query;
mod route;
mod state;

use cdr_db::DbStatus;
use importer::{BulkReport, ImportReport};
use model::{Cdr, QueryFilter, QueryResult};
use profiles::Profile;
use state::{Inner, LedgerEntry, Settings};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, State};

#[derive(Clone, serde::Serialize)]
struct BulkProgress {
    done: usize,
    total: usize,
}

/// Build a throttled progress callback that emits `bulk-progress` events (~200 updates max).
fn progress_emitter(app: tauri::AppHandle) -> impl FnMut(usize, usize) {
    let mut last = 0usize;
    move |done, total| {
        let step = (total / 200).max(1);
        if done == total || done - last >= step {
            last = done;
            let _ = app.emit("bulk-progress", BulkProgress { done, total });
        }
    }
}

type Shared = Arc<Mutex<Inner>>;

fn lock(state: &Shared) -> std::sync::MutexGuard<'_, Inner> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct NavStatus {
    loaded: bool,
    cycle: Option<String>,
    source: Option<String>,
    fixes: usize,
    vors: usize,
    ndbs: usize,
    airways: usize,
    error: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewReport {
    rcode: String,
    fms: String,
    warnings: Vec<String>,
    unresolved: usize,
    leg_count: usize,
}

// ---------- database ----------

#[tauri::command]
fn db_status(state: State<'_, Shared>) -> DbStatus {
    let inner = lock(&state);
    cdr_db::status(&inner.data_dir, !inner.cdrs.is_empty())
}

#[tauri::command]
async fn db_update(state: State<'_, Shared>) -> Result<DbStatus, String> {
    let arc = state.inner().clone();
    let data_dir = lock(&arc).data_dir.clone();
    tokio::task::spawn_blocking(move || {
        let (rows, _meta) = cdr_db::download(&data_dir).map_err(|e| e.to_string())?;
        let mut inner = lock(&arc);
        inner.cdrs = rows;
        Ok(cdr_db::status(&inner.data_dir, !inner.cdrs.is_empty()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_check(state: State<'_, Shared>) -> Result<bool, String> {
    let data_dir = lock(&state.inner().clone()).data_dir.clone();
    tokio::task::spawn_blocking(move || cdr_db::check_for_update(&data_dir).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

// ---------- query ----------

#[tauri::command]
fn query_cdrs(state: State<'_, Shared>, filter: QueryFilter) -> QueryResult {
    let inner = lock(&state);
    query::run(&inner.cdrs, &filter)
}

#[tauri::command]
fn get_cdr(state: State<'_, Shared>, rcode: String) -> Option<Cdr> {
    lock(&state).find_cdr(&rcode)
}

// ---------- settings / profiles ----------

#[tauri::command]
fn get_settings(state: State<'_, Shared>) -> Settings {
    lock(&state).settings.clone()
}

#[tauri::command]
fn autodetect_xplane() -> Vec<String> {
    profiles::detect_xplane()
}

#[tauri::command]
fn set_xplane_path(state: State<'_, Shared>, path: String) -> Result<Settings, String> {
    let p = path.trim().to_string();
    if !Path::new(&p).is_dir() {
        return Err(format!("'{p}' is not a folder"));
    }
    let mut inner = lock(&state);
    inner.settings.xplane_path = Some(p.clone());
    // Always (re)detect installed add-ons for this install.
    inner.settings.profiles = profiles::default_profiles(Path::new(&p));
    inner.navdata = None; // force reload from the new install
    inner.save_settings().map_err(|e| e.to_string())?;
    Ok(inner.settings.clone())
}

#[tauri::command]
fn set_include_procedures(state: State<'_, Shared>, value: bool) -> Result<Settings, String> {
    let mut inner = lock(&state);
    inner.settings.include_procedures = value;
    inner.save_settings().map_err(|e| e.to_string())?;
    Ok(inner.settings.clone())
}

#[tauri::command]
fn list_profiles(state: State<'_, Shared>) -> Vec<Profile> {
    lock(&state).settings.profiles.clone()
}

// ---------- navdata ----------

#[tauri::command]
async fn navdata_status(state: State<'_, Shared>) -> Result<NavStatus, String> {
    let arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut inner = lock(&arc);
        let err = inner.ensure_navdata().err().map(|e| e.to_string());
        match &inner.navdata {
            Some(nav) => NavStatus {
                loaded: true,
                cycle: Some(nav.cycle.clone()),
                source: Some(nav.source.clone()),
                fixes: nav.fixes.len(),
                vors: nav.vors.len(),
                ndbs: nav.ndbs.len(),
                airways: nav.airways.count(),
                error: None,
            },
            None => NavStatus {
                loaded: false,
                cycle: None,
                source: None,
                fixes: 0,
                vors: 0,
                ndbs: 0,
                airways: 0,
                error: err,
            },
        }
    })
    .await
    .map_err(|e| e.to_string())
}

// ---------- import / preview / remove ----------

#[tauri::command]
async fn preview_route(state: State<'_, Shared>, rcode: String) -> Result<PreviewReport, String> {
    let arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut inner = lock(&arc);
        let cdr = inner
            .find_cdr(&rcode)
            .ok_or_else(|| format!("route '{rcode}' not found"))?;
        inner.ensure_navdata().map_err(|e| e.to_string())?;
        let _ = inner.airports();
        let nav = inner.navdata.as_ref().unwrap();
        let apts = inner.airports.as_ref().unwrap();
        let plan = route::build_plan(&cdr, nav, apts);
        let include = inner.settings.include_procedures;
        let fms = fms_writer::render(&plan, include);
        let unresolved = plan.legs.iter().filter(|l| !l.resolved).count();
        Ok(PreviewReport {
            rcode: plan.rcode,
            fms,
            warnings: plan.warnings,
            unresolved,
            leg_count: plan.legs.len(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_route(
    state: State<'_, Shared>,
    rcode: String,
    profile_ids: Vec<String>,
) -> Result<ImportReport, String> {
    let arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut inner = lock(&arc);
        importer::import(&mut inner, &rcode, &profile_ids).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn remove_route(
    state: State<'_, Shared>,
    rcode: String,
    profile_ids: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut inner = lock(&state);
    importer::remove(&mut inner, &rcode, &profile_ids).map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_all(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    filter: QueryFilter,
    profile_ids: Vec<String>,
) -> Result<BulkReport, String> {
    let arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut inner = lock(&arc);
        let rcodes = query::matching_rcodes(&inner.cdrs, &filter);
        importer::import_many(&mut inner, &rcodes, &profile_ids, progress_emitter(app))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn update_all(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    profile_ids: Vec<String>,
) -> Result<BulkReport, String> {
    let arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut inner = lock(&arc);
        importer::update_all(&mut inner, &profile_ids, progress_emitter(app)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remove_all(state: State<'_, Shared>, profile_ids: Vec<String>) -> Result<usize, String> {
    let arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let mut inner = lock(&arc);
        importer::remove_all(&mut inner, &profile_ids).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Re-detect installed add-ons for the configured X-Plane install.
#[tauri::command]
fn refresh_profiles(state: State<'_, Shared>) -> Result<Settings, String> {
    let mut inner = lock(&state);
    let path = inner
        .settings
        .xplane_path
        .clone()
        .ok_or_else(|| "X-Plane path not set".to_string())?;
    inner.settings.profiles = profiles::default_profiles(Path::new(&path));
    inner.save_settings().map_err(|e| e.to_string())?;
    Ok(inner.settings.clone())
}

#[tauri::command]
fn list_imported(state: State<'_, Shared>) -> Vec<LedgerEntry> {
    let mut v: Vec<LedgerEntry> = lock(&state).ledger.entries.values().cloned().collect();
    v.sort_by(|a, b| a.rcode.cmp(&b.rcode));
    v
}

/// Just the imported route codes (lightweight; used for the "imported" markers).
#[tauri::command]
fn imported_rcodes(state: State<'_, Shared>) -> Vec<String> {
    lock(&state).ledger.entries.keys().cloned().collect()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionGroup {
    effective: Option<String>,
    cycle: Option<String>,
    count: usize,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportedSummary {
    total: usize,
    current: usize,
    outdated: usize,
    db_effective: Option<String>,
    airac: Option<String>,
    groups: Vec<VersionGroup>,
}

/// Counts of imported routes by the DB/AIRAC version they were built from, and how many
/// are current vs the live database + loaded navdata cycle.
#[tauri::command]
fn imported_summary(state: State<'_, Shared>) -> ImportedSummary {
    use std::collections::HashMap;
    let inner = lock(&state);
    let db_eff = cdr_db::load_meta(&inner.data_dir).effective;
    let airac = inner.navdata.as_ref().map(|n| n.cycle.clone());

    let mut groups_map: HashMap<(Option<String>, Option<String>), usize> = HashMap::new();
    let mut current = 0usize;
    for e in inner.ledger.entries.values() {
        *groups_map.entry((e.effective.clone(), e.cycle.clone())).or_default() += 1;
        let eff_ok = e.effective == db_eff;
        let cyc_ok = airac.is_none() || e.cycle == airac;
        if eff_ok && cyc_ok {
            current += 1;
        }
    }
    let total = inner.ledger.entries.len();
    let mut groups: Vec<VersionGroup> = groups_map
        .into_iter()
        .map(|((effective, cycle), count)| VersionGroup { effective, cycle, count })
        .collect();
    groups.sort_by(|a, b| b.count.cmp(&a.count));

    ImportedSummary {
        total,
        current,
        outdated: total - current,
        db_effective: db_eff,
        airac,
        groups,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("no app data dir");
            std::fs::create_dir_all(&data_dir).ok();
            let inner = Inner::new(data_dir);
            app.manage(Arc::new(Mutex::new(inner)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            db_status,
            db_update,
            db_check,
            query_cdrs,
            get_cdr,
            get_settings,
            autodetect_xplane,
            set_xplane_path,
            set_include_procedures,
            list_profiles,
            navdata_status,
            preview_route,
            import_route,
            remove_route,
            import_all,
            update_all,
            remove_all,
            refresh_profiles,
            list_imported,
            imported_rcodes,
            imported_summary,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests;
