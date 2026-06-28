use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Output format adapter. Currently only `fms_v11`.
    pub format: String,
    pub enabled: bool,
    /// Whether the add-on aircraft was found in the X-Plane install.
    #[serde(default)]
    pub installed: bool,
    /// Detected aircraft folder, if installed.
    #[serde(default)]
    pub aircraft_path: Option<String>,
}

/// `<root>/Output/FMS plans` — the shared folder all three v1 targets read.
pub fn fms_plans_dir(xplane_root: &Path) -> PathBuf {
    xplane_root.join("Output").join("FMS plans")
}

/// Top-level directory names under `<root>/Aircraft`.
fn aircraft_dirs(xplane_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(xplane_root.join("Aircraft")) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                out.push(e.path());
            }
        }
    }
    out
}

fn dir_name_lower(p: &Path) -> String {
    p.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Zibo Mod: folder named `B737-800X`/`Zibo…`, or any aircraft folder containing the
/// `plugins/zibomod` plugin (the definitive marker).
pub fn detect_zibo(xplane_root: &Path) -> Option<PathBuf> {
    for d in aircraft_dirs(xplane_root) {
        let n = dir_name_lower(&d);
        if n.contains("zibo") || n.contains("737-800x") || d.join("plugins").join("zibomod").is_dir()
        {
            return Some(d);
        }
    }
    None
}

/// ToLiss: any aircraft folder whose name starts with `ToLiss` (A319/A320/A321/A330/A340).
pub fn detect_toliss(xplane_root: &Path) -> Option<PathBuf> {
    aircraft_dirs(xplane_root)
        .into_iter()
        .find(|d| dir_name_lower(d).starts_with("toliss"))
}

/// X-Crafts E-Jets (E170/175/190/195), commonly installed as `Embraer E-Jets Family`.
pub fn detect_ejets(xplane_root: &Path) -> Option<PathBuf> {
    aircraft_dirs(xplane_root).into_iter().find(|d| {
        let n = dir_name_lower(d);
        n.contains("e-jets") || n.contains("ejets") || n.contains("e175") || n.contains("e190")
    })
}

/// X-Crafts ERJ (E135/E140/E145), commonly installed as `Embraer ERJ Family`.
pub fn detect_erj(xplane_root: &Path) -> Option<PathBuf> {
    aircraft_dirs(xplane_root).into_iter().find(|d| {
        let n = dir_name_lower(d);
        n.contains("erj") || n.contains("e135") || n.contains("e145") || n.contains("e140")
    })
}

/// Build the three default profiles, detecting which add-ons are installed.
pub fn default_profiles(xplane_root: &Path) -> Vec<Profile> {
    let folder = fms_plans_dir(xplane_root).display().to_string();
    let zibo = detect_zibo(xplane_root);
    let toliss = detect_toliss(xplane_root);
    let ejets = detect_ejets(xplane_root);
    let erj = detect_erj(xplane_root);

    vec![
        Profile {
            id: "xp12".into(),
            name: "X-Plane 12 (default GPS/FMS)".into(),
            folder: folder.clone(),
            format: "fms_v11".into(),
            enabled: true,
            installed: true, // the sim itself
            aircraft_path: None,
        },
        Profile {
            id: "zibo".into(),
            name: "Zibo Mod 737-800".into(),
            folder: folder.clone(),
            format: "fms_v11".into(),
            enabled: zibo.is_some(),
            installed: zibo.is_some(),
            aircraft_path: zibo.map(|p| p.display().to_string()),
        },
        Profile {
            id: "toliss".into(),
            name: "ToLiss Airbus".into(),
            folder: folder.clone(),
            format: "fms_v11".into(),
            enabled: toliss.is_some(),
            installed: toliss.is_some(),
            aircraft_path: toliss.map(|p| p.display().to_string()),
        },
        Profile {
            id: "xcrafts".into(),
            name: "X-Crafts E-Jets (E170/175/190/195)".into(),
            folder: folder.clone(),
            format: "fms_v11".into(),
            enabled: ejets.is_some(),
            installed: ejets.is_some(),
            aircraft_path: ejets.map(|p| p.display().to_string()),
        },
        Profile {
            id: "xcrafts_erj".into(),
            name: "X-Crafts ERJ (E135/E145)".into(),
            folder,
            format: "fms_v11".into(),
            enabled: erj.is_some(),
            installed: erj.is_some(),
            aircraft_path: erj.map(|p| p.display().to_string()),
        },
    ]
}

/// Read X-Plane 12 install roots recorded by the installer in
/// `%LOCALAPPDATA%\x-plane_install_12.txt` (one path per line, possibly with
/// forward slashes / trailing slash). Only existing directories are returned.
pub fn detect_xplane() -> Vec<String> {
    let mut out = Vec::new();
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return out;
    };
    let file = Path::new(&local).join("x-plane_install_12.txt");
    if let Ok(txt) = std::fs::read_to_string(&file) {
        for line in txt.lines() {
            let p = line.trim().trim_end_matches(['/', '\\']);
            if p.is_empty() {
                continue;
            }
            let norm = p.replace('/', "\\");
            if Path::new(&norm).is_dir() && !out.contains(&norm) {
                out.push(norm);
            }
        }
    }
    out
}
