use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("public_lookups", |table| {
            table.id();
            table.string("domain").unique();
            table.timestamp("looked_up_at").index();
        })
        .await
}
