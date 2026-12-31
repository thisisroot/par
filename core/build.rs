use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=devtools-frontend.lock.json");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let lock_path = manifest_dir.join("devtools-frontend.lock.json");
    let lock_text = std::fs::read_to_string(&lock_path)
        .expect("core/devtools-frontend.lock.json missing");

    // Extract revision and sha256 without adding serde to build-dependencies
    let extract = |key: &str| -> String {
        let needle = format!("\"{key}\"");
        let after = lock_text
            .split(&needle)
            .nth(1)
            .and_then(|s| s.split(':').nth(1))
            .unwrap_or("");
        after
            .trim()
            .trim_start_matches('"')
            .split('"')
            .next()
            .unwrap_or("")
            .to_string()
    };
    let rev = extract("revision");
    let expected_sha = extract("sha256");

    let cache_dir = manifest_dir.join(".devtools-cache");
    let stripped_zip = cache_dir.join(format!("devtools-frontend-stripped-{rev}.zip"));
    let marker = cache_dir.join(format!("devtools-frontend-stripped-{rev}.sha256"));
    println!("cargo:rerun-if-changed={}", stripped_zip.display());
    println!("cargo:rerun-if-changed={}", marker.display());

    let profile = std::env::var("PROFILE").unwrap_or_default();
    let has_verified = stripped_zip.exists()
        && marker.exists()
        && std::fs::read_to_string(&marker)
            .map(|s| s.trim().eq_ignore_ascii_case(&expected_sha))
            .unwrap_or(false);

    let bundle_rs = out_dir.join("devtools_bundle.rs");
    if has_verified {
        let abs = stripped_zip.canonicalize().unwrap_or(stripped_zip);
        let escaped = abs.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            &bundle_rs,
            format!(
                "pub const DEVTOOLS_REVISION: &str = \"{rev}\";\n\
                 pub const DEVTOOLS_SHA256: &str = \"{expected_sha}\";\n\
                 pub const DEVTOOLS_BUNDLE_ZIP: &[u8] = include_bytes!(\"{escaped}\");\n"
            ),
        )
        .unwrap();
    } else if profile == "release" {
        panic!(
            "Verified DevTools frontend bundle missing or SHA-256 mismatch for rev {rev}. \
             Run `npm run prepare:devtools` first."
        );
    } else {
        std::fs::write(
            &bundle_rs,
            format!(
                "pub const DEVTOOLS_REVISION: &str = \"{rev}\";\n\
                 pub const DEVTOOLS_SHA256: &str = \"{expected_sha}\";\n\
                 pub const DEVTOOLS_BUNDLE_ZIP: &[u8] = &[];\n"
            ),
        )
        .unwrap();
    }

    tauri_build::build()
}
