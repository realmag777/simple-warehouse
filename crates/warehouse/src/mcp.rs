//! `almacen.exe --mcp`: a Model Context Protocol server on stdin/stdout, so
//! that Claude Desktop on the club computer can ask about stock and sales.
//!
//! This process holds no data. Every tool call goes to the running program
//! through its local HTTP API (marked `X-Almacen-Actor: mcp`, accepted only
//! when `mcp.enabled` is on in settings.json). The tools read; the only
//! change they can make is a draft order, which the owner confirms or
//! deletes on screen.

use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{json, Value};

const SERVER_NAME: &str = "almacen";
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Access to the local API of the running program.
pub trait Backend {
    /// Returns the HTTP status and the response body.
    fn request(&self, method: &str, path: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String>;
}

/// Plain HTTP/1.1 over a loopback socket; enough for the local API.
pub struct LocalApi {
    pub port: u16,
    /// The value of the actor header (the member lookup reads the members
    /// program with no header at all).
    pub actor: Option<&'static str>,
}

impl Backend for LocalApi {
    fn request(&self, method: &str, path: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
        let not_running = format!("The program on port {} is not running on this computer.", self.port);
        let mut stream =
            TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_secs(3)).map_err(|_| not_running.clone())?;
        stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
        stream.set_write_timeout(Some(Duration::from_secs(30))).ok();
        let payload = body.unwrap_or(&[]);
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nAccept: application/json\r\n", self.port);
        if let Some(actor) = self.actor {
            head.push_str(&format!("X-Almacen-Actor: {actor}\r\n"));
        }
        if body.is_some() {
            head.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", payload.len()));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
        stream.write_all(payload).map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
        parse_http_response(&raw).ok_or_else(|| "unexpected answer from the program".to_string())
    }
}

/// Split a raw HTTP response into status and body (chunked bodies included).
pub fn parse_http_response(raw: &[u8]) -> Option<(u16, Vec<u8>)> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = &raw[split + 4..];
    let status: u16 = head.lines().next()?.split_whitespace().nth(1)?.parse().ok()?;
    let chunked = head
        .lines()
        .any(|line| line.to_ascii_lowercase().starts_with("transfer-encoding:") && line.to_ascii_lowercase().contains("chunked"));
    if !chunked {
        return Some((status, body.to_vec()));
    }
    let mut out = Vec::new();
    let mut rest = body;
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size_text = String::from_utf8_lossy(&rest[..line_end]).to_string();
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            break;
        }
        if rest.len() < size {
            return None;
        }
        out.extend_from_slice(&rest[..size]);
        rest = rest.get(size + 2..)?;
    }
    Some((status, out))
}

type ToolResult = Result<Value, String>;

fn api_json(backend: &dyn Backend, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let bytes = body.map(|b| b.to_string().into_bytes());
    let (status, raw) = backend.request(method, path, bytes.as_deref())?;
    let value: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    if status >= 400 {
        return Err(value["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("HTTP {status}")));
    }
    Ok(value)
}

fn text(value: &Value) -> Value {
    json!([{ "type": "text", "text": serde_json::to_string_pretty(value).unwrap_or_default() }])
}

fn euros(cents: i64) -> f64 {
    cents as f64 / 100.0
}

/// Lower case without accents, for searching.
fn fold(text: &str) -> String {
    crate::import::normalize(text)
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "properties": properties, "required": required } })
}

pub fn tool_list() -> Vec<Value> {
    vec![
        tool(
            "search_products",
            "Find products by name, flavour/size, brand, barcode or internal code. Returns stock, sale price (PVP) and minimum stock.",
            json!({ "query": { "type": "string" }, "include_inactive": { "type": "boolean" }, "limit": { "type": "integer" } }),
            &["query"],
        ),
        tool(
            "get_product",
            "One product with its stock, prices, average cost, lots with expiry dates and its last movements.",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool("low_stock", "Active products at or under their minimum stock, with their supplier.", json!({}), &[]),
        tool(
            "expiring",
            "Lots that expire within a number of days (30 by default).",
            json!({ "days": { "type": "integer" } }),
            &[],
        ),
        tool(
            "sales_summary",
            "Sales and margin of a period (dates YYYY-MM-DD, this month by default): totals, per payment method, per category.",
            json!({ "from": { "type": "string" }, "to": { "type": "string" } }),
            &[],
        ),
        tool(
            "best_sellers",
            "Best selling products of a period by units or by margin.",
            json!({ "from": { "type": "string" }, "to": { "type": "string" }, "by": { "type": "string", "enum": ["units", "margin"] }, "limit": { "type": "integer" } }),
            &[],
        ),
        tool("list_suppliers", "Suppliers with their id, for draft orders.", json!({}), &[]),
        tool(
            "draft_order",
            "Prepare a DRAFT order to a supplier. It is not sent and moves nothing: the owner checks it on screen (Documentos, Pedidos) and confirms or deletes it. Without lines, the program's own proposal for that supplier is used (what is at or under its minimum).",
            json!({
                "supplier_id": { "type": "integer" },
                "lines": { "type": "array", "items": { "type": "object", "properties": { "product_id": { "type": "integer" }, "qty": { "type": "integer" } }, "required": ["product_id", "qty"] } },
                "notes": { "type": "string" }
            }),
            &["supplier_id"],
        ),
    ]
}

fn search_products(backend: &dyn Backend, args: &Value) -> ToolResult {
    let query = fold(args["query"].as_str().unwrap_or(""));
    let tokens: Vec<&str> = query.split(' ').filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return Err("argument \"query\" must not be empty".into());
    }
    let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 100) as usize;
    let inactive = args["include_inactive"].as_bool().unwrap_or(false);
    let data = api_json(backend, "GET", "/api/products", None)?;
    let empty = Vec::new();
    let found: Vec<Value> = data["products"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|p| inactive || p["active"].as_bool().unwrap_or(false))
        .filter(|p| {
            let haystack = fold(&format!(
                "{} {} {} {} {}",
                p["name"].as_str().unwrap_or(""),
                p["variant"].as_str().unwrap_or(""),
                p["brand"].as_str().unwrap_or(""),
                p["ean"].as_str().unwrap_or(""),
                p["sku"].as_str().unwrap_or("")
            ));
            tokens.iter().all(|t| haystack.contains(t))
        })
        .take(limit)
        .map(|p| {
            json!({
                "id": p["id"], "name": p["name"], "variant": p["variant"], "sku": p["sku"], "ean": p["ean"],
                "stock": p["stock"], "min_stock": p["min_stock"], "price_eur": euros(p["price_cents"].as_i64().unwrap_or(0)),
                "active": p["active"], "category": p["category"], "supplier": p["supplier"],
            })
        })
        .collect();
    Ok(text(&json!({ "count": found.len(), "products": found })))
}

fn get_product(backend: &dyn Backend, args: &Value) -> ToolResult {
    let id = args["id"].as_i64().ok_or("argument \"id\" must be an integer")?;
    let view = api_json(backend, "GET", &format!("/api/products/{id}"), None)?;
    let p = &view["product"];
    let moves: Vec<Value> = view["stock"]["moves"].as_array().cloned().unwrap_or_default().into_iter().take(10).collect();
    Ok(text(&json!({
        "id": p["id"], "name": p["name"], "variant": p["variant"], "brand": p["brand"], "sku": p["sku"], "ean": p["ean"],
        "category": p["category"], "supplier": p["supplier"], "location": p["location"],
        "stock": view["stock"]["stock"], "stock_value_eur": euros(view["stock"]["value_cents"].as_i64().unwrap_or(0)),
        "price_eur": euros(p["price_cents"].as_i64().unwrap_or(0)),
        "last_purchase_cost_eur": euros(p["cost_cents"].as_i64().unwrap_or(0)),
        "average_cost_eur": euros(p["avg_cost_cents"].as_i64().unwrap_or(0)),
        "min_stock": p["min_stock"], "active": p["active"],
        "lots": view["stock"]["lots"], "last_moves": moves,
    })))
}

fn low_stock(backend: &dyn Backend) -> ToolResult {
    let data = api_json(backend, "GET", "/api/products", None)?;
    let empty = Vec::new();
    let found: Vec<Value> = data["products"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|p| p["active"].as_bool().unwrap_or(false) && p["stock"].as_i64().unwrap_or(0) <= p["min_stock"].as_i64().unwrap_or(0))
        .map(|p| json!({ "id": p["id"], "name": p["name"], "variant": p["variant"], "stock": p["stock"], "min_stock": p["min_stock"], "supplier": p["supplier"], "supplier_id": p["supplier_id"] }))
        .collect();
    Ok(text(&json!({ "count": found.len(), "products": found })))
}

fn expiring(backend: &dyn Backend, args: &Value) -> ToolResult {
    let days = args["days"].as_i64().unwrap_or(30).clamp(1, 730);
    let data = api_json(backend, "GET", &format!("/api/lots/expiring?days={days}"), None)?;
    Ok(text(&data))
}

fn period_query(args: &Value) -> String {
    let mut q = Vec::new();
    for key in ["from", "to"] {
        if let Some(v) = args[key].as_str() {
            if v.len() == 10 && v.chars().all(|c| c.is_ascii_digit() || c == '-') {
                q.push(format!("{key}={v}"));
            }
        }
    }
    if q.is_empty() {
        String::new()
    } else {
        format!("?{}", q.join("&"))
    }
}

fn sales_summary(backend: &dyn Backend, args: &Value) -> ToolResult {
    let stats = api_json(backend, "GET", &format!("/api/stats{}", period_query(args)), None)?;
    let money = |v: &Value| euros(v.as_i64().unwrap_or(0));
    let groups = |key: &str| -> Vec<Value> {
        stats[key]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|g| json!({ "name": g["key"], "notes": g["count"], "units": g["units"], "sales_eur": money(&g["sales_cents"]), "margin_eur": money(&g["margin_cents"]) }))
            .collect()
    };
    Ok(text(&json!({
        "from": stats["from"], "to": stats["to"],
        "sales_eur": money(&stats["totals"][0]), "margin_eur": money(&stats["totals"][1]),
        "per_payment_method": groups("payments"), "per_category": groups("categories"),
    })))
}

fn best_sellers(backend: &dyn Backend, args: &Value) -> ToolResult {
    let stats = api_json(backend, "GET", &format!("/api/stats{}", period_query(args)), None)?;
    let key = if args["by"].as_str() == Some("margin") { "by_margin" } else { "by_units" };
    let limit = args["limit"].as_u64().unwrap_or(10).clamp(1, 10) as usize;
    let list: Vec<Value> = stats[key]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .take(limit)
        .map(|s| json!({ "product_id": s["product_id"], "name": s["name"], "variant": s["variant"], "units": s["units"], "sales_eur": euros(s["sales_cents"].as_i64().unwrap_or(0)), "margin_eur": euros(s["margin_cents"].as_i64().unwrap_or(0)) }))
        .collect();
    Ok(text(&json!({ "from": stats["from"], "to": stats["to"], "by": key, "products": list })))
}

fn list_suppliers(backend: &dyn Backend) -> ToolResult {
    let data = api_json(backend, "GET", "/api/suppliers", None)?;
    let list: Vec<Value> = data["suppliers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s["active"].as_bool().unwrap_or(false))
        .map(|s| json!({ "id": s["id"], "name": s["name"], "phone": s["phone"], "products": s["products"] }))
        .collect();
    Ok(text(&json!({ "suppliers": list })))
}

fn draft_order(backend: &dyn Backend, args: &Value) -> ToolResult {
    let supplier = args["supplier_id"].as_i64().ok_or("argument \"supplier_id\" must be an integer")?;
    let lines: Vec<Value> = args["lines"].as_array().cloned().unwrap_or_default();
    let body = json!({ "supplier_id": supplier, "lines": lines, "notes": args["notes"].as_str().unwrap_or("") });
    let saved = api_json(backend, "POST", "/api/mcp/draft-order", Some(&body))?;
    Ok(text(&json!({
        "draft": saved["number"], "lines": saved["lines"],
        "note": "Draft only. The owner confirms or deletes it on screen (Documentos, Pedidos).",
    })))
}

fn call_tool(backend: &dyn Backend, name: &str, args: &Value) -> Option<ToolResult> {
    Some(match name {
        "search_products" => search_products(backend, args),
        "get_product" => get_product(backend, args),
        "low_stock" => low_stock(backend),
        "expiring" => expiring(backend, args),
        "sales_summary" => sales_summary(backend, args),
        "best_sellers" => best_sellers(backend, args),
        "list_suppliers" => list_suppliers(backend),
        "draft_order" => draft_order(backend, args),
        _ => return None,
    })
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Handle one line from the client. Notifications give no answer.
pub fn handle_line(line: &str, backend: &dyn Backend) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let message: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(_) => return Some(rpc_error(&Value::Null, -32700, "Parse error").to_string()),
    };
    let method = message["method"].as_str().unwrap_or("");
    let params = &message["params"];
    // No id: a notification (for example "notifications/initialized").
    let id = message.get("id").cloned()?;
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = if PROTOCOL_VERSIONS.contains(&asked) { asked } else { PROTOCOL_VERSIONS[0] };
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Tools of the gym's stock program (Almacén) on this computer. Amounts are in euros, dates YYYY-MM-DD. The tools read stock and sales; the only change is a draft order that the owner confirms on screen.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_list() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            let empty = json!({});
            let args = if params["arguments"].is_object() { &params["arguments"] } else { &empty };
            match call_tool(backend, name, args) {
                None => return Some(rpc_error(&id, -32602, &format!("Unknown tool: {name}")).to_string()),
                Some(Ok(content)) => json!({ "content": content, "isError": false }),
                Some(Err(text)) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
            }
        }
        _ => return Some(rpc_error(&id, -32601, &format!("Method not found: {method}")).to_string()),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

/// Serve until stdin closes.
pub fn run(port: u16) {
    let backend = LocalApi { port, actor: Some("mcp") };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(answer) = handle_line(&line, &backend) {
            if writeln!(stdout, "{answer}").and_then(|_| stdout.flush()).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A stand-in for the running program: answers by path and records calls.
    struct Fake {
        calls: RefCell<Vec<(String, String, Option<String>)>>,
    }

    impl Backend for Fake {
        fn request(&self, method: &str, path: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
            self.calls.borrow_mut().push((method.into(), path.into(), body.map(|b| String::from_utf8_lossy(b).into_owned())));
            let value = match path {
                "/api/products" => json!({ "products": [
                    { "id": 1, "name": "Whey Isolate", "variant": "Chocolate 2 kg", "brand": "", "ean": "8400000000017", "sku": "P00001", "stock": 2, "min_stock": 3, "price_cents": 4990, "active": true, "supplier": "Nutri", "supplier_id": 7 },
                    { "id": 2, "name": "Creatina", "variant": "500 g", "brand": "", "ean": "", "sku": "P00002", "stock": 9, "min_stock": 3, "price_cents": 2490, "active": true },
                    { "id": 3, "name": "Whey Vieja", "variant": "", "brand": "", "ean": "", "sku": "P00003", "stock": 0, "min_stock": 0, "price_cents": 100, "active": false }
                ] }),
                "/api/mcp/draft-order" => json!({ "number": "P2026-0004", "lines": 1 }),
                _ => return Ok((404, br#"{"error":"not found"}"#.to_vec())),
            };
            Ok((200, value.to_string().into_bytes()))
        }
    }

    fn call(fake: &Fake, name: &str, args: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }).to_string();
        serde_json::from_str(&handle_line(&line, fake).unwrap()).unwrap()
    }

    fn payload(answer: &Value) -> Value {
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn the_handshake_lists_the_tools() {
        let fake = Fake { calls: RefCell::new(vec![]) };
        let init = handle_line(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#, &fake).unwrap();
        assert!(init.contains("\"protocolVersion\":\"2025-03-26\""));
        assert!(handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &fake).is_none());
        let list: Value = serde_json::from_str(&handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &fake).unwrap()).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"search_products") && names.contains(&"draft_order"));
        // Reading tools and one draft order; nothing that deletes, sells or receives.
        let allowed = ["search_products", "get_product", "low_stock", "expiring", "sales_summary", "best_sellers", "list_suppliers", "draft_order"];
        assert!(names.iter().all(|n| allowed.contains(n)), "{names:?}");
    }

    #[test]
    fn search_and_low_stock_read_the_product_list() {
        let fake = Fake { calls: RefCell::new(vec![]) };
        let found = payload(&call(&fake, "search_products", json!({ "query": "whey" })));
        assert_eq!(found["count"], 1, "inactive products are left out");
        assert_eq!(found["products"][0]["price_eur"], 49.9);
        let low = payload(&call(&fake, "low_stock", json!({})));
        assert_eq!(low["count"], 1);
        assert!(fake.calls.borrow().iter().all(|(m, _, _)| m == "GET"));
    }

    #[test]
    fn a_draft_order_goes_to_its_own_endpoint() {
        let fake = Fake { calls: RefCell::new(vec![]) };
        let answer = payload(&call(&fake, "draft_order", json!({ "supplier_id": 7, "lines": [{ "product_id": 1, "qty": 6 }] })));
        assert_eq!(answer["draft"], "P2026-0004");
        let calls = fake.calls.borrow();
        assert_eq!((calls[0].0.as_str(), calls[0].1.as_str()), ("POST", "/api/mcp/draft-order"));
        assert!(calls[0].2.as_deref().unwrap().contains("\"qty\":6"));
        // A wrong argument is an error the client can read, not a crash.
        drop(calls);
        let wrong = call(&fake, "get_product", json!({ "id": "x" }));
        assert_eq!(wrong["result"]["isError"], true);
    }

    #[test]
    fn http_answers_are_parsed_plain_and_chunked() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"a\":1}";
        assert_eq!(parse_http_response(plain).unwrap(), (200, b"{\"a\":1}".to_vec()));
        let chunked = b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a\r\n4\r\n\":1}\r\n0\r\n\r\n";
        assert_eq!(parse_http_response(chunked).unwrap(), (201, b"{\"a\":1}".to_vec()));
    }
}
