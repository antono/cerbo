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
        }
    }

    /// The request body for `messages` and `tools`.
    pub fn body(&self, messages: &[Value], tools: &[Value]) -> Value {
        let mut body = json!({"model": self.model, "messages": messages, "stream": true});
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
        body
    }

    /// Ask the model; `on_text` gets each piece of text as it arrives.
    pub fn complete(&self, messages: &[Value], tools: &[Value], on_text: &mut dyn FnMut(&str)) -> Result<Reply, String> {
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
        Reply { text: self.text, tool_calls, finish_reason: self.finish_reason }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(lines: &[&str]) -> (Reply, Vec<String>) {
        let text = lines.join("\n");
        let mut pieces = Vec::new();
        let reply = read_stream(text.as_bytes(), &mut |t| pieces.push(t.to_string())).unwrap();
        (reply, pieces)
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
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":1,"id":"call_b","function":{"name":"cerbo__list_pages","arguments":"{}"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"137\"}"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            "data: [DONE]",
        ]);
        assert_eq!(
            reply.tool_calls,
            [
                ToolCall { id: "call_a".into(), name: "cerbo__search_text".into(), arguments: r#"{"query":"137"}"#.into() },
                ToolCall { id: "call_b".into(), name: "cerbo__list_pages".into(), arguments: "{}".into() },
            ]
        );
        assert_eq!(reply.message()["tool_calls"][1]["function"]["name"], "cerbo__list_pages");
        assert_eq!(reply.message()["content"], Value::Null);
    }

    #[test]
    fn a_whole_tool_call_in_one_piece_without_index() {
        // The shape Ollama streams: each call whole, no index.
        let (reply, _) = stream(&[
            r#"data: {"choices":[{"delta":{"tool_calls":[{"id":"call_x","function":{"name":"cerbo__read_page","arguments":"{\"page\":\"a\"}"}}]}}]}"#,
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
