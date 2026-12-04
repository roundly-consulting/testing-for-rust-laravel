//! A test application for a package.
//!
//! ```ignore
//! use laravel::testing::prelude::*;
//!
//! fn create() -> Application {
//!     testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), CommentsServiceProvider).create()
//! }
//!
//! #[laravel::test(app = create)]
//! async fn it_boots(app: Application) {
//!     app.get("/comments").await.assert_ok();
//! }
//! ```

use laravel::Application;
use laravel::foundation::{ApplicationBuilder, ServiceProvider};

/// An application in the `testing` environment, based in `manifest_dir`, with `provider`
/// registered.
///
/// Chain `.refresh_database()`, `.with_envs(..)`, `.with_routing(..)` and friends before
/// `.create()`.
pub fn configure<P>(manifest_dir: &str, provider: P) -> ApplicationBuilder
where
    P: ServiceProvider + 'static,
{
    Application::configure()
        .for_testing(manifest_dir)
        .with_providers(|providers| {
            providers.add(provider);
        })
}
