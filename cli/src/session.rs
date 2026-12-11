//! A blocking wrapper around the SDK connection: connect, wait for the full subscription, run
//! reducers one at a time and wait for each result.

use std::sync::mpsc;
use std::time::Duration;

use spacetimedb_sdk::DbContext;

use crate::catalog::Catalog;
use crate::config::{load_token, save_token, Settings};
use crate::error::{CliError, Result};
use crate::module_bindings::{DbConnection, ReducerEventContext, RemoteReducers};

const TIMEOUT: Duration = Duration::from_secs(15);

/// The callback passed to a generated `<reducer>_then` method.
pub type ReducerCallback =
    Box<dyn FnOnce(&ReducerEventContext, std::result::Result<std::result::Result<(), String>, spacetimedb_sdk::__codegen::InternalError>) + Send>;

/// An open connection with every table subscribed.
pub struct Session {
    conn: DbConnection,
}

impl Session {
    /// Connects and waits until every table is in the client cache.
    pub fn open(settings: &Settings) -> Result<Self> {
        let token = load_token(&settings.host);
        match connect(settings, token.clone()) {
            Err(Attempt::TokenRejected) => {
                // The stored token isn't valid on this server (e.g. it was reset): start a fresh identity.
                save_token(&settings.host, None);
                connect(settings, None).map_err(Attempt::into_error)
            }
            other => other.map_err(Attempt::into_error),
        }
    }

    /// A fresh snapshot of the client cache (cheap: the catalog is small).
    pub fn catalog(&self) -> Catalog {
        Catalog::from_conn(&self.conn)
    }

    /// This client's identity (fixed by the token saved in the config file).
    pub fn identity(&self) -> spacetimedb_sdk::Identity {
        self.conn.try_identity().expect("identity is known once connected")
    }

    /// This client's role, from the server's `my_access` view.
    pub fn my_access(&self) -> crate::module_bindings::MyAccess {
        use crate::module_bindings::MyAccessTableAccess;
        use spacetimedb_sdk::Table;
        self.conn.db.my_access().iter().next().unwrap_or(crate::module_bindings::MyAccess {
            role: "read-only".into(),
            name: String::new(),
            unclaimed: false,
        })
    }

    /// Identities with write access. The server only sends this list to admins; for everyone
    /// else it is empty.
    pub fn editors(&self) -> Vec<crate::module_bindings::Editor> {
        use crate::module_bindings::EditorListTableAccess;
        use spacetimedb_sdk::Table;
        let mut v: Vec<_> = self.conn.db.editor_list().iter().collect();
        v.sort_by(|a, b| b.admin.cmp(&a.admin).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        v
    }

    /// Runs a reducer and waits for its result. The server's error message becomes the CliError.
    ///
    /// `f` receives the reducers and a callback to hand to the generated `<reducer>_then` method:
    /// `session.call(|r, cb| r.delete_part_then(id, cb))`.
    pub fn call(&self, f: impl FnOnce(&RemoteReducers, ReducerCallback) -> spacetimedb_sdk::Result<()>) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let cb: ReducerCallback = Box::new(move |_, result| {
            let _ = tx.send(result);
        });
        f(&self.conn.reducers, cb).map_err(|e| CliError::new(format!("Could not send request: {e}")))?;
        match rx.recv_timeout(TIMEOUT) {
            Ok(Ok(Ok(()))) => Ok(()),
            Ok(Ok(Err(message))) => Err(CliError::new(message)),
            Ok(Err(internal)) => Err(CliError::new(format!("Server error: {internal}"))),
            Err(_) => Err(CliError::new("Timed out waiting for the server to answer")),
        }
    }

    /// Runs a create reducer and returns the id of the row it inserted. Reducers return nothing,
    /// but the SDK applies the transaction to the cache before the callback runs, so the new row is
    /// the one whose id wasn't there before.
    pub fn create(
        &self,
        ids: impl Fn(&Catalog) -> Vec<u64>,
        f: impl FnOnce(&RemoteReducers, ReducerCallback) -> spacetimedb_sdk::Result<()>,
    ) -> Result<u64> {
        let before: std::collections::HashSet<u64> = ids(&self.catalog()).into_iter().collect();
        self.call(f)?;
        ids(&self.catalog())
            .into_iter()
            .filter(|id| !before.contains(id))
            .max()
            .ok_or_else(|| CliError::new("The row was created but could not be found afterwards"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.conn.disconnect();
    }
}

enum Attempt {
    TokenRejected,
    Failed(String),
}

impl Attempt {
    fn into_error(self) -> CliError {
        match self {
            Self::TokenRejected => CliError::new("The server rejected this client's identity token"),
            Self::Failed(m) => CliError::new(m),
        }
    }
}

fn looks_like_auth_error(message: &str) -> bool {
    let m = message.to_lowercase();
    ["401", "403", "unauthorized", "forbidden", "token"].iter().any(|k| m.contains(k))
}

fn connect(settings: &Settings, token: Option<String>) -> std::result::Result<Session, Attempt> {
    let had_token = token.is_some();
    let target = format!("{} (database \"{}\")", settings.host, settings.database);
    let classify = move |message: String| {
        if had_token && looks_like_auth_error(&message) { Attempt::TokenRejected } else { Attempt::Failed(message) }
    };

    let (tx, rx) = mpsc::channel::<std::result::Result<(), String>>();
    let (on_connect_tx, on_error_tx, on_disconnect_tx) = (tx.clone(), tx.clone(), tx);
    let host = settings.host.clone();
    let stored = token.clone();

    let conn = DbConnection::builder()
        .with_uri(settings.host.as_str())
        .with_database_name(settings.database.as_str())
        .with_token(token)
        .on_connect(move |conn, _identity, new_token| {
            if stored.as_deref() != Some(new_token) {
                save_token(&host, Some(new_token));
            }
            let applied = on_connect_tx.clone();
            conn.subscription_builder()
                .on_applied(move |_| {
                    let _ = applied.send(Ok(()));
                })
                .on_error(move |_, e| {
                    let _ = on_connect_tx.send(Err(format!("Subscription failed: {e}")));
                })
                .subscribe_to_all_tables();
        })
        .on_connect_error({
            let target = target.clone();
            move |_, e| {
                let _ = on_error_tx.send(Err(format!("Cannot connect to {target}: {e}")));
            }
        })
        .on_disconnect({
            let target = target.clone();
            move |_, e| {
                let why = e.map(|e| e.to_string()).unwrap_or_else(|| "connection closed".into());
                let _ = on_disconnect_tx.send(Err(format!("Disconnected from {target}: {why}")));
            }
        })
        .build()
        .map_err(|e| classify(format!("Cannot connect to {target}: {e}")))?;

    conn.run_threaded();
    match rx.recv_timeout(TIMEOUT) {
        Ok(Ok(())) => Ok(Session { conn }),
        Ok(Err(message)) => {
            let _ = conn.disconnect();
            Err(classify(message))
        }
        Err(_) => {
            let _ = conn.disconnect();
            Err(Attempt::Failed(format!("Timed out after {}s connecting to {target}", TIMEOUT.as_secs())))
        }
    }
}
