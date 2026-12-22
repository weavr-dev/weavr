//! Notes which build this is: releases between two version numbers differ only in their commit.

fn main() -> Result<(), std::env::VarError> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    let version = std::env::var("CARGO_PKG_VERSION")?;
    let build = match std::env::var("GITHUB_SHA") {
        Ok(commit) if commit.len() >= 7 && commit.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("{version}+{}", &commit[..7])
        }
        _ => version,
    };
    println!("cargo:rustc-env=WEAVR_BUILD={build}");
    Ok(())
}
