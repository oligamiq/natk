mod proof;
mod workspace;
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{self as lsp, Uri};
use natk_analysis::{
    Change, Document, Encoding, Position, Snapshot, SymbolKind, Token, import_target, indent_edits,
    lex,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    error::Error,
    ops::Range,
    sync::{Arc, atomic::Ordering, mpsc::TryRecvError},
    time::Duration,
};
use workspace::{Sources, Workspace};

struct OpenDocument {
    document: Document,
    snapshot: Snapshot,
}
impl OpenDocument {
    fn new(version: i32, text: String) -> Self {
        let document = Document::new(version, Arc::from(text));
        let snapshot = Snapshot::default();
        Self { document, snapshot }
    }
    fn range(&self, r: Range<usize>, e: Encoding) -> Option<lsp::Range> {
        let pos = |n| {
            self.document
                .lines()
                .position(self.document.text(), n, e)
                .map(|p| lsp::Position::new(p.line, p.character))
        };
        Some(lsp::Range::new(pos(r.start)?, pos(r.end)?))
    }
    fn offset(&self, p: lsp::Position, e: Encoding) -> Option<usize> {
        self.document
            .lines()
            .offset(self.document.text(), position(p), e)
    }
}
fn position(p: lsp::Position) -> Position {
    Position {
        line: p.line,
        character: p.character,
    }
}
fn kind(k: SymbolKind) -> u32 {
    match k {
        SymbolKind::Function => 12,
        SymbolKind::Parameter | SymbolKind::Local => 13,
        SymbolKind::Struct => 23,
        SymbolKind::Enum => 10,
        SymbolKind::Resource => 5,
        SymbolKind::Field => 8,
        SymbolKind::Variant => 22,
        SymbolKind::Import => 2,
    }
}
fn completion_kind(k: SymbolKind) -> u32 {
    match k {
        SymbolKind::Function => 3,
        SymbolKind::Parameter | SymbolKind::Local => 6,
        SymbolKind::Struct => 22,
        SymbolKind::Enum => 13,
        SymbolKind::Resource => 7,
        SymbolKind::Field => 5,
        SymbolKind::Variant => 20,
        SymbolKind::Import => 9,
    }
}
struct Server {
    documents: HashMap<Uri, OpenDocument>,
    encoding: Encoding,
    workspace: Workspace,
    generation: u64,
    proofs: HashMap<Uri, Value>,
}
impl Server {
    fn sources(&self) -> Sources {
        self.workspace
            .sources(|uri| self.documents.get(uri).map(|d| d.document.shared_text()))
    }
    fn refresh(&mut self, conn: &Connection, uri: Option<&Uri>) -> Result<(), Box<dyn Error>> {
        // A dependency edit invalidates any older artifact proof.
        self.generation = self.generation.wrapping_add(1);
        self.proofs.clear();
        let sources = self.sources();
        let registry = sources.registry();
        let uris: Vec<_> = match uri {
            Some(uri) => vec![uri.clone()],
            None => self.documents.keys().cloned().collect(),
        };
        for uri in uris {
            if let Some(doc) = self.documents.get_mut(&uri) {
                doc.snapshot = Snapshot::with_modules(doc.document.text(), &registry);
            }
            self.diagnostics(conn, &uri)?;
        }
        Ok(())
    }
    fn changed(&mut self, conn: &Connection, uri: &Uri) -> Result<(), Box<dyn Error>> {
        self.refresh(conn, (!self.workspace.contains(uri)).then_some(uri))
    }
    fn diagnostics(&self, conn: &Connection, uri: &Uri) -> Result<(), Box<dyn Error>> {
        let Some(doc) = self.documents.get(uri) else {
            return Ok(());
        };
        let diagnostics:Vec<_>=doc.snapshot.diagnostics.iter().filter_map(|d|{
            let range=doc.range(d.span.start..d.span.end,self.encoding)?;
            Some(json!({"range":range,"severity":1,"source":"natk","code":format!("{:?}",d.phase),"message":d.message}))
        }).collect();
        conn.sender.send(
            Notification::new(
                "textDocument/publishDiagnostics".into(),
                json!({"uri":uri,"version":doc.document.version(),"diagnostics":diagnostics}),
            )
            .into(),
        )?;
        Ok(())
    }
    fn notify(&mut self, conn: &Connection, n: Notification) -> Result<(), Box<dyn Error>> {
        match n.method.as_str() {
            "textDocument/didOpen" => {
                let p: lsp::DidOpenTextDocumentParams = serde_json::from_value(n.params)?;
                let d = p.text_document;
                self.documents
                    .insert(d.uri.clone(), OpenDocument::new(d.version, d.text));
                self.changed(conn, &d.uri)?;
            }
            "textDocument/didChange" => {
                let p: lsp::DidChangeTextDocumentParams = serde_json::from_value(n.params)?;
                let uri = p.text_document.uri;
                if let Some(doc) = self.documents.get_mut(&uri) {
                    let changes: Vec<_> = p
                        .content_changes
                        .into_iter()
                        .map(|c| Change {
                            range: c.range.map(|r| (position(r.start), position(r.end))),
                            text: c.text,
                        })
                        .collect();
                    if doc
                        .document
                        .apply(p.text_document.version, &changes, self.encoding)
                    {
                        self.changed(conn, &uri)?;
                    }
                }
            }
            "textDocument/didClose" => {
                let p: lsp::DidCloseTextDocumentParams = serde_json::from_value(n.params)?;
                self.documents.remove(&p.text_document.uri);
                self.generation = self.generation.wrapping_add(1);
                self.proofs.clear();
                if self.workspace.reload(&p.text_document.uri) {
                    self.refresh(conn, None)?;
                }
                conn.sender.send(
                    Notification::new(
                        "textDocument/publishDiagnostics".into(),
                        json!({"uri":p.text_document.uri,"diagnostics":[]}),
                    )
                    .into(),
                )?;
            }
            "workspace/didChangeWatchedFiles" => {
                let p: lsp::DidChangeWatchedFilesParams = serde_json::from_value(n.params)?;
                let mut changed = false;
                for c in p.changes {
                    changed |= self.workspace.reload(&c.uri)
                }
                if changed {
                    self.refresh(conn, None)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn request(&self, r: &Request) -> Result<Value, (ErrorCode, String)> {
        let invalid = |e: serde_json::Error| (ErrorCode::InvalidParams, e.to_string());
        if r.method == "natk/analysisStatus" {
            let p: lsp::DidCloseTextDocumentParams =
                serde_json::from_value(r.params.clone()).map_err(invalid)?;
            let Some(doc) = self.documents.get(&p.text_document.uri) else {
                return Ok(Value::Null);
            };
            return Ok(
                json!({"version":doc.document.version(),"coverage":doc.snapshot.coverage.map(|c|format!("{c:?}")),"artifactProof":self.proofs.get(&p.text_document.uri).and_then(|v|v.get("artifactProof")).and_then(Value::as_str).unwrap_or("NotRun"),"proof":self.proofs.get(&p.text_document.uri),"partial":doc.snapshot.partial}),
            );
        }

        if r.method == "textDocument/codeLens" {
            let p: lsp::CodeLensParams =
                serde_json::from_value(r.params.clone()).map_err(invalid)?;
            let Some(doc) = self.documents.get(&p.text_document.uri) else {
                return Ok(json!([]));
            };
            let Some(main) = doc.snapshot.symbols.iter().find(|s| {
                s.depth == 0
                    && s.kind == SymbolKind::Function
                    && doc.document.text().get(s.name.clone()) == Some("main")
            }) else {
                return Ok(json!([]));
            };
            let title = self
                .proofs
                .get(&p.text_document.uri)
                .map(|proof| {
                    format!(
                        "Natk artifact: {} (verify again)",
                        proof
                            .get("artifactProof")
                            .and_then(Value::as_str)
                            .unwrap_or("NotRun")
                    )
                })
                .unwrap_or_else(|| "Verify final Core Wasm (explicit)".to_string());
            return Ok(
                json!([{"range":doc.range(main.name.clone(),self.encoding),"command":{"title":title,"command":"natk.verifyCurrent","arguments":[p.text_document.uri]}}]),
            );
        }
        if r.method == "textDocument/documentSymbol" {
            let p: lsp::DocumentSymbolParams =
                serde_json::from_value(r.params.clone()).map_err(invalid)?;
            let Some(doc) = self.documents.get(&p.text_document.uri) else {
                return Ok(json!([]));
            };
            let symbols:Vec<_>=doc.snapshot.symbols.iter().filter(|s|s.parent.is_none()&&s.depth==0).filter_map(|s|{
                Some(json!({"name":doc.document.text().get(s.name.clone())?,"kind":kind(s.kind),
                    "location":{"uri":p.text_document.uri,"range":doc.range(s.extent.clone(),self.encoding)?}}))
            }).collect();
            return Ok(json!(symbols));
        }
        if r.method == "textDocument/formatting" {
            let p: lsp::DocumentFormattingParams =
                serde_json::from_value(r.params.clone()).map_err(invalid)?;
            let Some(doc) = self.documents.get(&p.text_document.uri) else {
                return Ok(json!([]));
            };
            let Some(edits) = indent_edits(
                doc.document.text(),
                p.options.tab_size,
                !p.options.insert_spaces,
            ) else {
                return Ok(json!([]));
            };
            return Ok(json!(
                edits
                    .into_iter()
                    .filter_map(|edit| Some(
                        json!({"range":doc.range(edit.range,self.encoding)?,"newText":edit.text})
                    ))
                    .collect::<Vec<_>>()
            ));
        }
        if r.method == "textDocument/semanticTokens/full" {
            let p: lsp::SemanticTokensParams =
                serde_json::from_value(r.params.clone()).map_err(invalid)?;
            let Some(doc) = self.documents.get(&p.text_document.uri) else {
                return Ok(json!({"data":[]}));
            };
            return Ok(json!({"data":semantic_tokens(doc,self.encoding)}));
        }
        if !matches!(
            r.method.as_str(),
            "textDocument/hover"
                | "textDocument/definition"
                | "textDocument/references"
                | "textDocument/completion"
                | "textDocument/prepareRename"
                | "textDocument/rename"
        ) {
            return Err((ErrorCode::MethodNotFound, r.method.clone()));
        }
        let p: lsp::TextDocumentPositionParams =
            serde_json::from_value(r.params.clone()).map_err(invalid)?;
        let Some(doc) = self.documents.get(&p.text_document.uri) else {
            return Ok(Value::Null);
        };
        let Some(offset) = doc.offset(p.position, self.encoding) else {
            return Err((
                ErrorCode::InvalidParams,
                "invalid character boundary".into(),
            ));
        };
        if r.method == "textDocument/completion" {
            let items:Vec<_>=doc.snapshot.visible(doc.document.text(),offset).into_iter().filter_map(|i|{
                let s=&doc.snapshot.symbols[i];
                Some(json!({"label":doc.document.text().get(s.name.clone())?,"kind":completion_kind(s.kind),"detail":s.detail.clone().and_then(|r|doc.document.text().get(r))}))
            }).collect();
            return Ok(json!({"isIncomplete":doc.snapshot.partial,"items":items}));
        }
        let Some(id) = doc.snapshot.symbol_at(offset) else {
            return Ok(Value::Null);
        };
        let s = &doc.snapshot.symbols[id];
        match r.method.as_str() {
            "textDocument/hover" => {
                let name = doc.document.text().get(s.name.clone()).unwrap_or_default();
                let detail = s.detail.clone().and_then(|r| doc.document.text().get(r));
                let text = if s.kind == SymbolKind::Function {
                    detail.unwrap_or(name).trim().to_owned()
                } else {
                    match detail {
                        Some(info) => format!("{name}: {info}"),
                        None => format!("{:?} {name}", s.kind),
                    }
                };
                Ok(
                    json!({"contents":{"kind":"markdown","value":format!("```natk\n{text}\n```")},"range":doc.snapshot.occurrence_at(offset).and_then(|r|doc.range(r,self.encoding))}),
                )
            }
            "textDocument/prepareRename" => {
                if doc.snapshot.partial
                    || !doc.snapshot.diagnostics.is_empty()
                    || !matches!(s.kind, SymbolKind::Local | SymbolKind::Parameter)
                {
                    return Ok(Value::Null);
                }
                Ok(
                    json!({"range":doc.snapshot.occurrence_at(offset).and_then(|r|doc.range(r,self.encoding)),"placeholder":doc.document.text().get(s.name.clone())}),
                )
            }
            "textDocument/rename" => {
                let new_name = r
                    .params
                    .get("newName")
                    .and_then(Value::as_str)
                    .ok_or((ErrorCode::InvalidParams, "newName must be a string".into()))?;
                let ranges = doc
                    .snapshot
                    .rename_local(doc.document.text(), offset, new_name)
                    .map_err(|e| (ErrorCode::RequestFailed, e.into()))?;
                let edits: Vec<_> = ranges
                    .into_iter()
                    .filter_map(|range| {
                        Some(json!({"range":doc.range(range,self.encoding)?,"newText":new_name}))
                    })
                    .collect();
                Ok(
                    json!({"documentChanges":[{"textDocument":{"uri":p.text_document.uri,"version":doc.document.version()},"edits":edits}]}),
                )
            }
            "textDocument/definition" => {
                if s.kind == SymbolKind::Import
                    && let Some((module, name)) = import_target(doc.document.text(), &s.name)
                {
                    let sources = self.sources();
                    if let Some((uri, text)) = sources.get(&module) {
                        let registry = sources.registry();
                        let snapshot = Snapshot::with_modules(text, &registry);
                        if let Some(target) = snapshot.symbols.iter().find(|sym| {
                            sym.public && sym.depth == 0 && text.get(sym.name.clone()) == Some(name)
                        }) {
                            let lines = natk_analysis::LineIndex::new(text);
                            let pos = |n| {
                                lines
                                    .position(text, n, self.encoding)
                                    .map(|p| lsp::Position::new(p.line, p.character))
                            };
                            if let (Some(start), Some(end)) =
                                (pos(target.name.start), pos(target.name.end))
                            {
                                return Ok(json!({"uri":uri,"range":lsp::Range::new(start,end)}));
                            }
                        }
                    }
                }
                Ok(
                    json!({"uri":p.text_document.uri,"range":doc.range(s.name.clone(),self.encoding)}),
                )
            }
            "textDocument/references" => {
                let include = r
                    .params
                    .pointer("/context/includeDeclaration")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(json!(
                    doc.snapshot
                        .occurrences(id, include)
                        .into_iter()
                        .filter_map(|r| Some(
                            json!({"uri":p.text_document.uri,"range":doc.range(r,self.encoding)?})
                        ))
                        .collect::<Vec<_>>()
                ))
            }
            _ => unreachable!(),
        }
    }
}
const TOKEN_TYPES: [&str; 10] = [
    "keyword",
    "number",
    "string",
    "operator",
    "function",
    "variable",
    "parameter",
    "struct",
    "enum",
    "type",
];
fn semantic_tokens(doc: &OpenDocument, encoding: Encoding) -> Vec<u32> {
    let Ok(tokens) = lex(doc.document.text()) else {
        return vec![];
    };
    let mut data = Vec::new();
    let mut previous = (0, 0);
    for t in tokens {
        let span = t.span.start..t.span.end;
        let decl = doc.snapshot.symbols.iter().find(|s| s.name == span);
        let reference = doc
            .snapshot
            .references
            .iter()
            .find(|r| r.span == span)
            .and_then(|r| doc.snapshot.symbols.get(r.symbol));
        let kind = match t.value {
            Token::Keyword(_) => 0,
            Token::Number(_) => 1,
            Token::StringLiteral(_) => 2,
            Token::Symbol(_) => 3,
            Token::Ident(name) => match decl.or(reference).map(|s| s.kind) {
                Some(SymbolKind::Function) => 4,
                Some(SymbolKind::Local) => 5,
                Some(SymbolKind::Parameter) => 6,
                Some(SymbolKind::Struct) => 7,
                Some(SymbolKind::Enum) => 8,
                Some(SymbolKind::Resource) => 9,
                _ if matches!(name, "u64" | "bool" | "str16") => 9,
                _ => continue,
            },
        };
        let Some(range) = doc.range(span, encoding) else {
            continue;
        };
        if range.start.line != range.end.line {
            continue;
        }
        let delta_line = range.start.line - previous.0;
        let delta_col = if delta_line == 0 {
            range.start.character - previous.1
        } else {
            range.start.character
        };
        data.extend([
            delta_line,
            delta_col,
            range.end.character - range.start.character,
            kind,
            u32::from(decl.is_some()),
        ]);
        previous = (range.start.line, range.start.character);
    }
    data
}
fn run() -> Result<(), Box<dyn Error>> {
    let (conn, io) = Connection::stdio();
    let (id, params) = conn.initialize_start()?;
    let params: lsp::InitializeParams = serde_json::from_value(params)?;
    // A single explicit workspace registry; multi-root configuration needs a per-root manifest.
    #[allow(deprecated)]
    let root = params
        .workspace_folders
        .as_ref()
        .filter(|v| v.len() == 1)
        .and_then(|v| v.first().map(|w| &w.uri))
        .or(params.root_uri.as_ref());
    let workspace = Workspace::new(root, params.initialization_options);
    let encoding = params
        .capabilities
        .general
        .and_then(|g| g.position_encodings)
        .and_then(|v| {
            v.into_iter().find_map(|e| match e.as_str() {
                "utf-8" => Some(Encoding::Utf8),
                "utf-16" => Some(Encoding::Utf16),
                "utf-32" => Some(Encoding::Utf32),
                _ => None,
            })
        })
        .unwrap_or(Encoding::Utf16);
    conn.initialize_finish(id,json!({"capabilities":{
        "positionEncoding":match encoding{Encoding::Utf8=>"utf-8",Encoding::Utf16=>"utf-16",Encoding::Utf32=>"utf-32"},
        "textDocumentSync":{"openClose":true,"change":2},"documentSymbolProvider":true,"hoverProvider":true,
        "definitionProvider":true,"referencesProvider":true,"completionProvider":{},
        "renameProvider":{"prepareProvider":true},"documentFormattingProvider":true,
        "semanticTokensProvider":{"legend":{"tokenTypes":TOKEN_TYPES,"tokenModifiers":["declaration"]},"full":true},
        "codeLensProvider":{"resolveProvider":false},"executeCommandProvider":{"commands":["natk.verifyCurrent"]}
    },"serverInfo":{"name":"natk-lsp","version":env!("CARGO_PKG_VERSION")}}))?;
    let mut server = Server {
        documents: HashMap::new(),
        encoding,
        workspace,
        generation: 0,
        proofs: HashMap::new(),
    };
    let mut shutdown = false;
    let mut pending: Option<proof::Job> = None;
    loop {
        if let Some(job) = &mut pending {
            match job.receiver.try_recv() {
                Ok(value) => {
                    if !job.replied {
                        if server.generation == job.generation
                            && server
                                .documents
                                .get(&job.uri)
                                .is_some_and(|d| d.document.version() == job.version)
                        {
                            let summary = format!(
                                "Natk final artifact: {}; {} evidence item(s)",
                                value["artifactProof"].as_str().unwrap_or("Unknown"),
                                value["evidence"].as_array().map_or(0, Vec::len)
                            );
                            server.proofs.insert(job.uri.clone(), value.clone());
                            conn.sender
                                .send(Response::new_ok(job.id.clone(), value).into())?;
                            conn.sender.send(
                                Notification::new(
                                    "window/showMessage".into(),
                                    json!({"type":3,"message":summary}),
                                )
                                .into(),
                            )?;
                        } else {
                            conn.sender.send(
                                Response::new_err(
                                    job.id.clone(),
                                    ErrorCode::ContentModified as i32,
                                    "snapshot changed during explicit verification".into(),
                                )
                                .into(),
                            )?;
                        }
                    }
                    pending = None;
                }
                Err(TryRecvError::Disconnected) => {
                    if !job.replied {
                        conn.sender.send(
                            Response::new_err(
                                job.id.clone(),
                                ErrorCode::InternalError as i32,
                                "verification worker stopped".into(),
                            )
                            .into(),
                        )?;
                    }
                    pending = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let msg = match conn.receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(msg) => msg,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        };
        match msg {
            Message::Request(r) => {
                if r.method == "shutdown" {
                    conn.sender.send(Response::new_ok(r.id, ()).into())?;
                    shutdown = true;
                    if let Some(job) = &mut pending
                        && !job.replied
                    {
                        job.cancelled.store(true, Ordering::Release);
                        job.replied = true;
                        conn.sender.send(
                            Response::new_err(
                                job.id.clone(),
                                ErrorCode::RequestCanceled as i32,
                                "server shutting down".into(),
                            )
                            .into(),
                        )?;
                    }
                    continue;
                }
                if !shutdown
                    && (r.method == "natk/verifyCurrent" || r.method == "workspace/executeCommand")
                {
                    let uri = if r.method == "natk/verifyCurrent" {
                        r.params
                            .pointer("/textDocument/uri")
                            .and_then(Value::as_str)
                    } else if r.params.get("command").and_then(Value::as_str)
                        == Some("natk.verifyCurrent")
                    {
                        r.params.pointer("/arguments/0").and_then(Value::as_str)
                    } else {
                        None
                    }
                    .and_then(|s| s.parse::<Uri>().ok());
                    if pending.is_some() {
                        conn.sender.send(
                            Response::new_err(
                                r.id,
                                ErrorCode::RequestFailed as i32,
                                "a verification is already running".into(),
                            )
                            .into(),
                        )?;
                    } else if let Some(uri) = uri
                        && let Some(doc) = server.documents.get(&uri)
                    {
                        pending = Some(proof::Job::spawn(
                            r.id,
                            uri,
                            doc.document.version(),
                            server.generation,
                            doc.document.shared_text(),
                            server.sources(),
                        ));
                    } else {
                        conn.sender.send(
                            Response::new_err(
                                r.id,
                                ErrorCode::InvalidParams as i32,
                                "expected an open .nk document URI and natk.verifyCurrent".into(),
                            )
                            .into(),
                        )?;
                    }
                    continue;
                }
                let response = if shutdown {
                    Response::new_err(
                        r.id,
                        ErrorCode::InvalidRequest as i32,
                        "already shut down".into(),
                    )
                } else {
                    match server.request(&r) {
                        Ok(value) => Response::new_ok(r.id, value),
                        Err((code, msg)) => Response::new_err(r.id, code as i32, msg),
                    }
                };
                conn.sender.send(response.into())?;
            }
            Message::Notification(n) => {
                if n.method == "exit" {
                    break;
                }
                if n.method == "$/cancelRequest"
                    && let Some(job) = &mut pending
                    && serde_json::from_value::<lsp_server::RequestId>(
                        n.params.get("id").cloned().unwrap_or(Value::Null),
                    )
                    .ok()
                    .as_ref()
                        == Some(&job.id)
                    && !job.replied
                {
                    job.cancelled.store(true, Ordering::Release);
                    job.replied = true;
                    conn.sender.send(
                        Response::new_err(
                            job.id.clone(),
                            ErrorCode::RequestCanceled as i32,
                            "verification canceled".into(),
                        )
                        .into(),
                    )?;
                    continue;
                }

                if !shutdown && let Err(e) = server.notify(&conn, n) {
                    eprintln!("natk-lsp notification: {e}")
                }
            }
            Message::Response(_) => {}
        }
    }
    drop(conn);
    io.join()?;
    if !shutdown {
        return Err("client exited without shutdown".into());
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    run()
}
