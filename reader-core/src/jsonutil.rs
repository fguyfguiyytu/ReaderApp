//! JSON 信封：所有 FFI 返回值都是 `{ok,data}` 或 `{ok:false,code,error}`。

use serde::Serialize;

pub fn ok_json<T: Serialize>(data: &T) -> String {
    serde_json::json!({ "ok": true, "data": data }).to_string()
}

pub fn ok_null() -> String {
    "{\"ok\":true,\"data\":null}".to_string()
}

pub fn err_json(code: &str, message: &str) -> String {
    serde_json::json!({ "ok": false, "code": code, "error": message }).to_string()
}
