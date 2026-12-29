// `sqlx::migrate!` embeds the migrations at compile time, but Cargo only
// rebuilds when Rust sources change. Without this a new migration file alone
// leaves the old binary in place, and the server starts without it.
//
// The brand comes from `brand.json` beside this directory, the same file the
// frontend reads, so a rename is one line there. It reaches the code as
// `BRAND_*` variables (`crate::brand`), which also work inside `concat!`.
fn main() {
    println!("cargo:rerun-if-changed=migrations");

    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let path = dir.join("..").join("brand.json");
    println!("cargo:rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is needed to build: {e}", path.display()));
    let brand: serde_json::Value = serde_json::from_str(&text).expect("brand.json is not JSON");
    for (key, var) in [
        ("name", "BRAND_NAME"),
        ("slug", "BRAND_SLUG"),
        ("organisation", "BRAND_ORGANISATION"),
        ("tagline", "BRAND_TAGLINE"),
        ("front", "BRAND_FRONT"),
        ("description", "BRAND_DESCRIPTION"),
        ("repository", "BRAND_REPOSITORY"),
    ] {
        let value = brand[key]
            .as_str()
            .unwrap_or_else(|| panic!("brand.json has no \"{key}\""));
        println!("cargo:rustc-env={var}={value}");
    }
}
