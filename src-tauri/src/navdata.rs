use crate::airways::Airways;
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// X-Plane `.fms` waypoint type codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // Airport (1) is emitted directly by the writer for ADEP/ADES rows
pub enum WptType {
    Airport = 1,
    Ndb = 2,
    Vor = 3,
    Fix = 11,
}

#[derive(Clone, Copy, Debug)]
pub struct NavPoint {
    pub lat: f64,
    pub lon: f64,
    pub us: bool,
}

/// A resolved navaid/fix with the `.fms` type code to use for it.
#[derive(Clone, Copy, Debug)]
pub struct Resolved {
    pub wtype: WptType,
    pub lat: f64,
    pub lon: f64,
}

pub struct NavData {
    pub cycle: String,
    pub source: String,
    pub fixes: HashMap<String, NavPoint>,
    pub vors: HashMap<String, NavPoint>,
    pub ndbs: HashMap<String, NavPoint>,
    pub airways: Airways,
}

fn is_us_region(region: &str) -> bool {
    matches!(region.chars().next(), Some('K') | Some('P'))
}

/// Insert biasing toward US (K*/P*) coordinates when an ident collides across regions.
fn insert_biased(map: &mut HashMap<String, NavPoint>, ident: &str, p: NavPoint) {
    match map.get(ident) {
        Some(existing) if existing.us || !p.us => {}
        _ => {
            map.insert(ident.to_string(), p);
        }
    }
}

/// Decide which navdata directory to read: prefer Navigraph `Custom Data`, else `Resources/default data`.
pub fn locate_dir(xplane_root: &Path) -> Option<PathBuf> {
    let custom = xplane_root.join("Custom Data");
    if custom.join("earth_fix.dat").exists() {
        return Some(custom);
    }
    let default = xplane_root.join("Resources").join("default data");
    if default.join("earth_fix.dat").exists() {
        return Some(default);
    }
    None
}

fn read_cycle(dir: &Path) -> String {
    // Prefer cycle_info.txt: "AIRAC cycle    : 2605"
    if let Ok(txt) = std::fs::read_to_string(dir.join("cycle_info.txt")) {
        for line in txt.lines() {
            if let Some(idx) = line.to_ascii_lowercase().find("airac cycle") {
                if let Some(colon) = line[idx..].find(':') {
                    let val: String = line[idx + colon + 1..]
                        .trim()
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if !val.is_empty() {
                        return val;
                    }
                }
            }
        }
    }
    // Fallback: second line of earth_fix.dat "... data cycle 2605, ..."
    if let Ok(f) = std::fs::File::open(dir.join("earth_fix.dat")) {
        let mut rdr = BufReader::new(f);
        let mut line = String::new();
        for _ in 0..2 {
            line.clear();
            if rdr.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
        }
        if let Some(idx) = line.find("data cycle ") {
            let val: String = line[idx + 11..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !val.is_empty() {
                return val;
            }
        }
    }
    "0000".to_string()
}

/// earth_fix.dat row: `lat lon IDENT termArea REGION ...`
fn parse_fixes(dir: &Path, map: &mut HashMap<String, NavPoint>) -> Result<()> {
    let f = std::fs::File::open(dir.join("earth_fix.dat"))?;
    for line in BufReader::new(f).lines() {
        let line = line?;
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() < 5 {
            continue;
        }
        let (Ok(lat), Ok(lon)) = (p[0].parse::<f64>(), p[1].parse::<f64>()) else {
            continue;
        };
        let ident = p[2];
        let region = p[4];
        insert_biased(
            map,
            ident,
            NavPoint {
                lat,
                lon,
                us: is_us_region(region),
            },
        );
    }
    Ok(())
}

/// earth_nav.dat row: `TYPE lat lon elev freq range bearing IDENT termArea REGION name...`
/// TYPE 2 = NDB; 3 = VOR/VORTAC/TACAN; 12/13 = DME (incl. DME-only stations left after a
/// VOR is decommissioned). All of 3/12/13 are treated as VOR-class navaids (.fms type 3)
/// since CDR route strings reference them as enroute waypoints.
fn parse_nav(
    dir: &Path,
    vors: &mut HashMap<String, NavPoint>,
    ndbs: &mut HashMap<String, NavPoint>,
) -> Result<()> {
    let f = std::fs::File::open(dir.join("earth_nav.dat"))?;
    for line in BufReader::new(f).lines() {
        let line = line?;
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() < 10 {
            continue;
        }
        let ty = p[0];
        if ty != "2" && ty != "3" && ty != "12" && ty != "13" {
            continue;
        }
        let (Ok(lat), Ok(lon)) = (p[1].parse::<f64>(), p[2].parse::<f64>()) else {
            continue;
        };
        let ident = p[7];
        let region = p[9];
        let point = NavPoint {
            lat,
            lon,
            us: is_us_region(region),
        };
        if ty == "2" {
            insert_biased(ndbs, ident, point);
        } else {
            insert_biased(vors, ident, point);
        }
    }
    Ok(())
}

/// earth_awy.dat row: `id1 reg1 t1 id2 reg2 t2 dir layer base top NAMES`
/// NAMES may be hyphen-joined when a segment is shared by multiple airways.
fn parse_airways(dir: &Path, awy: &mut Airways) -> Result<()> {
    let f = std::fs::File::open(dir.join("earth_awy.dat"))?;
    for line in BufReader::new(f).lines() {
        let line = line?;
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() < 11 {
            continue;
        }
        let id1 = p[0];
        let id2 = p[3];
        for name in p[10].split('-') {
            if !name.is_empty() {
                awy.add(name, id1, id2);
            }
        }
    }
    Ok(())
}

/// Parse all navdata under `xplane_root`.
pub fn load(xplane_root: &Path) -> Result<NavData> {
    let dir = locate_dir(xplane_root)
        .ok_or_else(|| anyhow!("could not find earth_fix.dat under Custom Data or default data"))?;
    let cycle = read_cycle(&dir);

    let mut fixes = HashMap::new();
    let mut vors = HashMap::new();
    let mut ndbs = HashMap::new();
    let mut airways = Airways::new();
    parse_fixes(&dir, &mut fixes)?;
    parse_nav(&dir, &mut vors, &mut ndbs)?;
    parse_airways(&dir, &mut airways)?;

    Ok(NavData {
        cycle,
        source: dir.display().to_string(),
        fixes,
        vors,
        ndbs,
        airways,
    })
}

impl NavData {
    /// Resolve a route token to a `.fms` waypoint: prefer VOR, then NDB, then fix.
    pub fn resolve(&self, ident: &str) -> Option<Resolved> {
        let id = ident.to_ascii_uppercase();
        if let Some(p) = self.vors.get(&id) {
            return Some(Resolved {
                wtype: WptType::Vor,
                lat: p.lat,
                lon: p.lon,
            });
        }
        if let Some(p) = self.ndbs.get(&id) {
            return Some(Resolved {
                wtype: WptType::Ndb,
                lat: p.lat,
                lon: p.lon,
            });
        }
        if let Some(p) = self.fixes.get(&id) {
            return Some(Resolved {
                wtype: WptType::Fix,
                lat: p.lat,
                lon: p.lon,
            });
        }
        None
    }
}
