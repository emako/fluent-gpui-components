fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let icon = std::path::Path::new(&manifest_dir).join("../../branding/logo.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let icon = std::fs::canonicalize(&icon).unwrap_or_else(|err| {
        panic!("failed to resolve Windows icon {}: {err}", icon.display());
    });
    // `canonicalize` yields a `\\?\` path that rc.exe does not accept.
    let icon = icon.to_string_lossy();
    let icon = icon.strip_prefix(r"\\?\").unwrap_or(&icon);

    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon);
    res.compile().unwrap_or_else(|err| {
        panic!("failed to embed Windows icon {icon}: {err}");
    });
}
