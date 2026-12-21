// Embeds res/app.rc (Windows manifest: per-monitor DPI v2, long paths; the
// app icon), and in this fork the version's details: Task Manager and
// Windows' list of startup apps show the description, not the file's name.
fn main() {
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=res/pixelperch.ico");
    // Its DLLs come from System32 only: the setup runs in the downloads
    // folder, where anyone's DLL may lie, and asks for an administrator.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    let rc = if std::env::var_os("CARGO_FEATURE_STORE").is_some() { store_resources() } else { app_resources() };
    embed_resource::compile(rc, embed_resource::NONE)
        .manifest_required()
        .expect("failed to compile res/app.rc");
}

/// res/app.rc with the version's details (this fork). The file names in it
/// are made whole, as it is written next to the build's other output.
fn app_resources() -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let here = std::env::current_dir().expect("the project's folder");
    let path = |p: std::path::PathBuf| p.display().to_string().replace('\\', "/");
    let version = env!("CARGO_PKG_VERSION");
    let n: Vec<&str> = version.split('.').collect();
    assert_eq!(n.len(), 3, "a version is X.Y.Z");
    let numbers = format!("{},{},{},0", n[0], n[1], n[2]);
    let rc = format!(
        "1 24 \"{manifest}\"\n1 ICON \"{icon}\"\n\
         1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nFILEOS 0x40004\nFILETYPE 0x1\n\
         BEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904b0\"\n    BEGIN\n\
         \x20     VALUE \"CompanyName\", \"PixelPier\"\n\
         \x20     VALUE \"FileDescription\", \"PixelPier\"\n\
         \x20     VALUE \"FileVersion\", \"{version}\"\n\
         \x20     VALUE \"InternalName\", \"pixelperch\"\n\
         \x20     VALUE \"LegalCopyright\", \"MIT licence. Based on PixelPerch by Rover1218.\"\n\
         \x20     VALUE \"OriginalFilename\", \"pixelperch.exe\"\n\
         \x20     VALUE \"ProductName\", \"PixelPier\"\n\
         \x20     VALUE \"ProductVersion\", \"{version}\"\n\
         \x20   END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n",
        manifest = path(here.join("res/app.manifest")),
        icon = path(here.join("res/pixelperch.ico")),
    );
    std::fs::write(out.join("app.rc"), rc).expect("app.rc");
    out.join("app.rc")
}

/// The Store's package gives the app its identity, so its manifest names no
/// other package.
fn store_resources() -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let here = std::env::current_dir().expect("the project's folder");
    let manifest = std::fs::read_to_string("res/app.manifest").expect("app.manifest");
    let kept: Vec<&str> = manifest.lines().filter(|l| !l.trim_start().starts_with("<msix ")).collect();
    assert_eq!(kept.len() + 1, manifest.lines().count(), "one <msix> line");
    std::fs::write(out.join("store.manifest"), kept.join("\n")).expect("store.manifest");
    let path = |p: std::path::PathBuf| p.display().to_string().replace('\\', "/");
    let rc = format!("1 24 \"{}\"\n1 ICON \"{}\"\n", path(out.join("store.manifest")), path(here.join("res/pixelperch.ico")));
    std::fs::write(out.join("store.rc"), rc).expect("store.rc");
    out.join("store.rc")
}
