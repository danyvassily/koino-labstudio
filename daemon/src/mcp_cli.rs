use crate::config::{AppConfig, default_config_path, escape_json, home_dir};
use crate::json_util::{JsonValue, parse_json};
use crate::models_hub::{loopback_request_auth, percent_encode};
use crate::state::{DAEMON_VERSION, sanitize_text};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

pub fn default_control_port() -> u16 {
    if let Ok(raw) = std::env::var("KOINO_CONTROL_PORT")
        && let Ok(p) = raw.trim().parse::<u16>()
        && p > 0
    {
        return p;
    }
    let cfg_path = default_config_path();
    if cfg_path.exists() {
        AppConfig::load_or_create(&cfg_path).control_port
    } else {
        18089
    }
}

pub fn install_koino_cli_symlink() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot resolve binary path: {e}"))?;
    let bin_dir = home_dir().join(".local/bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("Failed creating ~/.local/bin: {e}"))?;
    let link_path = bin_dir.join("koino");

    if let Ok(meta) = fs::symlink_metadata(&link_path) {
        if meta.is_dir() {
            return Err(format!("{} is a directory", link_path.display()));
        }
        fs::remove_file(&link_path).map_err(|e| format!("Failed removing old {}: {e}", link_path.display()))?;
    }

    #[cfg(unix)]
    std::os::unix::fs::symlink(&exe, &link_path)
        .map_err(|e| format!("Failed creating symlink {}: {e}", link_path.display()))?;

    Ok(link_path)
}

pub fn try_run_cli(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    let is_cli = matches!(
        first,
        "--mcp"
            | "mcp"
            | "status"
            | "search"
            | "inspect"
            | "vram"
            | "configure"
            | "connect"
            | "start"
            | "stop"
            | "test"
            | "notebook"
            | "sessions"
            | "attach"
            | "release"
            | "install-cli"
            | "version"
            | "--version"
            | "help"
            | "--help"
            | "-h"
    );
    if !is_cli && !LAB_COMMANDS.contains(&first) {
        return None;
    }

    if matches!(first, "--mcp" | "mcp") {
        let port = parse_port_flag(&args[1..]).unwrap_or_else(default_control_port);
        run_mcp_stdio(port);
        return Some(0);
    }

    let (code, stdout, stderr) = run_cli_command(args);
    if !stdout.is_empty() {
        print!("{stdout}");
        if !stdout.ends_with('\n') {
            println!();
        }
    }
    if !stderr.is_empty() {
        eprint!("{stderr}");
        if !stderr.ends_with('\n') {
            eprintln!();
        }
    }
    Some(code)
}

fn parse_port_flag(args: &[String]) -> Option<u16> {
    let mut i = 0;
    while i < args.len() {
        if matches!(args[i].as_str(), "--port" | "--control-port")
            && let Some(v) = args.get(i + 1)
            && let Ok(p) = v.parse::<u16>()
            && p > 0
        {
            return Some(p);
        }
        i += 1;
    }
    None
}

pub fn run_mcp_stdio(control_port: u16) {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let reader = BufReader::new(stdin.lock());
    for line in reader.lines().map_while(Result::ok) {
        if let Some(resp) = handle_mcp_line(&line, control_port) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
}

pub fn handle_mcp_line(line: &str, control_port: u16) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Ok(req) = parse_json(trimmed) else {
        return Some(jsonrpc_err("null", -32700, "Parse error"));
    };
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let id_val = req.get("id");
    if method.starts_with("notifications/") || id_val.is_none() {
        return None;
    }
    let id_json = format_jsonrpc_id(id_val.unwrap());

    match method {
        "initialize" => {
            let res = format!(
                "{{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"koino-labstudio\",\"version\":\"{}\"}}}}",
                escape_json(DAEMON_VERSION)
            );
            Some(jsonrpc_ok(&id_json, &res))
        }
        "ping" => Some(jsonrpc_ok(&id_json, "{}")),
        "tools/list" => Some(jsonrpc_ok(&id_json, &mcp_tools_list_json())),
        "tools/call" => {
            let params = req.get("params");
            let name = params.and_then(|p| p.get("name")).and_then(|v| v.as_str()).unwrap_or("");
            let args = params.and_then(|p| p.get("arguments"));
            let (is_err, text) = if let Some(cmd)=name.strip_prefix("koino_").filter(|c|LAB_COMMANDS.contains(c)){
                let raw:serde_json::Value=serde_json::from_str(trimmed).ok()?;
                let (ok,text)=lab_command(cmd,&raw["params"]["arguments"],control_port);
                (!ok,text)
            }else{execute_mcp_tool(name, args, control_port)};
            let res = format!(
                "{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{}}}",
                escape_json(&text),
                is_err
            );
            Some(jsonrpc_ok(&id_json, &res))
        }
        _ => Some(jsonrpc_err(&id_json, -32601, "Method not found")),
    }
}

fn format_jsonrpc_id(val: &JsonValue) -> String {
    match val {
        JsonValue::Num(n) => {
            if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        JsonValue::Str(s) => format!("\"{}\"", escape_json(s)),
        _ => "null".to_string(),
    }
}

fn jsonrpc_ok(id_json: &str, result_json: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id_json},\"result\":{result_json}}}")
}

fn jsonrpc_err(id_json: &str, code: i32, msg: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id_json},\"error\":{{\"code\":{code},\"message\":\"{}\"}}}}",
        escape_json(msg)
    )
}

fn mcp_tools_list_json() -> String {
    let original=concat!(
        "{\"tools\":[",
        "{\"name\":\"koino_status\",\"description\":\"Inspect KOINO labstudio runtime state, Colab balance, active GPU/model, VRAM fit, recent errors, and telemetry (never exposes raw secrets).\",\"inputSchema\":{\"type\":\"object\",\"properties\":{}}},",
        "{\"name\":\"koino_search_models\",\"description\":\"Search Hugging Face and Ollama models with live Colab compatibility badges and cursor pagination.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"query\":{\"type\":\"string\"},\"source\":{\"type\":\"string\",\"enum\":[\"all\",\"Hugging Face\",\"Ollama\"]},\"gguf_only\":{\"type\":\"boolean\"},\"sort\":{\"type\":\"string\",\"enum\":[\"trending\",\"downloads\",\"likes\",\"recent\"]},\"limit\":{\"type\":\"integer\"},\"cursor\":{\"type\":\"string\"}}}},",
        "{\"name\":\"koino_inspect_repo\",\"description\":\"Inspect all GGUF quantizations, shard counts, and Colab compatibility of a Hugging Face repo or URL.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"repo\":{\"type\":\"string\"}},\"required\":[\"repo\"]}},",
        "{\"name\":\"koino_check_vram\",\"description\":\"Check whether a GPU, model weight size (GB), context length, and optional TTS fit in VRAM cleanly.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"gpu_type\":{\"type\":\"string\"},\"model_vram_gb\":{\"type\":\"number\"},\"context_length\":{\"type\":\"integer\"},\"enable_tts\":{\"type\":\"boolean\"}}}},",
        "{\"name\":\"koino_configure\",\"description\":\"Update KOINO labstudio settings (GPU, RAM shape, context window, model repo/file/alias, Drive cache, idle shutoff, auto-wake, language).\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"execution_mode\":{\"type\":\"string\",\"enum\":[\"colab\",\"mac_local\"]},\"gpu_type\":{\"type\":\"string\"},\"high_mem\":{\"type\":\"boolean\"},\"context_length\":{\"type\":\"integer\"},\"model_source\":{\"type\":\"string\"},\"model_repo\":{\"type\":\"string\"},\"model_file\":{\"type\":\"string\"},\"model_alias\":{\"type\":\"string\"},\"model_vram_gb\":{\"type\":\"number\"},\"enable_tts\":{\"type\":\"boolean\"},\"use_drive_cache\":{\"type\":\"boolean\"},\"idle_timeout_seconds\":{\"type\":\"integer\"},\"auto_wake\":{\"type\":\"boolean\"},\"language\":{\"type\":\"string\",\"enum\":[\"en\",\"fr\"]},\"appearance_mode\":{\"type\":\"string\",\"enum\":[\"system\",\"dark\",\"light\"]},\"onboarding_completed\":{\"type\":\"boolean\"}}}},",
        "{\"name\":\"koino_apply_connector\",\"description\":\"Auto-configure an AI client integration: hermes (~/.hermes/config.yaml), claude_code (colab-mcp), or koino_mcp (~/.local/bin/koino + MCP registration).\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"id\":{\"type\":\"string\",\"enum\":[\"hermes\",\"claude_code\",\"koino_mcp\"]}},\"required\":[\"id\"]}},",
        "{\"name\":\"koino_start_runtime\",\"description\":\"Start the configured runtime. IMPORTANT: always obtain explicit user confirmation before setting confirmed=true on a billable Colab GPU.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"confirmed\":{\"type\":\"boolean\"}}}},",
        "{\"name\":\"koino_stop_runtime\",\"description\":\"Request shutdown of the managed Colab runtime and verify status afterwards.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{}}},",
        "{\"name\":\"koino_test_inference\",\"description\":\"Send a quick test chat completion through the local KOINO gateway and return latency + preview reply.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{}}},",
        "{\"name\":\"koino_open_notebook\",\"description\":\"Open the active Google Colab notebook URL (or Colab home) in the Mac browser for troubleshooting.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{}}},",
        "{\"name\":\"koino_attach_session\",\"description\":\"Attach the KOINO gateway to an EXISTING Google Colab notebook/runtime already running on the user's account (avoids duplicate allocations). target = session name or endpoint from koino_status.detected_sessions; empty picks the best match.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"target\":{\"type\":\"string\"}}}},",
        "{\"name\":\"koino_release_session\",\"description\":\"Release only the current verified KOINO allocation. IMPORTANT: confirm with the user first because it terminates the notebook runtime.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"target\":{\"type\":\"string\"}},\"required\":[\"target\"]}}",
        "]}"
    );
    use serde_json::{Value,json};
    let mut list:Value=serde_json::from_str(original).unwrap();
    for cmd in LAB_COMMANDS {
        let (description,properties)=match cmd {
            "benchmark"=>("Read recent measurements. To run on the loaded model, obtain explicit user approval for a unit and time limit, then set confirmed. Never starts a machine.",json!({
                "confirmed":{"type":"boolean"},"units":{"type":"number","exclusiveMinimum":0},"seconds":{"type":"integer","minimum":10,"maximum":1800},
                "cancel":{"type":"boolean"},"repeats":{"type":"integer","minimum":1,"maximum":20},
                "clients":{"type":"array","items":{"enum":[1,2,4,8]}},"contexts":{"type":"array","items":{"type":"integer"}}})),
            "optimize"|"budget"=>("Read policy or billing. Only submit settings and confirmed after explicit user approval. Does not start a GPU.",json!({"settings":{"type":"object"},"confirmed":{"type":"boolean"}})),
            "recommend"=>("Recommend an already loaded model. Local only unless the user allows Colab.",json!({"task":{"type":"string"},"context":{"type":"integer"},"privacy":{"enum":["local","colab"]}})),
            "engines"=>("Read inference capabilities, optionally probe a local service.",json!({"name":{"enum":["mlx","ollama","vllm"]}})),
            "diagnostics"=>("Report runtime phase, lease, request queue and context.",json!({})),
            "gpu"=>("Read assigned GPU and memory samples.",json!({})),
            "cache"=>("Inspect the last VM cache inventory and transfers.",json!({})),
            "latency"=>("Read timings and token counts without prompts.",json!({})),
            "profiles"=>("List tuning profiles and active settings.",json!({})),
            "advisor"=>("Find the best model, quantization, context and runtime settings for a GPU and use case (labels measured vs estimated).",json!({"gpu":{"type":"string"},"use_case":{"enum":["coding","assistant","reasoning","content","agents","multimodal"]},"prefer_uncensored":{"type":"boolean"},"enable_tts":{"type":"boolean"},"budget_tier":{"enum":["eco","balanced","performance"]}})),
            "compare"=>("Return the measured model comparison matrix and use-case winner, or run a live side-by-side comparison when prompt & targets are supplied.",json!({"use_case":{"type":"string"},"prompt":{"type":"string"},"max_tokens":{"type":"integer"},"targets":{"type":"array"}})),
            "keys"=>("List per-app API keys (hashes never returned). Creating or revoking requires confirmed=true.",json!({"create":{"type":"string"},"revoke":{"type":"string"},"allow_llm":{"type":"boolean"},"allow_tts":{"type":"boolean"},"allow_wake":{"type":"boolean"},"allow_external_failover":{"type":"boolean"},"rate_limit_rpm":{"type":"integer"},"confirmed":{"type":"boolean"}})),
            _=>("Read the performance dashboard.",json!({}))
        };
        list["tools"].as_array_mut().unwrap().push(json!({"name":format!("koino_{cmd}"),"description":description,
            "inputSchema":{"type":"object","properties":properties,"additionalProperties":false}}));
    }
    list.to_string()
}

const LAB_COMMANDS:[&str;14]=["diagnostics","gpu","cache","budget","latency","performance","recommend","profiles","benchmark","optimize","engines","advisor","compare","keys"];
fn lab_command(cmd:&str,args:&serde_json::Value,port:u16)->(bool,String){
    use serde_json::{Value,json};
    let get=|path:&str|call_daemon_api(port,"GET",path,None,8000);
    let post=|path:&str,value:&Value|call_daemon_api(port,"POST",path,Some(&value.to_string()),8000);
    let arg=|k:&str|percent_encode(args[k].as_str().unwrap_or(""));
    match cmd {
        "keys" if args.get("create").and_then(|v|v.as_str()).is_some_and(|s|!s.trim().is_empty())=>{
            if args["confirmed"]!=true{return (false,"Explicit confirmation required to create an API key".into())}
            let body=json!({
                "name":args["create"],
                "allow_llm":args.get("allow_llm").and_then(|v|v.as_bool()).unwrap_or(true),
                "allow_tts":args.get("allow_tts").and_then(|v|v.as_bool()).unwrap_or(false),
                "allow_wake":args.get("allow_wake").and_then(|v|v.as_bool()).unwrap_or(false),
                "allow_external_failover":args.get("allow_external_failover").and_then(|v|v.as_bool()).unwrap_or(false),
                "rate_limit_rpm":args.get("rate_limit_rpm").and_then(|v|v.as_u64()).unwrap_or(0)
            });
            return post("/keys",&body)
        },
        "keys" if args.get("revoke").and_then(|v|v.as_str()).is_some_and(|s|!s.trim().is_empty())=>{
            if args["confirmed"]!=true{return (false,"Explicit confirmation required to revoke an API key".into())}
            return post("/keys/revoke",&json!({"id":args["revoke"]}))
        },
        "keys"=>return get("/keys"),
        "advisor"=>return post("/lab/advisor",args),
        "compare" if args.get("prompt").and_then(|v|v.as_str()).is_some_and(|s|!s.trim().is_empty())=>{
            return call_daemon_api(port,"POST","/lab/compare",Some(&args.to_string()),120_000)
        },
        "compare"=>return get(&format!("/lab/compare?use_case={}",arg("use_case"))),
        "recommend"=>return get(&format!("/lab/recommend?task={}&context={}&privacy={}",arg("task"),args["context"].as_u64().unwrap_or(0),arg("privacy"))),
        "engines"=>return get(&format!("/lab/engines?name={}",arg("name"))),
        "benchmark" if args["cancel"]==true =>return post("/lab/cancel",&json!({})),
        "benchmark" if args["confirmed"]==true =>return post("/lab/benchmark",args),
        "benchmark" if !args["units"].is_null()=>return (false,"Explicit confirmation required".into()),
        "benchmark"=>return get("/lab/benchmark"),
        "budget"|"optimize" if !args["settings"].is_null()=>{
            if args["confirmed"]!=true{return (false,"Explicit confirmation required".into())}
            return post("/lab/policy",&args["settings"])
        },
        _=>()
    }
    let (ok,text)=get("/lab");
    if !ok{return(false,text)}
    let Ok(data)=serde_json::from_str::<Value>(&text) else{return(false,"Invalid daemon response".into())};
    let result=match cmd {
        "gpu"=>data["hardware"].clone(),
        "cache"=>json!({"cache":data["hardware"]["cache"],"progress":data["hardware"]["progress"]}),
        "budget"=>json!({"cost":data["cost"],"policy":data["policy"]}),
        "profiles"=>json!({"profiles":["AUTO","ECO","FAST","QUALITY","EXPERT"],"plan":data["hardware"]["plan"],"policy":data["policy"]}),
        "optimize"=>data["policy"].clone(),
        "latency"=>data["recent"].clone(),
        "diagnostics"=>json!({"phase":data["phase"],"owned":data["owned"],"context":data["context"],"active":data["active"],"waiting":data["waiting"]}),
        _=>data
    };
    (true,result.to_string())
}

fn lab_flags(rest:&[String])->Result<serde_json::Value,String>{
    let mut value=serde_json::json!({});
    let mut args=rest.iter();
    while let Some(flag)=args.next(){
        match flag.as_str(){
            "--confirm"=>value["confirmed"]=true.into(),
            "--cancel"=>value["cancel"]=true.into(),
            "--uncensored"=>value["prefer_uncensored"]=true.into(),
            "--tts"=>value["enable_tts"]=true.into(),
            "--json"=>(),
            "--port"|"--control-port"=>{args.next().ok_or("Missing port")?;},
            "--task"|"--privacy"|"--name"|"--gpu"|"--use-case"|"--budget-tier"|"--prompt"|"--create"|"--revoke"=>{
                let key=flag[2..].replace('-',"_" );
                value[key.as_str()]=args.next().ok_or("Missing option value")?.clone().into()
            },
            "--units"|"--seconds"|"--repeats"|"--clients"|"--contexts"|"--context"|"--settings"|"--targets"|"--max-tokens"=>{
                let raw=args.next().ok_or("Missing JSON argument")?;
                let item:serde_json::Value=serde_json::from_str(raw).map_err(|_|format!("Invalid JSON after {flag}"))?;
                if matches!(flag.as_str(),"--clients"|"--contexts"|"--targets")&&!item.is_array(){return Err("Expected JSON array".into())}
                let key=flag[2..].replace('-',"_" );
                value[key.as_str()]=item
            }
            _=>return Err(format!("Unknown option {flag}"))
        }
    }
    Ok(value)
}

fn call_daemon_api(port: u16, method: &str, path: &str, body: Option<&str>, timeout_ms: u64) -> (bool, String) {
    #[cfg(not(test))]
    let key=fs::read_to_string(crate::config::data_dir().join("admin.key")).unwrap_or_default();
    #[cfg(test)]
    let key="fixture-admin".to_string();
    match loopback_request_auth(port, method, path, body, timeout_ms, Some(key.trim())) {
        Ok((code, resp)) => ((200..300).contains(&code), resp),
        Err(e) => (
            false,
            format!(
                "{{\"ok\":false,\"error\":\"{} — Is KOINO labstudio running on control port {port}?\"}}",
                escape_json(&e)
            ),
        ),
    }
}

fn execute_mcp_tool(name: &str, args: Option<&JsonValue>, port: u16) -> (bool, String) {
    let ok_to_is_err = |(ok, txt): (bool, String)| (!ok, txt);
    match name {
        "koino_status" => ok_to_is_err(call_daemon_api(port, "GET", "/status", None, 8_000)),
        "koino_search_models" => {
            let q = args.and_then(|a| a.get("query")).and_then(|v| v.as_str()).unwrap_or("");
            let src = args.and_then(|a| a.get("source")).and_then(|v| v.as_str()).unwrap_or("all");
            let gguf = args.and_then(|a| a.get("gguf_only")).and_then(|v| v.as_bool()).unwrap_or(true);
            let sort = args.and_then(|a| a.get("sort")).and_then(|v| v.as_str()).unwrap_or("trending");
            let limit = args.and_then(|a| a.get("limit")).and_then(|v| v.as_u64()).unwrap_or(25);
            let cursor = args.and_then(|a| a.get("cursor")).and_then(|v| v.as_str()).unwrap_or("");
            let mut path = format!(
                "/models/catalog?q={}&source={}&gguf={}&sort={}&limit={limit}",
                percent_encode(q),
                percent_encode(src),
                if gguf { "1" } else { "0" },
                percent_encode(sort)
            );
            if !cursor.trim().is_empty() {
                path.push_str(&format!("&cursor={}", percent_encode(cursor.trim())));
            }
            ok_to_is_err(call_daemon_api(port, "GET", &path, None, 25_000))
        }
        "koino_inspect_repo" => {
            let repo = args.and_then(|a| a.get("repo")).and_then(|v| v.as_str()).unwrap_or("").trim();
            if repo.is_empty() {
                return (true, "{\"ok\":false,\"error\":\"repo parameter is required\"}".to_string());
            }
            let path = format!("/models/hf/inspect?repo={}", percent_encode(repo));
            ok_to_is_err(call_daemon_api(port, "GET", &path, None, 25_000))
        }
        "koino_check_vram" => {
            let payload = serialize_allowed_object(
                args,
                &["gpu_type", "model_vram_gb", "context_length", "enable_tts"],
            );
            ok_to_is_err(call_daemon_api(port, "POST", "/vram/check", Some(&payload), 8_000))
        }
        "koino_configure" => {
            let payload = serialize_allowed_object(
                args,
                &[
                    "execution_mode",
                    "gpu_type",
                    "high_mem",
                    "context_length",
                    "model_source",
                    "model_repo",
                    "model_file",
                    "model_alias",
                    "model_vram_gb",
                    "enable_tts",
                    "use_drive_cache",
                    "idle_timeout_seconds",
                    "auto_wake",
                    "language",
                    "appearance_mode",
                    "onboarding_completed",
                ],
            );
            if payload == "{}" {
                return (true, "{\"ok\":false,\"error\":\"At least one configuration field is required\"}".to_string());
            }
            ok_to_is_err(call_daemon_api(port, "POST", "/config", Some(&payload), 8_000))
        }
        "koino_apply_connector" => {
            let id = args.and_then(|a| a.get("id")).and_then(|v| v.as_str()).unwrap_or("").trim();
            if !matches!(id, "hermes" | "claude_code" | "koino_mcp") {
                return (true, "{\"ok\":false,\"error\":\"id must be hermes, claude_code, or koino_mcp\"}".to_string());
            }
            let payload = format!("{{\"id\":\"{}\"}}", escape_json(id));
            ok_to_is_err(call_daemon_api(port, "POST", "/connectors/apply", Some(&payload), 15_000))
        }
        "koino_start_runtime" => {
            let confirmed = args.and_then(|a| a.get("confirmed")).and_then(|v| v.as_bool()).unwrap_or(false);
            let payload = format!("{{\"confirmed\":{confirmed}}}");
            ok_to_is_err(call_daemon_api(port, "POST", "/runtime/start", Some(&payload), 8_000))
        }
        "koino_stop_runtime" => ok_to_is_err(call_daemon_api(port, "POST", "/runtime/stop", Some("{}"), 8_000)),
        "koino_test_inference" => ok_to_is_err(call_daemon_api(port, "POST", "/runtime/test-inference", Some("{}"), 30_000)),
        "koino_open_notebook" => ok_to_is_err(call_daemon_api(port, "POST", "/runtime/open-notebook", Some("{}"), 8_000)),
        "koino_attach_session" => {
            let target = args.and_then(|a| a.get("target")).and_then(|v| v.as_str()).unwrap_or("").trim();
            let payload = format!("{{\"target\":\"{}\"}}", escape_json(target));
            ok_to_is_err(call_daemon_api(port, "POST", "/runtime/attach", Some(&payload), 60_000))
        }
        "koino_release_session" => {
            let target = args.and_then(|a| a.get("target")).and_then(|v| v.as_str()).unwrap_or("").trim();
            if target.is_empty() {
                return (true, "{\"ok\":false,\"error\":\"target parameter is required\"}".to_string());
            }
            let payload = format!("{{\"target\":\"{}\"}}", escape_json(target));
            ok_to_is_err(call_daemon_api(port, "POST", "/runtime/stop-session", Some(&payload), 60_000))
        }
        _ => (true, format!("{{\"ok\":false,\"error\":\"Unknown MCP tool: {}\"}}", escape_json(name))),
    }
}

fn serialize_allowed_object(args: Option<&JsonValue>, allowed: &[&str]) -> String {
    let Some(JsonValue::Obj(entries)) = args else {
        return "{}".to_string();
    };
    let mut parts = Vec::new();
    for &key in allowed {
        if let Some((_, v)) = entries.iter().rev().find(|(k, _)| k == key) {
            let formatted = match v {
                JsonValue::Str(s) => format!("\"{}\"", escape_json(s)),
                JsonValue::Bool(b) => b.to_string(),
                JsonValue::Num(n) => {
                    if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                        format!("{}", *n as i64)
                    } else {
                        format!("{n}")
                    }
                }
                JsonValue::Null => "null".to_string(),
                _ => continue,
            };
            parts.push(format!("\"{}\":{formatted}", escape_json(key)));
        }
    }
    format!("{{{}}}", parts.join(","))
}

pub fn run_cli_command(args: &[String]) -> (i32, String, String) {
    if args.is_empty() || matches!(args[0].as_str(), "help" | "--help" | "-h") {
        return (0, cli_help_text(), String::new());
    }
    if matches!(args[0].as_str(), "version" | "--version") {
        return (0, format!("koino-labstudio v{DAEMON_VERSION}\n"), String::new());
    }

    let port = parse_port_flag(&args[1..]).unwrap_or_else(default_control_port);
    let json_mode = args.iter().any(|a| a == "--json");
    let sub = args[0].as_str();
    let rest = &args[1..];

    if LAB_COMMANDS.contains(&sub){
        let flags=match lab_flags(rest){Ok(v)=>v,Err(e)=>return(1,String::new(),e)};
        let (ok,out)=lab_command(sub,&flags,port);
        return format_cli_result(ok,&out,true,str::to_string)
    }
    match sub {
        "install-cli" => match install_koino_cli_symlink() {
            Ok(p) => {
                let out = if json_mode {
                    format!("{{\"ok\":true,\"path\":\"{}\"}}\n", escape_json(&p.display().to_string()))
                } else {
                    format!("Installed `koino` CLI symlink -> {}\n", p.display())
                };
                (0, out, String::new())
            }
            Err(e) => (1, String::new(), format!("install-cli error: {e}\n")),
        },
        "status" => {
            let (ok, resp) = call_daemon_api(port, "GET", "/status", None, 8_000);
            format_cli_result(ok, &resp, json_mode, summarize_status)
        }
        "sessions" => {
            let (ok, resp) = call_daemon_api(port, "GET", "/runtime/sessions", None, 30_000);
            format_cli_result(ok, &resp, json_mode, summarize_sessions)
        }
        "attach" => {
            let target = first_positional(rest, &["--port", "--control-port"]).unwrap_or_default();
            let payload = format!("{{\"target\":\"{}\"}}", escape_json(&target));
            let (ok, resp) = call_daemon_api(port, "POST", "/runtime/attach", Some(&payload), 60_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "release" => {
            let Some(target) = first_positional(rest, &["--port", "--control-port"]) else {
                return (1, String::new(), "Usage: koino release <session|endpoint|all>\n".to_string());
            };
            let payload = format!("{{\"target\":\"{}\"}}", escape_json(&target));
            let (ok, resp) = call_daemon_api(port, "POST", "/runtime/stop-session", Some(&payload), 60_000);
            format_cli_result(ok, &resp, json_mode, |_| "Released.".to_string())
        }
        "search" => {
            let mut query = String::new();
            let mut source = "all".to_string();
            let mut gguf = true;
            let mut sort = "trending".to_string();
            let mut limit = "25".to_string();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--port" | "--control-port" => i += 1,
                    "--json" => {}
                    "--all-formats" => gguf = false,
                    "--source" => {
                        if let Some(v) = rest.get(i + 1) {
                            source = v.clone();
                            i += 1;
                        }
                    }
                    "--sort" => {
                        if let Some(v) = rest.get(i + 1) {
                            sort = v.clone();
                            i += 1;
                        }
                    }
                    "--limit" => {
                        if let Some(v) = rest.get(i + 1) {
                            limit = v.clone();
                            i += 1;
                        }
                    }
                    arg if !arg.starts_with('-') && query.is_empty() => query = arg.to_string(),
                    _ => {}
                }
                i += 1;
            }
            let path = format!(
                "/models/catalog?q={}&source={}&gguf={}&sort={}&limit={limit}",
                percent_encode(&query),
                percent_encode(&source),
                if gguf { "1" } else { "0" },
                percent_encode(&sort)
            );
            let (ok, resp) = call_daemon_api(port, "GET", &path, None, 25_000);
            format_cli_result(ok, &resp, json_mode, summarize_catalog)
        }
        "inspect" => {
            let repo = first_positional(rest, &["--port", "--control-port"]);
            let Some(r) = repo else {
                return (1, String::new(), "Usage: koino inspect <owner/repo>\n".to_string());
            };
            let path = format!("/models/hf/inspect?repo={}", percent_encode(&r));
            let (ok, resp) = call_daemon_api(port, "GET", &path, None, 25_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "vram" => {
            let mut fields = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--port" | "--control-port" => i += 1,
                    "--gpu" => {
                        if let Some(v) = rest.get(i + 1) {
                            fields.push(format!("\"gpu_type\":\"{}\"", escape_json(v)));
                            i += 1;
                        }
                    }
                    "--vram-gb" => {
                        if let Some(v) = rest.get(i + 1)
                            && let Ok(n) = v.parse::<f64>()
                        {
                            fields.push(format!("\"model_vram_gb\":{n}"));
                            i += 1;
                        }
                    }
                    "--ctx" => {
                        if let Some(v) = rest.get(i + 1)
                            && let Ok(n) = v.parse::<u32>()
                        {
                            fields.push(format!("\"context_length\":{n}"));
                            i += 1;
                        }
                    }
                    "--tts" => fields.push("\"enable_tts\":true".to_string()),
                    _ => {}
                }
                i += 1;
            }
            let payload = format!("{{{}}}", fields.join(","));
            let (ok, resp) = call_daemon_api(port, "POST", "/vram/check", Some(&payload), 8_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "configure" => {
            let mut fields = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--port" | "--control-port" => i += 1,
                    "--json" => {}
                    "--mode" => push_str_arg(&mut fields, "execution_mode", rest.get(i + 1), &mut i),
                    "--gpu" => push_str_arg(&mut fields, "gpu_type", rest.get(i + 1), &mut i),
                    "--high-ram" => push_bool_arg(&mut fields, "high_mem", rest.get(i + 1), &mut i),
                    "--ctx" => push_num_arg(&mut fields, "context_length", rest.get(i + 1), &mut i),
                    "--repo" => {
                        fields.push("\"model_source\":\"huggingface\"".to_string());
                        push_str_arg(&mut fields, "model_repo", rest.get(i + 1), &mut i);
                    }
                    "--file" => push_str_arg(&mut fields, "model_file", rest.get(i + 1), &mut i),
                    "--alias" => push_str_arg(&mut fields, "model_alias", rest.get(i + 1), &mut i),
                    "--vram-gb" => push_num_arg(&mut fields, "model_vram_gb", rest.get(i + 1), &mut i),
                    "--tts" => push_bool_arg(&mut fields, "enable_tts", rest.get(i + 1), &mut i),
                    "--drive-cache" => push_bool_arg(&mut fields, "use_drive_cache", rest.get(i + 1), &mut i),
                    "--idle-timeout" => push_num_arg(&mut fields, "idle_timeout_seconds", rest.get(i + 1), &mut i),
                    "--auto-wake" => push_bool_arg(&mut fields, "auto_wake", rest.get(i + 1), &mut i),
                    "--lang" => push_str_arg(&mut fields, "language", rest.get(i + 1), &mut i),
                    _ => {}
                }
                i += 1;
            }
            if fields.is_empty() {
                return (1, String::new(), "No configuration flags supplied. Run `koino --help`.\n".to_string());
            }
            let payload = format!("{{{}}}", fields.join(","));
            let (ok, resp) = call_daemon_api(port, "POST", "/config", Some(&payload), 8_000);
            format_cli_result(ok, &resp, json_mode, summarize_status)
        }
        "connect" => {
            let target = first_positional(rest, &["--port", "--control-port"]).unwrap_or_default();
            if !matches!(target.as_str(), "hermes" | "claude_code" | "koino_mcp") {
                return (1, String::new(), "Usage: koino connect <hermes|claude_code|koino_mcp>\n".to_string());
            }
            let payload = format!("{{\"id\":\"{}\"}}", escape_json(&target));
            let (ok, resp) = call_daemon_api(port, "POST", "/connectors/apply", Some(&payload), 15_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "start" => {
            let confirmed = rest.iter().any(|a| a == "--confirm" || a == "--confirmed");
            let payload = format!("{{\"confirmed\":{confirmed}}}");
            let (ok, resp) = call_daemon_api(port, "POST", "/runtime/start", Some(&payload), 8_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "stop" => {
            let (ok, resp) = call_daemon_api(port, "POST", "/runtime/stop", Some("{}"), 8_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "test" => {
            let (ok, resp) = call_daemon_api(port, "POST", "/runtime/test-inference", Some("{}"), 30_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        "notebook" => {
            let (ok, resp) = call_daemon_api(port, "POST", "/runtime/open-notebook", Some("{}"), 8_000);
            format_cli_result(ok, &resp, json_mode, |raw| raw.to_string())
        }
        other => (1, String::new(), format!("Unknown command `{other}`. Run `koino --help`.\n")),
    }
}

fn push_str_arg(fields: &mut Vec<String>, key: &str, val: Option<&String>, i: &mut usize) {
    if let Some(v) = val {
        fields.push(format!("\"{}\":\"{}\"", escape_json(key), escape_json(v)));
        *i += 1;
    }
}

fn push_bool_arg(fields: &mut Vec<String>, key: &str, val: Option<&String>, i: &mut usize) {
    if let Some(v) = val {
        let b = matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on");
        fields.push(format!("\"{}\":{b}", escape_json(key)));
        *i += 1;
    }
}

fn push_num_arg(fields: &mut Vec<String>, key: &str, val: Option<&String>, i: &mut usize) {
    if let Some(v) = val
        && let Ok(n) = v.parse::<f64>()
    {
        if n.fract() == 0.0 && n >= 0.0 {
            fields.push(format!("\"{}\":{}", escape_json(key), n as u64));
        } else {
            fields.push(format!("\"{}\":{n}", escape_json(key)));
        }
        *i += 1;
    }
}

fn first_positional(rest: &[String], value_flags: &[&str]) -> Option<String> {
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if value_flags.contains(&arg) {
            i += 2;
            continue;
        }
        if !arg.starts_with('-') {
            return Some(arg.to_string());
        }
        i += 1;
    }
    None
}

fn format_cli_result(
    ok: bool,
    raw: &str,
    json_mode: bool,
    human: fn(&str) -> String,
) -> (i32, String, String) {
    if ok {
        let out = if json_mode { raw.to_string() } else { human(raw) };
        (0, out, String::new())
    } else {
        (1, String::new(), sanitize_text(raw))
    }
}

fn summarize_status(raw: &str) -> String {
    let Ok(v) = parse_json(raw) else {
        return raw.to_string();
    };
    let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("?");
    let st = v.get("state").and_then(|x| x.as_str()).unwrap_or("?");
    let gw = v.get("gateway_url").and_then(|x| x.as_str()).unwrap_or("");
    let cfg = v.get("config");
    let gpu = cfg.and_then(|c| c.get("gpu_type")).and_then(|x| x.as_str()).unwrap_or("?");
    let repo = cfg.and_then(|c| c.get("model_repo")).and_then(|x| x.as_str()).unwrap_or("?");
    let file = cfg.and_then(|c| c.get("model_file")).and_then(|x| x.as_str()).unwrap_or("?");
    let fit = v.get("vram_fit").and_then(|f| f.get("message_en")).and_then(|x| x.as_str()).unwrap_or("");
    format!(
        "KOINO labstudio v{ver} | state={st} | gpu={gpu} | model={repo} ({file})\ngateway={gw}\nvram={fit}\n"
    )
}

fn summarize_sessions(raw: &str) -> String {
    let Ok(v) = parse_json(raw) else {
        return raw.to_string();
    };
    let Some(items) = v.get("detected_sessions").and_then(|x| x.as_array()) else {
        return "No active Google Colab sessions detected.\n".to_string();
    };
    if items.is_empty() {
        return "No active Google Colab sessions detected.\n".to_string();
    }
    let mut out = String::new();
    for it in items {
        let name = it.get("name").and_then(|x| x.as_str()).unwrap_or("?");
        let ep = it.get("endpoint").and_then(|x| x.as_str()).unwrap_or("?");
        let gpu = it.get("gpu").and_then(|x| x.as_str()).unwrap_or("?");
        let shape = it.get("shape").and_then(|x| x.as_str()).unwrap_or("?");
        out.push_str(&format!("[{name}] {ep} | {gpu} | {shape}\n"));
    }
    out
}

fn summarize_catalog(raw: &str) -> String {
    let Ok(v) = parse_json(raw) else {
        return raw.to_string();
    };
    let Some(items) = v.get("items").and_then(|x| x.as_array()) else {
        return raw.to_string();
    };
    let mut out = String::new();
    for it in items.iter().take(20) {
        let id = it.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let src = it.get("source").and_then(|x| x.as_str()).unwrap_or("?");
        let compat = it.get("compat_status").and_then(|x| x.as_str()).unwrap_or("?");
        out.push_str(&format!("{id}  [{src} | {compat}]\n"));
    }
    out
}

fn cli_help_text() -> String {
    format!(
        concat!(
            "KOINO labstudio CLI & MCP (v{})\n\n",
            "Usage:\n",
            "  koino --mcp [--port 18089]              Start stdio JSON-RPC 2.0 MCP server\n",
            "  koino status [--json]                   Show runtime, GPU, model & VRAM status\n",
            "  koino diagnostics | performance | latency | gpu | cache | profiles | engines\n",
            "  koino benchmark [--confirm --units 0.1 --seconds 120 --clients '[1]' --contexts '[0]']\n",
            "  koino benchmark --cancel                Cancel current measurement\n",
            "  koino optimize | budget [--settings <JSON> --confirm]\n",
            "  koino recommend [--task tools --privacy local --context 8192]\n",
            "  koino search <query> [--all-formats]    Search Hugging Face & Ollama models\n",
            "  koino inspect <owner/repo>              Inspect GGUF files & shards\n",
            "  koino vram [--gpu T4] [--ctx 32768]     Check VRAM fit\n",
            "  koino configure [--gpu L4] [--repo ...] Update KOINO configuration\n",
            "  koino connect <hermes|claude_code|koino_mcp>\n",
            "  koino start --confirm                   Start runtime (requires --confirm for Colab GPUs)\n",
            "  koino stop                              Request release of the managed runtime\n",
            "  koino test                              Run local inference test\n",
            "  koino notebook                          Open Colab notebook in browser\n",
            "  koino sessions [--json]                 List existing Colab notebooks/runtimes on your account\n",
            "  koino attach [session|endpoint]         Reuse an existing Colab notebook (no new allocation)\n",
            "  koino release <session|endpoint|all>    Release only the verified KOINO allocation\n",
            "  koino install-cli                       Link ~/.local/bin/koino\n",
            "  koino version                           Print version\n"
        ),
        DAEMON_VERSION
    )
}
