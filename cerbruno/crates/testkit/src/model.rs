//! A model for Agilo: an API like OpenAI's, on 127.0.0.1.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

/// Accepts one key and has the models `m137`, `m138` and `think-137`, which
/// can think. It answers a message about "pages" with a call of
/// `cerbo__page_list`, a tool's result with "Agilo found 137 pages.", and
/// anything else with "Hello from Agilo".
pub struct ModelServer {
    address: SocketAddr,
    seen: Arc<Mutex<Seen>>,
}

#[derive(Default)]
struct Seen {
    lists: usize,
    chats: Vec<Value>,
}

impl ModelServer {
    pub fn start(key: &str) -> ModelServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = listener.local_addr().expect("a bound port");
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (key, theirs) = (format!("Bearer {key}"), seen.clone());
        // It ends with the process, as every test has its own.
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // A client that hangs up is no failure of the server.
                answer(&stream, &key, &theirs).ok();
            }
        });
        ModelServer { address, seen }
    }

    /// The base address for the settings of Agilo.
    pub fn url(&self) -> String {
        format!("http://{}/v1", self.address)
    }

    /// The chat requests so far, as they came.
    pub fn chats(&self) -> Vec<Value> {
        self.seen().chats.clone()
    }

    /// How often the list of models was asked for, also with a wrong key.
    pub fn lists(&self) -> usize {
        self.seen().lists
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn answer(mut stream: &TcpStream, key: &str, seen: &Mutex<Seen>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut length, mut authorized) = (0, false);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        match name.to_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap_or(0),
            "authorization" => authorized = value == key,
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;

    let mut words = first.split(' ');
    let (method, path) = (words.next(), words.next().unwrap_or_default());
    let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
    let asks_list = method == Some("GET");
    if asks_list {
        seen.lists += 1;
    }
    let (status, kind, text) = if !authorized {
        let error = json!({ "error": { "message": "invalid key" } });
        ("401 Unauthorized", "application/json", error.to_string())
    } else if asks_list && path.ends_with("/models") {
        ("200 OK", "application/json", models().to_string())
    } else if method == Some("POST") && path.ends_with("/chat/completions") {
        let chat: Value = serde_json::from_slice(&body)?;
        let text = events(&chat);
        seen.chats.push(chat);
        ("200 OK", "text/event-stream", text)
    } else {
        ("404 Not Found", "application/json", json!({}).to_string())
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )
}

fn models() -> Value {
    json!({ "data": [
        { "id": "m137", "name": "M 137" },
        { "id": "m138", "name": "M 138" },
        { "id": "think-137", "name": "Think 137",
          "reasoning": { "supported_efforts": ["none", "low", "high"] } },
    ]})
}

/// The answer to `chat`, as a stream of events.
fn events(chat: &Value) -> String {
    let last = chat["messages"].as_array().and_then(|m| m.last());
    let last = last.unwrap_or(&Value::Null);
    let says = |text: &str| json!({ "delta": { "content": text } });
    let ends = |why: &str| json!({ "delta": {}, "finish_reason": why });
    let choices = if last["role"] == "tool" {
        vec![says("Agilo found "), says("137 pages."), ends("stop")]
    } else if last["content"].to_string().contains("pages") {
        let call = json!({ "delta": { "tool_calls": [{
            "index": 0, "id": "call_1", "type": "function",
            "function": { "name": "cerbo__page_list", "arguments": "{}" },
        }]}});
        vec![call, ends("tool_calls")]
    } else {
        vec![says("Hello from Agilo"), ends("stop")]
    };
    let events = choices
        .iter()
        .map(|choice| format!("data: {}\n\n", json!({ "choices": [choice] })));
    events.chain(["data: [DONE]\n\n".to_owned()]).collect()
}
