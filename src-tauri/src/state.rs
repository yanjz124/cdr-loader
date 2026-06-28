use crate::airports::AirportDb;
use crate::model::Cdr;
use crate::navdata::{self, NavData};
use crate::profiles::Profile;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Bundled airport coordinate table (OurAirports subset, public domain).
const AIRPORTS_CSV: &str = include_str!("../resources/airports.csv");

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub xplane_path: Option<String>,
    pub profiles: Vec<Profile>,
    /// Embed SID/STAR names as `.fms` header lines (best-effort; pilot confirms runway in FMC).
    pub include_procedures: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            xplane_path: None,
            profiles: Vec::new(),
            include_procedures: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LedgerFile {
    pub profile_id: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub rcode: String,
    pub files: Vec<LedgerFile>,
    pub imported_at: String,
    /// FAA database effective date the `.fms` was generated from.
    pub effective: Option<String>,
    /// Navdata AIRAC cycle used to resolve coordinates.
    #[serde(default)]
    pub cycle: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub entries: HashMap<String, LedgerEntry>,
}

pub struct Inner {
    pub data_dir: PathBuf,
    pub settings: Settings,
    pub cdrs: Vec<Cdr>,
    pub navdata: Option<NavData>,
    pub airports: Option<AirportDb>,
    pub ledger: Ledger,
}

impl Inner {
    pub fn new(data_dir: PathBuf) -> Self {
        let settings = read_json(&data_dir.join("settings.json")).unwrap_or_default();
        let ledger = read_json(&data_dir.join("ledger.json")).unwrap_or_default();
        let cdrs = crate::cdr_db::load_cached(&data_dir).unwrap_or_default();
        Inner {
            data_dir,
            settings,
            cdrs,
            navdata: None,
            airports: None,
            ledger,
        }
    }

    pub fn save_settings(&self) -> Result<()> {
        write_json(&self.data_dir.join("settings.json"), &self.settings)
    }

    pub fn save_ledger(&self) -> Result<()> {
        write_json(&self.data_dir.join("ledger.json"), &self.ledger)
    }

    pub fn airports(&mut self) -> &AirportDb {
        if self.airports.is_none() {
            self.airports = Some(AirportDb::from_str(AIRPORTS_CSV));
        }
        self.airports.as_ref().unwrap()
    }

    /// Load navdata from the configured X-Plane install if not already cached.
    pub fn ensure_navdata(&mut self) -> Result<()> {
        if self.navdata.is_some() {
            return Ok(());
        }
        let root = self
            .settings
            .xplane_path
            .as_ref()
            .ok_or_else(|| anyhow!("X-Plane path not set"))?;
        let nav = navdata::load(Path::new(root))?;
        self.navdata = Some(nav);
        Ok(())
    }

    pub fn find_cdr(&self, rcode: &str) -> Option<Cdr> {
        let r = rcode.trim().to_ascii_uppercase();
        self.cdrs.iter().find(|c| c.rcode.to_ascii_uppercase() == r).cloned()
    }
}

pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let s = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&s).ok()
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(value)?)?;
    Ok(())
}
