//! Opt-in backend HTTP adapter;not selected by desktop startup or IPC.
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
const POLL: Duration = Duration::from_millis(25);

pub struct HttpTextProvider {
    endpoint: Url,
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
        let endpoint = Url::parse(lease.endpoint()).map_err(|_| Failure::Unavailable)?;
        if endpoint.scheme() != "https"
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
        let mut bytes = Zeroizing::new(b"Bearer ".to_vec());
        bytes.extend_from_slice(key);
        let mut authorization = HeaderValue::from_bytes(&bytes).map_err(|_| Failure::Auth)?;
        authorization.set_sensitive(true);
        Ok(Self {
            endpoint,
            model: lease.config().model().into(),
            authorization,
            revoked: lease.revocation(),
            #[cfg(test)]
            test_pool: None,
        })
    }
    fn client(https: bool) -> Result<Client, Failure> {
        Client::builder()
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
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|_| Failure::Unavailable)
    }
    #[cfg(test)]
    fn local_test(address: std::net::SocketAddr) -> Self {
        assert!(address.ip().is_loopback());
        let mut authorization = HeaderValue::from_static("Bearer synthetic-loopback-only");
        authorization.set_sensitive(true);
        Self {
            endpoint: Url::parse(&format!("http://{address}/v1/chat/completions")).unwrap(),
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
                Err(_) => continue,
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
        // Locale is not converted into untrusted system authority. No tools,
        // filesystem text,headers or caller-supplied URLs enter this request.
        let body = serde_json::to_vec(
            &serde_json::json!({"model":self.model,"stream":true,"messages":messages}),
        )
        .map_err(|_| Failure::Protocol)?;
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
        pool.submit(Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                produce(endpoint, authorization, body, &sender)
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
) -> Result<(), Failure> {
    let control = &sender.control;
    control.check()?;
    let client = HttpTextProvider::client(endpoint.scheme() == "https")?;
    control.check()?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        // Default system DNS/platform helpers cannot create unbounded blocking
        // threads per job. Stuck teardown keeps this worker's slot occupied.
        .max_blocking_threads(2)
        .build()
        .map_err(|_| Failure::Unavailable)?;
    let request = client
        .post(endpoint)
        .header(AUTHORIZATION, authorization)
        .header(CONTENT_TYPE, "application/json")
        .header("accept", "text/event-stream")
        .timeout(control.remaining()?)
        .body(body);
    let mut response: Response = wait(&rt, control, || request.send())?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 => return Err(Failure::Auth),
        429 => return Err(Failure::RateLimit),
        300..=399 => return Err(Failure::Protocol),
        _ => return Err(Failure::Io),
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
            .is_some_and(|n| n > MAX_WIRE as u64)
    {
        return Err(Failure::OutputLimit);
    }
    sender.send(Frame::Ready)?;
    let mut parser = Sse::default();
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
#[derive(Default)]
struct Sse {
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
                    return Ok(Some(Chunk::Done));
                }
                let value: serde_json::Value =
                    serde_json::from_slice(&data).map_err(|_| Failure::Protocol)?;
                if value.get("error").is_some() || self.finished {
                    return Err(Failure::Protocol);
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
                if delta.contains_key("tool_calls")
                    || delta.contains_key("function_call")
                    || delta.get("refusal").is_some_and(|v| !v.is_null())
                {
                    return Err(Failure::Protocol);
                }
                if let Some(role) = delta.get("role") {
                    if role.as_str() != Some("assistant") {
                        return Err(Failure::Protocol);
                    }
                }
                if let Some(reason) = choice.get("finish_reason").filter(|v| !v.is_null()) {
                    match reason.as_str() {
                        Some("stop") => self.finished = true,
                        Some("length") => return Err(Failure::OutputLimit),
                        _ => return Err(Failure::Protocol),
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
                if field == b"event" && value != b"message" {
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
    load: impl FnOnce() -> crate::error::Result<CredentialLease> + Send + 'static,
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
            Err(_) => return Err(AppError::new("provider_io")),
        }
    }
}
fn produce_models(lease: CredentialLease, control: &JobControl) -> Result<Vec<String>, Failure> {
    let preset = lease.config().preset();
    let endpoint =
        Url::parse(&format!("{}/v1/models", preset.origin())).map_err(|_| Failure::Unavailable)?;
    let origin = endpoint.origin().ascii_serialization();
    let key = lease
        .api_key_for_origin(&origin)
        .map_err(|_| Failure::Auth)?;
    let mut bytes = Zeroizing::new(b"Bearer ".to_vec());
    bytes.extend_from_slice(key);
    let mut authorization = HeaderValue::from_bytes(&bytes).map_err(|_| Failure::Auth)?;
    authorization.set_sensitive(true);
    read_models(endpoint, authorization, control, preset)
}
fn read_models(
    endpoint: Url,
    authorization: HeaderValue,
    control: &JobControl,
    preset: super::provider::ProviderPreset,
) -> Result<Vec<String>, Failure> {
    control.check()?;
    let client = HttpTextProvider::client(endpoint.scheme() == "https")?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()
        .map_err(|_| Failure::Unavailable)?;
    let request = client
        .get(endpoint)
        .header(AUTHORIZATION, authorization)
        .header("accept", "application/json")
        .timeout(control.remaining()?);
    let mut response = wait(&rt, control, || request.send())?;
    match response.status().as_u16() {
        200 => (),
        401 | 403 => return Err(Failure::Auth),
        429 => return Err(Failure::RateLimit),
        300..=399 => return Err(Failure::Protocol),
        _ => return Err(Failure::Io),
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
            .is_some_and(|n| n > MAX_WIRE as u64)
    {
        return Err(Failure::OutputLimit);
    }
    let mut body = Vec::new();
    while let Some(chunk) = wait(&rt, control, || response.chunk())? {
        if chunk.len() > MAX_WIRE.saturating_sub(body.len()) {
            return Err(Failure::OutputLimit);
        }
        body.extend_from_slice(&chunk);
    }
    control.check()?;
    parse_models(&body, preset)
}
fn parse_models(
    bytes: &[u8],
    preset: super::provider::ProviderPreset,
) -> Result<Vec<String>, Failure> {
    if bytes.len() > MAX_WIRE {
        return Err(Failure::OutputLimit);
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Failure::Protocol)?;
    let rows = value
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or(Failure::Protocol)?;
    if rows.len() > 1024 {
        return Err(Failure::OutputLimit);
    }
    let mut ids = std::collections::BTreeSet::new();
    for row in rows {
        let id = row
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or(Failure::Protocol)?;
        // Unsupported IDs cannot be saved under the app's model-ID contract.
        if super::provider::ProviderConfig::new(preset, id).is_ok() {
            ids.insert(id.to_owned());
        }
    }
    Ok(ids.into_iter().collect())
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
            parse_models(&vec![b' '; MAX_WIRE + 1], OpenAi).unwrap_err(),
            Failure::OutputLimit
        );
        let many = serde_json::to_vec(
            &serde_json::json!({"data": vec![serde_json::json!({"id":"a"});1025]}),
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
        for extra in ["Content-Encoding: gzip\r\n", "Content-Length: 1048577\r\n"] {
            let raw = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{extra}Connection: close\r\n\r\n");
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
    fn context() -> Context {
        Context {
            locale: "id".into(),
            history: vec![("prior-user".into(), "prior-answer".into())],
            user_text: "hello 世界".into(),
        }
    }
    fn control() -> Control {
        Control::new(Duration::from_secs(3)).unwrap()
    }
    fn text(value: &str) -> String {
        format!(
            "data: {}\n\n",
            serde_json::json!({"choices":[{"index":0,"delta":{"content":value},"finish_reason":null}]})
        )
    }
    fn done() -> &'static str {
        "data: [DONE]\n\n"
    }
    fn parse(input: &[u8]) -> Result<Vec<String>, Failure> {
        let mut p = Sse::default();
        p.feed(input)?;
        let mut out = Vec::new();
        loop {
            match p.next()? {
                Some(Chunk::Text(t)) => out.push(t),
                Some(Chunk::Done) => return Ok(out),
                None => return Err(Failure::Protocol),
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
                    Ok((s, _)) => break s,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && started.elapsed() < Duration::from_secs(3) =>
                    {
                        thread::sleep(Duration::from_millis(5))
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
    fn serve(
        body: &str,
        status: u16,
        mime: &str,
    ) -> (HttpTextProvider, thread::JoinHandle<Vec<u8>>) {
        serve_raw(format!("HTTP/1.1 {status} Test\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes(), Duration::ZERO)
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
            let body = format!("\u{feff}:comment\nid: one\nretry: 5\nevent: message\ndata: {{\ndata: \"choices\":[{{\"delta\":{{\"content\":\"x\"}}}}]}}\n\n{}", done()).replace('\n', ending);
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
                    Ok((s, _)) => break s,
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
                    Ok(0) | Err(_) => return false,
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
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 100\r\n\r\n").unwrap();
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
    use super::*;
    use crate::chat::{
        credentials::{
            CredentialError, CredentialStore, CredentialTarget, CredentialVault, Secret,
        },
        provider::{ProviderConfig, ProviderPreset},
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
    fn a_zeroized_owned_buffer_is_no_longer_usable_as_a_secret() {
        use zeroize::Zeroize;
        let mut bytes = b"synthetic-zeroize".to_vec();
        bytes.zeroize();
        assert!(Secret::new(bytes).is_err());
        // This tests the owned-buffer primitive,not every HTTP/OS/library copy.
    }
}
