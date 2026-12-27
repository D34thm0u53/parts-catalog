---
name: parts-catalog
description: Use the `parts` CLI to query and update the user's hobby electronics parts catalog (what parts they own, how many are available, where each is stored, which projects use them, and what is on order from suppliers). Use it when planning or building an electronics/hardware project: choosing components, writing or checking a BOM, finding out whether the user already has a part, reserving parts for a project, or producing a pick list of where parts are stored. Also when the user asks what parts they have, where something is, or what they've ordered that hasn't arrived.
---

# Parts catalog CLI

`parts` talks to the user's parts catalog (a SpacetimeDB database, also editable in a web UI).
Run `parts --help` or `parts <command> --help` for full details. Add `--json` to any command when you need to parse the output.

## Concepts
- **Part**: one row per distinct part. It has a name, a part number (MPN), an electrical value (`10k`, `100nF`), a package (`0805`, `SOT-23`, `THT`), a type, a manufacturer, a location, `quantity` (units owned, in its `unit`; blank means pieces) and an optional minimum stock. Values match however they are written: `10k` = `10kΩ` = `10000`, and `100n` = `0.1uF`.
- **Type** and **location** are trees, for example `Microcontroller > Dev Board > ESP32 > ESP32-S3` and `Shelf A > Drawer 3 > Bin 12`. Filtering by a node includes everything below it.
- **Project**: has assigned parts, called *usages*. Assigning parts *reserves* them. It does not change the number owned. Once the project is built, `parts project build` *uses up* the reserved units: they are subtracted from the number owned and are no longer reserved.
- **Available** = owned − reserved by any project. A negative number means over-allocated.
- **Order**: parts bought from a *supplier* that haven't all arrived. Units still to arrive are *on order*. They are shown next to the available count but are not counted in it. Receiving an order adds the units to the quantity owned.
- **On order** = units on supplier orders that haven't arrived yet. They are shown next to available, but they are **not** counted as available. `parts order receive` adds arrived units to the quantity owned.
- **References**: id (`12`, or `"#12"` quoted because `#` starts a shell comment) or name. Parts also match by part number, a unique substring, or a unique search hit. Paths look like `"Shelf A/Drawer 3"`. If a reference is ambiguous, the command fails and lists the candidates with ids; re-run using the id. Never guess.

## Planning workflow
1. **Explore what's on hand.** `parts search <terms>` matches any term across name, MPN, description, notes, manufacturer and type, best matches first. Also: `parts type list`, `parts part list --type ESP32 --in-stock`, `parts part show <part>`.
2. **Check a BOM.** Write requirements one per line as `<qty> <part>`, with optional ` -- note`. For passives, give the value and package, e.g. `4 10k 0805`. Then run `parts check --file bom.txt` (or pass lines as arguments, or `-f -` for stdin). A BOM CSV exported from KiCad, EasyEDA or JLCPCB also works as the file. Rows are matched by part number, then value + package, then value; DNP rows are skipped; designators become notes.
   - Each line is reported as `ok`, `short` (with shortfall), `ambiguous` (with candidates) or `missing` (with similar parts).
   - Check `matched_by`/`[partial match]`: a loose match may not be the part you meant. Pin it with `#id` in the BOM.
   - Exit code 2 means something is not available. Tell the user what's short or missing; don't silently substitute parts. `parts shortages` lists everything to buy across projects.
   - A short line may show `SHORT n (m on order)`. The JSON has `on_order`. If m ≥ n, tell the user the shortfall is covered once that order arrives (`parts part show <part>` lists the orders and their expected dates).
3. **Create the project** (if it doesn't exist): `parts project add -n "<name>" -d "<description>" [--url <repo>]`. Check `parts project list` first.
4. **Mark parts as used**: `parts usage set "<project>" --file bom.txt`.
   - `set` is idempotent: it sets exact quantities and is safe to re-run after editing the BOM.
   - `--prune` also removes parts that are no longer in the list.
   - `usage add` increments instead. `usage remove <project> <part>` unassigns.
   - All references are resolved before anything changes, so a bad line aborts the whole batch.
5. **Pick list**: `parts where --project "<project>"` groups the project's parts that are still to be picked by storage location, with the quantity needed.
6. **After the build**: when the user says the project (or part of it) is built, run `parts project build "<project>" [<part> -q N]`. `parts project unbuild` undoes it.

Re-check an existing project with `parts check --file bom.txt --project "<project>"`. Units already assigned to that project count as available to it.

## Other commands
- `parts where [<part>...] [--location L] [--search T]`: where parts are stored. `parts location show <loc>` lists everything in a location.
- `parts project show <project>`: the project's parts with owned/available/location. A `!` marks over-allocated parts.
- `parts order list [--all]` lists open orders and what is still to arrive. `parts order show <order>` shows an order's lines. Orders are referenced by id (`"#7"`) or by order number.
- `parts order add --supplier S [--ref R] [--expected YYYY-MM-DD] "<qty> <part>"... | --file bom.txt`, `parts order line add|set|remove`, `parts order receive <order> [<part> [qty]]`, `parts order unreceive`, `parts order cancel`, `parts supplier list|add|edit|delete`.
- To order a part the catalog doesn't have yet, create it first with quantity 0: `parts part add -n ... -t ... -q 0`.
- `parts order list|show|add|edit|receive|unreceive|cancel|delete` and `parts order line add|set|remove`: supplier orders. `parts order add --supplier Mouser --ref <order no> "10 2N2222"` takes the same line format as `check`. A part must exist before you can order it, so add new parts with `-q 0`. `parts supplier list|add|edit|delete`.
- `parts shortages`: what to buy, meaning project shortfalls plus parts below their minimum, with the last supplier, SKU and price. `--supplier S --create-order` turns it into an order. Only create orders when the user asks.
- `parts part history <part>`: every change to the quantity owned. `parts part adjust <part> -2 --note "why"` records a reason.
- `parts import <csv> [--dry-run] [--create-missing]` bulk-adds or updates parts from a spreadsheet. `parts export [--format csv]` writes a backup. Run `--dry-run` first and only import when the user asks.
- `parts part add|edit|adjust|delete` (`--value`, `--package`, `--unit`, `--min` on add/edit), `parts location|type|manufacturer|status add|edit|delete`, `parts config`, `parts access` (identity and who can write).

## Rules
- Reading is always fine. You may create projects and set or modify usages for the project you are working on.
- If a BOM is short, say how much is already on order (`parts part show` / `parts order list`) before suggesting a purchase. Only create or receive orders when the user asks.
- Only change what the user owns (`part add/edit/adjust`), lookups (types, locations, manufacturers, statuses, suppliers), orders (create, receive, cancel, edit), or other projects when the user asks.
- Never delete anything (`delete` needs `--yes`) without the user's explicit go-ahead.
- Reading needs no permission, but changes need write access. If a change fails with "Read-only access", don't retry: run `parts access` to get this machine's identity and ask the user to grant it (`parts access add <identity>` on an admin machine, or Settings › Access in the web UI).
- If `parts` reports a connection error, tell the user. The server and database are set with `parts config` or `PARTS_CATALOG_HOST`/`PARTS_CATALOG_DB`.
- If `parts` isn't installed (command not found), tell the user rather than working around it. It's built from the parts-catalog repo with `cargo install --path cli`.
