use std::sync::Arc;

use oxkey_core::Vault;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WasmVault(Arc<Vault>);

fn js<E: ToString>(e: E) -> JsValue {
    JsValue::from_str(&e.to_string())
}

#[wasm_bindgen]
impl WasmVault {
    pub fn open(data: Vec<u8>, password: String) -> Result<WasmVault, JsValue> {
        Vault::open_bytes(data, Some(password), None).map(WasmVault).map_err(js)
    }

    /// New empty database in memory; persist `exportBytes()` yourself.
    pub fn create(name: String, password: String) -> Result<WasmVault, JsValue> {
        Vault::create_bytes(name, password, None).map(WasmVault).map_err(js)
    }

    #[wasm_bindgen(js_name = exportBytes)]
    pub fn export_bytes(&self) -> Result<Vec<u8>, JsValue> {
        self.0.to_bytes().map_err(js)
    }

    pub fn tree(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.0.root()).map_err(js)
    }

    #[wasm_bindgen(js_name = entriesForUrl)]
    pub fn entries_for_url(&self, url: String) -> Result<String, JsValue> {
        serde_json::to_string(&self.0.entries_for_url(url)).map_err(js)
    }

    pub fn entry(&self, id: String) -> Result<String, JsValue> {
        serde_json::to_string(&self.0.entry(id).map_err(js)?).map_err(js)
    }
}

/// `fields_json`: JSON array of `CustomField`. Returns JSON of `Option<TotpCode>` ("null" if no OTP config).
#[wasm_bindgen]
pub fn totp_code(fields_json: String, unix_time: f64) -> Result<String, JsValue> {
    if !unix_time.is_finite() || unix_time < 0.0 {
        return Err(js("invalid unix time"));
    }
    let fields: Vec<oxkey_core::CustomField> = serde_json::from_str(&fields_json).map_err(js)?;
    let code = oxkey_core::totp(fields, unix_time as u64).map_err(js)?;
    serde_json::to_string(&code).map_err(js)
}
