//! Tests for the package test application.

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::testing::prelude::*;

struct Greeting(&'static str);

struct DemoServiceProvider;

impl ServiceProvider for DemoServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.instance(Greeting("hello from the package"));
        app.routing().web(|route| {
            route.get("/demo", async |greeting: Inject<Greeting>| greeting.0);
        });
    }
}

fn create() -> Application {
    testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), DemoServiceProvider).create()
}

#[laravel::test(app = create)]
async fn the_provider_is_registered(app: Application) {
    app.get("/demo").await.assert_ok().assert_see("hello from the package");
}
