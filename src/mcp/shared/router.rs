//! One upstream MCP session. Request IDs and progress tokens are scoped to
//! each downstream client. Never broadcast tool results or server logs.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub enum Send {
    Server(Value),
    Client(u64, Value),
}

#[derive(Default)]
enum Phase {
    #[default]
    New,
    Waiting(Value),
    Initialized,
    Ready,
}
struct Pending {
    client: u64,
    id: Value,
    progress: Option<Value>,
}
#[derive(Default)]
pub struct Router {
    clients: BTreeMap<u64, Phase>,
    pending: BTreeMap<u64, Pending>,
    next: u64,
    initializing: bool,
    handshake: Option<Value>,
}

fn reply(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn valid_id(id: &Value) -> bool {
    id.is_i64() || id.is_u64() || id.as_str().is_some_and(|s| s.len() <= 4096)
}
fn cancel(id: u64) -> Send {
    Send::Server(
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id}}),
    )
}

impl Router {
    pub fn starting(&self) -> bool {
        self.initializing && self.handshake.is_none()
    }

    pub fn disconnect(&mut self, client: u64) -> Vec<Send> {
        self.clients.remove(&client);
        let mut sends = vec![];
        self.pending.retain(|id, p| {
            if p.client == client {
                sends.push(cancel(*id));
            }
            p.client != client
        });
        sends
    }

    pub fn client(&mut self, client: u64, mut message: Value) -> Result<Vec<Send>> {
        ensure!(message["jsonrpc"] == "2.0", "Invalid JSON-RPC version");
        let method = message["method"].as_str().context("Expected MCP request")?;
        let phase = self.clients.entry(client).or_default();
        let Some(id) = message.get("id").cloned() else {
            match method {
                "notifications/initialized" if matches!(phase, Phase::Initialized) => {
                    *phase = Phase::Ready
                }
                "notifications/cancelled" => {
                    let target = &message["params"]["requestId"];
                    if let Some((&n, _)) = self
                        .pending
                        .iter()
                        .find(|(_, p)| p.client == client && p.id == *target)
                    {
                        self.pending.remove(&n);
                        return Ok(vec![cancel(n)]);
                    }
                }
                _ => {}
            }
            return Ok(vec![]);
        };
        ensure!(valid_id(&id), "Invalid request ID");
        let respond = |v| Ok(vec![Send::Client(client, v)]);
        if method == "ping" {
            return respond(reply(id, json!({})));
        }
        if method == "initialize" && matches!(phase, Phase::New) {
            let version = message["params"]["protocolVersion"]
                .as_str()
                .context("Missing protocol version")?;
            ensure!(
                matches!(
                    version,
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                ),
                "Unsupported protocol version"
            );
            if let Some(result) = &self.handshake {
                *phase = Phase::Initialized;
                return respond(reply(id, result.clone()));
            }
            *phase = Phase::Waiting(id);
            if self.initializing {
                return Ok(vec![]);
            }
            self.initializing = true;
            return Ok(vec![Send::Server(
                json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
                    "protocolVersion":version,"capabilities":{},"clientInfo":{"name":"RigRune","version":env!("CARGO_PKG_VERSION")}
                }}),
            )]);
        }
        if !matches!(phase, Phase::Ready) {
            return respond(error(id, -32600, "Initialize this client first"));
        }
        if !matches!(method, "tools/list" | "tools/call") || message["params"].get("task").is_some()
        {
            return respond(error(
                id,
                -32601,
                "Shared mode supports synchronous tools only",
            ));
        }
        if self.pending.len() >= 256 {
            return respond(error(id, -32000, "Shared server is busy"));
        }
        ensure!(
            !self
                .pending
                .values()
                .any(|p| p.client == client && p.id == id),
            "Duplicate request ID"
        );
        self.next += 1;
        let n = self.next;
        let mut progress = None;
        if let Some(token) = message.pointer_mut("/params/_meta/progressToken") {
            ensure!(valid_id(token), "Invalid progress token");
            progress = Some(std::mem::replace(token, json!(n)));
        }
        self.pending.insert(
            n,
            Pending {
                client,
                id,
                progress,
            },
        );
        message["id"] = json!(n);
        Ok(vec![Send::Server(message)])
    }

    pub fn server(&mut self, mut message: Value) -> Result<Vec<Send>> {
        ensure!(message["jsonrpc"] == "2.0", "Invalid server message");
        if let Some(method) = message.get("method") {
            if let Some(id) = message.get("id") {
                let answer = if method == "ping" {
                    reply(id.clone(), json!({}))
                } else {
                    error(id.clone(), -32601, "Client capability unavailable")
                };
                return Ok(vec![Send::Server(answer)]);
            }
            if method == "notifications/tools/list_changed" {
                return Ok(self
                    .clients
                    .iter()
                    .filter(|(_, phase)| matches!(phase, Phase::Ready))
                    .map(|(&client, _)| {
                        Send::Client(
                            client,
                            json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"}),
                        )
                    })
                    .collect());
            }
            if method == "notifications/progress"
                && let Some(n) = message["params"]["progressToken"].as_u64()
                && let Some(p) = self.pending.get(&n)
                && let Some(token) = &p.progress
            {
                message["params"]["progressToken"] = token.clone();
                return Ok(vec![Send::Client(p.client, message)]);
            }
            return Ok(vec![]);
        }
        let n = message["id"].as_u64().context("Invalid server response")?;
        if n == 0 && self.starting() {
            let result = &message["result"];
            let tools = &result["capabilities"]["tools"];
            ensure!(
                tools.is_object()
                    && result["serverInfo"].is_object()
                    && result["protocolVersion"].is_string(),
                "Server does not support tools"
            );
            let mut hello = json!({"protocolVersion":result["protocolVersion"],"serverInfo":result["serverInfo"],"capabilities":{"tools":tools}});
            if result["instructions"].is_string() {
                hello["instructions"] = result["instructions"].clone()
            }
            let mut sends = vec![Send::Server(
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            )];
            for (&client, phase) in &mut self.clients {
                if let Phase::Waiting(id) = phase {
                    sends.push(Send::Client(client, reply(id.take(), hello.clone())));
                    *phase = Phase::Initialized;
                }
            }
            self.handshake = Some(hello);
            return Ok(sends);
        }
        if let Some(p) = self.pending.remove(&n) {
            message["id"] = p.id;
            return Ok(vec![Send::Client(p.client, message)]);
        }
        // Late result of a cancelled call.
        Ok(vec![])
    }
}

#[test]
fn cancellation_progress_and_disconnect_are_local_to_one_client() -> Result<()> {
    let mut router = Router::default();
    let hello = json!({"jsonrpc":"2.0","method":"initialize","id":1,"params":{"protocolVersion":"2025-11-25","capabilities":{"roots":{}}}});
    let sent = router.client(1, hello.clone())?;
    assert!(matches!(&sent[..],[Send::Server(v)] if v["params"]["capabilities"]==json!({})));
    assert!(router.client(2, hello)?.is_empty());
    let init=router.server(json!({"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-11-25","serverInfo":{},"capabilities":{"tools":{}}}}))?;
    assert_eq!(init.len(), 3);
    for client in [1, 2] {
        router.client(
            client,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )?;
        let unsupported = router.client(
            client,
            json!({"jsonrpc":"2.0","id":2,"method":"resources/list"}),
        )?;
        assert!(matches!(&unsupported[..],[Send::Client(_,v)] if v["error"]["code"]==-32601));
        let send=router.client(client,json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"_meta":{"progressToken":"same"}}}))?;
        assert!(
            matches!(&send[..],[Send::Server(v)] if v["id"]==client&&v["params"]["_meta"]["progressToken"]==client)
        );
    }
    let progress=router.server(json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":2,"progress":0.5}}))?;
    assert!(matches!(&progress[..],[Send::Client(2,v)] if v["params"]["progressToken"]=="same"));
    let cancel = router.client(
        1,
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":3}}),
    )?;
    assert!(matches!(&cancel[..],[Send::Server(v)] if v["params"]["requestId"]==1));
    assert!(
        router
            .server(reply(json!(1), json!({"private":"first"})))?
            .is_empty()
    );
    assert!(router.server(json!({"jsonrpc":"2.0","method":"notifications/message","params":{"data":"private"}}))?.is_empty());
    assert!(matches!(&router.disconnect(2)[..],[Send::Server(v)] if v["params"]["requestId"]==2));
    Ok(())
}
