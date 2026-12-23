//! Puts the icon of Weavr and the version into weavr-core.exe.

#[path = "../../build/windows_resources.rs"]
mod windows_resources;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = windows_resources::Program {
        name: "weavr-core",
        description: "Weavr local service",
    };
    windows_resources::link("../weavr/weavr.ico", Some(&program))
}
