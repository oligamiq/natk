use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
struct Client {
    child: Child,
    input: ChildStdin,
    messages: Receiver<Value>,
}
impl Client {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_natk-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (tx, messages) = mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(output);
            loop {
                let mut n = None;
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap() == 0 {
                        return;
                    }
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(s) = line.strip_prefix("Content-Length: ") {
                        n = Some(s.trim().parse::<usize>().unwrap());
                    }
                }
                let mut body = vec![0; n.unwrap()];
                if r.read_exact(&mut body).is_err() {
                    return;
                }
                if tx.send(serde_json::from_slice(&body).unwrap()).is_err() {
                    return;
                }
            }
        });
        Self {
            child,
            input,
            messages,
        }
    }
    fn send(&mut self, v: Value) {
        let bytes = serde_json::to_vec(&v).unwrap();
        write!(self.input, "Content-Length: {}\r\n\r\n", bytes.len()).unwrap();
        self.input.write_all(&bytes).unwrap();
        self.input.flush().unwrap();
    }
    fn wait(&self, p: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = self
                .messages
                .recv_timeout(Duration::from_secs(20))
                .expect("expected LSP response");
            if p(&v) {
                return v;
            }
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
#[test]
fn stdio_lifecycle_and_unicode_edits() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let init = c.wait(|v| v["id"] == 1);
    assert_eq!(init["result"]["capabilities"]["positionEncoding"], "utf-16");
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/natk-protocol.nk";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":"fn main()->u64{return 42;}"}}}));
    let diag =
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics" && v["params"]["version"] == 1);
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}));
    let symbols = c.wait(|v| v["id"] == 2);
    assert_eq!(symbols["result"][0]["name"], "main");
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":4}}}));
    assert!(
        c.wait(|v| v["id"] == 3)["result"]["contents"]
            .to_string()
            .contains("fn main")
    );
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"fn main()->u64{return 42"}]}}));
    let diag =
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics" && v["params"]["version"] == 2);
    assert!(!diag["params"]["diagnostics"].as_array().unwrap().is_empty());
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}));
    let diag =
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics" && v["params"]["uri"] == uri);
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    assert!(c.wait(|v| v["id"] == 9)["result"].is_null());
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = c.child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(std::time::Instant::now() < deadline, "exit timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn navigation_completion_semantic_and_unicode_negotiation() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"general":{"positionEncodings":["utf-8","utf-16"]}},"processId":null}}));
    assert_eq!(
        c.wait(|v| v["id"] == 1)["result"]["capabilities"]["positionEncoding"],
        "utf-8"
    );
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/nav.nk";
    let text = "fn f(x:u64)->u64{return x;}\nfn main()->u64{return f(1);}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":text}}}));
    assert_eq!(
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics")["params"]["diagnostics"],
        json!([])
    );
    let req = |id, method, line, character| json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character},"context":{"includeDeclaration":true}}});
    c.send(req(2, "textDocument/definition", 1, 22));
    assert_eq!(
        c.wait(|v| v["id"] == 2)["result"]["range"]["start"],
        json!({"line":0,"character":3})
    );
    c.send(req(3, "textDocument/references", 1, 22));
    assert_eq!(
        c.wait(|v| v["id"] == 3)["result"].as_array().unwrap().len(),
        2
    );
    c.send(req(4, "textDocument/completion", 0, 24));
    let result = c.wait(|v| v["id"] == 4);
    assert!(
        result["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["label"] == "x")
    );
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":"fn main()->u64{return true;}"}]}}));
    let d = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert_eq!(d["params"]["version"], 3);
    assert_eq!(d["params"]["diagnostics"][0]["code"], "Type");
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"fn main()->u64{return 0;}"}]}}));
    c.send(req(5, "textDocument/hover", 0, 3));
    assert!(
        c.wait(|v| v["id"] == 5)["result"]["contents"]
            .to_string()
            .contains("main")
    );
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}
#[test]
fn formatting_rename_and_semantic_tokens() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/edits.nk";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":"fn main()->u64 {\nlet y:u64=42;\nreturn y;\n}"}}}));
    let _ = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{"tabSize":4,"insertSpaces":true}}}));
    let edit = c.wait(|v| v["id"] == 2);
    assert_eq!(edit["result"].as_array().unwrap().len(), 1);
    assert_eq!(
        edit["result"][0]["range"],
        json!({"start":{"line":0,"character":0},"end":{"line":3,"character":1}})
    );
    assert_eq!(
        edit["result"][0]["newText"],
        "fn main() -> u64 {\n    let y: u64 = 42;\n    return y;\n}\n"
    );
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"textDocument/rename","params":{"textDocument":{"uri":uri},"position":{"line":2,"character":7},"newName":"answer"}}));
    let rename = c.wait(|v| v["id"] == 3);
    assert_eq!(
        rename["result"]["documentChanges"][0]["textDocument"]["version"],
        1
    );
    assert_eq!(
        rename["result"]["documentChanges"][0]["edits"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    c.send(json!({"jsonrpc":"2.0","id":4,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":uri}}}));
    let tokens = c.wait(|v| v["id"] == 4);
    let data = tokens["result"]["data"].as_array().unwrap();
    assert!(data.len() >= 20 && data.len().is_multiple_of(5));
    c.send(json!({"jsonrpc":"2.0","id":5,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status = c.wait(|v| v["id"] == 5);
    assert_eq!(status["result"]["coverage"], "Ordinary");
    assert_eq!(status["result"]["artifactProof"], "NotRun");
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}
#[test]
fn explicit_workspace_import_path_navigation_and_live_source() {
    let root = std::env::temp_dir().join(format!("natk-lsp-workspace-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let lib = root.join("math.nk");
    std::fs::write(&lib, "pub fn answer()->u64{return 42;}").unwrap();
    let root_uri = url::Url::from_file_path(&root).unwrap().to_string();
    let uri = url::Url::from_file_path(root.join("main.nk"))
        .unwrap()
        .to_string();
    let lib_uri = url::Url::from_file_path(&lib).unwrap().to_string();
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":root_uri,"capabilities":{},"processId":null,"initializationOptions":{"modules":{"math":"math.nk","outside":"../other.nk"}}}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":"use math::answer as a;\nfn main()->u64{return a();}"}}}));
    let diag = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":22}}}));
    let def = c.wait(|v| v["id"] == 2);
    assert_eq!(def["result"]["uri"], lib_uri);
    assert_eq!(def["result"]["range"]["start"]["character"], 7);
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":lib_uri,"languageId":"natk","version":1,"text":"pub fn answer()->bool{return true;}"}}}));
    let diag =
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics" && v["params"]["uri"] == uri);
    assert_eq!(diag["params"]["diagnostics"][0]["code"], "Type");
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":lib_uri}}}));
    let diag =
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics" && v["params"]["uri"] == uri);
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn proof_is_explicit_real_final_artifact_and_versioned() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/proof.nk";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":"#[require(no_alloc,no_suspend)] fn main()->u64{return 42;}"}}}));
    let diag = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/codeLens","params":{"textDocument":{"uri":uri}}}));
    let lens = c.wait(|v| v["id"] == 2);
    assert_eq!(
        lens["result"][0]["command"]["command"],
        "natk.verifyCurrent"
    );
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    assert_eq!(
        c.wait(|v| v["id"] == 3)["result"]["artifactProof"],
        "NotRun"
    );
    c.send(json!({"jsonrpc":"2.0","id":4,"method":"workspace/executeCommand","params":{"command":"natk.verifyCurrent","arguments":[uri]}}));
    let checked = c.wait(|v| v["id"] == 4);
    assert_eq!(checked["result"]["artifactProof"], "ArtifactChecked");
    assert_eq!(checked["result"]["version"], 1);
    assert!(checked["result"]["byteSize"].as_u64().unwrap() > 0);
    let evidence = checked["result"]["evidence"].as_array().unwrap();
    assert!(
        evidence
            .iter()
            .any(|e| e["property"] == "no_alloc" && e["status"] == "Verified")
    );
    assert!(
        evidence
            .iter()
            .any(|e| e["property"] == "no_suspend" && e["status"] == "Verified")
    );
    let message = c.wait(|v| v["method"] == "window/showMessage");
    let text = message["params"]["message"].as_str().unwrap();
    assert!(text.contains("no_alloc = Verified") && text.contains("no_suspend = Verified"));

    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"fn main()->u64{return 43;}"}]}}));
    let _ =
        c.wait(|v| v["method"] == "textDocument/publishDiagnostics" && v["params"]["version"] == 2);
    c.send(json!({"jsonrpc":"2.0","id":5,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    assert_eq!(
        c.wait(|v| v["id"] == 5)["result"]["artifactProof"],
        "NotRun"
    );
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}
#[test]
fn explicit_proof_cancellation_keeps_server_responsive() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/cancel.nk";
    let mut source = "fn main()->u64{return 42;}\n".to_string();
    for i in 0..512 {
        source.push_str(&format!("fn f{i}(x:u64)->u64{{return x+{i};}}\n"));
    }
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let diag = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/verifyCurrent","params":{"textDocument":{"uri":uri}}}));
    c.send(json!({"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":2}}));
    let result = c.wait(|v| v["id"] == 2);
    // Already-completed requests may race with cancellation per LSP.
    // For canceled work no stale proof is published; the server remains responsive.
    if result.get("error").is_some() {
        assert_eq!(result["error"]["code"], -32800);
    } else {
        assert_eq!(result["result"]["artifactProof"], "ArtifactChecked");
    }
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status = c.wait(|v| v["id"] == 3);
    if result.get("error").is_some() {
        assert_eq!(status["result"]["artifactProof"], "NotRun");
    }
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}

#[test]
fn formatting_preserves_utf16_ranges_crlf_tabs_and_rejects_syntax_errors() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/format-utf16.nk";
    let source = "fn main()->u64{\r\nreturn 1;}// 👋";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let _ = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{"tabSize":4,"insertSpaces":false}}}));
    let formatted = c.wait(|v| v["id"] == 2);
    let expected = "fn main() -> u64 {\r\n\treturn 1;\r\n} // 👋\r\n";
    assert_eq!(formatted["result"][0]["newText"], expected);
    assert_eq!(
        formatted["result"][0]["range"],
        json!({"start":{"line":0,"character":0},"end":{"line":1,"character":source.split('\n').next_back().unwrap().encode_utf16().count()}})
    );
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":expected}]}}));
    let _ = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{"tabSize":4,"insertSpaces":false}}}));
    assert_eq!(c.wait(|v| v["id"] == 3)["result"], json!([]));
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":"fn main(){"}]}}));
    let _ = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    c.send(json!({"jsonrpc":"2.0","id":4,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{"tabSize":4,"insertSpaces":false}}}));
    assert_eq!(c.wait(|v| v["id"] == 4)["result"], json!([]));
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}
#[test]
fn actual_receiver_definition_is_local_but_prepare_rename_rejects() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/receiver-sugar.nk";
    let source = "#[copy]struct A{x:u64}impl A{pub fn add(mut self,v:u64)->Self{self.x=self.x+v;return self;}}fn main()->u64{let a:A=A{x:0};let b=A::add(a,42);return b.x;}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let diag = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert_eq!(diag["params"]["diagnostics"], json!([]));
    let decl = source.find("mut self").unwrap() + 4;
    let usage = source.find("self.x").unwrap();
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":usage}}}));
    let def = c.wait(|v| v["id"] == 2);
    assert_eq!(def["result"]["range"]["start"]["character"], decl);
    c.send(json!({"jsonrpc":"2.0","id":3,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":usage}}}));
    assert!(c.wait(|v| v["id"] == 3)["result"].is_null());
    c.send(json!({"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":usage},"newName":"other"}}));
    assert!(c.wait(|v| v["id"] == 4).get("error").is_some());
}

#[test]
fn region_signature_source_status_does_not_claim_physical_artifact_proof() {
    let mut c = Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _ = c.wait(|v| v["id"] == 1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri = "file:///tmp/region-source-proof.nk";
    let valid="struct Counter{value:u64}fn f<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>)->Counter @ id<'a>{return x;}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":valid}}}));
    let diagnostics = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert!(diagnostics["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .is_empty());
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status = c.wait(|v| v["id"] == 2);
    assert_eq!(status["result"]["coverage"], "RegionSignatureOnly");
    assert_eq!(status["result"]["artifactProof"], "NotRun");
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":valid.replace("return x;","return y;")} ]}}));
    let diagnostics = c.wait(|v| v["method"] == "textDocument/publishDiagnostics");
    assert_eq!(diagnostics["params"]["version"], 2);
    assert!(diagnostics["params"]["diagnostics"][0]["message"]
        .as_str()
        .unwrap()
        .contains("return region relation mismatch"));
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _ = c.wait(|v| v["id"] == 9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}

#[test]
fn existential_result_reports_unproved_owner_and_no_coverage() {
    let mut c=Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _=c.wait(|v|v["id"]==1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri="file:///tmp/existential-result.nk";
    let source="struct Arena<'a>{size:u64}fn make()->exists<'r> Arena<'r>{return 0;}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");
    assert!(diag["params"]["diagnostics"].as_array().unwrap().iter().any(|d|d["message"].as_str().unwrap().contains("existential result owner construction or packing")),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status=c.wait(|v|v["id"]==2);
    assert!(status["result"]["coverage"].is_null(),"{status}");
    assert_eq!(status["result"]["artifactProof"],"NotRun");
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _=c.wait(|v|v["id"]==9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}

#[test]
fn existential_open_witness_editor_coverage_is_source_only() {
    let mut c=Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _=c.wait(|v|v["id"]==1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri="file:///tmp/existential-owner-witness.nk";
    let source="use alloc::typed::Memory;use alloc::typed::open;struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");
    assert_eq!(diag["params"]["diagnostics"],json!([]),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status=c.wait(|v|v["id"]==2);
    assert_eq!(status["result"]["coverage"],"RegionSignatureOnly","{status}");
    assert_eq!(status["result"]["artifactProof"],"NotRun");
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":source.replace("open(1)","1")}]}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");
    assert!(diag["params"]["diagnostics"].as_array().unwrap().iter().any(|d|d["message"].as_str().unwrap().contains("existential result owner construction or packing")),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));
    let _=c.wait(|v|v["id"]==9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}

#[test]
fn existential_repack_editor_proves_move_but_not_artifact() {
    let mut c=Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _=c.wait(|v|v["id"]==1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri="file:///tmp/existential-repack.nk";
    let source="use alloc::typed::Memory;use alloc::typed::open;struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}fn forward()->exists<'r> Arena<'r>{let a=make();let b=a;return b;}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");
    assert_eq!(diag["params"]["diagnostics"],json!([]),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status=c.wait(|v|v["id"]==2);
    assert_eq!(status["result"]["coverage"],"RegionSignatureOnly");
    assert_eq!(status["result"]["artifactProof"],"NotRun");
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":source.replace("return b;","return a;")}]}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");
    assert!(diag["params"]["diagnostics"].as_array().unwrap().iter().any(|d|d["message"].as_str().unwrap().contains("existential result owner construction or packing")),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));let _=c.wait(|v|v["id"]==9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}

#[test]
fn ordinary_owner_disposition_editor_requires_close_and_reports_source_coverage(){
    let mut c=Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));let _=c.wait(|v|v["id"]==1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri="file:///tmp/ordinary-owner-close.nk";
    let source="use alloc::typed::Memory;use alloc::typed::open;use alloc::typed::close;use alloc::typed::Closing;struct Arena<'a>{raw:Memory}fn make()->exists<'r> Arena<'r>{return Arena{raw:open(1)};}fn finish(m:Memory)->u64{match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}}fn main()->u64{let a=make();match close(a.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}}";
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":source}}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");assert_eq!(diag["params"]["diagnostics"],json!([]),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status=c.wait(|v|v["id"]==2);assert_eq!(status["result"]["coverage"],"RegionSignatureOnly");assert_eq!(status["result"]["artifactProof"],"NotRun");
    let dropped=source.replace("match close(a.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}","return 42;");
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":dropped}]}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics");
    assert!(diag["params"]["diagnostics"].as_array().unwrap().iter().any(|d|d["message"].as_str().unwrap().contains("ordinary existential owner disposition")),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown"}));let _=c.wait(|v|v["id"]==9);
    c.send(json!({"jsonrpc":"2.0","method":"exit"}));
}

#[test]
fn static_panic_lsp_source_proof_and_exact_utf16_capture_error() {
    let mut c=Client::start();
    c.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"processId":null}}));
    let _=c.wait(|v|v["id"]==1);
    c.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    let uri="file:///tmp/natk-panic-source-protocol.nk";
    let valid=r#"fn main()->u64{let 日本:u64=7;panic "{日本} {日本}";}"#;
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"natk","version":1,"text":valid}}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics"&&v["params"]["version"]==1);
    assert_eq!(diag["params"]["diagnostics"],json!([]),"{diag}");
    c.send(json!({"jsonrpc":"2.0","id":2,"method":"natk/analysisStatus","params":{"textDocument":{"uri":uri}}}));
    let status=c.wait(|v|v["id"]==2);
    assert_eq!(status["result"]["coverage"],"PanicTemplateOnly");
    assert_eq!(status["result"]["artifactProof"],"NotRun");
    let invalid=r#"fn main()->u64{let 日本:u64=7;panic "😀 {未定義}";}"#;
    let start=invalid[..invalid.find("未定義").unwrap()].encode_utf16().count();
    c.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":invalid}]}}));
    let diag=c.wait(|v|v["method"]=="textDocument/publishDiagnostics"&&v["params"]["version"]==2);
    let d=&diag["params"]["diagnostics"][0];
    assert!(d["message"].as_str().unwrap().contains("unknown binding 未定義"),"{diag}");
    assert_eq!(d["range"]["start"]["character"],start);
    assert_eq!(d["range"]["end"]["character"],start+3);
    c.send(json!({"jsonrpc":"2.0","id":9,"method":"shutdown","params":null}));
    let _=c.wait(|v|v["id"]==9);
    c.send(json!({"jsonrpc":"2.0","method":"exit","params":null}));
    assert!(c.child.wait().unwrap().success());
}
