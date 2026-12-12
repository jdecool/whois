fn main() {
    // The `migrations!` macro embeds this directory, but Cargo doesn't notice added or deleted files.
    println!("cargo::rerun-if-changed=database/migrations");
}
