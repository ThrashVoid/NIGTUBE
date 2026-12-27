#[path = "src/brand_pixels.rs"]
mod brand_pixels;
#[path = "src/oauth_config.rs"]
mod oauth_config;
fn embed_oauth_client() {
    println!("cargo:rerun-if-changed=oauth-client.json");
    println!("cargo:rustc-check-cfg=cfg(google_oauth)");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let found = std::fs::read_to_string("oauth-client.json").ok().and_then(|text| oauth_config::plausible(&text));
    match found {
        Some((id, secret)) => {
            let canonical = format!("{{\"client_id\":{},\"client_secret\":{}}}", serde_json::json!(id), serde_json::json!(secret));
            std::fs::write(out.join("oauth-client.json"), canonical).unwrap();
            println!("cargo:rustc-cfg=google_oauth");
        }
        None => println!("cargo:warning=oauth-client.json is missing or not a real Desktop OAuth client: Google sign-in is disabled in this build"),
    }
}
fn main() {
    embed_oauth_client();
    // Release builds set SKEWPLAY_BUILD (e.g. 2026.12.21); the in-app updater compares it.
    println!("cargo:rerun-if-env-changed=SKEWPLAY_BUILD");
    println!("cargo:rustc-env=SKEWPLAY_BUILD={}", std::env::var("SKEWPLAY_BUILD").ok().filter(|b| !b.trim().is_empty()).unwrap_or_else(|| "dev".into()));
    // With update-key.pub (scripts/sign-update.sh makes it), only signed updates are installed.
    println!("cargo:rerun-if-changed=update-key.pub");
    println!("cargo:rustc-env=SKEWPLAY_UPDATE_KEY={}", std::fs::read_to_string("update-key.pub").unwrap_or_default().trim());
    println!("cargo:rerun-if-changed=src/brand_pixels.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let icon = out.join("skewplay.ico");
    std::fs::write(&icon, brand_pixels::ico()).unwrap();
    let rc = out.join("skewplay.rc");
    std::fs::write(&rc, format!("1 ICON \"{}\"\n", icon.display().to_string().replace('\\', "/"))).unwrap();
    let res = out.join("skewplay.res");
    let status = std::process::Command::new("rc.exe")
        .arg("/nologo").arg("/fo").arg(&res).arg(&rc).status().expect("Windows SDK rc.exe is required");
    assert!(status.success(), "Windows icon resource compilation failed");
    println!("cargo:rustc-link-arg-bin=skewplay={}", res.display());
}
