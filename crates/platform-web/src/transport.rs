//! [`HttpTransport`] over `fetch`. Cookies go along for the server this page came from, which is how the web app is
//! signed in.

use std::cell::RefCell;
use std::sync::Arc;
use std::task::Waker;

use beatseam_core::audio::{GrowingBytes, GrowingWriter, MediaBytes};
use beatseam_core::http::{HttpRequest, HttpResponse, HttpTransport, TransportError};
use js_sys::Uint8Array;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

use crate::js_message;

#[derive(Clone, Copy, Default)]
pub struct FetchTransport;

impl HttpTransport for FetchTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        send(request).await.map_err(|e| TransportError(js_message(e)))
    }

    /// The file downloads from now on, and is read as it arrives.
    fn open_media(&self, url: &str, headers: &[(String, String)]) -> Option<Box<dyn MediaBytes>> {
        let (writer, bytes) = GrowingBytes::new(Some(Arc::new(breathe)));
        let (url, headers) = (url.to_owned(), headers.to_vec());
        wasm_bindgen_futures::spawn_local(async move {
            let result = download(&url, &headers, &writer).await;
            writer.finish(result.map_err(js_message));
        });
        Some(Box::new(bytes))
    }
}

/// How much of the file's end is fetched ahead of the rest.
const TAIL_BYTES: u32 = 128 * 1024;

thread_local! {
    static WAITING: RefCell<Vec<Waker>> = const { RefCell::new(Vec::new()) };
    static CHANNEL: Option<web_sys::MessageChannel> = web_sys::MessageChannel::new().ok().inspect(|channel| {
        let wake = Closure::<dyn FnMut()>::new(|| WAITING.take().into_iter().for_each(Waker::wake));
        channel.port1().set_onmessage(Some(wake.as_ref().unchecked_ref()));
        wake.forget();
    });
}

/// A message to ourselves: the page gets its turn first, and unlike a timer it isn't slowed in a background tab.
fn breathe(waker: Waker) {
    WAITING.with_borrow_mut(|w| w.push(waker));
    CHANNEL.with(|channel| match channel {
        Some(channel) => {
            let _ = channel.port2().post_message(&JsValue::NULL);
        }
        None => WAITING.take().into_iter().for_each(Waker::wake),
    });
}

async fn get(url: &str, headers: &[(String, String)], range: Option<String>) -> Result<web_sys::Response, JsValue> {
    let init = web_sys::RequestInit::new();
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let all = web_sys::Headers::new()?;
    for (name, value) in headers {
        all.append(name, value)?;
    }
    if let Some(range) = range {
        all.append("Range", &range)?;
    }
    init.set_headers(&all);
    let target = web_sys::Request::new_with_str_and_init(url, &init)?;
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&target)).await?.dyn_into()?;
    if !response.ok() {
        return Err(js_sys::Error::new(&format!("The server answered {}", response.status())).into());
    }
    Ok(response)
}

async fn download(url: &str, headers: &[(String, String)], writer: &GrowingWriter) -> Result<(), JsValue> {
    let tail = get(url, headers, Some(format!("bytes=-{TAIL_BYTES}"))).await?;
    // `bytes 100-199/200`: the last number is the whole file's length.
    let total = tail.headers().get("content-range")?.and_then(|r| r.rsplit_once('/')?.1.parse::<u64>().ok());
    if let Some(total) = total {
        let body = Uint8Array::new(&JsFuture::from(tail.array_buffer()?).await?).to_vec();
        writer.set_tail(body);
        writer.set_total(total);
    }

    let response = get(url, headers, None).await?;
    let stream = response.body().ok_or_else(|| JsValue::from_str("The server sent no audio"))?;
    let reader: web_sys::ReadableStreamDefaultReader = stream.get_reader().dyn_into()?;
    loop {
        if writer.abandoned() {
            let _ = reader.cancel();
            return Ok(());
        }
        let next = JsFuture::from(reader.read()).await?;
        if js_sys::Reflect::get(&next, &JsValue::from_str("done"))?.is_truthy() {
            return Ok(());
        }
        let chunk: Uint8Array = js_sys::Reflect::get(&next, &JsValue::from_str("value"))?.dyn_into()?;
        writer.push(&chunk.to_vec());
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
