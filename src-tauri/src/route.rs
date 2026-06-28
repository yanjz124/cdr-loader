use crate::airports::AirportDb;
use crate::model::Cdr;
use crate::navdata::{NavData, WptType};
use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

/// One enroute waypoint line for the `.fms`.
#[derive(Clone, Debug, Serialize)]
pub struct Leg {
    pub wtype: u8,
    pub ident: String,
    pub via: String,
    pub lat: f64,
    pub lon: f64,
    pub resolved: bool,
}

/// A structured flight plan ready to be written as a `.fms`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub rcode: String,
    pub adep: String,
    pub ades: String,
    pub adep_lat: f64,
    pub adep_lon: f64,
    pub ades_lat: f64,
    pub ades_lon: f64,
    pub sid: Option<String>,
    pub star: Option<String>,
    pub legs: Vec<Leg>,
    pub cycle: String,
    pub warnings: Vec<String>,
}

/// Procedure (SID/STAR) names look like `LARGO3`, `CHSLY7`, `HOBTT3`, and RNAV variants
/// with a directional suffix like `EMAPA1N` / `BEREL1W`: letters, a digit, optional letter.
fn proc_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Z]{2,6}[0-9][A-Z]?$").unwrap())
}

fn looks_like_procedure(tok: &str, nav: &NavData) -> bool {
    proc_re().is_match(tok) && !nav.airways.contains(tok)
}

/// Convert a CDR record into a structured plan using the user's navdata + airport coords.
pub fn build_plan(cdr: &Cdr, nav: &NavData, apts: &AirportDb) -> Plan {
    let mut warnings: Vec<String> = Vec::new();

    let orig = cdr.orig.trim().to_ascii_uppercase();
    let dest = cdr.dest.trim().to_ascii_uppercase();

    // Tokenize the route string; strip the leading origin and trailing destination if present.
    let mut toks: Vec<String> = cdr
        .route
        .split_whitespace()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    if toks.first().map(|t| t == &orig).unwrap_or(false) {
        toks.remove(0);
    }
    if toks.last().map(|t| t == &dest).unwrap_or(false) {
        toks.pop();
    }

    // Extract SID (first token) / STAR (last token) if they look like procedures.
    let mut sid = None;
    let mut star = None;
    if !toks.is_empty() && looks_like_procedure(&toks[0], nav) {
        sid = Some(toks.remove(0));
    }
    if !toks.is_empty() && looks_like_procedure(toks.last().unwrap(), nav) {
        star = toks.pop();
    }

    let mut legs: Vec<Leg> = Vec::new();
    let push_leg = |ident: &str, via: &str, legs: &mut Vec<Leg>, warnings: &mut Vec<String>| {
        match nav.resolve(ident) {
            Some(r) => legs.push(Leg {
                wtype: r.wtype as u8,
                ident: ident.to_string(),
                via: via.to_string(),
                lat: r.lat,
                lon: r.lon,
                resolved: true,
            }),
            None => {
                warnings.push(format!("waypoint '{ident}' not found in navdata (cycle {})", nav.cycle));
                legs.push(Leg {
                    wtype: WptType::Fix as u8,
                    ident: ident.to_string(),
                    via: via.to_string(),
                    lat: 0.0,
                    lon: 0.0,
                    resolved: false,
                });
            }
        }
    };

    let mut pending_airway: Option<String> = None;
    let mut prev_fix: Option<String> = None;

    for tok in &toks {
        if nav.airways.contains(tok) {
            pending_airway = Some(tok.clone());
            continue;
        }
        // tok is a fix/navaid
        if let Some(awy) = pending_airway.take() {
            if let Some(prev) = &prev_fix {
                match nav.airways.expand(&awy, prev, tok) {
                    Some(path) => {
                        for fix in path {
                            push_leg(&fix, &awy, &mut legs, &mut warnings);
                        }
                    }
                    None => {
                        warnings.push(format!(
                            "airway {awy} {prev}->{tok} could not be expanded; routing direct"
                        ));
                        push_leg(tok, "DRCT", &mut legs, &mut warnings);
                    }
                }
            } else {
                push_leg(tok, "DRCT", &mut legs, &mut warnings);
            }
        } else {
            push_leg(tok, "DRCT", &mut legs, &mut warnings);
        }
        prev_fix = Some(tok.clone());
    }
    if pending_airway.is_some() {
        warnings.push("route ended on an airway with no exit fix".to_string());
    }

    let (adep_lat, adep_lon) = apts.get(&orig).unwrap_or_else(|| {
        warnings.push(format!("origin airport '{orig}' coordinates unknown"));
        (0.0, 0.0)
    });
    let (ades_lat, ades_lon) = apts.get(&dest).unwrap_or_else(|| {
        warnings.push(format!("destination airport '{dest}' coordinates unknown"));
        (0.0, 0.0)
    });

    Plan {
        rcode: cdr.rcode.trim().to_ascii_uppercase(),
        adep: orig,
        ades: dest,
        adep_lat,
        adep_lon,
        ades_lat,
        ades_lon,
        sid,
        star,
        legs,
        cycle: nav.cycle.clone(),
        warnings,
    }
}
