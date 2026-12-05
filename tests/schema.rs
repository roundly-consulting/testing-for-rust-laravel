//! Tests for the SQLite schema dump compared with the PHP twin's golden.
#![cfg(feature = "schema")]

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::testing::prelude::*;
use serde_json::json;
use testing_for_rust_laravel::schema;

laravel::db::migrations!(fn migrations = "tests/fixtures/schema/database/migrations");

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/schema");

struct SchemaServiceProvider;

impl ServiceProvider for SchemaServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
    }
}

fn create() -> Application {
    testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), SchemaServiceProvider)
        .with_envs([("DB_CONNECTION", "sqlite"), ("DATABASE_URL", "sqlite::memory:")])
        .refresh_database()
        .create()
}

#[laravel::test(app = create)]
async fn it_dumps_the_columns_indexes_and_foreign_keys(_app: Application) -> laravel::Result<()> {
    let dump = schema::dump(&["widgets"]).await?;

    assert_eq!(
        dump["widgets"]["columns"][2],
        json!({
            "name": "status", "type": "varchar", "nullable": false, "default": "'draft'", "auto_increment": false,
        })
    );
    assert_eq!(
        dump["widgets"]["indexes"],
        json!([
            { "name": "primary", "columns": ["id"], "unique": true, "primary": true },
            { "name": "widgets_name_unique", "columns": ["name"], "unique": true, "primary": false },
        ])
    );
    assert_eq!(
        dump["widgets"]["foreign_keys"],
        json!([{
            "columns": ["parent_id"], "foreign_table": "widgets", "foreign_columns": ["id"],
            "on_update": "no action", "on_delete": "set null",
        }])
    );
    assert!(dump.get("gadgets").is_none(), "only the listed tables are dumped");
    Ok(())
}

#[laravel::test(app = create)]
async fn it_matches_the_golden(_app: Application) -> laravel::Result<()> {
    schema::assert_matches_golden(FIXTURE, "schema.sqlite.json", &["widgets"]).await
}

#[laravel::test(app = create)]
#[should_panic(expected = "schema differs from golden drift.sqlite.json")]
async fn it_reports_drift(_app: Application) {
    let _ = schema::assert_matches_golden(FIXTURE, "drift.sqlite.json", &["widgets"]).await;
}

#[tokio::test]
async fn outside_an_application_the_dump_is_an_error_not_a_panic() {
    let error = schema::dump(&["widgets"])
        .await
        .err()
        .unwrap_or_else(|| panic!("dumped"));
    assert!(
        error.to_string().contains("needs a running Laravel Rust application"),
        "{error}"
    );

    let error = schema::assert_matches_golden(FIXTURE, "schema.sqlite.json", &["widgets"])
        .await
        .err()
        .unwrap_or_else(|| panic!("compared"));
    assert!(error.to_string().contains("schema::dump"), "{error}");
}
