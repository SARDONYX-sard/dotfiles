//! All saved views in a JSON file.
//!
//! ```json
//! { "keys": [{ "path": "Bags\\1\\Shell", "values": [{ "name": "Mode", "kind": "dword", "value": 3 }] }] }
//! ```

use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};

use super::registry::{Key, REG_DWORD, REG_SZ, Value, string_data};

/// The keys that Explorer has the views in.
const KEYS: [&str; 2] = ["Bags", "BagMRU"];

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    keys: Vec<SavedKey>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SavedKey {
    /// Of the key of Explorer. Those above it come first.
    path: String,
    values: Vec<SavedValue>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SavedValue {
    name: String,
    #[serde(flatten)]
    data: Data,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
enum Data {
    Dword(u32),
    String(String),
    /// Of any other type, or a string that is no proper one.
    Raw {
        /// `REG_*`, e.g. 3 for `REG_BINARY`
        #[serde(rename = "type")]
        kind: u32,
        hex: String,
    },
}

impl Snapshot {
    /// `root`: the path of the key of Explorer.
    pub fn take(root: &str) -> Result<Self> {
        let mut keys = Vec::new();
        for name in KEYS {
            if let Some(key) = Key::open(&format!(r"{root}\{name}"))? {
                add_key(&mut keys, &key, name.to_owned())?;
            }
        }
        Ok(Self { keys })
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        std::fs::write(file, serde_json::to_string_pretty(self)? + "\n")?;
        // The views are cleared after this: they must be in the file.
        ensure!(
            Self::load(file)? == *self,
            "{} is not what was written",
            file.display()
        );
        Ok(())
    }

    pub fn load(file: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(file)
            .with_context(|| format!("failed to read {}", file.display()))?;
        serde_json::from_str(&text)
            .with_context(|| format!("not a backup of `dot explorer`: {}", file.display()))
    }

    /// Puts these views in the place of those that are there.
    pub fn restore(&self, root: &str, stop_explorer: impl FnOnce() -> Result<()>) -> Result<()> {
        let parent = Key::create(root)?;
        for name in KEYS {
            parent.delete_child(&format!("{name}.new"))?;
        }
        for saved in &self.keys {
            let (first, rest) = saved.path.split_once('\\').unwrap_or((&saved.path, ""));
            ensure!(
                KEYS.contains(&first),
                "not a key of the views: {}",
                saved.path
            );
            let key = Key::create(format!(r"{root}\{first}.new\{rest}").trim_end_matches('\\'))?;
            for value in &saved.values {
                let (kind, data) = value.data.to_registry()?;
                key.set(&value.name, kind, &data)?;
            }
        }
        replace(&parent, stop_explorer)
    }
}

/// Deletes all saved views.
pub fn clear(root: &str, stop_explorer: impl FnOnce() -> Result<()>) -> Result<()> {
    let parent = Key::create(root)?;
    for name in KEYS {
        parent.delete_child(&format!("{name}.new"))?;
    }
    replace(&parent, stop_explorer)
}

/// Puts `<name>.new` in the place of `<name>`, or nothing if it is not there.
///
/// Windows starts Explorer again at once, which then writes views. Deleting thousands of keys takes seconds, so they are
/// only renamed until then.
fn replace(parent: &Key, stop_explorer: impl FnOnce() -> Result<()>) -> Result<()> {
    let delete_old = || -> Result<()> {
        for name in KEYS {
            parent.delete_child(&format!("{name}.old"))?;
        }
        Ok(())
    };

    delete_old()?;
    stop_explorer()?;
    for name in KEYS {
        parent.rename_child(name, &format!("{name}.old"))?;
        parent.rename_child(&format!("{name}.new"), name)?;
    }
    delete_old()
}

fn add_key(keys: &mut Vec<SavedKey>, key: &Key, path: String) -> Result<()> {
    let values = key.values()?.into_iter().map(SavedValue::from).collect();
    let children = key.children()?;
    keys.push(SavedKey {
        path: path.clone(),
        values,
    });
    for name in children {
        if let Some(child) = key.open_child(&name)? {
            add_key(keys, &child, format!(r"{path}\{name}"))?;
        }
    }
    Ok(())
}

impl From<Value> for SavedValue {
    fn from(Value { name, kind, data }: Value) -> Self {
        let raw = || Data::Raw {
            kind,
            hex: data.iter().map(|byte| format!("{byte:02x}")).collect(),
        };
        let data = match kind {
            REG_DWORD => data
                .as_slice()
                .try_into()
                .map_or_else(|_| raw(), |bytes| Data::Dword(u32::from_le_bytes(bytes))),
            REG_SZ => proper_string(&data).map_or_else(raw, Data::String),
            _ => raw(),
        };
        Self { name, data }
    }
}

/// `None`: writing the text would not give the same data, e.g. without NUL at the end.
fn proper_string(data: &[u8]) -> Option<String> {
    let units: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16(units.strip_suffix(&[0])?).ok()?;
    (string_data(&text) == data).then_some(text)
}

impl Data {
    fn to_registry(&self) -> Result<(u32, Vec<u8>)> {
        Ok(match self {
            Self::Dword(value) => (REG_DWORD, value.to_le_bytes().to_vec()),
            Self::String(text) => (REG_SZ, string_data(text)),
            Self::Raw { kind, hex } => (*kind, from_hex(hex).context("invalid hex")?),
        })
    }
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = hex.chars().map(|c| Some(c.to_digit(16)? as u8)).collect();
    let digits = digits?;
    (digits.len() % 2 == 0).then(|| {
        digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[high, low]| high << 4 | low)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key of its own, not that of Explorer. Deleted at the end, also if the test fails.
    struct TestRoot(String);

    impl TestRoot {
        fn new(name: &str) -> Self {
            Self(format!(
                r"Software\dot_explorer_test_{name}_{}",
                std::process::id()
            ))
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let (parent, name) = self.0.split_once('\\').unwrap();
            let _ = Key::create(parent).and_then(|key| key.delete_child(name));
        }
    }

    #[test]
    fn views_are_the_same_after_clear_and_restore() {
        let TestRoot(root) = &TestRoot::new("restore");
        let bag = Key::create(&format!(r"{root}\Bags\1\Shell")).unwrap();
        bag.set_dword("Mode", 3).unwrap();
        bag.set_dword("FFlags", u32::MAX).unwrap();
        bag.set_string("Vid", "{137E7700}").unwrap();
        bag.set("Sort", 3, &[0, 1, 0xff]).unwrap();
        Key::create(&format!(r"{root}\BagMRU\0"))
            .unwrap()
            .set("", 3, &[])
            .unwrap();
        drop(bag);

        let file = std::env::temp_dir().join(format!("dot-explorer-{}.json", std::process::id()));
        let before = Snapshot::take(root).unwrap();
        assert_eq!(before.keys.len(), 6 - 1);
        before.save(&file).unwrap();

        let mut stopped = 0;
        clear(root, || {
            stopped += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(Snapshot::take(root).unwrap().keys, []);

        // What Explorer has written since then is replaced.
        Key::create(&format!(r"{root}\Bags\2")).unwrap();
        Snapshot::load(&file)
            .unwrap()
            .restore(root, || {
                stopped += 1;
                Ok(())
            })
            .unwrap();
        std::fs::remove_file(file).unwrap();

        assert_eq!(Snapshot::take(root).unwrap(), before);
        assert_eq!(stopped, 2);
        let mut left = Key::open(root).unwrap().unwrap().children().unwrap();
        left.sort();
        assert_eq!(left, ["BagMRU", "Bags"]);
    }

    /// Not through the registry: Windows adds the missing NUL to some reads, and not to others.
    #[test]
    fn only_proper_strings_are_text() {
        assert_eq!(proper_string(&string_data("一覧")).as_deref(), Some("一覧"));
        for data in [&b"a\0"[..], b"a\0\0", b"\x00\xd8\0\0", b""] {
            assert_eq!(proper_string(data), None, "{data:?}");
        }
    }

    #[test]
    fn restores_only_keys_of_the_views() {
        let TestRoot(root) = &TestRoot::new("foreign");
        let text = r#"{ "keys": [{ "path": "Other\\1", "values": [] }] }"#;
        let snapshot: Snapshot = serde_json::from_str(text).unwrap();
        let result = snapshot.restore(root, || panic!("Explorer must go on"));
        assert!(result.is_err());
    }
}
