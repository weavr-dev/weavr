//! Puts weavr.ico into weavr.exe.

#[path = "../../build/windows_resources.rs"]
mod windows_resources;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    windows_resources::link("weavr.ico", None)
}
