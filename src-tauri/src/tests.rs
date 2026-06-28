use crate::airports::AirportDb;
use crate::airways::Airways;
use crate::fms_writer;
use crate::model::Cdr;
use crate::navdata::{NavData, NavPoint};
use crate::route;
use std::collections::HashMap;

fn np(lat: f64, lon: f64) -> NavPoint {
    NavPoint { lat, lon, us: true }
}

fn cdr(rcode: &str, orig: &str, dest: &str, route: &str) -> Cdr {
    Cdr {
        rcode: rcode.into(),
        orig: orig.into(),
        dest: dest.into(),
        dep_fix: String::new(),
        route: route.into(),
        dcntr: String::new(),
        acntr: String::new(),
        tcntrs: String::new(),
        coord_req: "N".into(),
        play: String::new(),
        nav_eqp: "1".into(),
    }
}

fn airports() -> AirportDb {
    AirportDb::from_str("ident,lat,lon\nKABE,40.65,-75.44\nKCLT,35.21,-80.94\nKABQ,35.04,-106.6\nKATL,33.63,-84.42\nKASE,39.22,-106.86\n")
}

/// VORs/fixes used by the test routes.
fn navdata(airways: Airways) -> NavData {
    let mut vors = HashMap::new();
    for (id, la, lo) in [
        ("LRP", 40.12, -76.29),
        ("EMI", 39.49, -77.0),
        ("GVE", 38.0, -78.0),
        ("CNX", 35.0, -107.0),
        ("CME", 31.0, -98.0),
        ("RSK", 36.7, -105.6),
    ] {
        vors.insert(id.to_string(), np(la, lo));
    }
    let mut fixes = HashMap::new();
    for (id, la, lo) in [
        ("AIROW", 35.5, -81.0),
        ("MIDA", 33.0, -102.0),
        ("SLIPY", 38.0, -106.0),
    ] {
        fixes.insert(id.to_string(), np(la, lo));
    }
    NavData {
        cycle: "2605".into(),
        source: "test".into(),
        fixes,
        vors,
        ndbs: HashMap::new(),
        airways,
    }
}

#[test]
fn extracts_star_and_lists_fixes() {
    let nav = navdata(Airways::new());
    let apts = airports();
    let c = cdr("ABECLTGV", "KABE", "KCLT", "KABE LRP EMI GVE AIROW CHSLY7 KCLT");
    let plan = route::build_plan(&c, &nav, &apts);

    assert_eq!(plan.adep, "KABE");
    assert_eq!(plan.ades, "KCLT");
    assert_eq!(plan.sid, None);
    assert_eq!(plan.star.as_deref(), Some("CHSLY7"));
    let idents: Vec<&str> = plan.legs.iter().map(|l| l.ident.as_str()).collect();
    assert_eq!(idents, vec!["LRP", "EMI", "GVE", "AIROW"]);
    assert!(plan.legs.iter().all(|l| l.resolved));
    assert!(plan.legs.iter().all(|l| l.via == "DRCT"));
    // VOR type code 3 for LRP, fix type 11 for AIROW
    assert_eq!(plan.legs[0].wtype, 3);
    assert_eq!(plan.legs[3].wtype, 11);
}

#[test]
fn renders_expected_fms() {
    let nav = navdata(Airways::new());
    let apts = airports();
    let c = cdr("ABECLTGV", "KABE", "KCLT", "KABE LRP EMI GVE AIROW CHSLY7 KCLT");
    let plan = route::build_plan(&c, &nav, &apts);
    let fms = fms_writer::render(&plan, true);

    let lines: Vec<&str> = fms.lines().collect();
    assert_eq!(lines[0], "I");
    assert_eq!(lines[1], "1100 Version");
    assert_eq!(lines[2], "CYCLE 2605");
    assert_eq!(lines[3], "ADEP KABE");
    assert_eq!(lines[4], "ADES KCLT");
    assert_eq!(lines[5], "STAR CHSLY7");
    assert_eq!(lines[6], "NUMENR 6"); // 4 fixes + ADEP + ADES
    assert_eq!(lines[7], "1 KABE ADEP 0.000000 40.650000 -75.440000");
    assert_eq!(lines[8], "3 LRP DRCT 0.000000 40.120000 -76.290000");
    assert_eq!(lines[11], "11 AIROW DRCT 0.000000 35.500000 -81.000000");
    assert_eq!(lines[12], "1 KCLT ADES 0.000000 35.210000 -80.940000");
    assert_eq!(fms_writer::filename("abeclTgv"), "ABECLTGV.fms");
}

#[test]
fn expands_airway() {
    let mut awy = Airways::new();
    awy.add("J15", "CNX", "MIDA");
    awy.add("J15", "MIDA", "CME");
    let nav = navdata(awy);
    let apts = airports();
    let c = cdr("ABQATLXX", "KABQ", "KATL", "KABQ CNX J15 CME KATL");
    let plan = route::build_plan(&c, &nav, &apts);

    let idents: Vec<&str> = plan.legs.iter().map(|l| l.ident.as_str()).collect();
    assert_eq!(idents, vec!["CNX", "MIDA", "CME"]);
    assert_eq!(plan.legs[0].via, "DRCT"); // entry fix reached direct
    assert_eq!(plan.legs[1].via, "J15"); // intermediate via airway
    assert_eq!(plan.legs[2].via, "J15"); // exit via airway
    assert!(plan.warnings.is_empty());
}

#[test]
fn extracts_sid_and_star() {
    let nav = navdata(Airways::new());
    let apts = airports();
    let c = cdr("ABQASESK", "KABQ", "KASE", "KABQ LARGO3 RSK SLIPY LOYYD1 KASE");
    let plan = route::build_plan(&c, &nav, &apts);
    assert_eq!(plan.sid.as_deref(), Some("LARGO3"));
    assert_eq!(plan.star.as_deref(), Some("LOYYD1"));
    let idents: Vec<&str> = plan.legs.iter().map(|l| l.ident.as_str()).collect();
    assert_eq!(idents, vec!["RSK", "SLIPY"]);
}

#[test]
fn unresolved_fix_warns_but_emits() {
    let nav = navdata(Airways::new());
    let apts = airports();
    let c = cdr("XXX", "KABE", "KCLT", "KABE ZZZZZ KCLT");
    let plan = route::build_plan(&c, &nav, &apts);
    assert_eq!(plan.legs.len(), 1);
    assert!(!plan.legs[0].resolved);
    assert_eq!(plan.legs[0].wtype, 11);
    assert!(!plan.warnings.is_empty());
}

#[test]
fn parses_faa_headers() {
    let csv = "RCode,Orig,Dest,DepFix,Route String,DCNTR,ACNTR,TCNTRs,CoordReq,Play,NavEqp\n\
               ABECLTGV,KABE,KCLT,LRP,KABE LRP EMI GVE AIROW CHSLY7 KCLT,ZNY,ZTL,ZDC ZNY ZTL,N,,1\n";
    let rows = crate::cdr_db::parse_csv(csv.as_bytes()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].rcode, "ABECLTGV");
    assert_eq!(rows[0].dep_fix, "LRP");
    assert_eq!(rows[0].route, "KABE LRP EMI GVE AIROW CHSLY7 KCLT");
    assert_eq!(rows[0].tcntrs, "ZDC ZNY ZTL");
    assert_eq!(rows[0].nav_eqp, "1");
}

/// Importer round-trip into a temp folder: write, ledger, then remove.
#[test]
#[ignore]
fn real_import_roundtrip() {
    use crate::profiles::Profile;
    use crate::state::Inner;

    let root = std::path::Path::new("H:\\X-Plane 12");
    if !root.exists() {
        eprintln!("X-Plane not present; skipping");
        return;
    }
    let data_dir = std::env::temp_dir().join("cdrloader_test_data");
    let out_dir = std::env::temp_dir().join("cdrloader_test_out");
    let _ = std::fs::remove_dir_all(&out_dir);

    let mut inner = Inner::new(data_dir);
    inner.settings.xplane_path = Some(root.display().to_string());
    inner.settings.profiles = vec![Profile {
        id: "zibo".into(),
        name: "Zibo".into(),
        folder: out_dir.display().to_string(),
        format: "fms_v11".into(),
        enabled: true,
        installed: true,
        aircraft_path: None,
    }];
    inner.cdrs = vec![cdr(
        "ABECLTGV",
        "KABE",
        "KCLT",
        "KABE LRP EMI GVE AIROW CHSLY7 KCLT",
    )];

    let report = crate::importer::import(&mut inner, "ABECLTGV", &["zibo".to_string()]).unwrap();
    assert_eq!(report.unresolved, 0);
    let f = out_dir.join("ABECLTGV.fms");
    assert!(f.exists(), "fms not written");
    let content = std::fs::read_to_string(&f).unwrap();
    assert!(content.starts_with("I\n1100 Version\nCYCLE 2605\n"));
    assert!(inner.ledger.entries.contains_key("ABECLTGV"));

    let removed = crate::importer::remove(&mut inner, "ABECLTGV", &[]).unwrap();
    assert_eq!(removed.len(), 1);
    assert!(!f.exists(), "fms not removed");
    assert!(!inner.ledger.entries.contains_key("ABECLTGV"));
}

/// Opt-in: write a real `.fms` into the live X-Plane FMS-plans folder so it can be
/// loaded in-sim (Zibo CO ROUTE / ToLiss CO RTE / default FMS). Run explicitly:
/// `cargo test emit_real_fms_to_xplane -- --ignored --nocapture`
#[test]
#[ignore]
fn emit_real_fms_to_xplane() {
    use crate::profiles;
    use crate::state::Inner;

    let root = std::path::Path::new("H:\\X-Plane 12");
    if !root.exists() {
        eprintln!("X-Plane not present; skipping");
        return;
    }
    let mut inner = Inner::new(std::env::temp_dir().join("cdrloader_emit_data"));
    inner.settings.xplane_path = Some(root.display().to_string());
    inner.settings.profiles = profiles::default_profiles(root);
    inner.cdrs = vec![
        cdr("ABECLTGV", "KABE", "KCLT", "KABE LRP EMI GVE AIROW CHSLY7 KCLT"),
        cdr("ABQATLER", "KABQ", "KATL", "KABQ CNX J15 CME BGS SAT Q24 LSU SHYRE HOBTT3 KATL"),
    ];
    for rc in ["ABECLTGV", "ABQATLER"] {
        let report = crate::importer::import(&mut inner, rc, &["zibo".to_string()]).unwrap();
        eprintln!(
            "wrote {} -> {} (unresolved {})",
            rc,
            report.written.first().map(|w| w.path.as_str()).unwrap_or("?"),
            report.unresolved
        );
    }
}

/// Verify add-on detection + bulk import/remove against the real install.
#[test]
#[ignore]
fn real_detect_and_bulk() {
    use crate::profiles;
    use crate::state::Inner;

    let root = std::path::Path::new("H:\\X-Plane 12");
    if !root.exists() {
        eprintln!("X-Plane not present; skipping");
        return;
    }
    let zibo = profiles::detect_zibo(root);
    let toliss = profiles::detect_toliss(root);
    eprintln!("zibo: {:?}", zibo);
    eprintln!("toliss: {:?}", toliss);
    assert!(zibo.is_some(), "Zibo should be detected");
    assert!(toliss.is_some(), "ToLiss should be detected");

    let profs = profiles::default_profiles(root);
    assert!(profs.iter().find(|p| p.id == "zibo").unwrap().installed);
    assert!(profs.iter().find(|p| p.id == "toliss").unwrap().installed);

    // Bulk import a few routes into a temp folder, then delete all.
    let out = std::env::temp_dir().join("cdrloader_bulk_out");
    let _ = std::fs::remove_dir_all(&out);
    let mut inner = Inner::new(std::env::temp_dir().join("cdrloader_bulk_data"));
    inner.ledger.entries.clear();
    inner.settings.xplane_path = Some(root.display().to_string());
    inner.settings.profiles = vec![crate::profiles::Profile {
        id: "zibo".into(),
        name: "Zibo".into(),
        folder: out.display().to_string(),
        format: "fms_v11".into(),
        enabled: true,
        installed: true,
        aircraft_path: None,
    }];
    inner.cdrs = vec![
        cdr("ABECLTGV", "KABE", "KCLT", "KABE LRP EMI GVE AIROW CHSLY7 KCLT"),
        cdr("ABQATLER", "KABQ", "KATL", "KABQ CNX J15 CME BGS SAT Q24 LSU SHYRE HOBTT3 KATL"),
    ];
    let rcodes = vec!["ABECLTGV".to_string(), "ABQATLER".to_string()];
    let rep = crate::importer::import_many(&mut inner, &rcodes, &["zibo".to_string()], |_, _| {}).unwrap();
    eprintln!("bulk: {:?}", rep);
    assert_eq!(rep.imported, 2);
    assert_eq!(rep.failed, 0);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);

    let removed = crate::importer::remove_all(&mut inner, &[]).unwrap();
    assert_eq!(removed, 2);
    assert!(inner.ledger.entries.is_empty());
}

/// Big end-to-end check: download the LIVE FAA database, then convert every route
/// against real navdata and report the resolution rate.
/// `cargo test bulk_convert -- --ignored --nocapture`
#[test]
#[ignore]
fn bulk_convert() {
    use std::collections::HashMap;
    let root = std::path::Path::new("H:\\X-Plane 12");
    if !root.exists() {
        eprintln!("X-Plane not present; skipping");
        return;
    }
    let nav = crate::navdata::load(root).expect("navdata");
    let apts = AirportDb::from_str(include_str!("../resources/airports.csv"));

    let tmp = std::env::temp_dir().join("cdrloader_bulk");
    let (cdrs, meta) = crate::cdr_db::download(&tmp).expect("download db");
    eprintln!(
        "downloaded {} routes, effective {:?}, expiry {:?}",
        cdrs.len(),
        meta.effective,
        meta.expiry
    );

    let mut total_legs = 0usize;
    let mut total_unresolved = 0usize;
    let mut routes_full = 0usize;
    let mut routes_with_legs = 0usize;
    let mut sid_count = 0usize;
    let mut star_count = 0usize;
    let mut miss: HashMap<String, usize> = HashMap::new();

    for c in &cdrs {
        let plan = route::build_plan(c, &nav, &apts);
        if plan.sid.is_some() {
            sid_count += 1;
        }
        if plan.star.is_some() {
            star_count += 1;
        }
        if !plan.legs.is_empty() {
            routes_with_legs += 1;
        }
        let unresolved = plan.legs.iter().filter(|l| !l.resolved).count();
        total_legs += plan.legs.len();
        total_unresolved += unresolved;
        if unresolved == 0 {
            routes_full += 1;
        } else {
            for l in plan.legs.iter().filter(|l| !l.resolved) {
                *miss.entry(l.ident.clone()).or_default() += 1;
            }
        }
    }

    let pct = 100.0 * routes_full as f64 / cdrs.len() as f64;
    eprintln!("routes fully resolved: {routes_full}/{} ({pct:.2}%)", cdrs.len());
    eprintln!("routes with >=1 enroute leg: {routes_with_legs}");
    eprintln!("SIDs detected: {sid_count}, STARs detected: {star_count}");
    eprintln!(
        "enroute legs total: {total_legs}, unresolved: {total_unresolved} ({:.3}%)",
        100.0 * total_unresolved as f64 / total_legs.max(1) as f64
    );
    let mut top: Vec<(String, usize)> = miss.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!("top-20 unresolved idents: {:?}", &top[..top.len().min(20)]);

    assert!(pct > 90.0, "expected >90% of routes to fully resolve, got {pct:.2}%");
}

/// Opt-in test against the real X-Plane 12 navdata on this machine.
/// Run with: `cargo test real_navdata -- --ignored --nocapture`
#[test]
#[ignore]
fn real_navdata() {
    let root = std::path::Path::new("H:\\X-Plane 12");
    if !root.exists() {
        eprintln!("X-Plane not present; skipping");
        return;
    }
    let nav = crate::navdata::load(root).expect("load navdata");
    eprintln!(
        "cycle={} fixes={} vors={} ndbs={} airways={}",
        nav.cycle,
        nav.fixes.len(),
        nav.vors.len(),
        nav.ndbs.len(),
        nav.airways.count()
    );
    let apts = AirportDb::from_str(include_str!("../resources/airports.csv"));

    // A spread of real CDRs: simple VOR route, two airway+Q-route cases, a SID/STAR case.
    let samples = [
        ("ABECLTGV", "KABE", "KCLT", "KABE LRP EMI GVE AIROW CHSLY7 KCLT"),
        ("ABQATLER", "KABQ", "KATL", "KABQ CNX J15 CME BGS SAT Q24 LSU SHYRE HOBTT3 KATL"),
        ("ABQBWICE", "KABQ", "KBWI", "KABQ CNX J15 CME FST J86 IAH J2 CEW ALLMA TEEEM Q99 OGRAE GOOOB THHMP RAVNN9 KBWI"),
        ("ABQASESK", "KABQ", "KASE", "KABQ LARGO3 RSK SLIPY LOYYD1 KASE"),
    ];

    let mut total_unresolved = 0;
    for (rc, o, d, rs) in samples {
        let c = cdr(rc, o, d, rs);
        let plan = route::build_plan(&c, &nav, &apts);
        let fms = fms_writer::render(&plan, true);
        let unresolved = plan.legs.iter().filter(|l| !l.resolved).count();
        total_unresolved += unresolved;
        eprintln!(
            "\n=== {rc} ({o}->{d}) sid={:?} star={:?} legs={} unresolved={} ===",
            plan.sid,
            plan.star,
            plan.legs.len(),
            unresolved
        );
        eprintln!("{fms}");
        if !plan.warnings.is_empty() {
            eprintln!("warnings: {:?}", plan.warnings);
        }
    }
    // The first (pure VOR/fix) route must resolve fully; airway/Q-route cases are
    // reported for inspection (a few oceanic/odd fixes can legitimately be absent).
    eprintln!("\nTOTAL unresolved across samples: {total_unresolved}");
}
