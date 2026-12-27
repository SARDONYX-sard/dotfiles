//! COM objects by the names of their members (`IDispatch`), as scripts use them.
//!
//! ```text
//! JScript                               here
//! shell.Windows().Item(0).HWND          shell.get("Windows", ..)?.object()?.get("Item", ..)
//! document.CurrentViewMode = 3          document.set("CurrentViewMode", Arg::Int(3))
//! ```

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use anyhow::{Context as _, Result, bail};

use super::registry::wide;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const IID_NULL: Guid = Guid(0, 0, 0, [0; 8]);
const IID_IDISPATCH: Guid = Guid(0x0002_0400, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
/// `Shell.Application`
const CLSID_SHELL: Guid = Guid(
    0x1370_9620,
    0xc279,
    0x11ce,
    [0xa4, 0x9e, 0x44, 0x45, 0x53, 0x54, 0, 0],
);

const CLSCTX_INPROC_SERVER: u32 = 1;
const COINIT_APARTMENTTHREADED: u32 = 2;

const DISPATCH_METHOD: u16 = 1;
const DISPATCH_PROPERTYGET: u16 = 2;
const DISPATCH_PROPERTYPUT: u16 = 4;
const DISPID_PROPERTYPUT: i32 = -3;

const VT_I2: u16 = 2;
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_BOOL: u16 = 11;
const VT_UI4: u16 = 19;
const VT_I8: u16 = 20;
const VT_INT: u16 = 22;

/// `VARIANT`: a type, and the value or a pointer to it.
#[repr(C)]
struct Variant {
    vt: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}

#[repr(C)]
struct DispParams {
    args: *mut Variant,
    named: *mut i32,
    arg_count: u32,
    named_count: u32,
}

#[repr(C)]
struct Vtable {
    query_interface: *const c_void,
    add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut Raw) -> u32,
    get_type_info_count: *const c_void,
    get_type_info: *const c_void,
    get_ids_of_names: unsafe extern "system" fn(
        *mut Raw,
        *const Guid,
        *const *const u16,
        u32,
        u32,
        *mut i32,
    ) -> i32,
    invoke: unsafe extern "system" fn(
        *mut Raw,
        i32,
        *const Guid,
        u32,
        u16,
        *mut DispParams,
        *mut Variant,
        *mut c_void,
        *mut u32,
    ) -> i32,
}

/// `IDispatch`
#[repr(C)]
struct Raw {
    vtable: *const Vtable,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, kind: u32) -> i32;
    fn CoCreateInstance(
        class: *const Guid,
        outer: *const c_void,
        context: u32,
        interface: *const Guid,
        out: *mut *mut Raw,
    ) -> i32;
}

#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SysAllocString(text: *const u16) -> *mut u16;
    fn SysStringLen(text: *const u16) -> u32;
    fn VariantClear(variant: *mut Variant) -> i32;
}

impl Variant {
    const fn new(vt: u16, data: usize) -> Self {
        Self {
            vt,
            reserved: [0; 3],
            data: [data, 0],
        }
    }

    fn string(text: &str) -> Self {
        // SAFETY: the text ends with NUL. `Drop` frees the copy.
        Self::new(VT_BSTR, unsafe { SysAllocString(wide(text).as_ptr()) }
            as usize)
    }
}

impl Drop for Variant {
    fn drop(&mut self) {
        // SAFETY: it owns what it points to.
        unsafe { VariantClear(self) };
    }
}

/// An argument.
pub enum Arg<'a> {
    Int(i32),
    Str(&'a str),
}

impl From<&Arg<'_>> for Variant {
    fn from(arg: &Arg<'_>) -> Self {
        match arg {
            Arg::Int(value) => Self::new(VT_I4, *value as u32 as usize),
            Arg::Str(text) => Self::string(text),
        }
    }
}

/// What a member gives.
pub enum Output {
    Object(Object),
    Int(i64),
    Str(String),
    /// Also an object that is not there (any more).
    Nothing,
}

impl Output {
    pub fn object(self) -> Result<Object> {
        match self {
            Self::Object(object) => Ok(object),
            _ => bail!("not an object"),
        }
    }

    pub fn int(self) -> Result<i64> {
        match self {
            Self::Int(value) => Ok(value),
            _ => bail!("not a number"),
        }
    }

    pub fn string(self) -> Result<String> {
        match self {
            Self::Str(text) => Ok(text),
            _ => bail!("not a string"),
        }
    }
}

pub struct Object(*mut Raw);

impl Object {
    /// `Shell.Application`. It can only be used on this thread.
    pub fn shell() -> Result<Self> {
        let mut object = null_mut();
        // SAFETY: the GUIDs are valid, and `object` is written to. Never uninitialized: the process ends soon.
        unsafe {
            check(CoInitializeEx(null(), COINIT_APARTMENTTHREADED))?;
            check(CoCreateInstance(
                &CLSID_SHELL,
                null(),
                CLSCTX_INPROC_SERVER,
                &IID_IDISPATCH,
                &mut object,
            ))?;
        }
        Ok(Self(object))
    }

    /// A property, or the result of a method.
    pub fn get(&self, name: &str, args: &[Arg<'_>]) -> Result<Output> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
            .with_context(|| format!("`{name}` failed"))
    }

    pub fn set(&self, name: &str, value: Arg<'_>) -> Result<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[value])
            .with_context(|| format!("`{name}` cannot be set"))?;
        Ok(())
    }

    fn invoke(&self, name: &str, flags: u16, args: &[Arg<'_>]) -> Result<Output> {
        let id = self.id_of(name)?;
        // The last argument comes first.
        let mut args: Vec<Variant> = args.iter().rev().map(Variant::from).collect();
        let mut named = DISPID_PROPERTYPUT;
        let is_put = flags == DISPATCH_PROPERTYPUT;
        let mut params = DispParams {
            args: args.as_mut_ptr(),
            named: if is_put { &mut named } else { null_mut() },
            arg_count: args.len() as u32,
            named_count: u32::from(is_put),
        };
        let mut result = Variant::new(0, 0);
        // SAFETY: `self.0` is an object until `Drop`, and all pointers are valid during the call.
        check(unsafe {
            ((*(*self.0).vtable).invoke)(
                self.0,
                id,
                &IID_NULL,
                0,
                flags,
                &mut params,
                &mut result,
                null_mut(),
                null_mut(),
            )
        })?;
        Ok(output(result))
    }

    fn id_of(&self, name: &str) -> Result<i32> {
        let name = wide(name);
        let mut id = 0;
        // SAFETY: as in `invoke`. One name, for one id.
        check(unsafe {
            ((*(*self.0).vtable).get_ids_of_names)(self.0, &IID_NULL, &name.as_ptr(), 1, 0, &mut id)
        })?;
        Ok(id)
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: it is not used after this.
        unsafe { ((*(*self.0).vtable).release)(self.0) };
    }
}

fn output(mut variant: Variant) -> Output {
    let data = variant.data[0];
    match variant.vt {
        VT_DISPATCH if data != 0 => {
            variant.vt = 0; // The object is moved out: it must not be released with the variant.
            Output::Object(Object(data as *mut Raw))
        }
        VT_BSTR if data != 0 => {
            let text = data as *const u16;
            // SAFETY: a BSTR has its length.
            let text = unsafe { std::slice::from_raw_parts(text, SysStringLen(text) as usize) };
            Output::Str(String::from_utf16_lossy(text))
        }
        VT_I2 | VT_BOOL => Output::Int(i64::from(data as i16)),
        VT_I4 | VT_INT => Output::Int(i64::from(data as i32)),
        VT_UI4 => Output::Int(i64::from(data as u32)),
        VT_I8 => Output::Int(data as i64),
        _ => Output::Nothing,
    }
}

/// `code`: a `HRESULT`, negative if it failed.
fn check(code: i32) -> Result<()> {
    if code < 0 {
        return Err(std::io::Error::from_raw_os_error(code).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads only: `Shell.Application` is there on every Windows.
    #[test]
    fn members_are_called_by_name() {
        let shell = Object::shell().unwrap();

        let folder = std::env::temp_dir();
        let folder = folder.to_str().unwrap().trim_end_matches('\\');
        let item = shell.get("NameSpace", &[Arg::Str(folder)]).unwrap();
        let item = item.object().unwrap().get("Self", &[]).unwrap();
        let path = item.object().unwrap().get("Path", &[]).unwrap();
        // It may be given as a short path: `C:\Users\RUNNER~1\..`
        let name = |path: &str| path.rsplit('\\').next().unwrap().to_ascii_lowercase();
        assert_eq!(name(&path.string().unwrap()), name(folder));

        assert!(shell.get("NoSuchMember", &[]).is_err());
        let gone = shell.get("NameSpace", &[Arg::Str(r"C:\no\such\folder")]);
        assert!(matches!(gone.unwrap(), Output::Nothing));
    }
}
