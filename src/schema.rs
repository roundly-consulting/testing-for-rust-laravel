//! The SQLite schema of a package's tables, compared with the golden generated from the PHP
//! twin's migrations (`tests/goldens/contract/schema.sqlite.json`, copied by `./parity.sh`).
//!
//! The dump is `{table: {columns, indexes, foreign_keys}}`: columns in table order with their
//! SQLite type, nullability, raw default and auto-increment flag; indexes sorted by name;
//! foreign keys sorted by their columns, with lowercase referential actions. The PHP side builds
//! the same shape from `Schema::getColumns()`, `getIndexes()` and `getForeignKeys()`.
//!
//! Enable the `schema` feature and run it inside a migrated test application:
//!
//! ```ignore
//! #[laravel::test(app = create)]
//! async fn the_schema_matches_the_php_twin(_app: Application) -> laravel::Result<()> {
//!     testing_for_rust_laravel::schema::assert_matches_golden(
//!         env!("CARGO_MANIFEST_DIR"),
//!         "contract/schema.sqlite.json",
//!         &["comments"],
//!     )
//!     .await
//! }
//! ```

use laravel::db;
use laravel::db::schema::ReferentialAction;
use serde_json::{Map, Value, json};

use crate::goldens;

/// Dumps `tables` from the default connection.
///
/// # Errors
///
/// Returns an error outside a running application (never a panic), when there is no default
/// connection, or when an inspection query fails.
pub async fn dump(tables: &[&str]) -> laravel::Result<Value> {
    if laravel::context::Context::current().is_none() {
        return Err(laravel::Error::msg(
            "`testing_for_rust_laravel::schema::dump` needs a running Laravel Rust application: call it from a `#[laravel::test(app = ..)]` test.",
        ));
    }
    let connection = db::default_connection()?;
    let mut dump = Map::new();

    for table in tables {
        let columns = connection.schema().columns(*table).await?;
        let mut indexes = connection.schema().indexes(*table).await?;
        indexes.sort_by(|left, right| left.name.cmp(&right.name));
        let mut foreign_keys = connection.schema().foreign_keys(*table).await?;
        foreign_keys.sort_by_key(|key| key.columns.join(","));

        dump.insert(
            (*table).to_owned(),
            json!({
                "columns": columns.iter().map(|column| json!({
                    "name": column.name,
                    "type": column.type_name.to_lowercase(),
                    "nullable": column.nullable,
                    "default": column.default,
                    "auto_increment": column.auto_increment,
                })).collect::<Vec<_>>(),
                "indexes": indexes.iter().map(|index| json!({
                    "name": index.name,
                    "columns": index.columns,
                    "unique": index.unique,
                    "primary": index.primary,
                })).collect::<Vec<_>>(),
                "foreign_keys": foreign_keys.iter().map(|key| json!({
                    "columns": key.columns,
                    "foreign_table": key.foreign_table,
                    "foreign_columns": key.foreign_columns,
                    "on_update": action(key.on_update),
                    "on_delete": action(key.on_delete),
                })).collect::<Vec<_>>(),
            }),
        );
    }

    Ok(Value::Object(dump))
}

/// Asserts that `tables` match the JSON golden `name` (relative to `tests/goldens`).
///
/// # Errors
///
/// Returns an error when the schema can't be inspected, as outside a running application.
///
/// # Panics
///
/// Panics with both schemas when they differ, or when the golden can't be read.
#[track_caller]
pub fn assert_matches_golden<'a>(
    manifest_dir: &'a str,
    name: &'a str,
    tables: &'a [&'a str],
) -> impl Future<Output = laravel::Result<()>> + 'a {
    let caller = std::panic::Location::caller();
    async move {
        let actual = dump(tables).await?;
        let expected = goldens::json(manifest_dir, name);
        if expected != actual {
            let expected = serde_json::to_string_pretty(&expected).unwrap_or_default();
            let actual = serde_json::to_string_pretty(&actual).unwrap_or_default();
            panic!(
                "schema differs from golden {name} (asserted at {caller})\n--- golden\n{expected}\n--- actual\n{actual}"
            );
        }
        Ok(())
    }
}

fn action(action: ReferentialAction) -> &'static str {
    match action {
        ReferentialAction::Cascade => "cascade",
        ReferentialAction::Restrict => "restrict",
        ReferentialAction::SetNull => "set null",
        ReferentialAction::SetDefault => "set default",
        ReferentialAction::NoAction => "no action",
    }
}
