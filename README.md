# Parts Catalog

A catalog of hobby electronics parts: what you own, where it is stored, and which projects use it.

- **`server/`**: SpacetimeDB module in Rust. It holds all data and validation.
- **`web/`**: web UI in Vite + TypeScript, rendered with lit-html. It builds to static files you can host anywhere.
- **`cli/`**: `parts`, a command-line client in Rust for agents and scripts. It builds to a single native binary.
- **`android/`**: Android app (Kotlin, Jetpack Compose) with the same features as the web UI.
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
| `part_usage` | How many of a part a project uses (one row per part/project pair), and how many of those are already used up (`consumed`) by building it. |
| `stock_movement` | Append-only history of every change to a part's quantity owned: added, edited, adjusted (with a note), received, unreceived, built, unbuilt. |
| `supplier` | Flat lookup of places you buy from. |
| `purchase_order` | An order from a supplier. Its status is derived from its lines: open, partly received, received, or cancelled. |
| `editor` | **Private.** Identities with write access, and whether each is an admin (can add/remove editors). Clients see it only through two views: `my_access` (the caller's own role) and `editor_list` (every editor, sent to admins only). |
| `order_line` | A part and quantity on an order, its unit price (in the order's `currency`), and how many have been received. Receiving adds the units to `part.quantity`. |
| `supplier` | Flat lookup: where you buy parts. |
| `purchase_order` | An order with a supplier: reference, order date, expected date (`YYYY-MM-DD`), cancelled flag. |
| `order_line` | A part on an order: quantity ordered and quantity received so far. |

Parts and projects reference the lookups **by id**: `part_type_id`, `location_id`, `manufacturer_id`, `project_status_id`. A value of `0` means "none".
- You can rename or move a type or location without breaking anything.
- Filtering by a type or location matches that id and every id below it in the tree.

Parts also have an electrical **value** (`10k`, `100nF`, `3.3V`) and a **package** (`0805`, `SOT-23`, `THT`). Search and BOM matching compare values however they are written, so `10k`, `10kΩ`, `10000` and `10K` are the same value, as are `100n` and `0.1uF`. A part can have a **unit** (`m` for wire; blank means pieces) and a **minimum stock**. It counts as *low* when available + on order drops below the minimum.

**Reserved** = assigned to a project and not yet used up. **Building** a project (the "Mark built" button, or `parts project build`) subtracts its reserved units from `part.quantity` and marks them consumed. Undoing a build puts them back. **Available** = owned − reserved. When it goes negative, the UI shows a warning. **On order** = ordered but not yet received, on orders that aren't cancelled. It is shown next to the available count but is not counted in it.

**On order** = ordered − received, over orders that aren't cancelled. It is shown next to available but never added to it. Receiving units on an order line adds them to the part's `quantity` (un-receiving takes them off again). An order's status is derived: *cancelled* if flagged, *received* once every line is fully received, otherwise *open* (or *partly received*). A part must exist before it can be ordered, so add new parts with quantity 0 first.

### Server rules
- Names are trimmed and must not be empty.
- Sibling names must be unique within a tree level. Manufacturer and status names must be unique.
- Every referenced id must exist, and moving a tree node under itself or one of its descendants is rejected.
- A type, location, manufacturer or status can't be deleted while it is still in use.
- Deleting a part or a project also deletes its `part_usage` rows.
- A part can't be deleted while it is still on an open order. Otherwise, deleting it also deletes its order lines.
- An order line can't be reduced below, or removed after, units on it have been received. Un-receive them first.
- Deleting an order deletes its lines. Units already received stay in stock.

## Local development

```sh
spacetime start                                   # if not already running
cd server
cargo test                                        # validation unit tests
spacetime publish -s local parts-catalog          # (add --delete-data to reset; local only, see below)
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
parts search esp32 s3                              # any term may match somewhere (name, MPN, value, package, type, ...), parts with the most term hits first
parts search 4k7 0805                              # values match however written (4k7 = 4.7kΩ = 4700)
parts import stash.csv --dry-run                   # bulk-add parts from a spreadsheet (see `parts import --help`)
parts export -o backup.json                        # full backup; --format csv for a spreadsheet you can re-import
parts check --file bom.txt                         # lines like "3 ESP32-S3", or a KiCad/EasyEDA/JLCPCB BOM CSV → ok / short / ambiguous / missing (exit 2 if not all ok)
parts project add -n "Weather station"
parts usage set "Weather station" --file bom.txt   # idempotent; --prune drops parts no longer listed
parts where --project "Weather station"            # pick list grouped by location
parts project build "Weather station"              # built it: reserved parts leave stock
parts part adjust 2N2222 +20 --note "Jaycar"      # bought more (the note goes in the stock history)
parts part history 2N2222                          # every change to the quantity owned
parts shortages                                    # what to buy: project shortfalls + parts below their minimum
parts shortages --supplier LCSC --create-order     # ...as a new order (SKU and price from the last LCSC order)
parts order add --supplier Mouser --ref 270012345 --currency AUD --expected 2026-12-20 "10 2N2222"
parts order line set 270012345 2N2222 10 --price 0.12
parts order list                                   # open orders and what is still to arrive
parts order receive 270012345                      # it arrived: adds the units to stock
```

- **Building.** The SpacetimeDB SDK uses OpenSSL for `wss://`. The CLI compiles OpenSSL into the binary (the `vendored` feature), so the build needs perl, make and a C compiler. On Fedora, that means `sudo dnf install perl-FindBin perl-IPC-Cmd perl-File-Compare perl-File-Copy perl-Time-Piece`. The first build takes a few minutes.
- **Moving it to another machine.** `cli/target/release/parts` is a single file of about 9 MB that needs only glibc. Copy it onto the PATH there, then run `parts config set host|database ...`. Don't copy `config.json`: each machine gets its own identity token on first connect. For macOS or Windows, build on that OS with `cargo install --path cli`.
- **Settings.** Flags `--host`/`--db` come first, then `PARTS_CATALOG_HOST`/`PARTS_CATALOG_DB`, then `~/.config/parts-catalog/config.json`, then the defaults. Each server issues its own identity token, which is stored in the same file.
- **References.** Anything can be referred to by id or name. Paths such as `"Shelf A/Drawer 3"` work for types and locations. A reference that matches several things is an error that lists them. Deletes require `--yes`.
- **Agent skill.** `skill/parts-catalog/SKILL.md` teaches Claude Code agents when and how to use `parts`, so update it when CLI commands change. Edit it here, not in claude-skills. When `skill/` changes on `main`, the **Publish skill** workflow (`.github/workflows/publish-skill.yml`) copies it to the [claude-skills](https://github.com/D34thm0u53/claude-skills) repo. You can also run that workflow by hand from the Actions tab. It pushes with a write deploy key on claude-skills, whose private half is the `CLAUDE_SKILLS_DEPLOY_KEY` secret here. The claude-skills README explains how to install the skill.
- **Schema changes.** Keep them additive: new tables, or new columns added at the end of a table with `#[default(...)]`. Test by publishing over an existing local database without `--delete-data`. Because new columns change the client types, the publish disconnects every client, and the web and CLI need rebuilding (publish with `--break-clients`). Existing databases keep their part types: the starter types in `seed.rs` are only inserted into an empty table. `spacetime generate` regenerates `cli/src/module_bindings` along with the web bindings. Rebuild the CLI afterwards; if a reducer's arguments changed, the compiler points at every call that needs updating.

## Android app

Does what the web UI does: parts, projects (with BOM check and import), orders, the shopping list, the lookup tables, settings and CSV export. Like the web UI it subscribes to the database, so changes made anywhere appear as they happen. It disconnects while in the background, reconnects with backoff, and keeps the last state for offline viewing; changes need a connection. Edit forms refuse to overwrite a row that changed elsewhere since they were opened.

It connects with [Kazox61/spacetimedb-kotlin](https://github.com/Kazox61/spacetimedb-kotlin), a community SDK (not from Clockwork Labs) pinned as a git submodule, so fetch it first:

```sh
git submodule update --init
```

That repository declares no licence. Ask its author before distributing the app. Review the changes before moving the submodule to a newer commit: its build runs on your machine.

The server, database and token are under **More › Settings**. Plain `http://` is only allowed to `localhost` and the emulator's host.

Needs the Android SDK (path in `android/local.properties` as `sdk.dir=...`, which Android Studio writes) and a JDK with `javac`; Studio's bundled one works.

```sh
cd android
./gradlew testDebugUnitTest installDebug     # phone connected with USB debugging on
./gradlew installDebug -PstdbHost=https://example.com -PstdbDb=my-parts   # another database
```

With the Flathub build of Studio, set `JAVA_HOME` to `~/.local/share/flatpak/app/com.google.AndroidStudio/x86_64/stable/active/files/extra/jbr`.

Also add `--no-daemon -Pkotlin.compiler.execution.strategy=in-process` to command-line builds there. Studio's sandbox has its own `/tmp`, so if it reuses a daemon started outside, sync fails with `initialization script '/tmp/ijMapper1.gradle' does not exist`. To recover, run `./gradlew --stop` and sync again.

The stock, search and BOM rules are ported from `web/src/` (`state.ts`, `search.ts`, `value.ts`), so change both together.

To test every write against a throwaway local database (never a real one):

```sh
cd server && spacetime publish -s local --anonymous parts-android-test
cd ../android && STDB_TEST_HOST=http://127.0.0.1:3000 ./gradlew testDebugUnitTest
```

After changing tables or reducers, regenerate the bindings in `android/app/src/main/java/module_bindings/` and update `Server.kt`:

```sh
cd android/spacetimedb-kotlin
./gradlew -p spacetimedb-codegen installDist
spacetimedb-codegen/build/install/spacetimedb-codegen/bin/spacetimedb-codegen \
    --module-path ../../server --out-dir ../app/src/main/java/module_bindings
```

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

   **Live site:** https://d34thm0u53.github.io/parts-catalog/. The **Deploy web UI** workflow (`.github/workflows/deploy-web.yml`) builds `web/` and deploys it to GitHub Pages when `web/` changes on `main`. You can also run it by hand from the Actions tab. The workflow ignores `.env.local`. It builds with the repository variables `STDB_HOST` and `STDB_DB` if they're set, and otherwise uses maincloud and `parts-catalog`.

## Access

> **Write access is currently open.** Anyone who knows the server and database name can read **and change** the catalog. `require_editor` in `server/src/reducers/editor.rs` always succeeds, and `my_access` reports `editor` for everyone not in the table. The `editor` table, views and admin reducers below are kept (no schema change) so enforcement can be switched back on in those two functions. The rest of this section describes how it works when enforced.

When enforced, only identities in the `editor` table can **change** the catalog: every reducer checks the caller first. Admins can also see the editor list and add and remove editors. The `editor` table is private: other clients only learn their own role. The last admin can't be removed or demoted.

Each browser and each machine running `parts` has its own anonymous SpacetimeDB identity. Its token is kept in `localStorage` or in the CLI config file. If you clear that token you get a new identity, which (when enforced) is read-only.

- **First admin.** Publishing a *new* database makes the publisher (your `spacetime` CLI identity) its admin. A database that existed before access control starts with no editors, so claim it once, straight after publishing: `parts access claim -n "My laptop"`, the **Claim admin** button under Settings › Access, or `spacetime call <db> claim_admin '"name"'`. Claiming only works while there are no editors, so whoever claims first wins.
- **Adding a device.** On the new device, run `parts access` or open Settings › Access, and copy its identity. Then, on an admin device, run `parts access add <identity> -n "Workshop PC" [--admin]`, or use the form under Settings › Access.
- **Removing a device.** `parts access remove <identity|name> --yes`. The device can still read.

## Changing the schema

> **maincloud is production.** Since 2026-12-10 the maincloud database holds real data. Never publish there with `--delete-data` / `-c`, and never run `spacetime delete` on it. Local servers can be wiped freely. A Claude Code hook in `.claude/settings.json` (`.claude/hooks/guard-prod-publish.sh`) blocks destructive `spacetime` commands that don't explicitly target a local server.

- After editing `server/src/tables.rs` or the reducers, run `spacetime publish` followed by `spacetime generate`, then rebuild both the web UI (`npm run build` in `web/`) and the CLI (`cargo install --path cli`).
- Automatic migrations can add tables, indexes and reducers. Adding a column to an existing table needs a `#[default(...)]` value.
- Removing or retyping a column needs `--delete-data`, which is not allowed on maincloud. Redesign the change as an additive migration instead: add a new table, or a new column with a default, and stop using the old one.
- Index names are generated as `<table>_<column>_idx_btree` and must be unique across the whole module. That is why the foreign keys are called `part_type_id` and `project_status_id`, not `type_id` and `status_id`: those would clash with the `part_type.id` and `project_status.id` indexes.
