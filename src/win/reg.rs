//! Lectura y escritura mínima del registro.
use super::from_wide;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PWSTR};

pub fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then(|| from_wide(&buf))
}

pub fn dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then_some(v)
}

pub fn qword(root: HKEY, path: &str, name: &str) -> Option<u64> {
    let (mut v, mut len) = (0u64, 8u32);
    let r = unsafe {
        RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_QWORD, None, Some(&mut v as *mut u64 as *mut _), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then_some(v)
}

pub fn binary(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 1024];
    let mut len = buf.len() as u32;
    let r = unsafe {
        RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
    };
    buf.truncate(len as usize);
    (r == ERROR_SUCCESS).then_some(buf)
}

pub fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(from_wide(&buf));
        }
        let _ = RegCloseKey(key);
    }
    out
}

/// Nombres de los valores de una clave.
pub fn values(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            if RegEnumValueW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(from_wide(&buf));
        }
        let _ = RegCloseKey(key);
    }
    out
}

pub fn set_string(root: HKEY, path: &str, name: &str, value: &str) -> bool {
    let w: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe {
        RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(w.as_ptr() as *const _), (w.len() * 2) as u32)
            == ERROR_SUCCESS
    }
}

pub fn delete(root: HKEY, path: &str, name: &str) -> bool {
    unsafe { RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name)) == ERROR_SUCCESS }
}
