use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;

/// ICAO/local ident -> (lat, lon) loaded from the bundled OurAirports subset.
#[derive(Default)]
pub struct AirportDb {
    map: HashMap<String, (f64, f64)>,
}

impl AirportDb {
    /// Parse the bundled `ident,lat,lon` CSV text.
    pub fn from_str(text: &str) -> Self {
        let mut map = HashMap::new();
        for line in text.lines().skip(1) {
            let mut it = line.split(',');
            let (Some(id), Some(lat), Some(lon)) = (it.next(), it.next(), it.next()) else {
                continue;
            };
            if let (Ok(lat), Ok(lon)) = (lat.trim().parse::<f64>(), lon.trim().parse::<f64>()) {
                map.insert(id.trim().to_ascii_uppercase(), (lat, lon));
            }
        }
        Self { map }
    }

    #[allow(dead_code)]
    pub fn load(csv_path: &Path) -> Result<Self> {
        Ok(Self::from_str(&std::fs::read_to_string(csv_path)?))
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Look up an airport by ICAO/ident. Falls back to a trailing-3 match for
    /// US 4-letter codes (e.g. `KABE` -> `ABE`) when the exact code is missing.
    pub fn get(&self, ident: &str) -> Option<(f64, f64)> {
        let id = ident.trim().to_ascii_uppercase();
        if let Some(v) = self.map.get(&id) {
            return Some(*v);
        }
        if id.len() == 4 && id.starts_with('K') {
            if let Some(v) = self.map.get(&id[1..]) {
                return Some(*v);
            }
        }
        None
    }
}
