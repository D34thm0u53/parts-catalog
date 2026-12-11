//! `parts`: command-line client for the parts catalog.

mod catalog;
mod commands;
mod config;
mod error;
mod json;
#[allow(clippy::all, unused)]
mod module_bindings;
mod output;
mod requirements;
mod resolve;
mod search;
mod value;
mod session;

use clap::{Parser, Subcommand};

use commands::access::{AccessCmd, ACCESS_HELP};
use commands::check::{CheckArgs, CHECK_HELP};
use commands::config_cmd::ConfigCmd;
use commands::lookups::{Kind, ManufacturerCmd, StatusCmd, SupplierCmd, TreeCmd};
use commands::orders::{OrderCmd, ORDER_HELP};
use commands::parts::{PartCmd, SearchArgs};
use commands::projects::ProjectCmd;
use commands::shortages::{ShortagesArgs, SHORTAGES_HELP};
use commands::transfer::{ExportArgs, ImportArgs, EXPORT_HELP, IMPORT_HELP};
use commands::usage::UsageCmd;
use commands::where_::{WhereArgs, WHERE_HELP};
use commands::Ctx;
use error::Result;
use session::Session;

const ABOUT: &str = "Command-line client for the parts catalog: hobby electronics parts, where they are stored, and which projects use them.";

const AFTER_HELP: &str = "\
Referring to things:
  Anything can be referred to by id (12, or \"#12\" quoted) or by name. Parts also match by part
  number, a unique substring, or a unique search hit. Types and locations accept paths like
  \"Shelf A/Drawer 3\" (or \"Shelf A > Drawer 3\"); a trailing part of the path is enough if unique.
  If a reference matches several things, the command fails and lists them with their ids.

Quantities:
  Owned = units you have. Used = units assigned to projects. Available = owned - used
  (negative = over-allocated). Assigning parts to a project does not change \"owned\".

Typical planning flow:
  parts search esp32                                what do we have?
  parts check --file bom.txt                        is everything on the list available?
  parts project add -n \"Weather station\"
  parts usage set \"Weather station\" --file bom.txt  mark the parts as used by the project
  parts where --project \"Weather station\"           pick list grouped by storage location

Output and exit codes:
  Add --json to any command for structured output. Errors go to stderr with exit code 1;
  `parts check` exits 2 when something is short or not found. Deletes need --yes.

Access:
  Anyone can read. Changes need write access (`parts access` shows whether you have it).

Settings: --host/--db, then PARTS_CATALOG_HOST/PARTS_CATALOG_DB, then `parts config set`.";

#[derive(Parser)]
#[command(name = "parts", version, about = ABOUT, after_help = AFTER_HELP, max_term_width = 110)]
struct Cli {
    /// Machine-readable JSON output
    #[arg(long, global = true)]
    json: bool,
    /// Server URL (overrides PARTS_CATALOG_HOST and the config file)
    #[arg(long, global = true, value_name = "URL")]
    host: Option<String>,
    /// Database name (overrides PARTS_CATALOG_DB and the config file)
    #[arg(long, global = true, value_name = "NAME")]
    db: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Find parts: every term must appear in the name, part number, value, package, description, notes, manufacturer or type
    #[command(after_help = "Matching is case-insensitive and order-independent, so \"esp32 s3\" also finds parts whose\ntype is \"... > ESP32 > ESP32-S3\". A value term also matches the same value written differently\n(\"4k7\" finds a part whose value is 4.7kΩ). Results with more terms in the name or part number come first.\n\nExamples:\n  parts search esp32\n  parts search mosfet n-channel --in-stock\n  parts search 10k 0805 --location \"Shelf A\"")]
    Search(SearchArgs),
    /// Check whether the catalog has everything on a parts list (exit code 2 if not)
    #[command(after_help = CHECK_HELP)]
    Check(CheckArgs),
    /// Show where parts are stored, grouped by location (with --project: a pick list)
    #[command(after_help = WHERE_HELP)]
    Where(WhereArgs),
    /// What to buy: parts short for projects or below their minimum (optionally as a new order)
    #[command(alias = "shopping", after_help = SHORTAGES_HELP)]
    Shortages(ShortagesArgs),
    /// Write the whole catalog to JSON (backup) or the parts to CSV
    #[command(after_help = EXPORT_HELP)]
    Export(ExportArgs),
    /// Add or update parts from a CSV file (e.g. an existing spreadsheet)
    #[command(after_help = IMPORT_HELP)]
    Import(ImportArgs),
    /// Parts: list, show, add, edit, adjust quantity, history, delete
    #[command(alias = "parts")]
    Part {
        #[command(subcommand)]
        cmd: Option<PartCmd>,
    },
    /// Projects: list, show (with parts), add, edit, build, delete
    #[command(alias = "projects")]
    Project {
        #[command(subcommand)]
        cmd: Option<ProjectCmd>,
    },
    /// Part assignments: mark parts as used by a project (list, add, set, remove)
    #[command(aliases = ["use", "usages"])]
    Usage {
        #[command(subcommand)]
        cmd: Option<UsageCmd>,
    },
    /// Supplier orders: parts bought but not yet arrived (list, show, add, receive, ...)
    #[command(aliases = ["orders", "po"], after_help = ORDER_HELP)]
    Order {
        #[command(subcommand)]
        cmd: Option<OrderCmd>,
    },
    /// Suppliers you order from (list, add, edit, delete)
    #[command(alias = "suppliers")]
    Supplier {
        #[command(subcommand)]
        cmd: Option<SupplierCmd>,
    },
    /// Storage locations, a tree like Shelf A > Drawer 3 > Bin 12
    #[command(aliases = ["locations", "loc"])]
    Location {
        #[command(subcommand)]
        cmd: Option<TreeCmd>,
    },
    /// Part types, a tree like Microcontroller > Dev Board > ESP32 > ESP32-S3
    #[command(alias = "types")]
    Type {
        #[command(subcommand)]
        cmd: Option<TreeCmd>,
    },
    /// Manufacturers (list, add, edit, delete)
    #[command(aliases = ["manufacturers", "mfr"])]
    Manufacturer {
        #[command(subcommand)]
        cmd: Option<ManufacturerCmd>,
    },
    /// Project statuses (list, add, edit, delete)
    #[command(alias = "statuses")]
    Status {
        #[command(subcommand)]
        cmd: Option<StatusCmd>,
    },
    /// Who can change the catalog: your identity, editors, granting write access
    #[command(aliases = ["whoami", "editors"], after_help = ACCESS_HELP)]
    Access {
        #[command(subcommand)]
        cmd: Option<AccessCmd>,
    },
    /// Which server and database to use (show, set, unset)
    Config {
        #[command(subcommand)]
        cmd: Option<ConfigCmd>,
    },
}

fn run(cli: Cli) -> Result<i32> {
    let settings = config::resolve_settings(cli.host, cli.db)?;
    if let Command::Config { cmd } = cli.command {
        return commands::config_cmd::run(cli.json, &settings, cmd);
    }
    let ctx = Ctx { json: cli.json, s: Session::open(&settings)? };
    match cli.command {
        Command::Search(a) => commands::parts::search(&ctx, a),
        Command::Check(a) => commands::check::run(&ctx, a),
        Command::Where(a) => commands::where_::run(&ctx, a),
        Command::Shortages(a) => commands::shortages::run(&ctx, a),
        Command::Export(a) => commands::transfer::export(&ctx, a),
        Command::Import(a) => commands::transfer::import(&ctx, a),
        Command::Part { cmd } => commands::parts::run(&ctx, cmd),
        Command::Project { cmd } => commands::projects::run(&ctx, cmd),
        Command::Usage { cmd } => commands::usage::run(&ctx, cmd),
        Command::Order { cmd } => commands::orders::run(&ctx, cmd),
        Command::Supplier { cmd } => commands::lookups::run_supplier(&ctx, cmd),
        Command::Location { cmd } => commands::lookups::run_tree(&ctx, Kind::Location, cmd),
        Command::Type { cmd } => commands::lookups::run_tree(&ctx, Kind::Type, cmd),
        Command::Manufacturer { cmd } => commands::lookups::run_manufacturer(&ctx, cmd),
        Command::Status { cmd } => commands::lookups::run_status(&ctx, cmd),
        Command::Access { cmd } => commands::access::run(&ctx, cmd),
        Command::Config { .. } => unreachable!("handled above"),
    }
}

fn main() {
    // Exit code 2 is reserved for `check` ("not everything available"), so usage errors use 1.
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            std::process::exit(if e.use_stderr() { 1 } else { 0 });
        }
    };
    let code = match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            e.code
        }
    };
    std::process::exit(code);
}
