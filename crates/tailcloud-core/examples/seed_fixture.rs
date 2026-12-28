//! Seeds a local store with one Shared Folder for the desktop smoke test.
//!
//! Usage: `cargo run -p tailcloud-core --example seed_fixture -- <store-path>`

use std::path::PathBuf;

use tailcloud_core::store::{SharedFolder, Store};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::args()
        .nth(1)
        .ok_or("usage: seed_fixture <store-path>")?;
    let store = Store::open(&PathBuf::from(db_path))?;
    store.set_onboarding_completed(true)?;
    store.insert_shared_folder(&SharedFolder {
        share_name: "documents".to_string(),
        name: "Documents".to_string(),
        path: "/home/user/Documents".to_string(),
    })?;
    Ok(())
}
