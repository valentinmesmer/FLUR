// SPDX-License-Identifier: MIT

//! Re-embeds the core migrations whenever the directory changes
//! (`sqlx::migrate!` does not track new files on its own).

fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
