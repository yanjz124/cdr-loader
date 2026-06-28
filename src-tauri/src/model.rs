use serde::{Deserialize, Serialize};

/// One Coded Departure Route record. Deserializes from the FAA `codedswap_db.csv`
/// headers (via aliases) and serializes to clean camelCase for the frontend.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cdr {
    #[serde(alias = "RCode")]
    pub rcode: String,
    #[serde(alias = "Orig")]
    pub orig: String,
    #[serde(alias = "Dest")]
    pub dest: String,
    #[serde(alias = "DepFix")]
    pub dep_fix: String,
    #[serde(alias = "Route String")]
    pub route: String,
    #[serde(alias = "DCNTR")]
    pub dcntr: String,
    #[serde(alias = "ACNTR")]
    pub acntr: String,
    #[serde(alias = "TCNTRs")]
    pub tcntrs: String,
    #[serde(alias = "CoordReq")]
    pub coord_req: String,
    #[serde(alias = "Play")]
    pub play: String,
    #[serde(alias = "NavEqp")]
    pub nav_eqp: String,
}

/// FAA-style search filter. Every field is an optional, case-insensitive substring match;
/// blank fields match everything (AND across provided fields).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryFilter {
    pub orig: Option<String>,
    pub dest: Option<String>,
    pub rcode: Option<String>,
    pub dep_fix: Option<String>,
    pub route: Option<String>,
    pub dcntr: Option<String>,
    pub acntr: Option<String>,
    pub tcntr: Option<String>,
    pub coord_req: Option<String>,
    pub nav_eqp: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub total: usize,
    pub returned: usize,
    pub rows: Vec<Cdr>,
}
