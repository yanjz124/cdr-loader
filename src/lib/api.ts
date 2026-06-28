import { invoke } from "@tauri-apps/api/core";

export interface Cdr {
  rcode: string;
  orig: string;
  dest: string;
  depFix: string;
  route: string;
  dcntr: string;
  acntr: string;
  tcntrs: string;
  coordReq: string;
  play: string;
  navEqp: string;
}

export interface QueryFilter {
  orig?: string;
  dest?: string;
  rcode?: string;
  depFix?: string;
  route?: string;
  dcntr?: string;
  acntr?: string;
  tcntr?: string;
  coordReq?: string;
  navEqp?: string;
  limit?: number;
}

export interface QueryResult {
  total: number;
  returned: number;
  rows: Cdr[];
}

export interface DbStatus {
  state: "missing" | "valid" | "expiring" | "expired" | "unknown";
  effective: string | null;
  expiry: string | null;
  daysLeft: number | null;
  routeCount: number;
  downloaded: string | null;
}

export interface Profile {
  id: string;
  name: string;
  folder: string;
  format: string;
  enabled: boolean;
  installed: boolean;
  aircraftPath: string | null;
}

export interface BulkReport {
  requested: number;
  imported: number;
  failed: number;
  totalUnresolved: number;
  routesWithUnresolved: number;
  sampleWarnings: string[];
}

export interface Settings {
  xplanePath: string | null;
  profiles: Profile[];
  includeProcedures: boolean;
}

export interface NavStatus {
  loaded: boolean;
  cycle: string | null;
  source: string | null;
  fixes: number;
  vors: number;
  ndbs: number;
  airways: number;
  error: string | null;
}

export interface PreviewReport {
  rcode: string;
  fms: string;
  warnings: string[];
  unresolved: number;
  legCount: number;
}

export interface LedgerFile {
  profile_id: string;
  path: string;
}

export interface ImportReport {
  rcode: string;
  written: LedgerFile[];
  warnings: string[];
  unresolved: number;
  fmsPreview: string;
}

export interface LedgerEntry {
  rcode: string;
  files: LedgerFile[];
  importedAt: string;
  effective: string | null;
  cycle: string | null;
}

export interface VersionGroup {
  effective: string | null;
  cycle: string | null;
  count: number;
}

export interface ImportedSummary {
  total: number;
  current: number;
  outdated: number;
  dbEffective: string | null;
  airac: string | null;
  groups: VersionGroup[];
}

export const api = {
  dbStatus: () => invoke<DbStatus>("db_status"),
  dbUpdate: () => invoke<DbStatus>("db_update"),
  dbCheck: () => invoke<boolean>("db_check"),
  queryCdrs: (filter: QueryFilter) => invoke<QueryResult>("query_cdrs", { filter }),
  getCdr: (rcode: string) => invoke<Cdr | null>("get_cdr", { rcode }),
  getSettings: () => invoke<Settings>("get_settings"),
  autodetectXplane: () => invoke<string[]>("autodetect_xplane"),
  setXplanePath: (path: string) => invoke<Settings>("set_xplane_path", { path }),
  setIncludeProcedures: (value: boolean) =>
    invoke<Settings>("set_include_procedures", { value }),
  listProfiles: () => invoke<Profile[]>("list_profiles"),
  navdataStatus: () => invoke<NavStatus>("navdata_status"),
  previewRoute: (rcode: string) => invoke<PreviewReport>("preview_route", { rcode }),
  importRoute: (rcode: string, profileIds: string[]) =>
    invoke<ImportReport>("import_route", { rcode, profileIds }),
  removeRoute: (rcode: string, profileIds: string[]) =>
    invoke<string[]>("remove_route", { rcode, profileIds }),
  importAll: (filter: QueryFilter, profileIds: string[]) =>
    invoke<BulkReport>("import_all", { filter, profileIds }),
  updateAll: (profileIds: string[]) => invoke<BulkReport>("update_all", { profileIds }),
  removeAll: (profileIds: string[]) => invoke<number>("remove_all", { profileIds }),
  refreshProfiles: () => invoke<Settings>("refresh_profiles"),
  listImported: () => invoke<LedgerEntry[]>("list_imported"),
  importedRcodes: () => invoke<string[]>("imported_rcodes"),
  importedSummary: () => invoke<ImportedSummary>("imported_summary"),
};
