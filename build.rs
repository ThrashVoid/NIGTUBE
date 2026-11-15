#[path = "src/brand_pixels.rs"]
mod brand_pixels;
fn main() {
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
