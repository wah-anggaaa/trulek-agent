//! Bounded backend HTTP adapter selected by native desktop startup.
//! Supported provider protocols may use the single host-defined read_file tool.
//! Tests alone can inject a loopback endpoint with a hard-coded synthetic key.
use super::{
    credentials::CredentialLease,
    provider::{Chunk, Context, Control, Failure, Provider, TextStream},
    MAX_CONTEXT_BYTES, MAX_INPUT_BYTES, MAX_OUTPUT_BYTES,
};
use reqwest::{
    header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE},
    Client, Response, Url,
};
use std::{future::Future, time::Duration};
use zeroize::Zeroizing;
mod worker;
use worker::{Frame, Frames, JobControl, Pool, Sender};

const MAX_WIRE: usize = 1_048_576;
const MAX_EVENT: usize = 65_536;
const MAX_EVENTS: usize = 4096;
const MAX_TOOL_ARGUMENTS: usize = 8192;
const POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Protocol {
    #[default]
    OpenAi,
    Anthropic,
    Gemini,
}
pub struct HttpTextProvider {
    endpoint: Url,
    protocol: Protocol,
    custom: bool,
    model: String,
    authorization: HeaderValue,
    revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(test)]
    test_pool: Option<std::sync::Arc<Pool>>,
}
impl std::fmt::Debug for HttpTextProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HttpTextProvider([REDACTED])")
    }
}
impl HttpTextProvider {
    pub fn new(lease: CredentialLease) -> Result<Self, Failure> {
        use super::provider::ProviderPreset;
        let protocol = match lease.config().preset() {
            ProviderPreset::Anthropic => Protocol::Anthropic,
            ProviderPreset::Gemini => Protocol::Gemini,
            _ => Protocol::OpenAi,
        };
        let mut endpoint = Url::parse(&lease.endpoint()).map_err(|_| Failure::Unavailable)?;
        if protocol == Protocol::Anthropic {
            endpoint = Url::parse(&format!("{}/messages", lease.config().base_url()))
                .map_err(|_| Failure::Unavailable)?;
        }
        if protocol == Protocol::Gemini {
            endpoint = Url::parse(&format!("{}/models/", lease.config().base_url()))
                .map_err(|_| Failure::Unavailable)?;
            endpoint
                .path_segments_mut()
                .map_err(|_| Failure::Protocol)?
                .pop_if_empty()
                .push(&format!("{}:streamGenerateContent", lease.config().model()));
        }
        let custom = lease.config().preset() == ProviderPreset::Custom;
        // Custom endpoints follow the reference policy (http allowed for local models);
        // provider presets stay pinned to https.
        if !(endpoint.scheme() == "https" || (custom && endpoint.scheme() == "http"))
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            return Err(Failure::Unavailable);
        }
        let origin = endpoint.origin().ascii_serialization();
        let key = lease
            .api_key_for_origin(&origin)
            .map_err(|_| Failure::Auth)?;
        let mut bytes = Zeroizing::new(if protocol == Protocol::OpenAi {
            b"Bearer ".to_vec()
        } else {
            Vec::new()
        });
        bytes.extend_from_slice(key);
        let mut authorization = HeaderValue::from_bytes(&bytes).map_err(|_| Failure::Auth)?;
        authorization.set_sensitive(true);
        Ok(Self {
            endpoint,
            protocol,
            custom,
            model: lease.config().model().into(),
            authorization,
            revoked: lease.revocation(),
            #[cfg(test)]
            test_pool: None,
        })
    }
    fn client_with_pin(
        https: bool,
        pin: Option<(String, Vec<std::net::SocketAddr>)>,
    ) -> Result<Client, Failure> {
        let builder = Client::builder()
            .https_only(https)
            .no_proxy()
            // Defense against feature unification enabling auto-decompression.
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .referer(false)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(600));
        let builder = if let Some((host, addresses)) = pin {
            builder.resolve_to_addrs(&host, &addresses)
        } else {
            builder
        };
        builder.build().map_err(|_| Failure::Unavailable)
    }
    #[cfg(test)]
    fn local_test(address: std::net::SocketAddr) -> Self {
        assert!(address.ip().is_loopback());
        let mut authorization = HeaderValue::from_static("Bearer synthetic-loopback-only");
        authorization.set_sensitive(true);
        Self {
            endpoint: Url::parse(&format!("http://{address}/v1/chat/completions")).unwrap(),
            protocol: Protocol::OpenAi,
            custom: false,
            model: "test-model".into(),
            authorization,
            revoked: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            test_pool: Some(Pool::isolated()),
        }
    }
}
fn wait<T, F, Fut>(
    rt: &tokio::runtime::Runtime,
    control: &JobControl,
    operation: F,
) -> Result<T, Failure>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T, reqwest::Error>>,
{
    rt.block_on(async {
        // Reqwest can initialize timers/reactor handles when send() is called,
        // not only when polled. Construct AND poll under this owned runtime.
        let mut future = Box::pin(operation());
        loop {
            control.check()?;
            let interval = POLL.min(control.remaining()?);
            match tokio::time::timeout(interval, future.as_mut()).await {
                Ok(result) => {
                    control.check()?;
                    return result.map_err(|e| {
                        if e.is_timeout() {
                            Failure::Timeout
                        } else {
                            Failure::Io
                        }
                    });
                }
                Err(_) => {
                    continue;
                }
            }
        }
    })
}
impl Provider for HttpTextProvider {
    fn open(&self, context: &Context, control: &Control) -> Result<Box<dyn TextStream>, Failure> {
        let guarded = control.guarded(self.revoked.clone());
        let control = &guarded;
        control.check()?;
        if context.user_text.trim().is_empty()
            || context.user_text.len() > MAX_INPUT_BYTES
            || context.user_text.contains('\0')
            || context.history.len() > 20
            || !matches!(context.locale.as_str(), "id" | "en")
        {
            return Err(Failure::Protocol);
        }
        let mut bytes = context.user_text.len();
        let mut messages = Vec::new();
        for (user, assistant) in &context.history {
            bytes = bytes
                .checked_add(user.len())
                .and_then(|b| b.checked_add(assistant.len()))
                .ok_or(Failure::OutputLimit)?;
            if bytes > MAX_CONTEXT_BYTES || user.contains('\0') || assistant.contains('\0') {
                return Err(Failure::OutputLimit);
            }
            messages.push(serde_json::json!({"role":"user","content":user}));
            messages.push(serde_json::json!({"role":"assistant","content":assistant}));
        }
        messages.push(serde_json::json!({"role":"user","content":context.user_text}));
        if let Some(result) = &context.native_tool_result {
            if !matches!(
                self.protocol,
                Protocol::OpenAi | Protocol::Anthropic | Protocol::Gemini
            ) || (result.call_id.is_empty() && self.protocol != Protocol::Gemini)
                || (!result.call_id.is_empty() && !valid_tool_call_id(&result.call_id))
                || result.name != "read_file"
                || result.arguments.len() > MAX_TOOL_ARGUMENTS
                || result.content.len() > 40 * 1024
            {
                return Err(Failure::Protocol);
            }
            bytes = bytes
                .checked_add(result.arguments.len())
                .and_then(|size| size.checked_add(result.content.len()))
                .ok_or(Failure::OutputLimit)?;
            if bytes > MAX_CONTEXT_BYTES {
                return Err(Failure::OutputLimit);
            }
            let arguments: serde_json::Value =
                serde_json::from_str(&result.arguments).map_err(|_| Failure::Protocol)?;
            if !arguments.is_object() {
                return Err(Failure::Protocol);
            }
            let content: serde_json::Value =
                serde_json::from_str(&result.content).map_err(|_| Failure::Protocol)?;
            match self.protocol {
                Protocol::OpenAi => {
                    messages.push(
                        serde_json::json!({"role":"assistant","content":null,"tool_calls":[{"id":result.call_id,"type":"function","function":{"name":result.name,"arguments":serde_json::to_string(&arguments).map_err(|_|Failure::Protocol)?}}]})
                    );
                    messages.push(
                        serde_json::json!({"role":"tool","tool_call_id":result.call_id,"content":result.content})
                    );
                }
                Protocol::Anthropic => {
                    messages.push(
                        serde_json::json!({"role":"assistant","content":[{"type":"tool_use","id":result.call_id,"name":result.name,"input":arguments}]})
                    );
                    messages.push(
                        serde_json::json!({"role":"user","content":[{"type":"tool_result","tool_use_id":result.call_id,"content":result.content}]})
                    );
                }
                Protocol::Gemini => {
                    let mut function_call = serde_json::json!({
                        "name": result.name,
                        "args": arguments
                    });
                    let mut function_response = serde_json::json!({
                        "name": result.name,
                        "response": {"files": content}
                    });
                    if !result.call_id.is_empty() {
                        function_call["id"] = serde_json::json!(result.call_id);
                        function_response["id"] = serde_json::json!(result.call_id);
                    }
                    messages.push(serde_json::json!({
                        "role": "model",
                        "parts": [{"functionCall": function_call}]
                    }));
                    messages.push(serde_json::json!({
                        "role": "user",
                        "parts": [{"functionResponse": function_response}]
                    }));
                }
            }
        }
        // Locale is not converted into untrusted system authority. Filesystem
        // content enters only as a host-approved, bounded native tool result.
        let allow_native_tools = context.native_read_tool;
        let tool_description =
            "Read 1 to 4 relative project text files. The host will ask the user for approval before reading.";
        let body = match self.protocol {
            Protocol::OpenAi => {
                let mut body =
                    serde_json::json!({"model":self.model,"stream":true,"messages":messages});
                if allow_native_tools {
                    body["tools"] = serde_json::json!([{"type":"function","function":{"name":"read_file","description":tool_description,"parameters":{"type":"object","properties":{"paths":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"string"}}},"required":["paths"],"additionalProperties":false}}}]);
                    body["tool_choice"] = serde_json::json!("auto");
                }
                body
            }
            Protocol::Anthropic => {
                let mut body = serde_json::json!({"model":self.model,"stream":true,"max_tokens":4096,"messages":messages});
                if allow_native_tools {
                    body["tools"] = serde_json::json!([{"name":"read_file","description":tool_description,"input_schema":{"type":"object","properties":{"paths":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"string"}}},"required":["paths"],"additionalProperties":false}}]);
                    body["tool_choice"] = serde_json::json!({"type":"auto"});
                }
                body
            }
            Protocol::Gemini => {
                let contents = messages
                    .iter()
                    .map(|message| {
                        if message.get("parts").is_some() {
                            message.clone()
                        } else {
                            serde_json::json!({
                            "role": if message["role"] == "assistant" { "model" } else { "user" },
                            "parts": [{"text":message["content"]}]
                        })
                        }
                    })
                    .collect::<Vec<_>>();
                let mut body = serde_json::json!({"contents":contents,"generationConfig":{"maxOutputTokens":4096}});
                if allow_native_tools {
                    body["tools"] = serde_json::json!([{"functionDeclarations":[{"name":"read_file","description":tool_description,"parameters":{"type":"OBJECT","properties":{"paths":{"type":"ARRAY","items":{"type":"STRING"},"minItems":1,"maxItems":4}},"required":["paths"]}}]}]);
                    body["toolConfig"] = serde_json::json!({"functionCallingConfig":{"mode":"AUTO","allowedFunctionNames":["read_file"]}});
                }
                body
            }
        };
        let body = serde_json::to_vec(&body).map_err(|_| Failure::Protocol)?;
        control.check()?;
        let (mut frames, sender) = Frames::pipe(control.clone());
        #[cfg(test)]
        let pool = match &self.test_pool {
            Some(pool) => pool.clone(),
            None => Pool::global()?,
        };
        #[cfg(not(test))]
        let pool = Pool::global()?;
        let endpoint = self.endpoint.clone();
        let authorization = self.authorization.clone();
        let protocol = self.protocol;
        let custom = self.custom;
        pool.submit(Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                produce(
                    endpoint,
                    authorization,
                    body,
                    &sender,
                    protocol,
                    custom,
                    allow_native_tools,
                )
            }))
            .unwrap_or(Err(Failure::Io));
            if let Err(error) = result {
                let _ = sender.send(Frame::Failed(error));
            }
        }))?;
        frames.wait_ready(control)?;
        Ok(Box::new(frames))
    }
}

// All potentially blocking client/TLS initialization,DNS,request I/O and runtime
// destruction stay on a fixed worker. A timed-out caller never owns/joins them.
fn produce(
    endpoint: Url,
    authorization: HeaderValue,
    body: Vec<u8>,
    sender: &Sender,
    protocol: Protocol,
    custom: bool,
    allow_native_tools: bool,
) -> Result<(), Failure> {
    let control = &sender.control;
    control.check()?;
    let pin = if custom {
        Some(resolve_public(&endpoint)?)
    } else {
        None
    };
    let client = HttpTextProvider::client_with_pin(endpoint.scheme() == "https", pin)?;
    control.check()?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        // Default system DNS/platform helpers cannot create unbounded blocking
        // threads per job. Stuck teardown keeps this worker's slot occupied.
        .max_blocking_threads(2)
        .build()
        .map_err(|_| Failure::Unavailable)?;
    let mut endpoint = endpoint;
    if protocol == Protocol::Gemini {
        endpoint.query_pairs_mut().append_pair("alt", "sse");
    }
    let request = client.post(endpoint);
    let request = match protocol {
        Protocol::OpenAi => request.header(AUTHORIZATION, authorization),
        Protocol::Anthropic => request
            .header("x-api-key", authorization)
            .header("anthropic-version", "2023-06-01"),
        Protocol::Gemini => request.header("x-goog-api-key", authorization),
    };
    let request = request
        .header(CONTENT_TYPE, "application/json")
        .header("accept", "text/event-stream")
        .timeout(control.remaining()?)
        .body(body);
    let mut response: Response = wait(&rt, control, || request.send())?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 => {
            return Err(Failure::Auth);
        }
        429 => {
            return Err(Failure::RateLimit);
        }
        300..=399 => {
            return Err(Failure::Protocol);
        }
        _ => {
            return Err(Failure::Io);
        }
    }
    let mime = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("text/event-stream")
    {
        return Err(Failure::Protocol);
    }
    if response.headers().contains_key("content-encoding")
        || response
            .content_length()
            .is_some_and(|n| n > (MAX_WIRE as u64))
    {
        return Err(Failure::OutputLimit);
    }
    sender.send(Frame::Ready)?;
    let mut parser = Sse {
        protocol,
        allow_native_tools,
        ..Sse::default()
    };
    loop {
        control.check()?;
        if let Some(chunk) = parser.next()? {
            let done = matches!(chunk, Chunk::Done);
            sender.send(Frame::Chunk(chunk))?;
            if done {
                return Ok(());
            }
        } else {
            let bytes = wait(&rt, control, || response.chunk())?.ok_or(Failure::Protocol)?;
            parser.feed(&bytes)?;
        }
    }
}
fn valid_tool_call_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}
#[derive(Default)]
struct PartialToolCall {
    id: Option<String>,
    name: Option<String>,
    arguments: String,
}
#[derive(Default)]
struct Sse {
    protocol: Protocol,
    allow_native_tools: bool,
    tool_call: Option<PartialToolCall>,
    pending_done: bool,
    buffer: Vec<u8>,
    data: Vec<u8>,
    wire: usize,
    output: usize,
    events: usize,
    saw_line: bool,
    cr: bool,
    finished: bool,
}
impl Sse {
    fn native_event(&mut self, v: &serde_json::Value) -> Result<Option<Chunk>, Failure> {
        if self.protocol == Protocol::Anthropic {
            match v["type"].as_str().ok_or(Failure::Protocol)? {
                "message_start" => {
                    if v["message"]["role"] != "assistant" {
                        return Err(Failure::Protocol);
                    }
                }
                "content_block_start" => match v["content_block"]["type"].as_str() {
                    Some("text") => {
                        if self.tool_call.is_some() {
                            return Err(Failure::Protocol);
                        }
                        if let Some(text) = v["content_block"]["text"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                        {
                            return Ok(Some(Chunk::Text(text.into())));
                        }
                    }
                    Some("thinking") => (),
                    Some("tool_use") if self.allow_native_tools && self.tool_call.is_none() => {
                        let id = v["content_block"]["id"]
                            .as_str()
                            .filter(|id| valid_tool_call_id(id))
                            .ok_or(Failure::Protocol)?;
                        let name = v["content_block"]["name"]
                            .as_str()
                            .filter(|name| !name.is_empty() && name.len() <= 64)
                            .ok_or(Failure::Protocol)?;
                        let input = &v["content_block"]["input"];
                        if !input.is_object()
                            || input.as_object().is_some_and(|map| !map.is_empty())
                        {
                            return Err(Failure::Protocol);
                        }
                        self.tool_call = Some(PartialToolCall {
                            id: Some(id.to_owned()),
                            name: Some(name.to_owned()),
                            arguments: String::new(),
                        });
                    }
                    _ => {
                        return Err(Failure::Protocol);
                    }
                },
                "content_block_delta" => match v["delta"]["type"].as_str() {
                    Some("text_delta") => {
                        if self.tool_call.is_some() {
                            return Err(Failure::Protocol);
                        }
                        return Ok(Some(Chunk::Text(
                            v["delta"]["text"].as_str().ok_or(Failure::Protocol)?.into(),
                        )));
                    }
                    Some("input_json_delta") if self.allow_native_tools => {
                        let partial = self.tool_call.as_mut().ok_or(Failure::Protocol)?;
                        let json = v["delta"]["partial_json"]
                            .as_str()
                            .ok_or(Failure::Protocol)?;
                        if partial.arguments.len().saturating_add(json.len()) > MAX_TOOL_ARGUMENTS {
                            return Err(Failure::OutputLimit);
                        }
                        partial.arguments.push_str(json);
                    }
                    Some("thinking_delta" | "signature_delta") => (),
                    _ => {
                        return Err(Failure::Protocol);
                    }
                },
                "message_delta" => match v["delta"]["stop_reason"].as_str() {
                    Some("end_turn" | "stop_sequence") if self.tool_call.is_none() => {
                        self.finished = true;
                    }
                    Some("tool_use") if self.allow_native_tools => {
                        let call = self.tool_call.take().ok_or(Failure::Protocol)?;
                        let arguments: serde_json::Value =
                            serde_json::from_str(&call.arguments).map_err(|_| Failure::Protocol)?;
                        if !arguments.is_object() {
                            return Err(Failure::Protocol);
                        }
                        self.finished = true;
                        return Ok(Some(Chunk::ToolCall {
                            id: call.id.ok_or(Failure::Protocol)?,
                            name: call.name.ok_or(Failure::Protocol)?,
                            arguments: call.arguments,
                        }));
                    }
                    Some("max_tokens") => {
                        return Err(Failure::OutputLimit);
                    }
                    _ => {
                        return Err(Failure::Protocol);
                    }
                },
                "message_stop" => {
                    if !self.finished {
                        return Err(Failure::Protocol);
                    }
                    return Ok(Some(Chunk::Done));
                }
                "content_block_stop" | "ping" => (),
                _ => {
                    return Err(Failure::Protocol);
                }
            }
            return Ok(None);
        }
        if v["promptFeedback"].get("blockReason").is_some() {
            return Err(Failure::Protocol);
        }
        let candidates = v["candidates"].as_array().ok_or(Failure::Protocol)?;
        if candidates.len() != 1 {
            return Err(Failure::Protocol);
        }
        let candidate = &candidates[0];
        let mut text = String::new();
        if let Some(parts) = candidate["content"]["parts"].as_array() {
            for part in parts {
                if part["thought"] == true {
                    continue;
                }
                if let Some(function) = part.get("functionCall") {
                    if !self.allow_native_tools || self.tool_call.is_some() || !text.is_empty() {
                        return Err(Failure::Protocol);
                    }
                    let name = function["name"]
                        .as_str()
                        .filter(|name| !name.is_empty() && name.len() <= 64)
                        .ok_or(Failure::Protocol)?;
                    let args = function
                        .get("args")
                        .filter(|args| args.is_object())
                        .ok_or(Failure::Protocol)?;
                    let id = match function.get("id") {
                        Some(value) => value
                            .as_str()
                            .filter(|id| valid_tool_call_id(id))
                            .ok_or(Failure::Protocol)?,
                        None => "",
                    };
                    let arguments = serde_json::to_string(args).map_err(|_| Failure::Protocol)?;
                    if arguments.len() > MAX_TOOL_ARGUMENTS {
                        return Err(Failure::OutputLimit);
                    }
                    self.tool_call = Some(PartialToolCall {
                        id: Some(id.to_owned()),
                        name: Some(name.to_owned()),
                        arguments,
                    });
                } else if let Some(value) = part.get("text") {
                    text.push_str(value.as_str().ok_or(Failure::Protocol)?);
                } else {
                    return Err(Failure::Protocol);
                }
            }
        }
        if !text.is_empty() && self.tool_call.is_some() {
            return Err(Failure::Protocol);
        }
        if let Some(reason) = candidate["finishReason"].as_str() {
            match reason {
                "STOP" | "FUNCTION_CALL" => {
                    if let Some(call) = self.tool_call.take() {
                        self.pending_done = true;
                        return Ok(Some(Chunk::ToolCall {
                            id: call.id.ok_or(Failure::Protocol)?,
                            name: call.name.ok_or(Failure::Protocol)?,
                            arguments: call.arguments,
                        }));
                    }
                    self.pending_done = true;
                }
                "MAX_TOKENS" => {
                    return Err(Failure::OutputLimit);
                }
                _ => {
                    return Err(Failure::Protocol);
                }
            }
        }
        if !text.is_empty() {
            return Ok(Some(Chunk::Text(text)));
        }
        if self.pending_done {
            self.pending_done = false;
            return Ok(Some(Chunk::Done));
        }
        Ok(None)
    }
    fn feed(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        self.wire = self
            .wire
            .checked_add(bytes.len())
            .ok_or(Failure::OutputLimit)?;
        if self.wire > MAX_WIRE || self.buffer.len() + bytes.len() > MAX_WIRE {
            return Err(Failure::OutputLimit);
        }
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }
    fn next(&mut self) -> Result<Option<Chunk>, Failure> {
        if self.pending_done {
            self.pending_done = false;
            return Ok(Some(Chunk::Done));
        }
        loop {
            if self.cr {
                if self.buffer.is_empty() {
                    return Ok(None);
                }
                if self.buffer[0] == b'\n' {
                    self.buffer.remove(0);
                }
                self.cr = false;
            }
            let Some(end) = self.buffer.iter().position(|b| matches!(b, b'\n' | b'\r')) else {
                if self.buffer.len() + self.data.len() > MAX_EVENT {
                    return Err(Failure::OutputLimit);
                }
                return Ok(None);
            };
            if end + self.data.len() > MAX_EVENT {
                return Err(Failure::OutputLimit);
            }
            let mut line = self.buffer.drain(..=end).collect::<Vec<_>>();
            self.cr = line.pop() == Some(b'\r');
            if !self.saw_line {
                self.saw_line = true;
                if line.starts_with(&[0xef, 0xbb, 0xbf]) {
                    line.drain(..3);
                }
            }
            std::str::from_utf8(&line).map_err(|_| Failure::Protocol)?;
            if line.is_empty() {
                if self.data.is_empty() {
                    continue;
                }
                self.events += 1;
                if self.events > MAX_EVENTS {
                    return Err(Failure::OutputLimit);
                }
                self.data.pop();
                let data = std::mem::take(&mut self.data);
                if data == b"[DONE]" {
                    if self.protocol != Protocol::OpenAi || self.tool_call.is_some() {
                        return Err(Failure::Protocol);
                    }
                    return Ok(Some(Chunk::Done));
                }
                let value: serde_json::Value =
                    serde_json::from_slice(&data).map_err(|_| Failure::Protocol)?;
                if value.get("error").is_some()
                    || (self.finished && self.protocol == Protocol::OpenAi)
                {
                    return Err(Failure::Protocol);
                }
                if self.protocol != Protocol::OpenAi {
                    if let Some(chunk) = self.native_event(&value)? {
                        if let Chunk::Text(text) = &chunk {
                            if text.contains('\0') {
                                return Err(Failure::Protocol);
                            }
                            self.output = self
                                .output
                                .checked_add(text.len())
                                .ok_or(Failure::OutputLimit)?;
                            if self.output > MAX_OUTPUT_BYTES {
                                return Err(Failure::OutputLimit);
                            }
                        }
                        return Ok(Some(chunk));
                    }
                    continue;
                }
                let choices = value
                    .get("choices")
                    .and_then(|v| v.as_array())
                    .ok_or(Failure::Protocol)?;
                if choices.len() != 1 {
                    return Err(Failure::Protocol);
                }
                let choice = &choices[0];
                if choice.get("index").is_some_and(|v| v.as_u64() != Some(0)) {
                    return Err(Failure::Protocol);
                }
                let delta = choice
                    .get("delta")
                    .and_then(|v| v.as_object())
                    .ok_or(Failure::Protocol)?;
                if delta.contains_key("function_call")
                    || delta.get("refusal").is_some_and(|v| !v.is_null())
                {
                    return Err(Failure::Protocol);
                }
                if let Some(calls) = delta.get("tool_calls") {
                    if !self.allow_native_tools
                        || !calls.is_array()
                        || calls.as_array().is_none_or(|calls| calls.len() != 1)
                    {
                        return Err(Failure::Protocol);
                    }
                    let call = &calls[0];
                    if call
                        .get("index")
                        .is_some_and(|index| index.as_u64() != Some(0))
                        || call
                            .get("type")
                            .is_some_and(|kind| kind.as_str() != Some("function"))
                    {
                        return Err(Failure::Protocol);
                    }
                    let function = call.get("function").ok_or(Failure::Protocol)?;
                    let partial = self.tool_call.get_or_insert_with(PartialToolCall::default);
                    if let Some(id) = call.get("id") {
                        let id = id
                            .as_str()
                            .filter(|id| valid_tool_call_id(id))
                            .ok_or(Failure::Protocol)?;
                        if partial.id.as_deref().is_some_and(|previous| previous != id) {
                            return Err(Failure::Protocol);
                        }
                        partial.id = Some(id.to_owned());
                    }
                    if let Some(name) = function.get("name") {
                        let name = name
                            .as_str()
                            .filter(|name| !name.is_empty() && name.len() <= 64)
                            .ok_or(Failure::Protocol)?;
                        if partial
                            .name
                            .as_deref()
                            .is_some_and(|previous| previous != name)
                        {
                            return Err(Failure::Protocol);
                        }
                        partial.name = Some(name.to_owned());
                    }
                    if let Some(arguments) = function.get("arguments") {
                        let arguments = arguments.as_str().ok_or(Failure::Protocol)?;
                        if partial.arguments.len().saturating_add(arguments.len())
                            > MAX_TOOL_ARGUMENTS
                        {
                            return Err(Failure::OutputLimit);
                        }
                        partial.arguments.push_str(arguments);
                    }
                    if delta
                        .get("content")
                        .is_some_and(|content| !content.is_null())
                    {
                        return Err(Failure::Protocol);
                    }
                }
                if let Some(role) = delta.get("role") {
                    if role.as_str() != Some("assistant") {
                        return Err(Failure::Protocol);
                    }
                }
                if let Some(reason) = choice.get("finish_reason").filter(|v| !v.is_null()) {
                    match reason.as_str() {
                        Some("stop") if self.tool_call.is_none() => {
                            self.finished = true;
                        }
                        Some("tool_calls") if self.allow_native_tools => {
                            let call = self.tool_call.take().ok_or(Failure::Protocol)?;
                            let id = call.id.ok_or(Failure::Protocol)?;
                            let name = call.name.ok_or(Failure::Protocol)?;
                            if call.arguments.is_empty() {
                                return Err(Failure::Protocol);
                            }
                            let arguments: serde_json::Value =
                                serde_json::from_str(&call.arguments)
                                    .map_err(|_| Failure::Protocol)?;
                            if !arguments.is_object() {
                                return Err(Failure::Protocol);
                            }
                            self.finished = true;
                            return Ok(Some(Chunk::ToolCall {
                                id,
                                name,
                                arguments: call.arguments,
                            }));
                        }
                        Some("length") => {
                            return Err(Failure::OutputLimit);
                        }
                        _ => {
                            return Err(Failure::Protocol);
                        }
                    }
                }
                if let Some(content) = delta.get("content").filter(|v| !v.is_null()) {
                    let text = content.as_str().ok_or(Failure::Protocol)?;
                    if text.contains('\0') {
                        return Err(Failure::Protocol);
                    }
                    self.output = self
                        .output
                        .checked_add(text.len())
                        .ok_or(Failure::OutputLimit)?;
                    if self.output > MAX_OUTPUT_BYTES {
                        return Err(Failure::OutputLimit);
                    }
                    if !text.is_empty() {
                        return Ok(Some(Chunk::Text(text.into())));
                    }
                }
            } else if !line.starts_with(b":") {
                let (field, value) = match line.iter().position(|b| *b == b':') {
                    Some(i) => (&line[..i], &line[i + 1..]),
                    None => (&line[..], &[][..]),
                };
                let value = value.strip_prefix(b" ").unwrap_or(value);
                if field == b"data" {
                    self.data.extend_from_slice(value);
                    self.data.push(b'\n');
                }
                if field == b"event"
                    && value != b"message"
                    && !(self.protocol == Protocol::Anthropic
                        && matches!(
                            value,
                            b"message_start"
                                | b"message_delta"
                                | b"message_stop"
                                | b"content_block_start"
                                | b"content_block_delta"
                                | b"content_block_stop"
                                | b"ping"
                                | b"error"
                        ))
                {
                    return Err(Failure::Protocol);
                }
            }
        }
    }
}

// Catalog requests share the fixed HTTP pool; timed-out native reads or DNS/TLS
// retain both their pool slot and coordinator admission until actual exit.
pub(crate) fn fetch_models(
    control: Control,
    load: impl (FnOnce() -> crate::error::Result<CredentialLease>) + Send + 'static,
    keep_alive: impl Send + 'static,
) -> crate::error::Result<Vec<String>> {
    use crate::error::AppError;
    control.check().map_err(|e| AppError::new(e.code()))?;
    let (_frames, sender) = Frames::pipe(control.clone());
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    Pool::global()
        .map_err(|e| AppError::new(e.code()))?
        .submit(Box::new(move || {
            let _keep_alive = keep_alive;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sender
                    .control
                    .check()
                    .map_err(|e| AppError::new(e.code()))?;
                let lease = load()?;
                let guarded = sender.control.guarded(lease.revocation());
                produce_models(lease, &guarded).map_err(|e| AppError::new(e.code()))
            }))
            .unwrap_or(Err(AppError::new("provider_io")));
            let _ = tx.send(result);
        }))
        .map_err(|e| AppError::new(e.code()))?;
    loop {
        control.check().map_err(|e| AppError::new(e.code()))?;
        match rx.recv_timeout(POLL) {
            Ok(result) => {
                control.check().map_err(|e| AppError::new(e.code()))?;
                return result;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => (),
            Err(_) => {
                return Err(AppError::new("provider_io"));
            }
        }
    }
}
const MAX_CATALOG_WIRE: usize = 8 * 1_048_576;
const MAX_CATALOG_ROWS: usize = 4096;
fn produce_models(lease: CredentialLease, control: &JobControl) -> Result<Vec<String>, Failure> {
    use super::provider::ProviderPreset;
    let preset = lease.config().preset();
    let mut endpoint = Url::parse(&format!("{}/models", lease.config().base_url()))
        .map_err(|_| Failure::Unavailable)?;
    match preset {
        ProviderPreset::Gemini => {
            endpoint.query_pairs_mut().append_pair("pageSize", "1000");
        }
        ProviderPreset::Anthropic => {
            endpoint.query_pairs_mut().append_pair("limit", "1000");
        }
        _ => (),
    }
    let key = lease
        .api_key_for_origin(&endpoint.origin().ascii_serialization())
        .map_err(|_| Failure::Auth)?;
    let mut bytes = Zeroizing::new(Vec::new());
    if !matches!(preset, ProviderPreset::Gemini | ProviderPreset::Anthropic) {
        bytes.extend_from_slice(b"Bearer ");
    }
    bytes.extend_from_slice(key);
    let mut auth = HeaderValue::from_bytes(&bytes).map_err(|_| Failure::Auth)?;
    auth.set_sensitive(true);
    read_models(endpoint, auth, control, preset)
}
/// Validate resolved addresses, then PIN the entire allowed answer set into reqwest.
/// No second DNS lookup/redirect/proxy can rebind the key to loopback/private hosts.
fn public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192
                    && (b == 168 || (b == 0 && (c == 0 || c == 2)) || (b == 88 && c == 99)))
                || (a == 198 && (b == 18 || b == 19 || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            // Conservative global-unicast only; exclude IETF special-purpose and documentation.
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
                && s[0] != 0x2002
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}
fn resolve_public(endpoint: &Url) -> Result<(String, Vec<std::net::SocketAddr>), Failure> {
    use std::net::ToSocketAddrs;
    let host = endpoint.host_str().ok_or(Failure::Protocol)?;
    let addresses: Vec<_> = (
        host,
        endpoint.port_or_known_default().ok_or(Failure::Protocol)?,
    )
        .to_socket_addrs()
        .map_err(|_| Failure::Io)?
        .take(17)
        .collect();
    if addresses.is_empty() || addresses.len() > 16 || addresses.iter().any(|a| !public_ip(a.ip()))
    {
        return Err(Failure::Protocol);
    }
    Ok((host.into(), addresses))
}
fn read_models(
    endpoint: Url,
    authorization: HeaderValue,
    control: &JobControl,
    preset: super::provider::ProviderPreset,
) -> Result<Vec<String>, Failure> {
    use super::provider::ProviderPreset;
    control.check()?;
    let pin = if preset == ProviderPreset::Custom {
        Some(resolve_public(&endpoint)?)
    } else {
        None
    };
    control.check()?;
    let client = HttpTextProvider::client_with_pin(endpoint.scheme() == "https", pin)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()
        .map_err(|_| Failure::Unavailable)?;
    let mut headers = reqwest::header::HeaderMap::new();
    match preset {
        ProviderPreset::Anthropic => {
            headers.insert("x-api-key", authorization);
            headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
        }
        ProviderPreset::Gemini => {
            headers.insert("x-goog-api-key", authorization);
        }
        _ => {
            headers.insert(AUTHORIZATION, authorization);
        }
    }
    headers.insert("accept", HeaderValue::from_static("application/json"));
    let mut endpoint = endpoint;
    let mut bytes_seen = 0usize;
    let mut rows_seen = 0usize;
    let mut ids = std::collections::BTreeSet::new();
    let mut cursors = std::collections::BTreeSet::new();
    for _ in 0..8 {
        let request = client
            .get(endpoint.clone())
            .headers(headers.clone())
            .timeout(control.remaining()?);
        let mut response = wait(&rt, control, || request.send())?;
        match response.status().as_u16() {
            200 => (),
            401 | 403 => {
                return Err(Failure::Auth);
            }
            429 => {
                return Err(Failure::RateLimit);
            }
            300..=399 => {
                return Err(Failure::Protocol);
            }
            _ => {
                return Err(Failure::Io);
            }
        }
        let mime = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("application/json")
        {
            return Err(Failure::Protocol);
        }
        if response.headers().contains_key("content-encoding")
            || response
                .content_length()
                .is_some_and(|n| n > (MAX_CATALOG_WIRE.saturating_sub(bytes_seen) as u64))
        {
            return Err(Failure::OutputLimit);
        }
        let mut body = Vec::new();
        while let Some(chunk) = wait(&rt, control, || response.chunk())? {
            if chunk.len() > MAX_CATALOG_WIRE.saturating_sub(bytes_seen) {
                return Err(Failure::OutputLimit);
            }
            bytes_seen += chunk.len();
            body.extend_from_slice(&chunk);
        }
        control.check()?;
        let page = parse_model_page(&body, preset)?;
        rows_seen += page.rows;
        if rows_seen > MAX_CATALOG_ROWS {
            return Err(Failure::OutputLimit);
        }
        ids.extend(page.ids);
        let Some(cursor) = page.next else {
            return Ok(ids.into_iter().collect());
        };
        if !cursors.insert(cursor.clone()) {
            return Err(Failure::Protocol);
        }
        // Only an opaque cursor is accepted. Keep the original host/path and auth.
        let parameter = if preset == ProviderPreset::Gemini {
            "pageToken"
        } else {
            "after_id"
        };
        let pairs: Vec<(String, String)> = endpoint
            .query_pairs()
            .filter(|(k, _)| k != parameter)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        endpoint.set_query(None);
        endpoint
            .query_pairs_mut()
            .extend_pairs(pairs)
            .append_pair(parameter, &cursor);
    }
    Err(Failure::OutputLimit)
}
struct CatalogPage {
    ids: Vec<String>,
    rows: usize,
    next: Option<String>,
}
fn parse_model_page(
    bytes: &[u8],
    preset: super::provider::ProviderPreset,
) -> Result<CatalogPage, Failure> {
    use super::provider::{ProviderConfig, ProviderPreset};
    if bytes.len() > MAX_CATALOG_WIRE {
        return Err(Failure::OutputLimit);
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Failure::Protocol)?;
    let gemini = preset == ProviderPreset::Gemini;
    let rows = value
        .get(if gemini { "models" } else { "data" })
        .and_then(|v| v.as_array())
        .ok_or(Failure::Protocol)?;
    if rows.len() > MAX_CATALOG_ROWS {
        return Err(Failure::OutputLimit);
    }
    let mut ids = std::collections::BTreeSet::new();
    for row in rows {
        let id = row
            .get(if gemini { "name" } else { "id" })
            .and_then(|v| v.as_str())
            .ok_or(Failure::Protocol)?;
        let id = if gemini {
            id.strip_prefix("models/").ok_or(Failure::Protocol)?
        } else {
            id
        };
        if ProviderConfig::new(ProviderPreset::OpenAi, id).is_ok() {
            ids.insert(id.to_owned());
        }
    }
    let next = if gemini {
        match value.get("nextPageToken") {
            None => None,
            Some(v) => {
                let t = v.as_str().ok_or(Failure::Protocol)?;
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_owned())
                }
            }
        }
    } else if preset == ProviderPreset::Anthropic {
        match value.get("has_more") {
            None | Some(serde_json::Value::Bool(false)) => None,
            Some(serde_json::Value::Bool(true)) => Some(
                value
                    .get("last_id")
                    .and_then(|v| v.as_str())
                    .filter(|v| ProviderConfig::new(ProviderPreset::OpenAi, v).is_ok())
                    .ok_or(Failure::Protocol)?
                    .into(),
            ),
            _ => {
                return Err(Failure::Protocol);
            }
        }
    } else {
        if value.get("has_more").and_then(|v| v.as_bool()) == Some(true) {
            return Err(Failure::Protocol);
        }
        None
    };
    if next
        .as_ref()
        .is_some_and(|v| v.len() > 2048 || v.chars().any(char::is_control))
    {
        return Err(Failure::Protocol);
    }
    Ok(CatalogPage {
        ids: ids.into_iter().collect(),
        rows: rows.len(),
        next,
    })
}
#[cfg(test)]
fn parse_models(
    bytes: &[u8],
    preset: super::provider::ProviderPreset,
) -> Result<Vec<String>, Failure> {
    Ok(parse_model_page(bytes, preset)?.ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpListener},
        thread,
        time::Instant,
    };
    #[test]
    fn native_catalog_schemas_and_cursor_validation() {
        use crate::chat::provider::ProviderPreset::*;
        let g = parse_model_page(
            br#"{"models":[{"name":"models/gemini-test"}],"nextPageToken":"opaque/token+="}"#,
            Gemini,
        )
        .unwrap();
        assert_eq!(g.ids, vec!["gemini-test"]);
        assert_eq!(g.next.as_deref(), Some("opaque/token+="));
        let a = parse_model_page(
            br#"{"data":[{"id":"claude-test"}],"has_more":true,"last_id":"claude-test"}"#,
            Anthropic,
        )
        .unwrap();
        assert_eq!(a.ids, vec!["claude-test"]);
        assert_eq!(a.next.as_deref(), Some("claude-test"));
        assert!(parse_model_page(br#"{"models":[{"name":"wrong-prefix"}]}"#, Gemini).is_err());
        assert!(parse_model_page(br#"{"data":[],"has_more":true}"#, Anthropic).is_err());
        assert!(parse_model_page(br#"{"models":[],"nextPageToken":42}"#, Gemini).is_err());
    }
    #[test]
    fn native_catalogs_send_provider_specific_headers_not_bearer() {
        use crate::chat::provider::ProviderPreset::*;
        for (preset, body, header) in [
            (
                Anthropic,
                r#"{"data":[{"id":"claude-test"}],"has_more":false}"#,
                "x-api-key: synthetic-native",
            ),
            (
                Gemini,
                r#"{"models":[{"name":"models/gemini-test"}]}"#,
                "x-goog-api-key: synthetic-native",
            ),
        ] {
            let (p, w) = serve(body, 200, "application/json");
            let (_frames, sender) = Frames::pipe(control());
            read_models(
                p.endpoint,
                HeaderValue::from_static("synthetic-native"),
                &sender.control,
                preset,
            )
            .unwrap();
            let request = String::from_utf8(w.join().unwrap())
                .unwrap()
                .to_ascii_lowercase();
            assert!(request.contains(header));
            assert!(!request.contains("authorization:"));
            assert_eq!(
                request.contains("anthropic-version: 2023-06-01"),
                preset == Anthropic
            );
        }
    }
    #[test]
    fn catalog_pagination_keeps_host_path_headers_and_encodes_opaque_cursor() {
        use crate::chat::provider::ProviderPreset::{Anthropic, Gemini};
        for preset in [Anthropic, Gemini] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = Url::parse(&format!(
                "http://{}/original/models?limit=1000",
                listener.local_addr().unwrap()
            ))
            .unwrap();
            let server = thread::spawn(move || {
                listener.set_nonblocking(true).unwrap();
                let mut requests = Vec::new();
                for page in 0..2 {
                    let started = Instant::now();
                    let mut socket = loop {
                        match listener.accept() {
                            Ok((socket, _)) => {
                                break socket;
                            }
                            Err(e)
                                if e.kind() == std::io::ErrorKind::WouldBlock
                                    && started.elapsed() < Duration::from_secs(5) =>
                            {
                                thread::sleep(Duration::from_millis(5));
                            }
                            Err(_) => panic!("missing paginated request"),
                        }
                    };
                    socket.set_nonblocking(false).unwrap();
                    socket
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let mut request = Vec::new();
                    let mut buf = [0; 4096];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        let n = socket.read(&mut buf).unwrap();
                        assert!(n > 0);
                        request.extend_from_slice(&buf[..n]);
                        assert!(request.len() < 8192);
                    }
                    requests.push(String::from_utf8(request).unwrap());
                    let body = match (preset, page) {
                        (Gemini, 0) => {
                            r#"{"models":[{"name":"models/z"}],"nextPageToken":"opaque/+="}"#
                        }
                        (Gemini, _) => r#"{"models":[{"name":"models/a"}]}"#,
                        (_, 0) => r#"{"data":[{"id":"z"}],"has_more":true,"last_id":"z"}"#,
                        _ => r#"{"data":[{"id":"a"}],"has_more":false}"#,
                    };
                    write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
                }
                requests
            });
            let (_frames, sender) = Frames::pipe(control());
            assert_eq!(
                read_models(
                    endpoint,
                    HeaderValue::from_static("synthetic-pagination"),
                    &sender.control,
                    preset
                )
                .unwrap(),
                vec!["a", "z"]
            );
            let requests = server.join().unwrap();
            assert!(requests[0].starts_with("GET /original/models?limit=1000 HTTP/1.1"));
            let query = if preset == Gemini {
                "pageToken=opaque%2F%2B%3D"
            } else {
                "after_id=z"
            };
            assert!(requests[1]
                .starts_with(&format!("GET /original/models?limit=1000&{query} HTTP/1.1")));
            assert!(!requests[1].to_ascii_lowercase().contains("authorization:"));
        }
    }
    #[test]
    fn custom_dns_filter_rejects_private_mapped_reserved_addresses() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "169.254.169.254",
            "100.64.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "198.18.0.1",
            "224.1.1.1",
            "0.0.0.0",
            "::1",
            "::ffff:8.8.8.8",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
            "2002::1",
        ] {
            assert!(!public_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(public_ip("8.8.8.8".parse().unwrap()));
        assert!(public_ip("2606:4700:4700::1111".parse().unwrap()));
    }
    #[test]
    fn catalog_ids_are_bounded_validated_sorted_and_deduplicated() {
        use crate::chat::provider::ProviderPreset::OpenAi;
        assert_eq!(parse_models(br#"{"data":[{"id":"z"},{"id":"a"},{"id":"z"},{"id":"bad id"},{"id":"https://evil"}]}"#, OpenAi).unwrap(), vec!["a", "z"]);
        assert!(parse_models(br#"{"data":[]}"#, OpenAi).unwrap().is_empty());
        for invalid in [
            b"not json".as_slice(),
            br#"{"models":[]}"#,
            br#"{"data":[{}]}"#,
            br#"{"data":[{"id":1}]}"#,
        ] {
            assert_eq!(
                parse_models(invalid, OpenAi).unwrap_err(),
                Failure::Protocol
            );
        }
        assert_eq!(
            parse_models(&vec![b' '; MAX_CATALOG_WIRE + 1], OpenAi).unwrap_err(),
            Failure::OutputLimit
        );
        let many = serde_json::to_vec(
            &serde_json::json!({"data": vec![serde_json::json!({"id":"a"});4097]}),
        )
        .unwrap();
        assert_eq!(
            parse_models(&many, OpenAi).unwrap_err(),
            Failure::OutputLimit
        );
    }
    #[test]
    fn catalog_get_uses_auth_no_body_and_preserves_provider_ids() {
        let (p, server) = serve(
            r#"{"data":[{"id":"deepseek-chat"},{"id":"deepseek-reasoner"}]}"#,
            200,
            "application/json",
        );
        let mut endpoint = p.endpoint.clone();
        endpoint.set_path("/v1/models");
        let (_frames, sender) = Frames::pipe(control());
        assert_eq!(
            read_models(
                endpoint,
                p.authorization.clone(),
                &sender.control,
                crate::chat::provider::ProviderPreset::DeepSeek
            )
            .unwrap(),
            vec!["deepseek-chat", "deepseek-reasoner"]
        );
        let request = String::from_utf8(server.join().unwrap())
            .unwrap()
            .to_ascii_lowercase();
        assert!(request.starts_with("get /v1/models http/1.1"));
        assert!(request.contains("authorization: bearer synthetic-loopback-only"));
        assert!(request.ends_with("\r\n\r\n"));
        assert!(!request.contains("hello"));
    }
    #[test]
    fn catalog_rejects_auth_rate_limit_redirect_encoding_mime_and_large_body() {
        use crate::chat::provider::ProviderPreset::OpenAi;
        for (body, code, mime, expected) in [
            (
                "PRIVATE_UPSTREAM_MESSAGE",
                401,
                "application/json",
                Failure::Auth,
            ),
            (
                "PRIVATE_UPSTREAM_MESSAGE",
                403,
                "application/json",
                Failure::Auth,
            ),
            (
                "PRIVATE_UPSTREAM_MESSAGE",
                429,
                "application/json",
                Failure::RateLimit,
            ),
            ("", 302, "application/json", Failure::Protocol),
            ("", 200, "text/html", Failure::Protocol),
            ("not json", 200, "application/json", Failure::Protocol),
        ] {
            let (p, w) = serve(body, code, mime);
            let (_frames, sender) = Frames::pipe(control());
            assert_eq!(
                read_models(
                    p.endpoint.clone(),
                    p.authorization.clone(),
                    &sender.control,
                    OpenAi
                )
                .unwrap_err(),
                expected
            );
            w.join().unwrap();
        }
        for extra in ["Content-Encoding: gzip\r\n", "Content-Length: 8388609\r\n"] {
            let raw =
                format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{extra}Connection: close\r\n\r\n");
            let (p, w) = serve_raw(raw.into_bytes(), Duration::ZERO);
            let (_frames, sender) = Frames::pipe(control());
            assert_eq!(
                read_models(
                    p.endpoint.clone(),
                    p.authorization.clone(),
                    &sender.control,
                    OpenAi
                )
                .unwrap_err(),
                Failure::OutputLimit
            );
            w.join().unwrap();
        }
    }
    #[test]
    fn catalog_cancel_interrupts_actual_header_wait() {
        let (p, ready, finished, worker) = stalled_headers();
        let c = control();
        let other = c.clone();
        let canceller = thread::spawn(move || {
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let at = Instant::now();
            other.cancel();
            at
        });
        let (_frames, sender) = Frames::pipe(c);
        let result = read_models(
            p.endpoint.clone(),
            p.authorization.clone(),
            &sender.control,
            crate::chat::provider::ProviderPreset::OpenAi,
        );
        let at = Instant::now();
        let _ = finished.send(());
        let cancelled = canceller.join().unwrap();
        assert!(worker.join().unwrap());
        assert_eq!(result.unwrap_err(), Failure::Cancelled);
        assert!(at.duration_since(cancelled) < Duration::from_millis(900));
    }
    pub(super) fn context() -> Context {
        Context {
            locale: "id".into(),
            history: vec![("prior-user".into(), "prior-answer".into())],
            user_text: "hello 世界".into(),
            native_read_tool: false,
            native_tool_result: None,
        }
    }
    pub(super) fn control() -> Control {
        Control::new(Duration::from_secs(3)).unwrap()
    }
    pub(super) fn text(value: &str) -> String {
        format!(
            "data: {}\n\n",
            serde_json::json!({"choices":[{"index":0,"delta":{"content":value},"finish_reason":null}]})
        )
    }
    pub(super) fn done() -> &'static str {
        "data: [DONE]\n\n"
    }
    fn parse(input: &[u8]) -> Result<Vec<String>, Failure> {
        let mut p = Sse::default();
        p.feed(input)?;
        let mut out = Vec::new();
        loop {
            match p.next()? {
                Some(Chunk::Text(t)) => out.push(t),
                Some(Chunk::ToolCall { .. }) => {
                    return Err(Failure::Protocol);
                }
                Some(Chunk::Done) => {
                    return Ok(out);
                }
                None => {
                    return Err(Failure::Protocol);
                }
            }
        }
    }
    fn serve_raw(
        response: Vec<u8>,
        delay: Duration,
    ) -> (HttpTextProvider, thread::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let provider = HttpTextProvider::local_test(listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let started = Instant::now();
            let mut socket = loop {
                match listener.accept() {
                    Ok((s, _)) => {
                        break s;
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && started.elapsed() < Duration::from_secs(3) =>
                    {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => panic!("test listener did not receive connection"),
                }
            };
            // Windows can inherit the listener's nonblocking mode;Linux does
            // not. The fixture deliberately uses blocking,deadline-bounded I/O.
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = Vec::new();
            let mut buf = [0; 4096];
            loop {
                let n = socket.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
                assert!(request.len() < 1_048_576);
                if let Some(i) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..i]);
                    let len: usize = headers
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap_or(0);
                    if request.len() >= i + 4 + len {
                        break;
                    }
                }
            }
            thread::sleep(delay);
            let _ = socket.write_all(&response);
            request
        });
        (provider, worker)
    }
    pub(super) fn serve(
        body: &str,
        status: u16,
        mime: &str,
    ) -> (HttpTextProvider, thread::JoinHandle<Vec<u8>>) {
        serve_raw(
            format!("HTTP/1.1 {status} Test\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes(),
            Duration::ZERO
        )
    }
    #[test]
    fn split_utf8_and_every_byte_boundary_yield_same_sse_result() {
        let data = format!("{}{}", text("Halo 世界"), done()).into_bytes();
        for at in 0..=data.len() {
            let mut parser = Sse::default();
            let mut out = Vec::new();
            let mut completed = false;
            for bytes in [&data[..at], &data[at..]] {
                parser.feed(bytes).unwrap();
                while let Some(chunk) = parser.next().unwrap() {
                    match chunk {
                        Chunk::Text(t) => out.push(t),
                        Chunk::ToolCall { .. } => panic!("unexpected native tool call"),
                        Chunk::Done => {
                            completed = true;
                            break;
                        }
                    }
                }
            }
            assert_eq!(out, vec!["Halo 世界"]);
            assert!(completed);
        }
    }
    #[test]
    fn sse_bom_comments_crlf_cr_and_multiline_data() {
        for ending in ["\n", "\r\n", "\r"] {
            let body =
                format!("\u{feff}:comment\nid: one\nretry: 5\nevent: message\ndata: {{\ndata: \"choices\":[{{\"delta\":{{\"content\":\"x\"}}}}]}}\n\n{}", done()).replace(
                    '\n',
                    ending
                );
            assert_eq!(parse(body.as_bytes()).unwrap(), vec!["x"]);
        }
    }
    #[test]
    fn malformed_json_utf8_and_error_events_are_protocol_errors() {
        for body in [
            b"data: nope\n\n".to_vec(),
            b"data: \xff\n\n".to_vec(),
            b"event: error\ndata: {}\n\n".to_vec(),
            b"data: {\"error\":\"sensitive-upstream-body\"}\n\n".to_vec(),
        ] {
            assert_eq!(parse(&body).unwrap_err(), Failure::Protocol);
        }
    }
    #[test]
    fn rejects_tools_refusals_wrong_role_and_choice_shape() {
        for value in [
            serde_json::json!({"choices":[]}),
            serde_json::json!({"choices":[{},{}]}),
            serde_json::json!({"choices":[{"delta":{"tool_calls":[]}}]}),
            serde_json::json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_x","type":"function","function":{"name":"read_file","arguments":"{\"paths\":[\"README.md\"]}"}}]},"finish_reason":"tool_calls"}]}),
            serde_json::json!({"choices":[{"delta":{"refusal":"no"}}]}),
            serde_json::json!({"choices":[{"delta":{"role":"system"}}]}),
            serde_json::json!({"choices":[{"index":1,"delta":{}}]}),
            serde_json::json!({"choices":[{"delta":{"content":123}}]}),
        ] {
            assert_eq!(
                parse(format!("data: {value}\n\n").as_bytes()).unwrap_err(),
                Failure::Protocol
            );
        }
    }
    #[test]
    fn openai_native_read_tool_round_trips_call_and_host_result_messages() {
        let response = format!(
            "data: {}\n\ndata: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            serde_json::json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_read_1","type":"function","function":{"name":"read_file","arguments":"{\"paths\":["}}]},"finish_reason":null}]}),
            serde_json::json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"README.md\"]}"}}]},"finish_reason":null}]}),
            serde_json::json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]})
        );
        let (provider, worker) = serve(&response, 200, "text/event-stream");
        let mut request_context = context();
        request_context.native_read_tool = true;
        let control = control();
        let mut stream = provider.open(&request_context, &control).unwrap();
        match stream.next(&control).unwrap() {
            Chunk::ToolCall {
                id,
                name,
                arguments,
            } => {
                assert_eq!(id, "call_read_1");
                assert_eq!(name, "read_file");
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(&arguments).unwrap()["paths"][0],
                    "README.md"
                );
            }
            _ => panic!("expected native function call"),
        }
        assert!(matches!(stream.next(&control).unwrap(), Chunk::Done));
        let request = worker.join().unwrap();
        let split = request
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
        assert_eq!(body["tool_choice"], "auto");
        assert_eq!(body["tools"][0]["function"]["name"], "read_file");
        assert_eq!(
            body["tools"][0]["function"]["parameters"]["properties"]["paths"]["maxItems"],
            4
        );

        let (provider, worker) = serve(
            &format!("{}{}", text("Answer"), done()),
            200,
            "text/event-stream",
        );
        let mut followup = context();
        followup.native_tool_result = Some(crate::chat::provider::NativeToolResult {
            call_id: "call_read_1".into(),
            name: "read_file".into(),
            arguments: r#"{"paths":["README.md"]}"#.into(),
            content: r#"[{"path":"README.md","content":"approved bytes"}]"#.into(),
        });
        let mut stream = provider.open(&followup, &control).unwrap();
        assert!(matches!(stream.next(&control).unwrap(), Chunk::Text(text) if text == "Answer"));
        assert!(matches!(stream.next(&control).unwrap(), Chunk::Done));
        let request = worker.join().unwrap();
        let split = request
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
        assert_eq!(body["messages"][3]["role"], "assistant");
        assert_eq!(body["messages"][3]["tool_calls"][0]["id"], "call_read_1");
        assert_eq!(body["messages"][4]["role"], "tool");
        assert_eq!(body["messages"][4]["tool_call_id"], "call_read_1");
        assert!(body["messages"][4]["content"]
            .as_str()
            .unwrap()
            .contains("approved bytes"));
    }

    #[test]
    fn finish_reason_does_not_replace_done_sentinel() {
        let stop = "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n";
        assert_eq!(parse(stop.as_bytes()).unwrap_err(), Failure::Protocol);
        assert!(parse(format!("{stop}{}", done()).as_bytes())
            .unwrap()
            .is_empty());
        assert_eq!(
            parse(format!("{stop}{}", text("after-stop")).as_bytes()).unwrap_err(),
            Failure::Protocol
        );
        for (reason, failure) in [
            ("length", Failure::OutputLimit),
            ("tool_calls", Failure::Protocol),
            ("content_filter", Failure::Protocol),
        ] {
            assert_eq!(parse(format!("data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"{reason}\"}}]}}\n\n").as_bytes()).unwrap_err(), failure);
        }
    }
    #[test]
    fn wire_event_count_event_size_and_output_have_independent_bounds() {
        let mut p = Sse::default();
        assert_eq!(
            p.feed(&vec![b'x'; MAX_WIRE + 1]).unwrap_err(),
            Failure::OutputLimit
        );
        assert_eq!(
            parse(&vec![b'x'; MAX_EVENT + 1]).unwrap_err(),
            Failure::OutputLimit
        );
        assert_eq!(
            parse(
                format!(
                    "{}{}",
                    "data: {\"choices\":[{\"delta\":{}}]}\n\n".repeat(MAX_EVENTS + 1),
                    done()
                )
                .as_bytes()
            )
            .unwrap_err(),
            Failure::OutputLimit
        );
        assert_eq!(
            parse(format!("{}{}", text(&"x".repeat(40_000)).repeat(7), done()).as_bytes())
                .unwrap_err(),
            Failure::OutputLimit
        );
    }
    #[test]
    fn real_http_serializes_only_bounded_text_context_and_finishes() {
        let (provider, worker) = serve(
            &format!("{}{}", text("local 世界"), done()),
            200,
            "text/event-stream; charset=utf-8",
        );
        let c = control();
        let mut stream = provider.open(&context(), &c).unwrap();
        assert!(matches!(stream.next(&c).unwrap(), Chunk::Text(t) if t=="local 世界"));
        assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
        assert_eq!(stream.next(&c).unwrap_err(), Failure::Protocol);
        let request = worker.join().unwrap();
        let split = request.windows(4).position(|b| b == b"\r\n\r\n").unwrap();
        let headers = String::from_utf8_lossy(&request[..split]);
        assert!(headers
            .to_ascii_lowercase()
            .contains("authorization: bearer synthetic-loopback-only"));
        let value: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
        assert_eq!(value["model"], "test-model");
        assert_eq!(value["stream"], true);
        assert_eq!(value["messages"].as_array().unwrap().len(), 3);
        assert_eq!(value["messages"][0]["role"], "user");
        assert_eq!(value["messages"][1]["role"], "assistant");
        assert_eq!(value["messages"][2]["content"], "hello 世界");
        assert!(value.get("tools").is_none());
        assert_eq!(format!("{provider:?}"), "HttpTextProvider([REDACTED])");
    }
    #[test]
    fn http_statuses_and_content_types_map_to_safe_categories() {
        for (status, mime, expected) in [
            (401, "text/event-stream", Failure::Auth),
            (403, "text/event-stream", Failure::Auth),
            (429, "text/event-stream", Failure::RateLimit),
            (500, "text/event-stream", Failure::Io),
            (200, "application/json", Failure::Protocol),
        ] {
            let (p, w) = serve("sensitive-body-never-in-error", status, mime);
            let err = p.open(&context(), &control()).err().unwrap();
            assert_eq!(err, expected);
            w.join().unwrap();
        }
    }
    #[test]
    fn redirect_is_not_followed_or_given_an_authorization_header() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{}/capture\r\nContent-Length: 0\r\n\r\n",
            target.local_addr().unwrap()
        );
        let (p, w) = serve_raw(response.into_bytes(), Duration::ZERO);
        assert_eq!(
            p.open(&context(), &control()).err().unwrap(),
            Failure::Protocol
        );
        w.join().unwrap();
        assert_eq!(
            target.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
    #[test]
    fn eof_after_partial_is_failure_not_completion() {
        let (p, w) = serve(&text("partial"), 200, "text/event-stream");
        let c = control();
        let mut s = p.open(&context(), &c).unwrap();
        assert!(matches!(s.next(&c).unwrap(),Chunk::Text(t) if t=="partial"));
        assert_eq!(s.next(&c).unwrap_err(), Failure::Protocol);
        w.join().unwrap();
    }
    #[test]
    fn cancelled_before_open_never_connects() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let p = HttpTextProvider::local_test(listener.local_addr().unwrap());
        let c = control();
        c.cancel();
        assert_eq!(p.open(&context(), &c).err().unwrap(), Failure::Cancelled);
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
    // A short deadline may expire before the HTTP worker connects on a loaded
    // runner. Stop the fixture when the call returns; never require a connection
    // in that valid timeout path. Cancellation/revocation wait for request bytes
    // so those paths still prove interruption of an actual header wait.
    fn stalled_headers() -> (
        HttpTextProvider,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::Sender<()>,
        thread::JoinHandle<bool>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let p = HttpTextProvider::local_test(listener.local_addr().unwrap());
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            let start = Instant::now();
            let mut socket = loop {
                if done_rx.try_recv().is_ok() {
                    return false;
                }
                match listener.accept() {
                    Ok((s, _)) => {
                        break s;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            start.elapsed() < Duration::from_secs(5),
                            "stalled fixture accept exceeded setup bound"
                        );
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("stalled fixture accept failed: {e:?}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut bytes = [0; 4096];
            let mut request = Vec::new();
            loop {
                let n = match socket.read(&mut bytes) {
                    Ok(0) | Err(_) => {
                        return false;
                    }
                    Ok(n) => n,
                };
                request.extend_from_slice(&bytes[..n]);
                assert!(request.len() < 1_048_576);
                if let Some(i) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..i]);
                    let len: usize = headers
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap_or(0);
                    if request.len() >= i + 4 + len {
                        break;
                    }
                }
            }
            let _ = ready_tx.send(());
            // Hold the TCP connection with NO response headers until the caller
            // has observed timeout/cancellation. No wall-clock sleep race.
            done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            true
        });
        (p, ready_rx, done_tx, worker)
    }
    #[test]
    fn expired_before_connect_stops_stalled_fixture_without_accepting() {
        let (p, _ready, finished, worker) = stalled_headers();
        let c = Control::new(Duration::from_nanos(1)).unwrap();
        while c.check().is_ok() {
            thread::yield_now();
        }
        assert_eq!(p.open(&context(), &c).err().unwrap(), Failure::Timeout);
        finished.send(()).unwrap();
        assert!(!worker.join().unwrap());
    }
    #[test]
    fn deadline_and_cancel_interrupt_header_wait_without_detached_io_workers() {
        for cancelled in [false, true] {
            let (p, ready, finished, worker) = stalled_headers();
            let c = Control::new(if cancelled {
                Duration::from_secs(3)
            } else {
                Duration::from_millis(100)
            })
            .unwrap();
            let other = c.clone();
            let canceller = thread::spawn(move || {
                if cancelled {
                    ready.recv_timeout(Duration::from_secs(5)).unwrap();
                    let at = Instant::now();
                    other.cancel();
                    Some(at)
                } else {
                    None
                }
            });
            let start = Instant::now();
            let error = p.open(&context(), &c).err().unwrap();
            let returned = Instant::now();
            let _ = finished.send(());
            let cancelled_at = canceller.join().unwrap();
            let connected = worker.join().unwrap();
            assert_eq!(
                error,
                if cancelled {
                    Failure::Cancelled
                } else {
                    Failure::Timeout
                }
            );
            let measured_from = cancelled_at.unwrap_or(start);
            assert!(returned.duration_since(measured_from) < Duration::from_millis(900));
            if cancelled {
                assert!(
                    connected,
                    "cancellation must interrupt actual request header wait"
                );
            }
        }
    }
    #[test]
    fn deadline_interrupts_body_stall() {
        // Advertise a body,then omit it. TCP remains open to ensure this is a
        // deadline failure,not an EOF inferred as completion.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let p = HttpTextProvider::local_test(listener.local_addr().unwrap());
        let w = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut b = [0; 8192];
            let _ = s.read(&mut b);
            s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 100\r\n\r\n"
            ).unwrap();
            thread::sleep(Duration::from_secs(1));
        });
        // Start the body deadline only after headers are ready, not during
        // worker/client setup. Keep the body deadline itself at 200 ms.
        let setup = control();
        let mut stream = p.open(&context(), &setup).unwrap();
        let c = Control::new(Duration::from_millis(200)).unwrap();
        let started = Instant::now();
        assert_eq!(stream.next(&c).unwrap_err(), Failure::Timeout);
        assert!(started.elapsed() < Duration::from_millis(900));
        w.join().unwrap();
    }
    #[test]
    fn input_limit_is_checked_before_network_io() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let p = HttpTextProvider::local_test(listener.local_addr().unwrap());
        for ctx in [
            Context {
                user_text: "x".repeat(MAX_INPUT_BYTES + 1),
                ..context()
            },
            Context {
                history: vec![("x".repeat(MAX_CONTEXT_BYTES), "y".into())],
                ..context()
            },
            Context {
                locale: "invalid".into(),
                ..context()
            },
        ] {
            assert!(p.open(&ctx, &control()).is_err());
        }
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
    #[test]
    fn real_http_stream_uses_existing_persist_before_event_runner() {
        use crate::{
            chat::{runner::run_turn, AccessMode},
            storage::Storage,
        };
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
        let session = db
            .create_session(None, "HTTP mock", "en", AccessMode::ReadOnly)
            .unwrap();
        let (p, w) = serve(
            &format!("{}{}", text("persist me"), done()),
            200,
            "text/event-stream",
        );
        let turn = run_turn(&mut db, &session.id, "hello", &p, &control(), |_| {}).unwrap();
        assert_eq!(turn.state, "completed");
        assert_eq!(turn.assistant_text, "persist me");
        assert_eq!(db.turn(&turn.id).unwrap().assistant_text, "persist me");
        w.join().unwrap();
    }
    #[test]
    fn real_wire_emits_started_delta_and_completed_events_in_order() {
        use crate::{
            chat::{
                runner::{run_turn, EventKind},
                AccessMode,
            },
            storage::Storage,
        };
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
        let session = db
            .create_session(None, "HTTP events", "en", AccessMode::ReadOnly)
            .unwrap();
        let (p, w) = serve(
            &format!("{}{}{}", text("kirim "), text("menulis"), done()),
            200,
            "text/event-stream",
        );
        let mut events = Vec::new();
        let turn = run_turn(&mut db, &session.id, "hello", &p, &control(), |event| {
            events.push(event)
        })
        .unwrap();
        w.join().unwrap();
        assert_eq!(turn.state, "completed");
        assert_eq!(turn.assistant_text, "kirim menulis");
        let stored = db.turn(&turn.id).unwrap();
        assert_eq!(stored.state, "completed");
        assert_eq!(stored.assistant_text, "kirim menulis");
        let kinds: Vec<&str> = events
            .iter()
            .map(|event| match &event.kind {
                EventKind::TurnStarted => "started",
                EventKind::TextDelta { .. } => "delta",
                EventKind::TurnCompleted => "completed",
                EventKind::TurnFailed { .. } => "failed",
                EventKind::TurnCancelled => "cancelled",
            })
            .collect();
        assert_eq!(kinds, ["started", "delta", "delta", "completed"]);
        let deltas: Vec<&str> = events
            .iter()
            .filter_map(|event| match &event.kind {
                EventKind::TextDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, ["kirim ", "menulis"]);
        for (index, event) in events.iter().enumerate() {
            assert_eq!(event.sequence, index as u32 + 1);
            assert_eq!(event.turn_id, turn.id);
            assert_eq!(event.session_id, session.id);
        }
    }
    #[test]
    fn real_wire_cancel_mid_stream_keeps_partial_text_and_marks_turn_cancelled() {
        use crate::{
            chat::{
                runner::{run_turn, EventKind},
                AccessMode,
            },
            storage::Storage,
        };
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
        let session = db
            .create_session(None, "HTTP cancel", "en", AccessMode::ReadOnly)
            .unwrap();
        let (p, w) = serve(
            &format!("{}{}", text("half"), done()),
            200,
            "text/event-stream",
        );
        let c = control();
        let cancel = c.clone();
        let mut events = Vec::new();
        // Deterministic stand-in for the user pressing Stop: cancel the Control the
        // moment the partial delta is emitted, before the turn can read further.
        let turn = run_turn(&mut db, &session.id, "hello", &p, &c, |event| {
            if matches!(event.kind, EventKind::TextDelta { .. }) {
                cancel.cancel();
            }
            events.push(event)
        })
        .unwrap();
        w.join().unwrap();
        let detail = format!(
            "error_code={:?} text={:?}",
            turn.error_code, turn.assistant_text
        );
        assert_eq!(turn.state, "cancelled", "{detail}");
        assert_eq!(turn.error_code.as_deref(), Some("cancelled"));
        assert_eq!(turn.assistant_text, "half");
        let stored = db.turn(&turn.id).unwrap();
        assert_eq!(stored.state, "cancelled");
        assert_eq!(stored.assistant_text, "half");
        let kinds: Vec<&str> = events
            .iter()
            .map(|event| match &event.kind {
                EventKind::TurnStarted => "started",
                EventKind::TextDelta { .. } => "delta",
                EventKind::TurnCompleted => "completed",
                EventKind::TurnFailed { .. } => "failed",
                EventKind::TurnCancelled => "cancelled",
            })
            .collect();
        assert_eq!(kinds, ["started", "delta", "cancelled"]);
    }
    #[test]
    fn real_wire_anthropic_native_stream_completes_run_turn() {
        use crate::{
            chat::{
                runner::{run_turn, EventKind},
                AccessMode,
            },
            storage::Storage,
        };
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
        let session = db
            .create_session(None, "HTTP anthropic", "en", AccessMode::ReadOnly)
            .unwrap();
        let fixture = [
            serde_json::json!({"type":"message_start","message":{"role":"assistant"}}),
            serde_json::json!({"type":"content_block_start","content_block":{"type":"text","text":""}}),
            serde_json::json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"native "}}),
            serde_json::json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"stream"}}),
            serde_json::json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
            serde_json::json!({"type":"message_stop"}),
        ]
        .iter()
        .map(|v| format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap()))
        .collect::<String>();
        let (mut p, w) = serve(&fixture, 200, "text/event-stream");
        p.protocol = Protocol::Anthropic;
        p.endpoint.set_path("/messages");
        let mut events = Vec::new();
        let turn = run_turn(&mut db, &session.id, "hello", &p, &control(), |event| {
            events.push(event)
        })
        .unwrap();
        w.join().unwrap();
        assert_eq!(turn.state, "completed");
        assert_eq!(turn.assistant_text, "native stream");
        let stored = db.turn(&turn.id).unwrap();
        assert_eq!(stored.state, "completed");
        assert_eq!(stored.assistant_text, "native stream");
        let kinds: Vec<&str> = events
            .iter()
            .map(|event| match &event.kind {
                EventKind::TurnStarted => "started",
                EventKind::TextDelta { .. } => "delta",
                EventKind::TurnCompleted => "completed",
                EventKind::TurnFailed { .. } => "failed",
                EventKind::TurnCancelled => "cancelled",
            })
            .collect();
        assert_eq!(kinds, ["started", "delta", "delta", "completed"]);
    }
    #[test]
    fn real_wire_rate_limit_persists_failed_turn_with_stable_code() {
        use crate::{
            chat::{
                runner::{run_turn, EventKind},
                AccessMode,
            },
            storage::Storage,
        };
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
        let session = db
            .create_session(None, "HTTP 429", "en", AccessMode::ReadOnly)
            .unwrap();
        let (p, w) = serve("PRIVATE_UPSTREAM_MESSAGE", 429, "application/json");
        let mut events = Vec::new();
        let turn = run_turn(&mut db, &session.id, "hello", &p, &control(), |event| {
            events.push(event)
        })
        .unwrap();
        w.join().unwrap();
        assert_eq!(turn.state, "failed");
        assert_eq!(turn.error_code.as_deref(), Some("provider_rate_limit"));
        assert_eq!(turn.assistant_text, "");
        let stored = db.turn(&turn.id).unwrap();
        assert_eq!(stored.state, "failed");
        assert_eq!(stored.error_code.as_deref(), Some("provider_rate_limit"));
        let kinds: Vec<&str> = events
            .iter()
            .map(|event| match &event.kind {
                EventKind::TurnStarted => "started",
                EventKind::TextDelta { .. } => "delta",
                EventKind::TurnCompleted => "completed",
                EventKind::TurnFailed { .. } => "failed",
                EventKind::TurnCancelled => "cancelled",
            })
            .collect();
        assert_eq!(kinds, ["started", "failed"]);
        assert!(
            matches!(&events[1].kind, EventKind::TurnFailed { code } if *code == "provider_rate_limit")
        );
    }
    #[test]
    fn mock_constructor_is_loopback_only() {
        let addr: SocketAddr = "192.0.2.1:80".parse().unwrap();
        assert!(std::panic::catch_unwind(|| HttpTextProvider::local_test(addr)).is_err());
    }
    #[test]
    fn revocation_interrupts_real_header_wait_without_cancelling_unrelated_control() {
        let (p, ready, finished, worker) = stalled_headers();
        let revoked = p.revoked.clone();
        let revoker = thread::spawn(move || {
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let at = Instant::now();
            revoked.store(true, std::sync::atomic::Ordering::Release);
            at
        });
        let c = control();
        let error = p.open(&context(), &c).err().unwrap();
        let returned = Instant::now();
        let _ = finished.send(());
        let revoked_at = revoker.join().unwrap();
        assert!(
            worker.join().unwrap(),
            "revocation requires an actual HTTP request"
        );
        assert_eq!(error, Failure::Cancelled);
        assert!(returned.duration_since(revoked_at) < Duration::from_millis(900));
        assert!(c.check().is_ok());
    }
    #[test]
    fn revocation_preempts_even_already_buffered_real_http_text_and_done() {
        let (p, w) = serve(
            &format!("{}{}", text("must-not-deliver-after-revoke"), done()),
            200,
            "text/event-stream",
        );
        let c = control();
        let mut stream = p.open(&context(), &c).unwrap();
        w.join().unwrap();
        p.revoked.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(stream.next(&c).unwrap_err(), Failure::Cancelled);
        assert!(c.check().is_ok());
    }
    #[test]
    fn caller_async_context_does_not_own_or_drop_transport_runtime() {
        let (provider, worker) = serve(
            &format!("{}{}", text("worker-owned"), done()),
            200,
            "text/event-stream",
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let c = control();
            let mut stream = provider.open(&context(), &c).unwrap();
            assert!(matches!(stream.next(&c).unwrap(), Chunk::Text(t) if t == "worker-owned"));
            assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
            drop(stream);
            assert!(c.check().is_ok());
        });
        worker.join().unwrap();
    }
}

#[cfg(test)]
mod additional_tests {
    use super::tests::{context, control, serve};
    use super::*;
    use crate::chat::{
        credentials::{
            CredentialError, CredentialStore, CredentialTarget, CredentialVault, Secret,
        },
        provider::{CustomInput, ProviderConfig, ProviderPreset},
    };
    struct SyntheticStore;
    impl CredentialStore for SyntheticStore {
        fn read(&self, _: CredentialTarget) -> Result<Option<Vec<u8>>, CredentialError> {
            Ok(Some(b"synthetic-production-constructor".to_vec()))
        }
        fn replace(&self, _: CredentialTarget, _: &Secret) -> Result<(), CredentialError> {
            unreachable!()
        }
        fn delete(&self, _: CredentialTarget) -> Result<(), CredentialError> {
            Ok(())
        }
    }
    #[test]
    fn vault_revocation_reaches_existing_header_snapshot_and_rejects_old_lease() {
        let vault = CredentialVault::new(SyntheticStore);
        let config = ProviderConfig::new(ProviderPreset::OpenAi, "model").unwrap();
        let lease = vault.resolve(config.clone()).unwrap().unwrap();
        let provider = HttpTextProvider::new(vault.resolve(config).unwrap().unwrap()).unwrap();
        vault.delete(ProviderPreset::OpenAi).unwrap();
        assert_eq!(HttpTextProvider::new(lease).err().unwrap(), Failure::Auth);
        let c = Control::new(Duration::from_secs(2)).unwrap();
        let context = Context {
            locale: "id".into(),
            history: vec![],
            user_text: "no request".into(),
            native_read_tool: false,
            native_tool_result: None,
        };
        assert_eq!(
            provider.open(&context, &c).err().unwrap(),
            Failure::Cancelled
        );
        assert!(c.check().is_ok());
    }
    #[test]
    fn production_constructor_uses_fixed_https_and_sensitive_header() {
        for preset in [ProviderPreset::OpenAi, ProviderPreset::DeepSeek] {
            let lease = CredentialVault::new(SyntheticStore)
                .resolve(ProviderConfig::new(preset, "model").unwrap())
                .unwrap()
                .unwrap();
            let endpoint = lease.endpoint();
            let provider = HttpTextProvider::new(lease).unwrap();
            assert_eq!(provider.endpoint.as_str(), endpoint);
            assert_eq!(provider.endpoint.scheme(), "https");
            assert!(provider.authorization.is_sensitive());
            assert!(!format!("{provider:?}").contains("synthetic-production-constructor"));
        }
    }
    #[test]
    fn custom_loopback_http_endpoint_completes_run_turn() {
        use super::tests::{done, text};
        use crate::{
            chat::{runner::run_turn, AccessMode},
            storage::Storage,
        };
        let (stub, w) = serve(
            &format!("{}{}", text("local model works"), done()),
            200,
            "text/event-stream",
        );
        let port = stub.endpoint.port().unwrap();
        let vault = CredentialVault::new(SyntheticStore);
        let input = CustomInput {
            name: "local".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
        };
        let cfg = ProviderConfig::with_custom(ProviderPreset::Custom, "m", Some(input)).unwrap();
        let p = HttpTextProvider::new(vault.resolve(cfg).unwrap().unwrap()).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
        let session = db
            .create_session(None, "HTTP local", "en", AccessMode::ReadOnly)
            .unwrap();
        let turn = run_turn(&mut db, &session.id, "hello", &p, &control(), |_| {}).unwrap();
        w.join().unwrap();
        assert_eq!(turn.state, "completed");
        assert_eq!(turn.assistant_text, "local model works");
        assert_eq!(
            db.turn(&turn.id).unwrap().assistant_text,
            "local model works"
        );
    }
    fn native_fixture(protocol: Protocol) -> String {
        if protocol == Protocol::Anthropic {
            [
                serde_json::json!({"type":"message_start","message":{"role":"assistant"}}),
                serde_json::json!({"type":"content_block_start","content_block":{"type":"text","text":""}}),
                serde_json::json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"native 世界"}}),
                serde_json::json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
                serde_json::json!({"type":"message_stop"}),
            ]
                .iter()
                .map(|v| format!("event: {}\ndata: {v}\n\n",v["type"].as_str().unwrap()))
                .collect()
        } else {
            format!(
                "data: {}\n\n",
                serde_json::json!({"candidates":[{"content":{"parts":[{"text":"hidden","thought":true},{"text":"native 世界"}]},"finishReason":"STOP"}]})
            )
        }
    }
    #[test]
    fn native_protocols_preserve_split_utf8_and_require_native_completion() {
        for protocol in [Protocol::Anthropic, Protocol::Gemini] {
            let fixture = native_fixture(protocol);
            for step in [1, 2, 7, fixture.len()] {
                let mut parser = Sse {
                    protocol,
                    ..Sse::default()
                };
                let mut text = String::new();
                let mut completed = 0;
                for bytes in fixture.as_bytes().chunks(step) {
                    parser.feed(bytes).unwrap();
                    while let Some(chunk) = parser.next().unwrap() {
                        match chunk {
                            Chunk::Text(t) => text.push_str(&t),
                            Chunk::ToolCall { .. } => panic!("unexpected native tool call"),
                            Chunk::Done => {
                                completed += 1;
                            }
                        }
                    }
                }
                assert_eq!(text, "native 世界");
                assert_eq!(completed, 1);
            }
            let mut parser = Sse {
                protocol,
                ..Sse::default()
            };
            parser.feed(b"data: [DONE]\n\n").unwrap();
            assert_eq!(parser.next().unwrap_err(), Failure::Protocol);
        }
    }
    #[test]
    fn native_protocols_reject_tool_calls_refusals_and_limits() {
        for (protocol, value, expected) in [
            (
                Protocol::Anthropic,
                serde_json::json!({"type":"content_block_start","content_block":{"type":"tool_use","id":"toolu_read_1","name":"read_file","input":{}}}),
                Failure::Protocol,
            ),
            (
                Protocol::Anthropic,
                serde_json::json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"}}),
                Failure::OutputLimit,
            ),
            (
                Protocol::Anthropic,
                serde_json::json!({"type":"message_stop"}),
                Failure::Protocol,
            ),
            (
                Protocol::Gemini,
                serde_json::json!({
                    "candidates": [{
                        "content": {
                            "parts": [{
                                "functionCall": {
                                    "id": "call_read_1",
                                    "name": "read_file",
                                    "args": {"paths": ["README.md"]}
                                }
                            }]
                        },
                        "finishReason": "STOP"
                    }]
                }),
                Failure::Protocol,
            ),
            (
                Protocol::Gemini,
                serde_json::json!({"candidates":[{"finishReason":"MAX_TOKENS"}]}),
                Failure::OutputLimit,
            ),
            (
                Protocol::Gemini,
                serde_json::json!({"promptFeedback":{"blockReason":"SAFETY"}}),
                Failure::Protocol,
            ),
        ] {
            let mut parser = Sse {
                protocol,
                ..Sse::default()
            };
            parser
                .feed(format!("data: {value}\n\n").as_bytes())
                .unwrap();
            assert_eq!(parser.next().unwrap_err(), expected);
        }
    }
    #[test]
    fn native_http_uses_separate_headers_bodies_and_synthetic_loopback_only() {
        for protocol in [Protocol::Anthropic, Protocol::Gemini] {
            let (mut p, w) = serve(&native_fixture(protocol), 200, "text/event-stream");
            p.protocol = protocol;
            p.authorization = HeaderValue::from_static("synthetic-native-key");
            p.endpoint.set_path(if protocol == Protocol::Anthropic {
                "/v1/messages"
            } else {
                "/v1beta/models/test-model:streamGenerateContent"
            });
            let c = control();
            let mut stream = p.open(&context(), &c).unwrap();
            assert!(matches!(stream.next(&c).unwrap(),Chunk::Text(t) if t=="native 世界"));
            assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
            let request = w.join().unwrap();
            let split = request.windows(4).position(|b| b == b"\r\n\r\n").unwrap();
            let headers = String::from_utf8_lossy(&request[..split]).to_ascii_lowercase();
            assert!(!headers.contains("authorization:"));
            assert!(!headers.contains("?key="));
            let body: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
            assert!(body.get("tools").is_none());
            if protocol == Protocol::Anthropic {
                assert!(headers.contains("x-api-key: synthetic-native-key"));
                assert!(headers.contains("anthropic-version: 2023-06-01"));
                assert_eq!(body["max_tokens"], 4096);
                assert_eq!(body["messages"][2]["content"], "hello 世界");
            } else {
                assert!(headers.contains("x-goog-api-key: synthetic-native-key"));
                assert!(headers.contains("?alt=sse"));
                assert_eq!(body["contents"][1]["role"], "model");
                assert_eq!(body["contents"][2]["parts"][0]["text"], "hello 世界");
                assert!(body.get("messages").is_none());
            }
        }
    }
    #[test]
    fn anthropic_and_gemini_native_read_tools_round_trip_approved_results() {
        let anthropic_call = [
            (
                "message_start",
                serde_json::json!({"type":"message_start","message":{"role":"assistant"}}),
            ),
            (
                "content_block_start",
                serde_json::json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_read_1","name":"read_file","input":{}}}),
            ),
            (
                "content_block_delta",
                serde_json::json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"paths\":[\"README.md\"]}"}}),
            ),
            (
                "message_delta",
                serde_json::json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
            ),
            ("message_stop", serde_json::json!({"type":"message_stop"})),
        ]
            .iter()
            .map(|(event, value)| format!("event: {event}\ndata: {value}\n\n"))
            .collect::<String>();
        let gemini_call_value = serde_json::json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "functionCall": {
                            "id": "gemini_read_1",
                            "name": "read_file",
                            "args": {"paths": ["README.md"]}
                        }
                    }]
                },
                "finishReason": "STOP"
            }]
        });
        let gemini_call = format!("data: {gemini_call_value}\n\n");
        for (protocol, response, expected_id) in [
            (Protocol::Anthropic, anthropic_call, "toolu_read_1"),
            (Protocol::Gemini, gemini_call, "gemini_read_1"),
        ] {
            let (mut provider, worker) = serve(&response, 200, "text/event-stream");
            provider.protocol = protocol;
            provider.authorization = HeaderValue::from_static("synthetic-native-key");
            provider
                .endpoint
                .set_path(if protocol == Protocol::Anthropic {
                    "/v1/messages"
                } else {
                    "/v1beta/models/test-model:streamGenerateContent"
                });
            let mut planning = context();
            planning.native_read_tool = true;
            let c = control();
            let mut stream = provider.open(&planning, &c).unwrap();
            match stream.next(&c).unwrap() {
                Chunk::ToolCall {
                    id,
                    name,
                    arguments,
                } => {
                    assert_eq!(id, expected_id);
                    assert_eq!(name, "read_file");
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(&arguments).unwrap()["paths"][0],
                        "README.md"
                    );
                }
                _ => panic!("expected native read_file call"),
            }
            assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
            let request = worker.join().unwrap();
            let split = request.windows(4).position(|b| b == b"\r\n\r\n").unwrap();
            let body: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
            assert!(body["tools"].is_array());
            if protocol == Protocol::Anthropic {
                assert_eq!(body["tools"][0]["name"], "read_file");
                assert_eq!(body["tool_choice"]["type"], "auto");
            } else {
                assert_eq!(
                    body["tools"][0]["functionDeclarations"][0]["name"],
                    "read_file"
                );
                assert_eq!(
                    body["toolConfig"]["functionCallingConfig"]["allowedFunctionNames"][0],
                    "read_file"
                );
            }

            let (mut provider, worker) = serve(&native_fixture(protocol), 200, "text/event-stream");
            provider.protocol = protocol;
            provider.authorization = HeaderValue::from_static("synthetic-native-key");
            provider
                .endpoint
                .set_path(if protocol == Protocol::Anthropic {
                    "/v1/messages"
                } else {
                    "/v1beta/models/test-model:streamGenerateContent"
                });
            let mut followup = context();
            followup.native_tool_result = Some(crate::chat::provider::NativeToolResult {
                call_id: expected_id.into(),
                name: "read_file".into(),
                arguments: r#"{"paths":["README.md"]}"#.into(),
                content: r#"[{"path":"README.md","content":"approved snapshot"}]"#.into(),
            });
            let mut stream = provider.open(&followup, &c).unwrap();
            assert!(matches!(stream.next(&c).unwrap(), Chunk::Text(_)));
            assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
            let request = worker.join().unwrap();
            let split = request.windows(4).position(|b| b == b"\r\n\r\n").unwrap();
            let body: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
            if protocol == Protocol::Anthropic {
                assert_eq!(body["messages"][3]["content"][0]["type"], "tool_use");
                assert_eq!(body["messages"][3]["content"][0]["id"], expected_id);
                assert_eq!(body["messages"][4]["content"][0]["type"], "tool_result");
                assert!(body["messages"][4]["content"][0]["content"]
                    .as_str()
                    .unwrap()
                    .contains("approved snapshot"));
            } else {
                assert_eq!(
                    body["contents"][3]["parts"][0]["functionCall"]["id"],
                    expected_id
                );
                assert_eq!(
                    body["contents"][4]["parts"][0]["functionResponse"]["id"],
                    expected_id
                );
                assert!(
                    body["contents"][4]["parts"][0]["functionResponse"]["response"]["files"][0]
                        ["content"]
                        .as_str()
                        .unwrap()
                        .contains("approved snapshot")
                );
            }
        }
    }

    #[test]
    fn gemini_optional_call_id_is_not_fabricated_in_followup() {
        let response_value = serde_json::json!({
            "candidates": [{
                "content": {"parts": [{
                    "functionCall": {
                        "name": "read_file",
                        "args": {"paths": ["README.md"]}
                    }
                }]},
                "finishReason": "STOP"
            }]
        });
        let response = format!("data: {response_value}\n\n");
        let (mut provider, worker) = serve(&response, 200, "text/event-stream");
        provider.protocol = Protocol::Gemini;
        provider.authorization = HeaderValue::from_static("synthetic-native-key");
        provider
            .endpoint
            .set_path("/v1beta/models/test-model:streamGenerateContent");
        let mut planning = context();
        planning.native_read_tool = true;
        let c = control();
        let mut stream = provider.open(&planning, &c).unwrap();
        match stream.next(&c).unwrap() {
            Chunk::ToolCall { id, name, .. } => {
                assert!(id.is_empty());
                assert_eq!(name, "read_file");
            }
            _ => panic!("expected Gemini function call"),
        }
        assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
        worker.join().unwrap();

        let (mut provider, worker) =
            serve(&native_fixture(Protocol::Gemini), 200, "text/event-stream");
        provider.protocol = Protocol::Gemini;
        provider.authorization = HeaderValue::from_static("synthetic-native-key");
        provider
            .endpoint
            .set_path("/v1beta/models/test-model:streamGenerateContent");
        let mut followup = context();
        followup.native_tool_result = Some(crate::chat::provider::NativeToolResult {
            call_id: String::new(),
            name: "read_file".into(),
            arguments: r#"{"paths":["README.md"]}"#.into(),
            content: r#"[{"path":"README.md","content":"approved snapshot"}]"#.into(),
        });
        let mut stream = provider.open(&followup, &c).unwrap();
        assert!(matches!(stream.next(&c).unwrap(), Chunk::Text(_)));
        assert!(matches!(stream.next(&c).unwrap(), Chunk::Done));
        let request = worker.join().unwrap();
        let split = request.windows(4).position(|b| b == b"\r\n\r\n").unwrap();
        let body: serde_json::Value = serde_json::from_slice(&request[split + 4..]).unwrap();
        let function_call = &body["contents"][3]["parts"][0]["functionCall"];
        let function_response = &body["contents"][4]["parts"][0]["functionResponse"];
        assert!(function_call.get("id").is_none());
        assert!(function_response.get("id").is_none());
    }

    #[test]
    fn native_production_endpoints_are_fixed_and_contain_no_key() {
        for (preset, path) in [
            (ProviderPreset::Anthropic, "/v1/messages"),
            (
                ProviderPreset::Gemini,
                "/v1beta/models/model:streamGenerateContent",
            ),
        ] {
            let lease = CredentialVault::new(SyntheticStore)
                .resolve(ProviderConfig::new(preset, "model").unwrap())
                .unwrap()
                .unwrap();
            let p = HttpTextProvider::new(lease).unwrap();
            assert_eq!(p.endpoint.path(), path);
            assert!(p.endpoint.query().is_none());
            assert!(p.authorization.is_sensitive());
        }
    }
    #[test]
    fn a_zeroized_owned_buffer_is_no_longer_usable_as_a_secret() {
        use zeroize::Zeroize;
        let mut bytes = b"synthetic-zeroize".to_vec();
        bytes.zeroize();
        assert!(Secret::new(bytes).is_err());
        // This tests the owned-buffer primitive,not every HTTP/OS/library copy.
    }
}
