use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"], js_name = invoke)]
    async fn invoke(command: &str, arguments: JsValue) -> Result<JsValue, JsValue>;
}

pub fn available() -> bool {
    js_sys::Reflect::has(&js_sys::global(), &JsValue::from_str("__TAURI__")).unwrap_or(false)
}

pub async fn call<T: serde::de::DeserializeOwned>(
    command: &str,
    arguments: impl serde::Serialize,
) -> Result<T, String> {
    let arguments = serde_wasm_bindgen::to_value(&arguments).map_err(|error| error.to_string())?;
    let response = invoke(command, arguments).await.map_err(|error| {
        error
            .as_string()
            .unwrap_or_else(|| "Macで操作を実行できませんでした".into())
    })?;
    serde_wasm_bindgen::from_value(response).map_err(|error| error.to_string())
}
