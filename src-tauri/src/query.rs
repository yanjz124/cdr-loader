use crate::model::{Cdr, QueryFilter, QueryResult};

fn matches(field: &str, needle: &Option<String>) -> bool {
    match needle {
        None => true,
        Some(s) => {
            let s = s.trim();
            s.is_empty() || field.to_ascii_uppercase().contains(&s.to_ascii_uppercase())
        }
    }
}

fn hit(c: &Cdr, f: &QueryFilter) -> bool {
    matches(&c.orig, &f.orig)
        && matches(&c.dest, &f.dest)
        && matches(&c.rcode, &f.rcode)
        && matches(&c.dep_fix, &f.dep_fix)
        && matches(&c.route, &f.route)
        && matches(&c.dcntr, &f.dcntr)
        && matches(&c.acntr, &f.acntr)
        && matches(&c.tcntrs, &f.tcntr)
        && matches(&c.coord_req, &f.coord_req)
        && matches(&c.nav_eqp, &f.nav_eqp)
}

/// All route codes matching the filter, ignoring the display limit (used by bulk import).
pub fn matching_rcodes(cdrs: &[Cdr], f: &QueryFilter) -> Vec<String> {
    cdrs.iter().filter(|c| hit(c, f)).map(|c| c.rcode.clone()).collect()
}

/// Filter the in-memory CDR list with FAA-style AND-of-fields semantics.
pub fn run(cdrs: &[Cdr], f: &QueryFilter) -> QueryResult {
    let limit = f.limit.unwrap_or(500);
    let mut rows: Vec<Cdr> = Vec::new();
    let mut total = 0usize;

    for c in cdrs {
        if hit(c, f) {
            total += 1;
            if rows.len() < limit {
                rows.push(c.clone());
            }
        }
    }

    QueryResult {
        total,
        returned: rows.len(),
        rows,
    }
}
