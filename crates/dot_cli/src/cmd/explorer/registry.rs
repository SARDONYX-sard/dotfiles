//! Keys under `HKEY_CURRENT_USER`.

use std::ffi::c_void;
use std::io::{Error, Result};
use std::ptr::{null, null_mut};

type Hkey = *mut c_void;

const HKEY_CURRENT_USER: Hkey = 0x8000_0001_u32 as i32 as isize as Hkey;
const KEY_ALL_ACCESS: u32 = 0xF003F;
const KEY_READ: u32 = 0x20019;

const ERROR_SUCCESS: i32 = 0;
const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_NO_MORE_ITEMS: i32 = 259;

pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(key: Hkey, sub: *const u16, options: u32, access: u32, out: *mut Hkey) -> i32;
    fn RegCreateKeyExW(
        key: Hkey,
        sub: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        access: u32,
        security: *const c_void,
        out: *mut Hkey,
        disposition: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: Hkey) -> i32;
    fn RegEnumKeyExW(
        key: Hkey,
        index: u32,
        name: *mut u16,
        name_len: *mut u32,
        reserved: *const u32,
        class: *mut u16,
        class_len: *mut u32,
        time: *mut c_void,
    ) -> i32;
    fn RegQueryInfoKeyW(
        key: Hkey,
        class: *mut u16,
        class_len: *mut u32,
        reserved: *const u32,
        sub_keys: *mut u32,
        max_sub_key: *mut u32,
        max_class: *mut u32,
        values: *mut u32,
        max_value_name: *mut u32,
        max_value: *mut u32,
        security: *mut u32,
        time: *mut c_void,
    ) -> i32;
    fn RegEnumValueW(
        key: Hkey,
        index: u32,
        name: *mut u16,
        name_len: *mut u32,
        reserved: *const u32,
        kind: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Hkey,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        data_len: u32,
    ) -> i32;
    fn RegDeleteTreeW(key: Hkey, sub: *const u16) -> i32;
    fn RegRenameKey(key: Hkey, sub: *const u16, new_name: *const u16) -> i32;
}

pub struct Key(Hkey);

/// A value as it is stored.
pub struct Value {
    pub name: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

impl Key {
    /// `None`: there is no such key.
    pub fn open(path: &str) -> Result<Option<Self>> {
        Self::open_at(HKEY_CURRENT_USER, path)
    }

    pub fn open_child(&self, name: &str) -> Result<Option<Self>> {
        Self::open_at(self.0, name)
    }

    fn open_at(parent: Hkey, path: &str) -> Result<Option<Self>> {
        let mut key = null_mut();
        // SAFETY: the path ends with NUL, and `key` is written to.
        let code = unsafe { RegOpenKeyExW(parent, wide(path).as_ptr(), 0, KEY_READ, &mut key) };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        ok(code)?;
        Ok(Some(Self(key)))
    }

    /// Opens the key to write, with all keys above it if they are not there.
    pub fn create(path: &str) -> Result<Self> {
        let mut key = null_mut();
        // SAFETY: the path ends with NUL, `key` is written to, and the rest may be null.
        ok(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                null(),
                0,
                KEY_ALL_ACCESS,
                null(),
                &mut key,
                null_mut(),
            )
        })?;
        Ok(Self(key))
    }

    pub fn children(&self) -> Result<Vec<String>> {
        // The longest name of a key.
        let mut name = [0_u16; 256];
        let mut names = Vec::new();
        for index in 0.. {
            let mut len = name.len() as u32;
            // SAFETY: `name` has `len` characters.
            let code = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if code == ERROR_NO_MORE_ITEMS {
                break;
            }
            ok(code)?;
            names.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        Ok(names)
    }

    pub fn values(&self) -> Result<Vec<Value>> {
        let (mut count, mut max_name, mut max_data) = (0, 0, 0);
        // SAFETY: the three counts are written to, and the rest may be null.
        ok(unsafe {
            RegQueryInfoKeyW(
                self.0,
                null_mut(),
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut count,
                &mut max_name,
                &mut max_data,
                null_mut(),
                null_mut(),
            )
        })?;

        let mut name = vec![0_u16; max_name as usize + 1];
        let mut data = vec![0_u8; max_data as usize];
        let mut values = Vec::with_capacity(count as usize);
        for index in 0..count {
            let (mut name_len, mut data_len, mut kind) = (name.len() as u32, data.len() as u32, 0);
            // SAFETY: both buffers have the lengths given.
            ok(unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut name_len,
                    null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut data_len,
                )
            })?;
            values.push(Value {
                name: String::from_utf16_lossy(&name[..name_len as usize]),
                kind,
                data: data[..data_len as usize].to_vec(),
            });
        }
        Ok(values)
    }

    /// `None`: it is not there, or it is no number.
    pub fn dword(&self, name: &str) -> Option<u32> {
        let values = self.values().ok()?;
        dword_of(&values, name)
    }

    pub fn set(&self, name: &str, kind: u32, data: &[u8]) -> Result<()> {
        // SAFETY: the name ends with NUL, and `data` has the length given.
        ok(unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                kind,
                data.as_ptr(),
                data.len() as u32,
            )
        })
    }

    pub fn set_dword(&self, name: &str, value: u32) -> Result<()> {
        self.set(name, REG_DWORD, &value.to_le_bytes())
    }

    pub fn set_string(&self, name: &str, value: &str) -> Result<()> {
        self.set(name, REG_SZ, &string_data(value))
    }

    /// Deletes `name` in this key with all that is in it, if it is there.
    pub fn delete_child(&self, name: &str) -> Result<()> {
        // SAFETY: the name ends with NUL.
        found(unsafe { RegDeleteTreeW(self.0, wide(name).as_ptr()) })
    }

    /// Takes no time, however much is in it. Nothing happens if `from` is not there.
    pub fn rename_child(&self, from: &str, to: &str) -> Result<()> {
        // SAFETY: both names end with NUL.
        found(unsafe { RegRenameKey(self.0, wide(from).as_ptr(), wide(to).as_ptr()) })
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is open, and not used after this.
        unsafe { RegCloseKey(self.0) };
    }
}

pub fn dword_of(values: &[Value], name: &str) -> Option<u32> {
    let value = values.iter().find(|value| value.name == name)?;
    (value.kind == REG_DWORD).then_some(())?;
    Some(u32::from_le_bytes(value.data.as_slice().try_into().ok()?))
}

/// UTF-16 with NUL at the end.
pub fn string_data(text: &str) -> Vec<u8> {
    wide(text).iter().flat_map(|c| c.to_le_bytes()).collect()
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn ok(code: i32) -> Result<()> {
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(Error::from_raw_os_error(code)),
    }
}

fn found(code: i32) -> Result<()> {
    if code == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        ok(code)
    }
}
