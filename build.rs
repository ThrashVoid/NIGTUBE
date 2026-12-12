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
/// Optional app credentials for Discord status and Last.fm scrobbling, from a git-ignored
/// integrations.json ({"discord_app_id", "lastfm_key", "lastfm_secret"}) or the environment
/// variables of the same names in capitals. Missing ones turn the feature off in this build.
fn embed_integrations() {
    println!("cargo:rerun-if-changed=integrations.json");
    let file: serde_json::Value = std::fs::read_to_string("integrations.json").ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for key in ["discord_app_id", "lastfm_key", "lastfm_secret"] {
        let env = format!("NIGTUBE_{}", key.to_uppercase());
        println!("cargo:rerun-if-env-changed={env}");
        let value = file[key].as_str().map(str::to_owned).or_else(|| std::env::var(&env).ok()).unwrap_or_default();
        let value: String = value.trim().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        println!("cargo:rustc-env={env}={value}");
    }
}
fn main() {
    embed_oauth_client();
    embed_integrations();
    println!("cargo:rerun-if-changed=src/brand_pixels.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let icon = out.join("nigtube.ico");
    std::fs::write(&icon, brand_pixels::ico()).unwrap();
    let rc = out.join("nigtube.rc");
    std::fs::write(&rc, format!("1 ICON \"{}\"\n", icon.display().to_string().replace('\\', "/"))).unwrap();
    let res = out.join("nigtube.res");
    let status = std::process::Command::new("rc.exe")
        .arg("/nologo").arg("/fo").arg(&res).arg(&rc).status().expect("Windows SDK rc.exe is required");
    assert!(status.success(), "Windows icon resource compilation failed");
    println!("cargo:rustc-link-arg-bin=nigtube={}", res.display());
}
