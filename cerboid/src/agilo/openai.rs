//! A client of an OpenAI-compatible Chat Completions API (design D2, D3):
//! one streamed request per call, text deltas handed out as they come,
//! tool-call deltas merged into whole calls.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

/// How long to wait for the connection and for the first byte of the answer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(300);
/// The most of an error body kept for the message.
const ERROR_BODY_BYTES: u64 = 64 * 1024;

/// One tool call the model asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// The JSON text of the arguments, as the model wrote it.
    pub arguments: String,
}

/// A whole answer of the model.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reply {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
    /// The API's token counts for this request, when it gives them.
    pub usage: Option<Usage>,
}

/// An answer's `usage` (change `agent-context-pill`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

fn parse_usage(v: &Value) -> Option<Usage> {
    let u = v.get("usage").filter(|u| u.is_object())?;
    let get = |k: &str| u.get(k).and_then(Value::as_u64);
    Some(Usage { prompt_tokens: get("prompt_tokens")?, completion_tokens: get("completion_tokens").unwrap_or(0) })
}

impl Reply {
    /// The answer as an `assistant` message of the conversation.
    pub fn message(&self) -> Value {
        let mut msg = json!({"role": "assistant", "content": if self.text.is_empty() { Value::Null } else { Value::String(self.text.clone()) }});
        if !self.tool_calls.is_empty() {
            msg["tool_calls"] = self
                .tool_calls
                .iter()
                .map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.arguments}}))
                .collect();
        }
        msg
    }
}

/// The API to talk to.
#[derive(Debug, Clone)]
pub struct Client {
    agent: ureq::Agent,
    base_url: String,
    model: String,
    api_key: Option<String>,
    /// The effort level to ask for; `None` sends none (the model's default).
    effort: Option<String>,
    /// Ask for `usage` in the stream (`stream_options.include_usage`); off
    /// after a server refused it.
    include_usage: bool,
}

/// One model an API lists (`GET /models`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: Option<String>,
    /// OpenRouter's `reasoning.supported_efforts`, when the API tells them.
    pub efforts: Option<Vec<String>>,
    /// The model's context window, when the list gives it (`context_length`).
    pub context_length: Option<u64>,
    /// Whether the model reads images (`architecture.input_modalities`), when
    /// the list says; `None` when it does not.
    pub images: Option<bool>,
}

/// How long the model list may take.
const MODELS_TIMEOUT: Duration = Duration::from_secs(10);

/// Whether `base_url` is OpenRouter's, which takes effort as
/// `reasoning: {effort}` instead of `reasoning_effort`.
pub fn is_openrouter(base_url: &str) -> bool {
    let rest = base_url.split_once("://").map_or(base_url, |(_, r)| r);
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    host == "openrouter.ai" || host.ends_with(".openrouter.ai")
}

/// The models of a `GET /models` answer (`{"data": [{"id", "name"?, "reasoning"?}]}`).
pub fn parse_models(text: &str) -> Result<Vec<ModelInfo>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the model list is not JSON: {e}"))?;
    let data = v.get("data").and_then(Value::as_array).ok_or("the model list has no data")?;
    Ok(data
        .iter()
        .filter_map(|m| {
            Some(ModelInfo {
                id: m.get("id")?.as_str()?.to_string(),
                name: m.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string),
                efforts: m.pointer("/reasoning/supported_efforts").and_then(Value::as_array).map(|a| {
                    a.iter().filter_map(Value::as_str).filter(|e| *e != "none").map(str::to_string).collect()
                }),
                context_length: m
                    .get("context_length")
                    .or_else(|| m.pointer("/top_provider/context_length"))
                    .and_then(Value::as_u64)
                    .filter(|n| *n > 0),
                images: m.pointer("/architecture/input_modalities").and_then(Value::as_array).map(|a| a.iter().any(|v| v.as_str() == Some("image"))),
            })
        })
        .collect())
}

impl Client {
    pub fn new(base_url: &str, model: &str, api_key: Option<&str>) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .build()
            .into();
        Self {
            agent,
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            api_key: api_key.filter(|k| !k.is_empty()).map(str::to_string),
            effort: None,
            include_usage: true,
        }
    }

    /// The same client asking for `effort` (`None`: the model's default).
    pub fn with_effort(mut self, effort: Option<&str>) -> Self {
        self.effort = effort.filter(|e| !e.is_empty()).map(str::to_string);
        self
    }

    /// The models the API lists (`GET <base>/models`).
    pub fn models(&self) -> Result<Vec<ModelInfo>, String> {
        let url = format!("{}/models", self.base_url);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(MODELS_TIMEOUT))
            .build()
            .into();
        let mut request = agent.get(&url).header("Accept", "application/json");
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", &format!("Bearer {key}"));
        }
        let response = request.call().map_err(|e| format!("cannot reach {url}: {e}"))?;
        let status = response.status();
        let text = response.into_body().with_config().limit(32 * 1024 * 1024).read_to_string().map_err(|e| format!("reading {url}: {e}"))?;
        if !status.is_success() {
            return Err(api_error(status.as_u16(), &text));
        }
        parse_models(&text)
    }

    /// The request body for `messages` and `tools`.
    pub fn body(&self, messages: &[Value], tools: &[Value]) -> Value {
        let mut body = json!({"model": self.model, "messages": messages, "stream": true});
        if self.include_usage {
            body["stream_options"] = json!({"include_usage": true});
        }
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
        if let Some(effort) = &self.effort {
            if is_openrouter(&self.base_url) {
                body["reasoning"] = json!({"effort": effort});
            } else {
                body["reasoning_effort"] = json!(effort);
            }
        }
        body
    }

    /// Ask the model; `on_text` gets each piece of text as it arrives. A
    /// server that refuses `stream_options` is asked once more without it.
    pub fn complete(&self, messages: &[Value], tools: &[Value], on_text: &mut dyn FnMut(&str)) -> Result<Reply, String> {
        match self.complete_once(messages, tools, on_text) {
            Err(e) if self.include_usage && e.contains("HTTP 400") && e.contains("stream_options") => {
                let mut plain = self.clone();
                plain.include_usage = false;
                plain.complete_once(messages, tools, on_text)
            }
            other => other,
        }
    }

    fn complete_once(&self, messages: &[Value], tools: &[Value], on_text: &mut dyn FnMut(&str)) -> Result<Reply, String> {
        let url = format!("{}/chat/completions", self.base_url);
        let mut request = self.agent.post(&url).header("Content-Type", "application/json").header("Accept", "text/event-stream, application/json");
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", &format!("Bearer {key}"));
        }
        let body = self.body(messages, tools).to_string();
        let response = request.send(&body).map_err(|e| format!("cannot reach {url}: {e}"))?;
        let status = response.status();
        let event_stream = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("text/event-stream"));
        let mut body = response.into_body();
        if !status.is_success() {
            let text = body.with_config().limit(ERROR_BODY_BYTES).read_to_string().unwrap_or_default();
            return Err(api_error(status.as_u16(), &text));
        }
        if event_stream {
            read_stream(body.into_reader(), on_text)
        } else {
            let text = body.with_config().limit(64 * 1024 * 1024).read_to_string().map_err(|e| format!("reading the answer: {e}"))?;
            let reply = parse_whole(&text)?;
            if !reply.text.is_empty() {
                on_text(&reply.text);
            }
            Ok(reply)
        }
    }
}

/// The message for an answer with an error status: the status and the API's
/// own `error.message` when it gives one.
pub fn api_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.get("error").filter(|e| e.is_string()))
                .or_else(|| v.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| body.trim().chars().take(500).collect());
    if detail.is_empty() { format!("the API answered HTTP {status}") } else { format!("the API answered HTTP {status}: {detail}") }
}

/// Whether `error` is [`api_error`]'s message for a request the API refused
/// (HTTP 4xx, but not a wrong key or a rate limit, which another request
/// would not mend).
pub fn is_refusal(error: &str) -> bool {
    let Some(rest) = error.strip_prefix("the API answered HTTP ") else { return false };
    let status: String = rest.chars().take_while(char::is_ascii_digit).collect();
    matches!(status.parse::<u16>(), Ok(s) if (400..500).contains(&s) && !matches!(s, 401 | 403 | 429))
}

/// An answer that came as one JSON body (a server that does not stream).
pub fn parse_whole(text: &str) -> Result<Reply, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("the answer is not JSON: {e}"))?;
    let choice = v.pointer("/choices/0").ok_or_else(|| "the answer has no choices".to_string())?;
    let message = choice.get("message").cloned().unwrap_or(Value::Null);
    let tool_calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(|calls| {
            calls
                .iter()
                .enumerate()
                .map(|(i, c)| ToolCall {
                    id: c.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("call_{i}")),
                    name: c.pointer("/function/name").and_then(Value::as_str).unwrap_or_default().to_string(),
                    arguments: arguments_text(c.pointer("/function/arguments")),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Reply {
        text: message.get("content").and_then(Value::as_str).unwrap_or_default().to_string(),
        tool_calls,
        finish_reason: choice.get("finish_reason").and_then(Value::as_str).map(str::to_string),
        usage: parse_usage(&v),
    })
}

/// Arguments are a JSON string by the API's definition; some servers send an object.
fn arguments_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Reads a Server-Sent Events answer.
pub fn read_stream(reader: impl Read, on_text: &mut dyn FnMut(&str)) -> Result<Reply, String> {
    let mut state = StreamState::default();
    for line in BufReader::new(reader).lines() {
        let line = line.map_err(|e| format!("reading the answer: {e}"))?;
        match state.feed_line(&line)? {
            Feed::Text(t) => on_text(&t),
            Feed::Done => break,
            Feed::Nothing => {}
        }
    }
    Ok(state.finish())
}

/// What one line of the stream gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Feed {
    Text(String),
    Done,
    Nothing,
}

/// The answer so far, while it streams.
#[derive(Debug, Default)]
pub struct StreamState {
    text: String,
    calls: Vec<(Option<u64>, ToolCall)>,
    finish_reason: Option<String>,
    usage: Option<Usage>,
}

impl StreamState {
    /// Take in one line of the event stream.
    pub fn feed_line(&mut self, line: &str) -> Result<Feed, String> {
        let Some(data) = line.strip_prefix("data:") else { return Ok(Feed::Nothing) };
        let data = data.trim();
        if data == "[DONE]" {
            return Ok(Feed::Done);
        }
        if data.is_empty() {
            return Ok(Feed::Nothing);
        }
        let v: Value = serde_json::from_str(data).map_err(|e| format!("a streamed piece is not JSON: {e}"))?;
        if let Some(err) = v.get("error") {
            let message = err.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| err.to_string());
            return Err(format!("the API reported an error: {message}"));
        }
        // `usage` comes in the last chunk, often with no choices at all.
        if let Some(usage) = parse_usage(&v) {
            self.usage = Some(usage);
        }
        let Some(choice) = v.pointer("/choices/0") else { return Ok(Feed::Nothing) };
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish_reason = Some(reason.to_string());
        }
        let delta = choice.get("delta").cloned().unwrap_or(Value::Null);
        for call in delta.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
            self.merge_call(call);
        }
        match delta.get("content").and_then(Value::as_str) {
            Some(t) if !t.is_empty() => {
                self.text.push_str(t);
                Ok(Feed::Text(t.to_string()))
            }
            _ => Ok(Feed::Nothing),
        }
    }

    /// Merge a tool-call delta: by `index`, else by `id`, else into the last call.
    fn merge_call(&mut self, delta: &Value) {
        let index = delta.get("index").and_then(Value::as_u64);
        let id = delta.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
        let found = match (index, id) {
            (Some(i), _) => self.calls.iter().position(|(ci, _)| *ci == Some(i)),
            (None, Some(id)) => self.calls.iter().position(|(_, c)| c.id == id),
            (None, None) => self.calls.len().checked_sub(1),
        };
        let slot = match found {
            Some(pos) => pos,
            None => {
                self.calls.push((index, ToolCall::default()));
                self.calls.len() - 1
            }
        };
        let call = &mut self.calls[slot].1;
        if let Some(id) = id {
            call.id = id.to_string();
        }
        if let Some(name) = delta.pointer("/function/name").and_then(Value::as_str) {
            call.name.push_str(name);
        }
        match delta.pointer("/function/arguments") {
            Some(Value::String(piece)) => call.arguments.push_str(piece),
            Some(Value::Null) | None => {}
            Some(other) => call.arguments.push_str(&other.to_string()),
        }
    }

    /// The whole answer.
    pub fn finish(self) -> Reply {
        let tool_calls = self
            .calls
            .into_iter()
            .enumerate()
            .map(|(i, (_, mut c))| {
                if c.id.is_empty() {
                    c.id = format!("call_{i}");
                }
                c
            })
            .filter(|c| !c.name.is_empty())
            .collect();
        Reply { text: self.text, tool_calls, finish_reason: self.finish_reason, usage: self.usage }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_comes_from_the_last_chunk_and_the_whole_answer() {
        let (reply, _) = stream(&[
            r#"data: {"choices":[{"delta":{"content":"hi"},"finish_reason":"stop"}]}"#,
            r#"data: {"choices":[],"usage":{"prompt_tokens":137,"completion_tokens":5,"total_tokens":142}}"#,
            "data: [DONE]",
        ]);
        assert_eq!(reply.usage, Some(Usage { prompt_tokens: 137, completion_tokens: 5 }));
        let whole = parse_whole(r#"{"choices":[{"message":{"content":"x"}}],"usage":{"prompt_tokens":9}}"#).unwrap();
        assert_eq!(whole.usage, Some(Usage { prompt_tokens: 9, completion_tokens: 0 }));
        let (none, _) = stream(&[r#"data: {"choices":[{"delta":{"content":"a"}}],"usage":null}"#]);
        assert_eq!(none.usage, None);
    }

    #[test]
    fn the_body_asks_for_usage_and_the_list_gives_the_window() {
        let body = Client::new("http://x/v1", "m", None).body(&[], &[]);
        assert_eq!(body["stream_options"], json!({"include_usage": true}));
        let models = parse_models(r#"{"data":[{"id":"a","context_length":131072},{"id":"b","top_provider":{"context_length":8192}},{"id":"c"}]}"#).unwrap();
        assert_eq!(models.iter().map(|m| m.context_length).collect::<Vec<_>>(), vec![Some(131072), Some(8192), None]);
    }

    fn stream(lines: &[&str]) -> (Reply, Vec<String>) {
        let text = lines.join("\n");
        let mut pieces = Vec::new();
        let reply = read_stream(text.as_bytes(), &mut |t| pieces.push(t.to_string())).unwrap();
        (reply, pieces)
    }

    #[test]
    fn effort_goes_as_openrouter_or_openai_wants_it() {
        let or = Client::new("https://openrouter.ai/api/v1", "openrouter/auto", Some("k")).with_effort(Some("high"));
        let body = or.body(&[], &[]);
        assert_eq!(body["reasoning"], json!({"effort": "high"}));
        assert!(body.get("reasoning_effort").is_none());
        let other = Client::new("https://api.openai.com/v1", "gpt-137", None).with_effort(Some("low"));
        assert_eq!(other.body(&[], &[])["reasoning_effort"], json!("low"));
        let none = Client::new("https://openrouter.ai/api/v1", "m", None).with_effort(None);
        let body = none.body(&[], &[]);
        assert!(body.get("reasoning").is_none() && body.get("reasoning_effort").is_none());
        assert!(!is_openrouter("http://127.0.0.1:137/v1"));
        assert!(is_openrouter("https://openrouter.ai/api/v1/"));
    }

    #[test]
    fn models_are_read_with_their_efforts() {
        let text = r#"{"data": [
            {"id": "openrouter/auto", "name": "Auto Router"},
            {"id": "x/think-137", "name": "Think", "reasoning": {"supported_efforts": ["none", "low", "high"]}},
            {"name": "no id"}
        ]}"#;
        let models = parse_models(text).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].name.as_deref(), Some("Auto Router"));
        assert_eq!(models[1].efforts.as_deref(), Some(&["low".to_string(), "high".to_string()][..]));
        assert!(parse_models("[]").is_err());
        let seeing = parse_models(
            r#"{"data":[{"id":"v","architecture":{"input_modalities":["text","image"]}},{"id":"t","architecture":{"input_modalities":["text"]}},{"id":"u"}]}"#,
        )
        .unwrap();
        assert_eq!(seeing.iter().map(|m| m.images).collect::<Vec<_>>(), [Some(true), Some(false), None]);
        assert!(is_refusal(&api_error(400, r#"{"error":{"message":"image input is not supported"}}"#)));
        assert!(is_refusal(&api_error(404, "")));
        for status in [401, 403, 429, 500] {
            assert!(!is_refusal(&api_error(status, "")), "{status}");
        }
        assert!(!is_refusal("the connection was reset"));
    }

    #[test]
    fn text_deltas_are_handed_out_and_joined() {
        let (reply, pieces) = stream(&[
            r#"data: {"choices":[{"delta":{"role":"assistant","content":""}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{"content":"Hello, "}}]}"#,
            r#"data: {"choices":[{"delta":{"content":"137"},"finish_reason":"stop"}]}"#,
            "data: [DONE]",
        ]);
        assert_eq!(pieces, ["Hello, ", "137"]);
        assert_eq!(reply.text, "Hello, 137");
        assert_eq!(reply.finish_reason.as_deref(), Some("stop"));
        assert!(reply.tool_calls.is_empty());
    }

    #[test]
    fn tool_call_deltas_are_merged_by_index() {
        // The shape OpenAI streams: the id and name once, arguments in pieces.
        let (reply, _) = stream(&[
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"cerbo__search_text","arguments":""}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"query\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":1,"id":"call_b","function":{"name":"cerbo__page_list","arguments":"{}"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"137\"}"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            "data: [DONE]",
        ]);
        assert_eq!(
            reply.tool_calls,
            [
                ToolCall { id: "call_a".into(), name: "cerbo__search_text".into(), arguments: r#"{"query":"137"}"#.into() },
                ToolCall { id: "call_b".into(), name: "cerbo__page_list".into(), arguments: "{}".into() },
            ]
        );
        assert_eq!(reply.message()["tool_calls"][1]["function"]["name"], "cerbo__page_list");
        assert_eq!(reply.message()["content"], Value::Null);
    }

    #[test]
    fn a_whole_tool_call_in_one_piece_without_index() {
        // The shape Ollama streams: each call whole, no index.
        let (reply, _) = stream(&[
            r#"data: {"choices":[{"delta":{"tool_calls":[{"id":"call_x","function":{"name":"cerbo__page_read","arguments":"{\"page\":\"a\"}"}}]}}]}"#,
            "data: [DONE]",
        ]);
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].arguments, r#"{"page":"a"}"#);
    }

    #[test]
    fn an_error_in_the_stream_is_an_error() {
        let mut state = StreamState::default();
        let err = state.feed_line(r#"data: {"error":{"message":"quota exceeded"}}"#).unwrap_err();
        assert!(err.contains("quota exceeded"));
    }

    #[test]
    fn a_whole_answer_is_read_too() {
        let reply = parse_whole(
            r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"t","arguments":{"a":1}}}]},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(reply.tool_calls[0].arguments, r#"{"a":1}"#);
        assert_eq!(reply.text, "");
    }

    #[test]
    fn error_bodies_give_the_api_message() {
        assert_eq!(api_error(401, r#"{"error":{"message":"Incorrect API key provided"}}"#), "the API answered HTTP 401: Incorrect API key provided");
        assert_eq!(api_error(502, "Bad Gateway"), "the API answered HTTP 502: Bad Gateway");
        assert_eq!(api_error(500, ""), "the API answered HTTP 500");
    }

    #[test]
    fn the_body_streams_and_offers_tools_only_when_there_are_some() {
        let client = Client::new("https://example.org/v1/", "m137", Some("k"));
        let body = client.body(&[json!({"role": "user", "content": "hi"})], &[]);
        assert_eq!(body["model"], "m137");
        assert_eq!(body["stream"], true);
        assert!(body.get("tools").is_none());
        assert_eq!(client.base_url, "https://example.org/v1");
    }
}
