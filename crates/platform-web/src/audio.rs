//! Web Audio as a plain output for our mixer: an `AudioWorklet` plays what the page renders, and asks for more as it
//! runs low. Its messages reach a background tab too, unlike the page's timers, so they also drive the host.

use std::cell::RefCell;
use std::rc::Rc;

use beatseam_core::audio::DecodedAudio;
use js_sys::{Float32Array, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

use crate::js_message;

/// Keeps a queue of rendered stereo chunks and asks for another whenever there are fewer than `target` frames of it.
const WORKLET: &str = r#"
class BeatseamOutput extends AudioWorkletProcessor {
  constructor() {
    super();
    this.queue = [];
    this.offset = 0;
    this.queued = 0;
    this.asked = false;
    this.target = 8192;
    this.port.onmessage = (event) => {
      this.queue.push(event.data);
      this.queued += event.data.length / 2;
      this.asked = false;
    };
  }
  process(_inputs, outputs) {
    const [left, right = left] = outputs[0];
    for (let i = 0; i < left.length; i++) {
      const chunk = this.queue[0];
      if (!chunk) { left[i] = 0; right[i] = 0; continue; }
      left[i] = chunk[this.offset];
      right[i] = chunk[this.offset + 1];
      this.offset += 2;
      this.queued--;
      if (this.offset >= chunk.length) { this.queue.shift(); this.offset = 0; }
    }
    if (!this.asked && this.queued < this.target) {
      this.asked = true;
      this.port.postMessage(this.target);
    }
    return true;
  }
}
registerProcessor('beatseam-output', BeatseamOutput);
"#;

/// Frames rendered per request: about a tenth of a second, which is also how long pause and volume take to be heard.
const CHUNK_FRAMES: usize = 4096;

type Render = Box<dyn FnMut(&mut [f32])>;

/// The worklet's node and the handler answering its requests.
type Output = (web_sys::AudioWorkletNode, Closure<dyn FnMut(web_sys::MessageEvent)>);

#[derive(Clone)]
pub struct WebAudio {
    context: web_sys::AudioContext,
    /// Kept alive for as long as the output plays.
    node: Rc<RefCell<Option<Output>>>,
}

impl WebAudio {
    pub fn new() -> Result<Self, String> {
        let context = web_sys::AudioContext::new().map_err(js_message)?;
        Ok(Self { context, node: Rc::default() })
    }

    pub fn sample_rate(&self) -> u32 {
        self.context.sample_rate() as u32
    }

    /// Browsers hold audio back until the person has interacted with the page; call this from a click or key press.
    pub fn resume(&self) {
        let _ = self.context.resume();
    }

    /// Starts playing. `render` fills an interleaved stereo buffer with the next frames.
    pub async fn start(&self, mut render: impl FnMut(&mut [f32]) + 'static) -> Result<(), String> {
        self.start_inner(Box::new(move |out| render(out))).await.map_err(js_message)
    }

    async fn start_inner(&self, mut render: Render) -> Result<(), JsValue> {
        let parts = js_sys::Array::of1(&JsValue::from_str(WORKLET));
        let options = web_sys::BlobPropertyBag::new();
        options.set_type("text/javascript");
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let added = JsFuture::from(self.context.audio_worklet()?.add_module(&url)?).await;
        let _ = web_sys::Url::revoke_object_url(&url);
        added?;

        let options = web_sys::AudioWorkletNodeOptions::new();
        options.set_output_channel_count(&js_sys::Array::of1(&JsValue::from_f64(2.0)));
        let node = web_sys::AudioWorkletNode::new_with_options(&self.context, "beatseam-output", &options)?;
        node.connect_with_audio_node(&self.context.destination())?;

        let port = node.port()?;
        let reply = port.clone();
        let mut buffer = vec![0.0f32; CHUNK_FRAMES * 2];
        let on_message = Closure::new(move |_: web_sys::MessageEvent| {
            render(&mut buffer);
            let chunk = Float32Array::from(buffer.as_slice());
            let _ = reply.post_message_with_transferable(&chunk, &js_sys::Array::of1(&chunk.buffer()));
        });
        port.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        *self.node.borrow_mut() = Some((node, on_message));
        Ok(())
    }
}

/// Decodes a whole file with the browser's codecs, at the output's sample rate.
pub async fn decode_audio(audio: WebAudio, bytes: Vec<u8>) -> Result<DecodedAudio, String> {
    let array = Uint8Array::from(bytes.as_slice()).buffer();
    let promise = audio.context.decode_audio_data(&array).map_err(js_message)?;
    let buffer: web_sys::AudioBuffer = JsFuture::from(promise).await.map_err(js_message)?.dyn_into().map_err(js_message)?;
    let channel_data = (0..buffer.number_of_channels()).map(|c| buffer.get_channel_data(c).map_err(js_message)).collect::<Result<Vec<_>, _>>()?;
    Ok(DecodedAudio { sample_rate: buffer.sample_rate() as u32, channel_data, stream: None })
}
