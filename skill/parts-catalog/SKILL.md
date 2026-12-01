---
name: parts-catalog
description: Use the `parts` CLI to query and update the user's hobby electronics parts catalog (what parts they own, how many are available, where each is stored, and which projects use them). Use it when planning or building an electronics/hardware project: choosing components, writing or checking a BOM, finding out whether the user already has a part, reserving parts for a project, or producing a pick list of where parts are stored. Also when the user asks what parts they have or where something is.
---

# Parts catalog CLI

`parts` talks to the user's parts catalog (a SpacetimeDB database, also editable in a web UI).
Run `parts --help` or `parts <command> --help` for full details. Add `--json` to any command when you need to parse the output.

## Concepts
- **Part**: one row per distinct part. It has a name, a part number (MPN), a type, a manufacturer, a location, and `quantity` (units owned).
- **Type** and **location** are trees, for example `Microcontroller > Dev Board > ESP32 > ESP32-S3` and `Shelf A > Drawer 3 > Bin 12`. Filtering by a node includes everything below it.
- **Project**: has assigned parts, called *usages*. Assigning parts reserves them. It does not change the number owned.
- **Available** = owned − assigned to any project. A negative number means over-allocated.
- **References**: id (`12`, or `"#12"` quoted because `#` starts a shell comment) or name. Parts also match by part number, a unique substring, or a unique search hit. Paths look like `"Shelf A/Drawer 3"`. If a reference is ambiguous, the command fails and lists the candidates with ids; re-run using the id. Never guess.

## Planning workflow
1. **Explore what's on hand.** `parts search <terms>` matches all terms across name, MPN, description, notes, manufacturer and type. Also: `parts type list`, `parts part list --type ESP32 --in-stock`, `parts part show <part>`.
2. **Check a BOM.** Write requirements one per line as `<qty> <part>`, with optional ` -- note`. Then run `parts check --file bom.txt` (or pass lines as arguments, or `-f -` for stdin).
   - Each line is reported as `ok`, `short` (with shortfall), `ambiguous` (with candidates) or `missing` (with similar parts).
   - Check `matched_by`/`[partial match]`: a loose match may not be the part you meant. Pin it with `#id` in the BOM.
   - Exit code 2 means something is not available. Tell the user what's short or missing; don't silently substitute parts.
3. **Create the project** (if it doesn't exist): `parts project add -n "<name>" -d "<description>" [--url <repo>]`. Check `parts project list` first.
4. **Mark parts as used**: `parts usage set "<project>" --file bom.txt`.
   - `set` is idempotent: it sets exact quantities and is safe to re-run after editing the BOM.
   - `--prune` also removes parts that are no longer in the list.
   - `usage add` increments instead. `usage remove <project> <part>` unassigns.
   - All references are resolved before anything changes, so a bad line aborts the whole batch.
5. **Pick list**: `parts where --project "<project>"` groups the project's parts by storage location, with the quantity needed.

Re-check an existing project with `parts check --file bom.txt --project "<project>"`. Units already assigned to that project count as available to it.

## Other commands
- `parts where [<part>...] [--location L] [--search T]`: where parts are stored. `parts location show <loc>` lists everything in a location.
- `parts project show <project>`: the project's parts with owned/available/location. A `!` marks over-allocated parts.
- `parts part add|edit|adjust|delete`, `parts location|type|manufacturer|status add|edit|delete`, `parts config`.

## Rules
- Reading is always fine. You may create projects and set or modify usages for the project you are working on.
- Only change what the user owns (`part add/edit/adjust`), lookups (types, locations, manufacturers, statuses), or other projects when the user asks.
- Never delete anything (`delete` needs `--yes`) without the user's explicit go-ahead.
- If `parts` reports a connection error, tell the user. The server and database are set with `parts config` or `PARTS_CATALOG_HOST`/`PARTS_CATALOG_DB`.
- If `parts` isn't installed (command not found), tell the user rather than working around it. It's built from the parts-catalog repo with `cargo install --path cli`.
