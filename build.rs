fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
        let mut res = winres::WindowsResource::new();
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());

        res.set("FileVersion", &version);
        res.set("ProductVersion", &version);
        res.set("ProductName", "Code SPOG");
        res.set(
            "FileDescription",
            "Code SPOG Terminal Multiplexer for CLI Coding Agents",
        );
        res.set("LegalCopyright", "Upioneer");

        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to compile windows resources: {}", e);
        }
    }

    let cargo_version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
    let mut git_version = cargo_version.clone();

    if let Ok(output) = std::process::Command::new("git")
        .args(["describe", "--tags", "--always", "--dirty"])
        .output()
    {
        if output.status.success() {
            let mut raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if raw.starts_with('v') {
                raw = raw[1..].to_string();
            }
            if !raw.is_empty() && (!raw.ends_with("-dirty") || raw.starts_with(&cargo_version)) {
                git_version = raw;
            }
        }
    }

    println!("cargo:rustc-env=GIT_VERSION={}", git_version);
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/index");
}
