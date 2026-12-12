use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("registration_snapshots", |table| {
            table.id();
            table.string("domain");
            table.json("fields");
            table.json("rdap");
            table.timestamp("captured_at");

            table.index(["domain", "id"]);
        })
        .await
}
