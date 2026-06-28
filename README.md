# CDR Loader

Load FAA **Coded Departure Routes (CDRs)** into X-Plane 12 with one click.

When ATC reroutes you ("cleared via CDR `ABECLTGV`"), CDR Loader turns that 8-character
code into a ready-to-fly flight plan for the **default X-Plane 12 FMS**, the
**Zibo Mod 737-800**, and the **ToLiss Airbus** family. It fetches the current FAA
database, lets you search it like the FAA web page, and writes a proper
X-Plane `.fms` into `Output/FMS plans/`. In the cockpit you just type the route
code into the FMC **CO ROUTE** (Zibo) / **CO RTE** (ToLiss) field.

## How it works

- **Database** — downloads `codedswap_db.csv` from the FAA (≈41,000 routes). Validity
  comes from the HTTP `Last-Modified` header (= FAA effective date); expiry is +56 days
  (the FAA publishing cycle). The app shows a status pill and prompts to update when stale.
- **Conversion** — the CDR route string (e.g. `KABE LRP EMI GVE AIROW CHSLY7 KCLT`) is
  tokenized; SID/STAR names become `.fms` header lines; every fix/navaid is resolved to
  lat/lon and **airways (J64, Q24, …) are expanded into their constituent fixes** using
  **your own X-Plane navdata** (`earth_fix/nav/awy.dat`), so coordinates always match your
  installed AIRAC. Output is X-Plane v11 (`1100 Version`) `.fms`.
- **Targets** — default X-Plane, Zibo, and ToLiss all read the same `.fms` from the same
  `Output/FMS plans/` folder, so one file serves all three. The file is named `<RCODE>.fms`,
  which is exactly what you type into the FMC.

## Tech

- **Backend:** Rust (Tauri 2). Modules under `src-tauri/src/`:
  `cdr_db` (fetch/cache/validity), `navdata` + `airways` + `airports` (parse navdata, airway
  graph, bundled airport coords), `route` + `fms_writer` (the converter), `profiles` +
  `importer` (add-on folders, import/update/remove + a JSON ledger), `query` (FAA-style filter).
- **Frontend:** SvelteKit (static/SPA) + TypeScript. `src/routes/+page.svelte`, `src/lib/api.ts`.
- **Bundled data:** `src-tauri/resources/airports.csv` — public-domain OurAirports subset
  (ICAO → lat/lon) for airport reference points (embedded into the binary).

## Develop

Requirements: Rust (stable MSVC), Node 18+, WebView2 (preinstalled on Win11).

```bash
npm install
npm run tauri dev      # run the app with hot-reload
```

## Test

```bash
cd src-tauri
cargo test --lib                 # deterministic unit tests (parser, converter, fms output)

# opt-in tests that use a real X-Plane 12 install + live FAA download:
cargo test real_navdata        -- --ignored --nocapture   # convert sample routes on real navdata
cargo test bulk_convert        -- --ignored --nocapture   # download live DB, convert all ~41k routes
cargo test emit_real_fms_to_xplane -- --ignored --nocapture  # write .fms into Output/FMS plans
```

## Build the installer

```bash
npm run tauri build    # produces an NSIS installer under src-tauri/target/release/bundle/nsis/
```

## In-sim verification checklist

1. Open the app, set your X-Plane 12 folder (auto-detected from
   `%LOCALAPPDATA%\x-plane_install_12.txt`), confirm navdata shows your AIRAC cycle.
2. Search a route (e.g. `ABECLTGV`), click it, review the generated `.fms`, Import.
3. In X-Plane: load Zibo → **RTE** page → type `ABECLTGV` in **CO ROUTE** → ACTIVATE → EXEC.
   In ToLiss → **INIT/FPLN** → **CO RTE** `ABECLTGV`. Default aircraft → GPS/FMS flight-plan list.
4. Confirm the route loads with no discontinuities. Pick the active-runway SID/STAR/approach
   in the FMC DEP/ARR page (CDRs don't specify runways).

## Roadmap

MSFS 2020/2024 (`.pln` adapter); SID/STAR validation against CIFP; FAA Boolean query operators
(`& | !`); app auto-updater; macOS/Linux builds.
