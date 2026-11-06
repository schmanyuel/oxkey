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
