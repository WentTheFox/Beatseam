//! [`HttpTransport`] over `fetch`. Cookies go along for the server this page came from, which is how the web app is
//! signed in.

use beatseam_core::http::{HttpRequest, HttpResponse, HttpTransport, TransportError};
use js_sys::Uint8Array;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;

use crate::js_message;

#[derive(Clone, Copy, Default)]
pub struct FetchTransport;

impl HttpTransport for FetchTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        send(request).await.map_err(|e| TransportError(js_message(e)))
    }
}

async fn send(request: HttpRequest) -> Result<HttpResponse, JsValue> {
    let init = web_sys::RequestInit::new();
    init.set_method(request.method.as_str());
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    if let Some(body) = &request.body {
        init.set_body(&JsValue::from_str(body));
    }
    if let Some(millis) = request.timeout_ms {
        init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(u32::try_from(millis).unwrap_or(u32::MAX))));
    }
    let headers = web_sys::Headers::new()?;
    for (name, value) in &request.headers {
        headers.append(name, value)?;
    }
    init.set_headers(&headers);

    // A server address typed nowhere: paths are against the page's own origin.
    let target = web_sys::Request::new_with_str_and_init(&request.url, &init)?;
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&target)).await?.dyn_into()?;
    let body = JsFuture::from(response.array_buffer()?).await?;

    let mut headers = Vec::new();
    if let Some(entries) = js_sys::try_iter(&response.headers())? {
        for entry in entries {
            let pair: js_sys::Array = entry?.dyn_into()?;
            headers.push((pair.get(0).as_string().unwrap_or_default(), pair.get(1).as_string().unwrap_or_default()));
        }
    }
    Ok(HttpResponse { status: response.status(), status_text: response.status_text(), headers, body: Uint8Array::new(&body).to_vec() })
}
