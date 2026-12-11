//! Starter data, inserted by `init` only into empty tables. Everything is editable afterwards.

use spacetimedb::{ReducerContext, Table};

use crate::reducers::part_type::insert_part_type;
use crate::reducers::project_status::insert_project_status;
use crate::tables::{part_type, project_status};

/// A type and its sub-types.
struct Node(&'static str, &'static [Node]);

const TYPES: &[Node] = &[
    Node("Microcontroller", &[
        Node("Dev Board", &[
            Node("ESP32", &[
                Node("ESP32 (original)", &[]),
                Node("ESP32-C3", &[]),
                Node("ESP32-C5", &[]),
                Node("ESP32-C6", &[]),
                Node("ESP32-S3", &[]),
            ]),
            Node("Arduino", &[]),
        ]),
    ]),
    Node("Semiconductor", &[
        Node("Transistor", &[
            Node("BJT NPN", &[]),
            Node("BJT PNP", &[]),
            Node("MOSFET N-Channel", &[]),
            Node("MOSFET P-Channel", &[]),
        ]),
        Node("Diode", &[
            Node("Rectifier", &[]),
            Node("Signal", &[]),
            Node("Zener", &[]),
            Node("Schottky", &[]),
            Node("LED", &[]),
        ]),
        Node("IC", &[]),
    ]),
    Node("Passive", &[
        Node("Resistor", &[]),
        Node("Capacitor", &[]),
        Node("Inductor", &[]),
        Node("Crystal & Oscillator", &[]),
        Node("Fuse", &[]),
    ]),
    Node("Connector", &[Node("Header", &[]), Node("JST", &[]), Node("Terminal Block", &[]), Node("USB", &[])]),
    Node("Electromechanical", &[
        Node("Motor", &[Node("DC", &[]), Node("Stepper", &[]), Node("Servo", &[])]),
        Node("Relay", &[]),
        Node("Switch", &[]),
    ]),
    Node("Module", &[
        Node("Sensor", &[]),
        Node("Display", &[]),
        Node("Power", &[]),
        Node("Communication", &[]),
    ]),
    Node("Power", &[Node("Battery", &[]), Node("Battery Holder", &[])]),
    Node("Wire & Cable", &[]),
    Node("Hardware", &[Node("Screw & Nut", &[]), Node("Standoff", &[]), Node("Enclosure", &[])]),
    Node("Consumable", &[Node("Solder", &[]), Node("Heat Shrink", &[])]),
];

const STATUSES: &[&str] = &["Planned", "Active", "Complete", "Archived"];

fn insert_nodes(ctx: &ReducerContext, nodes: &[Node], parent_id: u64) -> Result<(), String> {
    for (i, Node(name, children)) in nodes.iter().enumerate() {
        let id = insert_part_type(ctx, name, parent_id, "", i as i32)?;
        insert_nodes(ctx, children, id)?;
    }
    Ok(())
}

pub fn seed(ctx: &ReducerContext) -> Result<(), String> {
    if ctx.db.part_type().count() == 0 {
        insert_nodes(ctx, TYPES, 0)?;
        log::info!("Seeded starter part types");
    }
    if ctx.db.project_status().count() == 0 {
        for (i, name) in STATUSES.iter().enumerate() {
            insert_project_status(ctx, name, i as i32)?;
        }
        log::info!("Seeded project statuses");
    }
    Ok(())
}
