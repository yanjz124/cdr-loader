use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Output format adapter. Currently only `fms_v11`.
    pub format: String,
    pub enabled: bool,
}

/// `<root>/Output/FMS plans` — the shared folder all three v1 targets read.
pub fn fms_plans_dir(xplane_root: &Path) -> PathBuf {
    xplane_root.join("Output").join("FMS plans")
}

/// The three default profiles for an X-Plane 12 install (all share the FMS plans folder).
pub fn default_profiles(xplane_root: &Path) -> Vec<Profile> {
    let folder = fms_plans_dir(xplane_root).display().to_string();
    vec![
        Profile {
            id: "xp12".into(),
            name: "X-Plane 12 (default GPS/FMS)".into(),
            folder: folder.clone(),
            format: "fms_v11".into(),
            enabled: true,
        },
        Profile {
            id: "zibo".into(),
            name: "Zibo Mod 737-800".into(),
            folder: folder.clone(),
            format: "fms_v11".into(),
            enabled: true,
        },
        Profile {
            id: "toliss".into(),
            name: "ToLiss Airbus (A319/20/21/40)".into(),
            folder,
            format: "fms_v11".into(),
            enabled: true,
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
