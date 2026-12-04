use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("widgets", |table| {
            table.id();
            table.string("name").length(64);
            table.string("status").length(16).default("draft");
            table.foreign_id("parent_id").nullable().references("widgets").null_on_delete();
            table.timestamps();
            table.unique(["name"]).name("widgets_name_unique");
        })
        .await?;
    tx.schema()
        .create("gadgets", |table| {
            table.id();
        })
        .await
}
