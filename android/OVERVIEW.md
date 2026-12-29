# Android app overview

A phone app for the parts catalog, with the same features as the web UI.

## Where it sits in the repo

```
parts-catalog/
├── server/    SpacetimeDB module (Rust): holds the data
├── web/       Web UI (TypeScript): reads and writes
├── cli/       `parts` command (Rust): reads and writes
├── android/   This app (Kotlin): reads and writes
└── skill/     Claude Code skill for `parts`
```

## Files

Paths are relative to `android/`. `…` stands for `app/src/main/java/com/d34thm0u53/partscatalog`.

### The code

| File | What it does | Change it when |
|---|---|---|
| `…/MainActivity.kt` | Entry point. Picks light or dark colours. | Rarely |
| `…/Ui.kt` | The frame: top bar, tabs, back stack, which screen shows. | Adding a screen |
| `…/Components.kt` | Shared controls: rows, fields, pickers, dialogs. | Changing how forms look |
| `…/Parts.kt` | Part list, part page, part form, CSV export. | Parts features |
| `…/Projects.kt` | Project list, pick list, building, assignments. | Project features |
| `…/BomUi.kt` | The BOM check and import panel. | BOM screen |
| `…/Orders.kt` | Orders, order lines, receiving, shopping list. | Order features |
| `…/More.kt` | Types, locations, other lookups, settings, access. | Those pages |
| `…/CatalogViewModel.kt` | App state: settings, loading, saving, errors. | Adding app-wide state |
| `…/Api.kt` | HTTP calls: queries, reducer calls, new identity. | How the server is reached |
| `…/Repository.kt` | Downloads the tables and saves the offline copy. | How data is cached |
| `…/Catalog.kt` | Rows into objects. Stock rules, search, sorting. | The data model or rules change |
| `…/Bom.kt` | Reads a BOM and matches it to parts. | BOM rules |
| `…/Value.kt` | Understands values such as `4k7` and `100nF`. | Value matching |
| `app/src/test/…` | Tests. `LiveServerTest` needs a local server; the rest don't. | Alongside the code above |

### Setup and build

| File | What it does |
|---|---|
| `app/build.gradle.kts` | App settings: version, Android versions, libraries, server address. |
| `build.gradle.kts` | Versions of the build plugins. |
| `settings.gradle.kts` | Project name and where libraries are downloaded from. |
| `gradle.properties` | Build options, such as memory. |
| `gradlew`, `gradle/wrapper/` | Downloads and runs the right Gradle version. |
| `app/src/main/AndroidManifest.xml` | Tells Android the app's name, icon and permissions (internet only). |
| `app/src/main/res/drawable/ic_launcher.xml` | The app icon. |
| `local.properties` | Path to your Android SDK. Specific to this machine, not in git. |

`build/` folders are generated output. They're safe to delete.

## How data flows

```
          ┌──HTTP SELECT──▶ Repository ──▶ Catalog ──▶ CatalogViewModel ──▶ screens
SpacetimeDB                    │  ▲                          │
          ▲                    ▼  │                          │
          │              offline copy on the phone           │
          └────────────── reducer calls (changes) ◀──────────┘
```

1. On launch, the app shows the saved copy (if any), then downloads a fresh one.
2. `Repository` queries each table listed in `TABLES` (`Catalog.kt`).
3. `Catalog` joins the rows and works out available, reserved, on order and low.
4. A change calls a reducer on the server (`model.write { it.call(...) }`), then reloads.
5. The server checks every change. If it refuses, its message is shown.

There is no live subscription: it reloads on launch, after a change, on pull-down and on **Refresh**.

## Reading Kotlin and Compose

- `val` can't be reassigned; `var` can.
- `String?` means the value may be null.
- A function marked `@Composable` draws part of the screen. You describe what it should look like, and it is redrawn when the state it reads changes.
- `suspend` marks a function that can wait (on the network, say) without freezing the screen, like `async` in C# or Rust.

## Common changes

- **Show another field on a part:** add a `Field(...)` line in `PartScreen` (`Parts.kt`). If the column isn't read yet, add it to `Part` in `Catalog.kt` first.
- **Add a field to a form:** add the state and a `TextInput` in the form, and pass it to the reducer in the order the server declares its arguments.
- **A server reducer changes:** update the matching `call(...)` and `LiveServerTest`.
- **Change stock, search or BOM rules:** change `web/src/` too, so the app and web UI agree.

## Running it

Press **Run** in Android Studio with the phone connected. For command-line builds, see the *Android app* section of the [main README](../README.md).
