//! The icon in a Windows program, read from the file itself: only its headers and resources, for
//! such a program can have hundreds of megabytes.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use weavr_types::Provider;

/// Resources larger than this are not looked at.
const MOST: u32 = 16 << 20;
const ICON: u32 = 3;
const GROUP: u32 = 14;
const VERSION: u32 = 16;

/// The icon of the program that `tool` starts from on this computer, as the content of an `.ico`
/// file with one picture and at most `most` bytes: the smallest of at least `pixels`, or else the
/// largest. The program is read and never run. Only Windows programs have an icon in them, and
/// what starts through the command shell would have that of another program.
pub fn program_icon(tool: Provider, pixels: u32, most: usize) -> Option<Vec<u8>> {
    let is_program = |path: &std::path::PathBuf| {
        let end = path.extension();
        end.is_some_and(|end| end.eq_ignore_ascii_case("exe"))
    };
    let path = cfg!(windows).then(|| crate::find(tool)).flatten();
    let mut program = File::open(path.filter(is_program)?).ok()?;
    of(&mut program, tool.name(), pixels, most)
}

/// `None` as well when what the program says about itself does not have `name` in it: then its
/// icon is somebody else's, as that of the runtime it is made with.
fn of(program: &mut (impl Read + Seek), name: &str, pixels: u32, most: usize) -> Option<Vec<u8>> {
    let (data, starts) = resources(program)?;
    let r = Resources {
        data: &data,
        starts,
    };
    let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if wide.is_empty()
        || !r
            .find(VERSION, None)?
            .windows(wide.len())
            .any(|w| w == wide)
    {
        return None;
    }
    let group = r.find(GROUP, None)?;
    let count = usize::from(short(group, 4)?);
    let size = |e: &&[u8]| if e[0] == 0 { 256 } else { u32::from(e[0]) };
    let entries: Vec<&[u8]> = (0..count)
        .filter_map(|i| group.get(6 + i * 14..20 + i * 14))
        .collect();
    // The head of the file and its entry take 22 bytes.
    let small = |e: &&[u8]| long(e, 8).is_some_and(|length| u64::from(length) + 22 <= most as u64);
    let entries = || entries.iter().copied().filter(small);
    let sharp = entries().filter(|e| size(e) >= pixels);
    let sharp = sharp.min_by_key(|e| (size(e), u16::MAX - short(e, 6).unwrap_or(0)));
    let entry = sharp.or_else(|| entries().max_by_key(size))?;
    let picture = r.find(ICON, Some(u32::from(short(entry, 12)?)))?;
    // One picture: the head, its entry, and where it begins.
    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&entry[..8]);
    ico.extend_from_slice(&u32::try_from(picture.len()).ok()?.to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(picture);
    Some(ico)
}

/// The resources of a program, and the address at which they are when it runs.
fn resources(program: &mut (impl Read + Seek)) -> Option<(Vec<u8>, u32)> {
    let mut read = |at: u64, length: usize| {
        let mut part = vec![0; length];
        program.seek(SeekFrom::Start(at)).ok()?;
        program.read_exact(&mut part).ok()?;
        Some(part)
    };
    let head = read(0, 64)?;
    let at = u64::from(long(&head, 0x3C)?);
    let coff = read(at, 24)?;
    if !head.starts_with(b"MZ") || !coff.starts_with(b"PE\0\0") {
        return None;
    }
    let (sections, options) = (short(&coff, 6)?, short(&coff, 20)?);
    let optional = read(at + 24, usize::from(options))?;
    let directory = if short(&optional, 0)? == 0x20B {
        112
    } else {
        96
    } + 2 * 8;
    let starts = long(&optional, directory)?;
    let table = read(at + 24 + u64::from(options), usize::from(sections) * 40)?;
    let section = table
        .as_chunks::<40>()
        .0
        .iter()
        .map(<[u8; 40]>::as_slice)
        .find(|s| {
            let (address, length) = (long(s, 12).unwrap_or(0), long(s, 16).unwrap_or(0));
            starts > 0 && (address..address.saturating_add(length)).contains(&starts)
        })?;
    let skipped = starts - long(section, 12)?;
    let length = long(section, 16)? - skipped;
    let data = (length <= MOST).then(|| {
        read(
            u64::from(long(section, 20)?) + u64::from(skipped),
            length as usize,
        )
    })??;
    Some((data, starts))
}

struct Resources<'a> {
    data: &'a [u8],
    starts: u32,
}

impl<'a> Resources<'a> {
    /// A resource of this kind, by its number or the first; in the first of its languages.
    fn find(&self, kind: u32, number: Option<u32>) -> Option<&'a [u8]> {
        let of_kind = self.below(0, Some(kind))?;
        let one = self.below(of_kind, number)?;
        let leaf = self.below(one, None)?;
        let from = long(self.data, leaf)?.checked_sub(self.starts)? as usize;
        self.data
            .get(from..from.checked_add(long(self.data, leaf + 4)? as usize)?)
    }

    /// Where an entry of the directory at `at` leads to: the one with this number, or the first.
    fn below(&self, at: usize, number: Option<u32>) -> Option<usize> {
        let count =
            usize::from(short(self.data, at + 12)?) + usize::from(short(self.data, at + 14)?);
        let mut entries = (0..count).map(|i| at + 16 + i * 8);
        let entry = entries.find(|e| number.is_none_or(|n| long(self.data, *e) == Some(n)))?;
        Some((long(self.data, entry + 4)? & 0x7FFF_FFFF) as usize)
    }
}

fn short(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::io::Cursor;

    use super::*;

    type Numbered = Vec<(u32, Vec<u8>)>;

    /// A program with nothing in it but resources: a version that says `about`, and icons of these
    /// sizes, whose picture is their size.
    fn program(about: &str, sizes: &[u8]) -> Vec<u8> {
        with_lengths(about, sizes, |_| 1)
    }

    fn with_lengths(about: &str, sizes: &[u8], length: impl Fn(u8) -> usize) -> Vec<u8> {
        const ADDRESS: u32 = 0x1000;
        let wide = about
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>();
        let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
        for (i, size) in sizes.iter().enumerate() {
            group.extend([*size, *size, 0, 0, 1, 0, 32, 0]);
            group.extend((length(*size) as u32).to_le_bytes());
            group.extend([i as u8 + 1, 0]);
        }
        let icons = sizes
            .iter()
            .enumerate()
            .map(|(i, size)| (i as u32 + 1, vec![*size; length(*size)]));
        let kinds: [(u32, Numbered); 3] = [
            (3, icons.collect()),
            (14, vec![(1, group)]),
            (16, vec![(1, wide)]),
        ];

        let mut data = Vec::new();
        let directory = |data: &mut Vec<u8>, ids: Vec<u32>| {
            let at = data.len();
            data.extend([0; 12]);
            data.extend((0u16).to_le_bytes());
            data.extend((ids.len() as u16).to_le_bytes());
            for id in &ids {
                data.extend(id.to_le_bytes());
                data.extend([0; 4]);
            }
            at
        };
        let put = |data: &mut Vec<u8>, at: usize, value: u32| {
            data[at..at + 4].copy_from_slice(&value.to_le_bytes())
        };
        let root = directory(&mut data, kinds.iter().map(|(kind, _)| *kind).collect());
        for (k, (_, list)) in kinds.iter().enumerate() {
            let of_kind = directory(&mut data, list.iter().map(|(id, _)| *id).collect());
            put(
                &mut data,
                root + 16 + k * 8 + 4,
                0x8000_0000 | of_kind as u32,
            );
            for (n, (_, bytes)) in list.iter().enumerate() {
                let languages = directory(&mut data, vec![0x409]);
                put(
                    &mut data,
                    of_kind + 16 + n * 8 + 4,
                    0x8000_0000 | languages as u32,
                );
                let leaf = data.len();
                put(&mut data, languages + 16 + 4, leaf as u32);
                data.extend((ADDRESS + leaf as u32 + 16).to_le_bytes());
                data.extend((bytes.len() as u32).to_le_bytes());
                data.extend([0; 8]);
                data.extend(bytes);
            }
        }

        let mut file = vec![0; 64];
        file[..2].copy_from_slice(b"MZ");
        file[0x3C] = 64;
        file.extend(b"PE\0\0");
        file.extend([0x64, 0x86, 1, 0]);
        file.extend([0; 12]);
        file.extend([240, 0, 0, 0]);
        let mut optional = vec![0; 240];
        optional[..2].copy_from_slice(&[0x0B, 0x02]);
        optional[112 + 16..112 + 20].copy_from_slice(&ADDRESS.to_le_bytes());
        file.extend(optional);
        let mut section = vec![0; 40];
        section[12..16].copy_from_slice(&ADDRESS.to_le_bytes());
        section[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
        section[20..24].copy_from_slice(&512u32.to_le_bytes());
        file.extend(section);
        file.resize(512, 0);
        file.extend(data);
        file
    }

    fn icon(program: Vec<u8>) -> Option<Vec<u8>> {
        of(&mut Cursor::new(program), "Some Tool", 32, 1000)
    }

    #[test]
    fn the_smallest_icon_that_is_sharp_is_taken() {
        let ico = icon(program("ProductName Some Tool", &[16, 64, 32, 0])).unwrap();
        assert_eq!(ico[..8], [0, 0, 1, 0, 1, 0, 32, 32]);
        assert_eq!(ico[14..], [1, 0, 0, 0, 22, 0, 0, 0, 32]);
        let ico = icon(program("Some Tool", &[16, 24])).unwrap();
        assert_eq!(ico[22..], [24], "or else the largest");
    }

    /// Of a tool whose icon is drawn with much detail a smaller one is better than none.
    #[test]
    fn what_is_too_long_is_passed_over() {
        let sizes = [16, 24, 32, 64];
        let long = |size: u8| if size >= 32 { 500 } else { 100 };
        let whole = with_lengths("Some Tool", &sizes, long);
        let take = |most| of(&mut Cursor::new(&whole), "Some Tool", 32, most);
        assert_eq!(take(522).unwrap()[6], 32);
        assert_eq!(take(522).unwrap().len(), 522);
        assert_eq!(take(521).unwrap()[6], 24);
        assert_eq!(take(121), None);
    }

    /// A tool can be packed into a runtime that brings its own icon.
    #[test]
    fn an_icon_that_may_be_of_somebody_else_is_not_taken() {
        assert_eq!(icon(program("A Runtime", &[32])), None);
        assert_eq!(icon(program("Some Tool", &[])), None);
    }

    #[test]
    fn a_broken_file_gives_none() {
        let whole = program("Some Tool", &[32]);
        for length in 0..whole.len() {
            assert_eq!(icon(whole[..length].to_vec()), None, "{length}");
        }
        for at in 0..whole.len() {
            let mut changed = whole.clone();
            changed[at] ^= 0xFF;
            let _ = icon(changed);
        }
        assert_eq!(icon(b"#!/bin/sh".to_vec()), None);
    }
}
