use crate::route::Plan;

/// Render a [`Plan`] as X-Plane v11 (`1100 Version`) `.fms` text.
///
/// `include_procedures` controls whether SID/STAR names are written as header
/// lines. When false (or when the CDR has none), the enroute fixes still fully
/// describe the route and the pilot selects procedures/runway in the FMC.
pub fn render(plan: &Plan, include_procedures: bool) -> String {
    let mut s = String::new();
    s.push_str("I\n");
    s.push_str("1100 Version\n");
    s.push_str(&format!("CYCLE {}\n", plan.cycle));
    s.push_str(&format!("ADEP {}\n", plan.adep));
    if include_procedures {
        if let Some(sid) = &plan.sid {
            s.push_str(&format!("SID {sid}\n"));
        }
    }
    s.push_str(&format!("ADES {}\n", plan.ades));
    if include_procedures {
        if let Some(star) = &plan.star {
            s.push_str(&format!("STAR {star}\n"));
        }
    }

    let numenr = plan.legs.len() + 2; // +ADEP +ADES rows
    s.push_str(&format!("NUMENR {numenr}\n"));

    s.push_str(&format!(
        "1 {} ADEP 0.000000 {:.6} {:.6}\n",
        plan.adep, plan.adep_lat, plan.adep_lon
    ));
    for leg in &plan.legs {
        s.push_str(&format!(
            "{} {} {} 0.000000 {:.6} {:.6}\n",
            leg.wtype, leg.ident, leg.via, leg.lat, leg.lon
        ));
    }
    s.push_str(&format!(
        "1 {} ADES 0.000000 {:.6} {:.6}\n",
        plan.ades, plan.ades_lat, plan.ades_lon
    ));
    s
}

/// Filename for the route: `<RCODE>.fms`. The base name is exactly what the user
/// types into the FMC CO ROUTE / CO RTE field.
pub fn filename(rcode: &str) -> String {
    format!("{}.fms", rcode.trim().to_ascii_uppercase())
}
