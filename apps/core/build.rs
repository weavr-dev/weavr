//! Puts the icon of Weavr, the version and a manifest into weavr-core.exe. Scanners trust a
//! program less that says nothing about itself. A Windows resource file is a plain
//! list of records, so it is written here and handed to the linker: no resource compiler and no
//! extra crate, which also makes it work when the release is cross-compiled on Linux.

use std::error::Error;
use std::path::Path;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;

/// It runs with the rights of whoever starts it. Said here, so that Windows does not guess from
/// the program's name or words whether it is an installer.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>
"#;

/// What the file's properties and the task manager say. Names, not sentences: Windows shows them
/// as they are in every language.
const NAME: &str = "weavr-core";
const DESCRIPTION: &str = "Weavr local service";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=weavr.ico");
    // The target, not the machine this runs on.
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows"
        || std::env::var("CARGO_CFG_TARGET_ENV")? != "msvc"
    {
        return Ok(());
    }
    // Every .res file starts with an empty record.
    let mut res = Vec::new();
    record(&mut res, 0, 0, 0, &[])?;
    icon(&mut res, &std::fs::read("weavr.ico")?)?;
    record(&mut res, RT_VERSION, 1, 0x0030, &version()?)?;
    record(&mut res, RT_MANIFEST, 1, 0x0030, MANIFEST.as_bytes())?;
    let out = Path::new(&std::env::var("OUT_DIR")?).join("weavr-core.res");
    std::fs::write(&out, res)?;
    println!("cargo:rustc-link-arg-bins={}", out.display());
    Ok(())
}

/// VS_VERSIONINFO: the package's version as numbers and as text, and the program's names.
fn version() -> Result<Vec<u8>, Box<dyn Error>> {
    let part = |name: &str| -> Result<u32, Box<dyn Error>> {
        Ok(u32::from(std::env::var(name)?.parse::<u16>()?))
    };
    let high = part("CARGO_PKG_VERSION_MAJOR")? << 16 | part("CARGO_PKG_VERSION_MINOR")?;
    let low = part("CARGO_PKG_VERSION_PATCH")? << 16;
    // VS_FIXEDFILEINFO: signature, layout, file and product version, flags, Windows, a program.
    let fixed = [
        0xfeef_04bd,
        0x0001_0000,
        high,
        low,
        high,
        low,
        0x3f,
        0,
        0x0004_0004,
        1,
        0,
        0,
        0,
    ];
    let fixed: Vec<u8> = fixed.iter().flat_map(|n: &u32| n.to_le_bytes()).collect();

    let text = std::env::var("CARGO_PKG_VERSION")?;
    let file = format!("{NAME}.exe");
    let strings = [
        ("CompanyName", "Weavr"),
        ("ProductName", "Weavr"),
        ("FileDescription", DESCRIPTION),
        ("FileVersion", &text),
        ("ProductVersion", &text),
        ("InternalName", NAME),
        ("OriginalFilename", &file),
    ];
    let mut table = Vec::new();
    for (key, value) in strings {
        let value = wide(value);
        child(&mut table, &node(key, 1, value.len() / 2, &value, &[])?);
    }
    // American English, Unicode: what programs look for first.
    let table = node("040904B0", 1, 0, &[], &table)?;
    let translation = [0x09, 0x04, 0xb0, 0x04];
    let translation = node("Translation", 0, translation.len(), &translation, &[])?;
    let mut children = Vec::new();
    child(&mut children, &node("StringFileInfo", 1, 0, &[], &table)?);
    child(
        &mut children,
        &node("VarFileInfo", 1, 0, &[], &translation)?,
    );
    node("VS_VERSION_INFO", 0, fixed.len(), &fixed, &children)
}

/// One block of a version: its length, the value's length and kind, the key, the value, what is
/// below it. Values and what is below start at a multiple of four bytes.
fn node(
    key: &str,
    kind: u16,
    value_length: usize,
    value: &[u8],
    children: &[u8],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut out = vec![0, 0];
    out.extend_from_slice(&u16::try_from(value_length)?.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&wide(key));
    for part in [value, children] {
        if !part.is_empty() {
            child(&mut out, part);
        }
    }
    let length = u16::try_from(out.len())?;
    out[..2].copy_from_slice(&length.to_le_bytes());
    Ok(out)
}

fn child(out: &mut Vec<u8>, part: &[u8]) {
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend_from_slice(part);
}

/// UTF-16 with a closing zero.
fn wide(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// Adds an .ico file: one RT_ICON per picture, then the group that lists them.
fn icon(res: &mut Vec<u8>, ico: &[u8]) -> Result<(), Box<dyn Error>> {
    let count = u16::from_le_bytes(ico.get(4..6).ok_or("weavr.ico is cut short")?.try_into()?);
    let mut group = ico.get(..6).ok_or("weavr.ico is cut short")?.to_vec();
    for id in 1..=count {
        let at = 6 + 16 * (usize::from(id) - 1);
        let entry = ico.get(at..at + 16).ok_or("weavr.ico is cut short")?;
        let size = u32::from_le_bytes(entry[8..12].try_into()?) as usize;
        let start = u32::from_le_bytes(entry[12..16].try_into()?) as usize;
        let picture = ico
            .get(start..start + size)
            .ok_or("weavr.ico is cut short")?;
        record(res, RT_ICON, id, 0x1010, picture)?;
        // The same entry as in the file, with the picture's id in place of its offset.
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    record(res, RT_GROUP_ICON, 1, 0x1030, &group)
}

/// One RESOURCEHEADER with a numeric type and name, then the data padded to four bytes.
fn record(
    res: &mut Vec<u8>,
    kind: u16,
    id: u16,
    flags: u16,
    data: &[u8],
) -> Result<(), Box<dyn Error>> {
    res.extend_from_slice(&u32::try_from(data.len())?.to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    for number in [kind, id] {
        res.extend_from_slice(&0xffffu16.to_le_bytes());
        res.extend_from_slice(&number.to_le_bytes());
    }
    res.extend_from_slice(&0u32.to_le_bytes()); // data version
    res.extend_from_slice(&flags.to_le_bytes());
    let language: u16 = if kind == 0 { 0 } else { 0x0409 };
    res.extend_from_slice(&language.to_le_bytes());
    res.extend_from_slice(&[0; 8]); // version, characteristics
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
    Ok(())
}
