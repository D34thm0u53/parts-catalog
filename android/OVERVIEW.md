# Android app overview

A read-only phone app for the parts catalog: search parts, see stock and location, and view project pick lists.

## Where it sits in the repo

```
parts-catalog/
├── server/    SpacetimeDB module (Rust): holds the data
├── web/       Web UI (TypeScript): reads and writes
├── cli/       `parts` command (Rust): reads and writes
├── android/   This app (Kotlin): reads only
└── skill/     Claude Code skill for `parts`
```

## Files

Paths are relative to `android/`. `…` stands for `app/src/main/java/com/d34thm0u53/partscatalog`.

### The code

| File | What it does | Change it when |
|---|---|---|
| `…/MainActivity.kt` | Entry point. Picks light or dark colours and shows the app. | Rarely |
| `…/Ui.kt` | Every screen: part list, part detail, project list, pick list. | Changing anything you see |
| `…/CatalogViewModel.kt` | Holds what's on screen (data, loading, error) and starts refreshes. | Adding app-wide state |
| `…/Repository.kt` | Downloads the tables and saves the offline copy. | Changing how data is fetched |
| `…/Catalog.kt` | Turns rows into parts and projects. Stock rules, search, sorting. | The data model or rules change |
| `…/Value.kt` | Understands values such as `4k7` and `100nF`. | Value matching changes |
| `app/src/test/…/CatalogTest.kt` | Tests for stock, search and values. Runs without a phone. | Alongside `Catalog.kt` or `Value.kt` |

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
SpacetimeDB ──HTTP SELECT──▶ Repository ──▶ Catalog ──▶ CatalogViewModel ──▶ Ui
                                 │  ▲
                                 ▼  │
                            catalog.json (offline copy on the phone)
```

1. On launch, the app shows the saved copy (if any), then downloads a fresh one.
2. `Repository` queries each table listed in `TABLES` (`Catalog.kt`).
3. `Catalog` joins the rows and works out available, reserved, on order and low.
4. The screens redraw when the data changes.

There is no live subscription: it updates on launch, on pull-down and on **Refresh**.

## Reading Kotlin and Compose

- `val` can't be reassigned; `var` can.
- `String?` means the value may be null.
- A function marked `@Composable` draws part of the screen. You describe what it should look like, and it is redrawn when the state it reads changes.
- `suspend` marks a function that can wait (on the network, say) without freezing the screen, like `async` in C# or Rust.

## Common changes

- **Show another field on a part:** add a `Field(...)` line in `PartDetail` (`Ui.kt`). If the column isn't read yet, add it to `Part` in `Catalog.kt` first.
- **Show another table:** add its name to `TABLES`, read it in `Catalog`, then draw it in `Ui.kt`.
- **Change stock or search rules:** change `web/src/` too, so the app and web UI agree.

## Running it

Press **Run** in Android Studio with the phone connected. For command-line builds, see the *Android app* section of the [main README](../README.md).
