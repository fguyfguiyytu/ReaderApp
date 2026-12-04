//! Windows DPAPI 加解密（用户级）。
//!
//! API Key 不再以明文写入 SQLite `settings` 表，而是：
//! 明文 --DPAPI(CryptProtectData，绑定当前 Windows 用户)--> `dpapi:v1:<base64>`。
//!
//! 设计取舍：
//! - 只能由**同一台机器上的同一个 Windows 用户**解密；拷贝数据库到别的机器/用户后
//!   解密会失败，需要重新填写 Key（与“便携包换机需要重新配置”的既有行为一致）。
//! - 历史明文数据保持可读（`reveal` 对不带前缀的值原样返回），并在启动时懒迁移为密文。
//! - 附加固定 entropy（应用标识），避免同机其它程序直接拿 DPAPI 解密同一份密文。

use base64::{engine::general_purpose::STANDARD, Engine as _};

const PREFIX: &str = "dpapi:v1:";
/// 应用级附加熵，防止同用户其它程序“顺手解密”。
const ENTROPY: &[u8] = b"ShiyeReader.secret.v1";

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        data_in: *const DataBlob,
        data_descr: *const u16,
        entropy: *const DataBlob,
        reserved: *const std::ffi::c_void,
        prompt: *const std::ffi::c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        data_in: *const DataBlob,
        data_descr: *mut *mut u16,
        entropy: *const DataBlob,
        reserved: *const std::ffi::c_void,
        prompt: *const std::ffi::c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(handle: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

/// DPAPI 的 `CRYPTPROTECT_UI_FORBIDDEN`
const UI_FORBIDDEN: u32 = 0x1;

fn blob(bytes: &mut [u8]) -> DataBlob {
    DataBlob {
        cb_data: bytes.len() as u32,
        pb_data: bytes.as_mut_ptr(),
    }
}

/// 加密：返回 `dpapi:v1:<base64>`；平台调用失败时返回 None（调用方可退回明文）。
pub fn protect(plain: &str) -> Option<String> {
    if plain.is_empty() {
        return None;
    }
    let mut input = plain.as_bytes().to_vec();
    let mut entropy = ENTROPY.to_vec();
    let data_in = blob(&mut input);
    let entropy_blob = blob(&mut entropy);
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &data_in,
            std::ptr::null(),
            &entropy_blob,
            std::ptr::null(),
            std::ptr::null(),
            UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 || data_out.pb_data.is_null() {
        return None;
    }
    let cipher = unsafe {
        std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize).to_vec()
    };
    unsafe {
        LocalFree(data_out.pb_data as *mut std::ffi::c_void);
    }
    Some(format!("{PREFIX}{}", STANDARD.encode(cipher)))
}

/// 解密 `dpapi:v1:` 前缀的密文；不是密文或解密失败时返回 None。
pub fn unprotect(stored: &str) -> Option<String> {
    let encoded = stored.strip_prefix(PREFIX)?;
    let cipher = STANDARD.decode(encoded.trim()).ok()?;
    let mut cipher = cipher;
    let mut entropy = ENTROPY.to_vec();
    let data_in = blob(&mut cipher);
    let entropy_blob = blob(&mut entropy);
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &data_in,
            std::ptr::null_mut(),
            &entropy_blob,
            std::ptr::null(),
            std::ptr::null(),
            UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 || data_out.pb_data.is_null() {
        return None;
    }
    let plain = unsafe {
        std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize).to_vec()
    };
    unsafe {
        LocalFree(data_out.pb_data as *mut std::ffi::c_void);
    }
    String::from_utf8(plain).ok()
}

/// 是否为本模块写入的密文。
pub fn is_protected(value: &str) -> bool {
    value.trim_start().starts_with(PREFIX)
}

/// 读取明文：密文则解密，历史明文原样返回（解密失败也返回 None 由上层决定）。
pub fn reveal(stored: &str) -> Option<String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_protected(trimmed) {
        return unprotect(trimmed);
    }
    Some(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_roundtrip_and_no_plaintext_leak() {
        let plain = "sk-test-1234567890-中文";
        let protected = protect(plain).expect("DPAPI 加密应可用");
        assert!(protected.starts_with(PREFIX));
        assert!(!protected.contains("sk-test"));
        assert!(!protected.contains("中文"));
        assert_eq!(reveal(&protected).as_deref(), Some(plain));
    }

    #[test]
    fn legacy_plaintext_still_reveals() {
        assert_eq!(reveal("  sk-legacy  ").as_deref(), Some("sk-legacy"));
        assert!(reveal("   ").is_none());
        assert!(is_protected("dpapi:v1:AAAA"));
        assert!(!is_protected("sk-legacy"));
    }

    #[test]
    fn corrupted_cipher_returns_none() {
        assert!(reveal("dpapi:v1:not-base64!!").is_none());
        assert!(reveal("dpapi:v1:AAAA").is_none());
    }
}
