//! Reads which folder has which view.

use std::fmt;

use anyhow::{Context as _, Result};
use dot_core::manifest::FolderView;

use super::registry::{Key, dword_of};

/// The view of a folder.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SavedView {
    folder: String,
    mode: u32,
    icon_size: u32,
}

impl fmt::Display for SavedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            folder,
            mode,
            icon_size,
        } = self;
        let known = FolderView::ALL
            .iter()
            .find(|view| view.mode() == *mode && view.icon_size() == *icon_size);
        match known {
            Some(view) => write!(f, "{:<12} {folder}", format!("{view:?}")),
            None => write!(f, "{:<12} {folder}", format!("{mode}/{icon_size}px")),
        }
    }
}

/// `root`: the key of Explorer. A folder is in it once for each type that it had, e.g. "Music".
pub fn read(root: &Key) -> Result<Vec<SavedView>> {
    let folders = root.open_child("BagMRU")?.context("no `BagMRU`")?;
    let bags = root.open_child("Bags")?.context("no `Bags`")?;

    let mut views = Vec::new();
    add_folder(&mut views, &folders, &bags, "")?;
    views.sort_unstable();
    Ok(views)
}

fn add_folder(views: &mut Vec<SavedView>, key: &Key, bags: &Key, folder: &str) -> Result<()> {
    let values = key.values()?;
    if let Some(slot) = dword_of(&values, "NodeSlot")
        && let Some(bag) = bags.open_child(&format!(r"{slot}\Shell"))?
    {
        for kind in bag.children()? {
            let Some(view) = bag.open_child(&kind)? else {
                continue;
            };
            let view = view.values()?;
            if let Some(mode) = dword_of(&view, "Mode") {
                views.push(SavedView {
                    folder: if folder.is_empty() { "Desktop" } else { folder }.to_owned(),
                    mode,
                    icon_size: dword_of(&view, "IconSize").unwrap_or_default(),
                });
            }
        }
    }

    for name in key.children()? {
        let Some(item) = values.iter().find(|value| value.name == name) else {
            continue;
        };
        if let Some(child) = key.open_child(&name)? {
            add_folder(views, &child, bags, &joined(folder, &item_name(&item.data)))?;
        }
    }
    Ok(())
}

const THIS_PC: &str = "This PC";

/// The drives are in "This PC", which is no part of a path.
fn joined(folder: &str, name: &str) -> String {
    match folder {
        "" | THIS_PC => name.to_owned(),
        folder => format!(r"{}\{name}", folder.trim_end_matches('\\')),
    }
}

/// The name in a shell item (`ITEMIDLIST`), which has no documented format. e.g. `D:\` or `Programming`
///
/// ```text
/// drive    19 00 2F 44 3A 5C ..                             D:\
/// known    14 00 1F 50 E0 4F D0 20 ..                       GUID of the folder
/// folder   .. 2C 00 09 00 04 00 EF BE .. 50 00 72 00 ..     block with the long name
///                   ^version ^signature  ^name
/// ```
fn item_name(item: &[u8]) -> String {
    if item.get(2) == Some(&0x1f)
        && let Some(guid) = item.get(4..20)
    {
        return known_folder(guid);
    }
    if let Some([letter, b':', b'\\']) = item.get(3..6)
        && letter.is_ascii_alphabetic()
    {
        return format!(r"{}:\", *letter as char);
    }
    long_name(item).unwrap_or_else(|| "?".to_owned())
}

fn known_folder(guid: &[u8]) -> String {
    /// `{20D04FE0-3AEA-1069-A2D8-08002B30309D}`
    const THIS_PC_GUID: [u8; 4] = [0xe0, 0x4f, 0xd0, 0x20];
    /// `{59031A47-3F72-44A7-89C5-5595FE6B30EE}`
    const HOME_GUID: [u8; 4] = [0x47, 0x1a, 0x03, 0x59];

    if guid.starts_with(&THIS_PC_GUID) {
        return THIS_PC.to_owned();
    }
    if guid.starts_with(&HOME_GUID)
        && let Some(home) = dirs_home()
    {
        return home;
    }
    let first = u32::from_le_bytes([guid[0], guid[1], guid[2], guid[3]]);
    format!("{{{first:08X}-..}}")
}

fn dirs_home() -> Option<String> {
    Some(dirs::home_dir()?.display().to_string())
}

fn long_name(item: &[u8]) -> Option<String> {
    const SIGNATURE: [u8; 4] = [0x04, 0x00, 0xef, 0xbe];
    let at = item.windows(4).position(|bytes| bytes == SIGNATURE)?;
    let (before, block) = item.split_at_checked(at)?;
    let version = u16::from_le_bytes(*before.last_chunk()?);
    let name_at = match version {
        9.. => 42,
        8 => 38,
        7 => 34,
        _ => 16,
    };
    let units = block.get(name_at..)?.as_chunks::<2>().0;
    let name: Vec<u16> = units
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    (!name.is_empty()).then(|| String::from_utf16_lossy(&name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_shell_items() {
        let drive = b"\x19\x00\x2fD:\\\x00\x00";
        assert_eq!(item_name(drive), r"D:\");

        let mut this_pc = vec![0x14, 0, 0x1f, 0x50, 0xe0, 0x4f, 0xd0, 0x20];
        this_pc.extend([0; 12]);
        assert_eq!(item_name(&this_pc), THIS_PC);

        let folder = |version: u8, name_at: usize| {
            let mut item = vec![0x50, 0, 0x31, 0, 0, 0, b'D', b'O', b'C', 0, 0, 0];
            item.extend([version, 0, 0x04, 0, 0xef, 0xbe]);
            item.extend(vec![0; name_at - 4]);
            item.extend("ドキュメント\0x".encode_utf16().flat_map(u16::to_le_bytes));
            item
        };
        for (version, name_at) in [(9, 42), (8, 38), (7, 34), (3, 16)] {
            assert_eq!(item_name(&folder(version, name_at)), "ドキュメント");
        }
        assert_eq!(item_name(&[]), "?");
        assert_eq!(item_name(&[0x04, 0, 0xef, 0xbe]), "?");
    }

    #[test]
    fn paths_start_at_the_drive() {
        assert_eq!(joined(THIS_PC, r"D:\"), r"D:\");
        assert_eq!(joined(r"D:\", "a"), r"D:\a");
        assert_eq!(joined(r"D:\a", "b"), r"D:\a\b");
    }
}
