# Parts Catalog

A catalog of hobby electronics parts: what you own, where it is stored, and which projects use it.

- **`server/`**: SpacetimeDB module in Rust. It holds all data and validation.
- **`web/`**: web UI in Vite + TypeScript, rendered with lit-html. It builds to static files you can host anywhere.
- **`cli/`**: `parts`, a command-line client in Rust for agents and scripts. It builds to a single native binary.
- **`skill/`**: the Claude Code skill for `parts`, published to [claude-skills](https://github.com/D34thm0u53/claude-skills).

## Data model

| Table | Purpose |
|---|---|
| `part_type` | Tree of part types (Microcontroller › Dev Board › ESP32 › ESP32-S3). Seeded on first publish. |
| `location` | Tree of storage locations (Shelf A › Drawer 3 › Bin 12). |
| `manufacturer` | Flat lookup. |
| `project_status` | Flat lookup. Seeded with Planned, Active, Complete, Archived. |
| `part` | One row per distinct part. `quantity` is the total you own. |
| `project` | Things you build. |
| `part_usage` | How many of a part a project uses (one row per part/project pair). |

Parts and projects reference the lookups **by id**: `part_type_id`, `location_id`, `manufacturer_id`, `project_status_id`. A value of `0` means "none".
- You can rename or move a type or location without breaking anything.
- Filtering by a type or location matches that id and every id below it in the tree.

**Available** = owned − assigned to projects. When it goes negative, the UI shows a warning.

### Server rules
- Names are trimmed and must not be empty.
- Sibling names must be unique within a tree level. Manufacturer and status names must be unique.
- Every referenced id must exist, and moving a tree node under itself or one of its descendants is rejected.
- A type, location, manufacturer or status can't be deleted while it is still in use.
- Deleting a part or a project also deletes its `part_usage` rows.

## Local development

```sh
spacetime start                                   # if not already running
cd server
cargo test                                        # validation unit tests
spacetime publish -s local parts-catalog          # (add --delete-data to reset)
spacetime generate                                # regenerates web/ and cli/ module_bindings (uses spacetime.json)

cd ../web
npm install
VITE_STDB_HOST=ws://localhost:3000 VITE_STDB_DB=parts-catalog npm run dev   # http://localhost:5175
```

The server and database can also be changed at runtime under **Settings**. Settings are stored per browser.

## CLI (`parts`)

`parts` can do everything the web UI can do from the shell. It is meant mainly for coding agents planning hardware projects: they can search stock, check a BOM, mark parts as used by a project, and print a pick list grouped by storage location. Every command accepts `--json`.

```sh
cd cli
cargo test                      # unit tests
cargo install --path . --target-dir target --locked   # builds a release binary into ~/.cargo/bin/parts

parts config set host ws://localhost:3000     # or wss://maincloud.spacetimedb.com (the default)
parts config set database parts-catalog
parts --help
```

```sh
parts search esp32 s3                              # every term must match somewhere (name, MPN, type, ...)
parts check --file bom.txt                         # lines like "3 ESP32-S3" → ok / short / ambiguous / missing (exit 2 if not all ok)
parts project add -n "Weather station"
parts usage set "Weather station" --file bom.txt   # idempotent; --prune drops parts no longer listed
parts where --project "Weather station"            # pick list grouped by location
parts part adjust 2N2222 +20                       # bought more
```

- **Building.** The SpacetimeDB SDK uses OpenSSL for `wss://`. The CLI compiles OpenSSL into the binary (the `vendored` feature), so the build needs perl, make and a C compiler. On Fedora, that means `sudo dnf install perl-FindBin perl-IPC-Cmd perl-File-Compare perl-File-Copy perl-Time-Piece`. The first build takes a few minutes.
- **Moving it to another machine.** `cli/target/release/parts` is a single file of about 9 MB that needs only glibc. Copy it onto the PATH there, then run `parts config set host|database ...`. Don't copy `config.json`: each machine gets its own identity token on first connect. For macOS or Windows, build on that OS with `cargo install --path cli`.
- **Settings.** Flags `--host`/`--db` come first, then `PARTS_CATALOG_HOST`/`PARTS_CATALOG_DB`, then `~/.config/parts-catalog/config.json`, then the defaults. Each server issues its own identity token, which is stored in the same file.
- **References.** Anything can be referred to by id or name. Paths such as `"Shelf A/Drawer 3"` work for types and locations. A reference that matches several things is an error that lists them. Deletes require `--yes`.
- **Agent skill.** `skill/parts-catalog/SKILL.md` teaches Claude Code agents when and how to use `parts`, so update it when CLI commands change. Edit it here, not in claude-skills. When `skill/` changes on `main`, the **Publish skill** workflow (`.github/workflows/publish-skill.yml`) copies it to the [claude-skills](https://github.com/D34thm0u53/claude-skills) repo. You can also run that workflow by hand from the Actions tab. It pushes with a write deploy key on claude-skills, whose private half is the `CLAUDE_SKILLS_DEPLOY_KEY` secret here. The claude-skills README explains how to install the skill.
- **Schema changes.** `spacetime generate` regenerates `cli/src/module_bindings` along with the web bindings. Rebuild the CLI afterwards; if a reducer's arguments changed, the compiler points at every call that needs updating.

## Hosting

1. **Database on maincloud.** Database names are global on maincloud, so choose a unique one:
   ```sh
   cd server
   spacetime publish -s maincloud <your-db-name>
   ```
2. **Web UI.** Put the build-time defaults in `web/.env.local` (see `.env.example`):
   ```
   VITE_STDB_HOST=wss://maincloud.spacetimedb.com
   VITE_STDB_DB=<your-db-name>
   ```
   Then run `npm run build` in `web/`. `web/dist/` is a static site with relative asset paths, so it works from any static host or sub-path, such as GitHub Pages, Cloudflare Pages, Netlify or nginx.

**Access:** there is no authentication. Anyone who knows the server and database name can read and edit the catalog. Each browser gets its own anonymous SpacetimeDB identity, whose token is kept in `localStorage`. If you later want owner-only writes, the `admin` table pattern from MouseRTS (`logic/auth.rs`) drops in cleanly.

## Changing the schema

- After editing `server/src/tables.rs` or the reducers, run `spacetime publish` followed by `spacetime generate`, then rebuild both the web UI (`npm run build` in `web/`) and the CLI (`cargo install --path cli`).
- Automatic migrations can add tables, indexes and reducers. Adding a column to an existing table needs a `#[default(...)]` value. Removing or retyping a column needs `--delete-data`, so export your data first.
- Index names are generated as `<table>_<column>_idx_btree` and must be unique across the whole module. That is why the foreign keys are called `part_type_id` and `project_status_id`, not `type_id` and `status_id`: those would clash with the `part_type.id` and `project_status.id` indexes.
