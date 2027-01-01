use natk_analysis::{Change, Document, Encoding, LineIndex, Position, Snapshot, SymbolKind};
fn pos(line: u32, character: u32) -> Position {
    Position { line, character }
}
#[test]
fn unicode_crlf_and_invalid_boundaries() {
    let text = "a😀日\r\nβ";
    let idx = LineIndex::new(text);
    assert_eq!(idx.offset(text, pos(0, 3), Encoding::Utf16), Some(5));
    assert_eq!(idx.offset(text, pos(0, 2), Encoding::Utf16), None);
    assert_eq!(idx.offset(text, pos(0, 3), Encoding::Utf8), None);
    assert_eq!(idx.position(text, 8, Encoding::Utf16), Some(pos(0, 4)));
    assert_eq!(idx.position(text, 9, Encoding::Utf16), Some(pos(0, 4)));
    assert_eq!(idx.position(text, 10, Encoding::Utf16), Some(pos(1, 0)));
    assert_eq!(idx.offset(text, pos(1, 1), Encoding::Utf16), Some(12));
}
#[test]
fn incremental_edits_atomic_and_versioned() {
    let mut doc = Document::new(1, "a😀b\n".into());
    assert!(!doc.apply(
        1,
        &[Change {
            range: None,
            text: "stale".into()
        }],
        Encoding::Utf16
    ));
    assert!(!doc.apply(
        2,
        &[Change {
            range: Some((pos(0, 2), pos(0, 3))),
            text: "x".into()
        }],
        Encoding::Utf16
    ));
    assert_eq!(doc.text(), "a😀b\n");
    assert!(doc.apply(
        2,
        &[Change {
            range: Some((pos(0, 1), pos(0, 3))),
            text: "日".into()
        }],
        Encoding::Utf16
    ));
    assert_eq!(doc.text(), "a日b\n");
    assert_eq!(doc.version(), 2);
}
#[test]
fn parsed_symbols_and_diagnostics() {
    let source = "fn helper(x:u64)->u64 {let v:u64=x;return v;} fn main()->u64{return helper(1);}";
    let snapshot = Snapshot::new(source);
    assert!(snapshot.diagnostics.is_empty());
    let names: Vec<_> = snapshot
        .symbols
        .iter()
        .map(|s| (&source[s.name.clone()], s.kind))
        .collect();
    assert!(names.contains(&("helper", SymbolKind::Function)));
    assert!(names.contains(&("v", SymbolKind::Local)));
    let partial = "fn helper()->u64{return 1;} fn unfinished(";
    let snapshot = Snapshot::new(partial);
    assert!(!snapshot.diagnostics.is_empty());
    assert!(
        snapshot
            .symbols
            .iter()
            .any(|s| &partial[s.name.clone()] == "helper")
    );
}
#[test]
fn real_scope_binding_and_shadowing() {
    let source = "fn main(x:u64)->u64{let y:u64=x; {let x:u64=2;y=x;} return x;}";
    let s = Snapshot::new(source);
    let original = source.find("x:u64").unwrap();
    let inner = source.rfind("x:u64").unwrap();
    let use_inner = source.find("y=x").unwrap() + 2;
    let use_outer = source.rfind("return x").unwrap() + 7;
    assert_eq!(
        s.symbol_at(use_inner).map(|i| s.symbols[i].name.start),
        Some(inner)
    );
    assert_eq!(
        s.symbol_at(use_outer).map(|i| s.symbols[i].name.start),
        Some(original)
    );
}
#[test]
fn editor_runs_real_ordinary_type_and_owner_checks_without_main_or_artifact() {
    use natk_analysis::Phase;
    let lib = Snapshot::new("pub fn answer()->u64{return 42;}");
    assert!(lib.diagnostics.is_empty());
    let wrong = Snapshot::new("fn f()->u64{return true;}");
    assert!(wrong.diagnostics.iter().any(|d| d.phase == Phase::Type));
    let ownership = Snapshot::new(
        "#[noncopy] enum X { V(u64) } fn main() { let x=X::V(1); let y=x; let z=x; }",
    );
    assert!(ownership.diagnostics.iter().any(|d| d.phase == Phase::Type));
    let unavailable = Snapshot::new("use absent::thing; fn main()->u64{return thing();}");
    assert!(
        unavailable
            .diagnostics
            .iter()
            .any(|d| d.phase == Phase::Resolve)
    );
}
#[test]
fn conservative_local_rename_identifiers_and_capture() {
    let src = "fn f(x:u64)->u64{let y:u64=x;return y;} fn main()->u64{return f(1);}";
    let s = Snapshot::new(src);
    let offset = src.find("y:u64").unwrap();
    let edits = s.rename_local(src, offset, "value").unwrap();
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|r| &src[r.clone()] == "y"));
    assert!(s.rename_local(src, offset, "x").is_err());
    assert!(s.rename_local(src, offset, "return").is_err());
    assert!(
        s.rename_local(src, src.find("f(").unwrap(), "other")
            .is_err()
    );
}
#[test]
fn formatting_preserves_tokens_and_comments() {
    let src = "fn main()->u64 {\nreturn 42; // keep here\n}\n";
    let result = natk_analysis::indent_edits(src, 4, false).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].range, 0..src.len());
    assert_eq!(
        result[0].text,
        "fn main() -> u64 {\n    return 42; // keep here\n}\n"
    );
    let invalid = "fn main(";
    assert!(natk_analysis::indent_edits(invalid, 4, false).is_none());
}

#[test]
fn lone_cr_line_end_is_supported() {
    let src = "a\rb\r\nc";
    let idx = LineIndex::new(src);
    assert_eq!(idx.offset(src, pos(1, 0), Encoding::Utf16), Some(2));
    assert_eq!(idx.offset(src, pos(2, 0), Encoding::Utf16), Some(5));
}
// Append tooling/natk-analysis/tests/analysis.rs after machine AST integration.
#[test]
fn finite_match_scrutinee_and_arm_expressions_keep_local_identity() {
    let src = "fn classify(c:u64,value:u64)->u64{return match c{0..=4|6=>value,_=>c};}";
    let snap = Snapshot::new(src);
    assert!(snap.diagnostics.is_empty(), "{:?}", snap.diagnostics);
    let decl_value = src.find("value:u64").unwrap();
    let arm_value = src.find("=>value").unwrap() + 2;
    let decl_c = src.find("c:u64").unwrap();
    let scrutinee = src.find("match c").unwrap() + 6;
    let arm_c = src.find("_=>c").unwrap() + 3;
    for (at, decl) in [
        (arm_value, decl_value),
        (scrutinee, decl_c),
        (arm_c, decl_c),
    ] {
        let symbol = snap.symbol_at(at).unwrap();
        assert_eq!(snap.symbols[symbol].name.start, decl);
        assert_eq!(snap.symbols[symbol].kind, SymbolKind::Parameter);
    }
    let edits = snap.rename_local(src, arm_value, "answer").unwrap();
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|r| &src[r.clone()] == "value"));
}
#[test]
fn state_match_nominal_patterns_and_transition_values_keep_identity_without_label_claim() {
    let src = "enum State{Start,Done,Other} fn route(state:State,next_state:State,amount:u64)->u64{return 'dispatch: match state{State::Start=>{continue 'dispatch next_state;},State::Done=>{break 'dispatch amount;},State::Other=>{continue 'dispatch State::Done;},};}";
    let snap = Snapshot::new(src);
    assert!(snap.diagnostics.is_empty(), "{:?}", snap.diagnostics);
    let lookup = |at| snap.symbol_at(at).map(|i| &snap.symbols[i]);
    let state = src.find("enum State").unwrap() + 5;
    let start = src.find("Start,").unwrap();
    let done = src.find("Done,").unwrap();
    let other = src.find("Other}").unwrap();
    for (spelling, decl) in [
        ("State::Start", start),
        ("State::Done", done),
        ("State::Other", other),
    ] {
        let at = src.find(spelling).unwrap();
        let ns = lookup(at + 1).unwrap();
        assert_eq!(ns.kind, SymbolKind::Enum);
        assert_eq!(ns.name.start, state);
        let v = lookup(at + 8).unwrap();
        assert_eq!(v.kind, SymbolKind::Variant);
        assert_eq!(v.name.start, decl);
    }
    let transition = src.rfind("State::Done").unwrap();
    assert_eq!(lookup(transition + 8).unwrap().name.start, done);
    assert_eq!(
        lookup(src.find("match state").unwrap() + 7)
            .unwrap()
            .name
            .start,
        src.find("state:State").unwrap()
    );
    assert_eq!(
        lookup(src.find("dispatch next_state").unwrap() + 10)
            .unwrap()
            .name
            .start,
        src.find("next_state:State").unwrap()
    );
    assert_eq!(
        lookup(src.find("dispatch amount").unwrap() + 10)
            .unwrap()
            .name
            .start,
        src.find("amount:u64").unwrap()
    );
    for (at, _) in src.match_indices("'dispatch") {
        assert!(
            lookup(at + 3).is_none(),
            "no fabricated symbol for machine label"
        );
        assert!(snap.rename_local(src, at + 3, "renamed").is_err());
    }
    let invalid = src.replace(
        "continue 'dispatch next_state",
        "continue 'unknown next_state",
    );
    let wrong = Snapshot::new(&invalid);
    assert!(
        wrong
            .diagnostics
            .iter()
            .any(|d| d.phase == natk_analysis::Phase::Type
                && d.message.contains("state match label")),
        "{:?}",
        wrong.diagnostics
    );
}

#[test]
fn generic_type_parameters_shadow_global_type_names_and_keep_nested_references() {
    let source = "#[copy] struct T{n:u64} struct Box<X>{item:X} fn id<T>(x:Box<T>)->Box<T>{x}";
    let snapshot = Snapshot::new(source);
    let t_decl = source.find("id<T>").unwrap() + 3;
    let nested_t = source.find("Box<T>").unwrap() + 4;
    let box_decl = source.find("Box<X>").unwrap();
    assert_eq!(
        snapshot
            .symbol_at(nested_t)
            .map(|i| snapshot.symbols[i].name.start),
        Some(t_decl)
    );
    assert_eq!(
        snapshot
            .symbol_at(nested_t - 4)
            .map(|i| snapshot.symbols[i].name.start),
        Some(box_decl)
    );
}

#[test]
fn named_variant_fields_and_pattern_bindings_keep_distinct_identity() {
    let source = "enum E{A{x:u64,y:bool}} fn f(e:E)->u64{match e{E::A{y:flag,x:n}=>{if flag{return n;}return 0;},}} fn make()->E{return E::A{y:true,x:42};}";
    let snapshot = Snapshot::new(source);
    let x = source.find("x:u64").unwrap();
    let pattern = source.find("x:n").unwrap();
    let initializer = source.find("x:42").unwrap();
    let binding = pattern + 2;
    let reference = source.find("return n").unwrap() + 7;
    assert_eq!(
        snapshot
            .symbol_at(pattern)
            .map(|id| snapshot.symbols[id].name.start),
        Some(x)
    );
    assert_eq!(
        snapshot
            .symbol_at(initializer)
            .map(|id| snapshot.symbols[id].name.start),
        Some(x)
    );
    assert_eq!(
        snapshot
            .symbol_at(reference)
            .map(|id| snapshot.symbols[id].name.start),
        Some(binding)
    );
}

#[test]
fn named_shorthand_rename_preserves_field_name_and_real_compilation() {
    let source =
        "enum E{A{x:u64}} fn main()->u64{let e:E=E::A{x:42};match e{E::A{x}=>{return x;},}}";
    let snapshot = Snapshot::new(source);
    let offset = source.find("E::A{x}").unwrap() + 5;
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    assert!(snapshot.rename_local(source, offset, "value").is_err());
    let mut edits = snapshot
        .rename_local_edits(source, offset, "value")
        .unwrap();
    assert!(edits.iter().any(|e| e.text == "x:value"));
    edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
    let mut modified = source.to_owned();
    for edit in edits {
        modified.replace_range(edit.range, &edit.text);
    }
    assert!(modified.contains("E::A{x:value}"), "{modified}");
    let artifact = natk_core::compile(&modified).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
}

#[test]
fn nominal_match_expression_named_bindings_are_scoped_and_rename_keeps_field() {
    let source = "enum E{A{x:u64},B} fn main()->u64{let e:E=E::A{x:42};let n:u64=match e{E::A{x}=>x,E::B=>return 0,};return n;}";
    let snapshot = Snapshot::new(source);
    let offset = source.find("E::A{x}").unwrap() + 5;
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let mut edits = snapshot
        .rename_local_edits(source, offset, "value")
        .unwrap();
    assert!(edits.iter().any(|e| e.text == "x:value"));
    edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
    let mut modified = source.to_owned();
    for edit in edits {
        modified.replace_range(edit.range, &edit.text);
    }
    assert!(modified.contains("E::A{x:value}=>value"), "{modified}");
    let artifact = natk_core::compile(&modified).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
}

#[test]
fn generic_opaque_resource_parameter_and_nominal_reference_have_distinct_symbols() {
    let source = "resource Handle<T>;fn pass(h:Handle<u64>)->Handle<u64>{return h;}fn main()->u64{return 42;}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let declaration = source.find("Handle<T>").unwrap();
    let parameter = declaration + "Handle<".len();
    let usage = source.find("Handle<u64>").unwrap();
    let id = snapshot
        .symbol_at(parameter)
        .expect("generic parameter symbol");
    assert_eq!(snapshot.symbols[id].name.start, parameter);
    assert_eq!(
        snapshot
            .symbol_at(usage)
            .map(|id| snapshot.symbols[id].name.start),
        Some(declaration)
    );
}

#[test]
fn associated_generic_namespace_resolves_type_not_same_named_local_or_free_member() {
    let source = "#[copy] struct Toolbox{marker:u64} impl Toolbox{pub fn echo<T>(x:T)->T{return x;}} fn echo<T>(x:T)->T{return x;} fn through<M>(x:u64)->u64{let M:u64=7;return M::echo<u64>(x)+M;} fn main()->u64{return Toolbox::echo<u64>(through<Toolbox>(35));}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let target = source.find("struct Toolbox").unwrap() + "struct ".len();
    let implementation = source.find("impl Toolbox").unwrap() + "impl ".len();
    let member = source.find("pub fn echo").unwrap() + "pub fn ".len();
    let free = source.find("} fn echo").unwrap() + "} fn ".len();
    let member_call = source.find("Toolbox::echo").unwrap() + "Toolbox::".len();
    let type_parameter = source.find("through<M>").unwrap() + "through<".len();
    let generic_namespace = source.find("M::echo").unwrap();
    for (usage, expected) in [
        (implementation, target),
        (member_call, member),
        (generic_namespace, type_parameter),
    ] {
        assert_eq!(
            snapshot
                .symbol_at(usage)
                .map(|id| snapshot.symbols[id].name.start),
            Some(expected)
        );
    }
    assert_ne!(
        snapshot
            .symbol_at(member_call)
            .map(|id| snapshot.symbols[id].name.start),
        Some(free)
    );
    assert!(
        snapshot
            .symbol_at(generic_namespace + "M::".len())
            .is_none()
    );
}

#[test]
fn associated_members_are_not_unqualified_visible_symbols() {
    let source = "#[copy] struct Toolbox{marker:u64} impl Toolbox{pub fn echo<T>(x:T)->T{return x;}} fn main()->u64{return Toolbox::echo<u64>(42);}";
    let snapshot = Snapshot::new(source);
    let offset = source.find("return Toolbox::").unwrap();
    assert!(
        !snapshot
            .visible(source, offset)
            .iter()
            .any(|id| &source[snapshot.symbols[*id].name.clone()] == "echo")
    );
    let unknown = "impl Unknown{fn extra<T>(x:T)->T{return x;}} fn main()->u64{return 42;}";
    let snapshot = Snapshot::new(unknown);
    assert!(
        !snapshot
            .visible(unknown, unknown.find("return 42").unwrap())
            .iter()
            .any(|id| &unknown[snapshot.symbols[*id].name.clone()] == "extra")
    );
}

#[test]
fn static_associated_self_resolves_original_owner_and_plain_member() {
    let source = "#[copy] struct A{marker:u64}impl A{pub fn new(x:u64)->Self{return Self{marker:x};}pub fn get(x:Self)->u64{return x.marker;}pub fn run()->u64{return Self::get(Self::new(42));}}fn main()->u64{return A::run();}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let owner = source.find("struct A").unwrap() + "struct ".len();
    for (offset, _) in source.match_indices("Self") {
        assert_eq!(
            snapshot
                .symbol_at(offset)
                .map(|id| snapshot.symbols[id].name.start),
            Some(owner)
        );
    }
    let method = source.find("fn get").unwrap() + "fn ".len();
    let call = source.find("Self::get").unwrap() + "Self::".len();
    assert_eq!(
        snapshot
            .symbol_at(call)
            .map(|id| snapshot.symbols[id].name.start),
        Some(method)
    );
    let run = source.find("fn run").unwrap() + "fn ".len();
    let direct = source.find("A::run").unwrap() + "A::".len();
    assert_eq!(
        snapshot
            .symbol_at(direct)
            .map(|id| snapshot.symbols[id].name.start),
        Some(run)
    );
}

#[test]
fn self_finite_pattern_references_actual_enum_not_global_spelling() {
    let source = "enum Self{Start,Done}enum State{Start,Done}impl State{pub fn run(x:Self)->u64{return 'dispatch: match x{Self::Start=>{continue 'dispatch Self::Done;},Self::Done=>{break 'dispatch 42;},};}}fn main()->u64{return State::run(State::Start);}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let actual = source.find("enum State").unwrap() + "enum ".len();
    let start = source.find("State{Start").unwrap() + "State{".len();
    let done = source.find("State{Start,Done").unwrap() + "State{Start,".len();
    for (text, member) in [("Self::Start", start), ("Self::Done", done)] {
        for (offset, _) in source.match_indices(text) {
            assert_eq!(
                snapshot
                    .symbol_at(offset)
                    .map(|id| snapshot.symbols[id].name.start),
                Some(actual)
            );
            assert_eq!(
                snapshot
                    .symbol_at(offset + "Self::".len())
                    .map(|id| snapshot.symbols[id].name.start),
                Some(member)
            );
        }
    }
}

#[test]
fn generic_impl_binders_have_exact_scope_across_methods() {
    let source = "#[copy]struct Box<T>{v:T}impl<U> Box<U>{pub fn new(x:U)->Self{return Self{v:x};}pub fn with<V>(x:Self,y:V)->(Self,V){return (x,y);}pub fn get(x:Self)->U{return x.v;}}fn other<U>(x:U)->U{return x;}fn main()->u64{return 42;}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let binder = source.find("impl<U>").unwrap() + "impl<".len();
    let method = source.find("with<V>").unwrap() + "with<".len();
    let other = source.find("other<U>").unwrap() + "other<".len();
    let owner = source.find("struct Box").unwrap() + "struct ".len();
    for (offset, _) in source.match_indices("Self") {
        assert_eq!(
            snapshot
                .symbol_at(offset)
                .map(|id| snapshot.symbols[id].name.start),
            Some(owner)
        );
    }
    for offset in [
        source.find("Box<U>").unwrap() + "Box<".len(),
        source.find("new(x:U)").unwrap() + "new(x:".len(),
        source.find("get(x:Self)->U").unwrap() + "get(x:Self)->".len(),
    ] {
        assert_eq!(
            snapshot
                .symbol_at(offset)
                .map(|id| snapshot.symbols[id].name.start),
            Some(binder)
        );
    }
    for offset in [
        source.find("y:V").unwrap() + "y:".len(),
        source.find("(Self,V)").unwrap() + "(Self,".len(),
    ] {
        assert_eq!(
            snapshot
                .symbol_at(offset)
                .map(|id| snapshot.symbols[id].name.start),
            Some(method)
        );
    }
    let usage = source.find("other<U>(x:U)").unwrap() + "other<U>(x:".len();
    assert_eq!(
        snapshot
            .symbol_at(usage)
            .map(|id| snapshot.symbols[id].name.start),
        Some(other)
    );
}

#[test]
fn receiver_name_is_the_actual_local_parameter_not_synthetic_self_type() {
    let source = "#[copy]struct A{x:u64}impl A{pub fn add(mut self,v:u64)->Self{self.x=self.x+v;return self;}}fn main()->u64{let a:A=A{x:0};let b=A::add(a,42);return b.x;}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let decl = source.find("mut self").unwrap() + "mut ".len();
    let owner = source.find("struct A").unwrap() + "struct ".len();
    for (offset, _) in source.match_indices("self") {
        let id = snapshot.symbol_at(offset).unwrap();
        assert_eq!(snapshot.symbols[id].name.start, decl);
        assert_eq!(snapshot.symbols[id].kind, SymbolKind::Parameter);
        assert!(snapshot.rename_local(source, offset, "other").is_err());
        assert!(
            snapshot
                .rename_local_edits(source, offset, "other")
                .is_err()
        );
    }
    let type_use = source.find("->Self").unwrap() + 2;
    assert_eq!(
        snapshot
            .symbol_at(type_use)
            .map(|id| snapshot.symbols[id].name.start),
        Some(owner)
    );
}

#[test]
fn ordinary_explicit_parameter_named_self_is_not_a_receiver() {
    let source = "fn identity(self:u64)->u64{return self;}fn main()->u64{return identity(42);}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let decl = source.find("self").unwrap();
    assert!(!snapshot.is_receiver_symbol(snapshot.symbol_at(decl).unwrap()));
    assert_eq!(
        snapshot.rename_local(source, decl, "other").unwrap().len(),
        2
    );
}

#[test]
fn lexical_receiver_member_navigation_uses_actual_receiver_and_owner() {
    let source = "#[copy]struct A{x:u64}impl A{fn get(self)->u64{return self.x;}pub fn relay(self)->u64{return self.get();}}fn main()->u64{let a:A=A{x:42};return A::relay(a);}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let decl = source.find("fn get").unwrap() + 3;
    let use_at = source.find("self.get").unwrap() + 5;
    assert_eq!(
        snapshot
            .symbol_at(use_at)
            .map(|id| snapshot.symbols[id].name.start),
        Some(decl)
    );
    let shadow = source.replace("return self.get();", "let self:u64=42;return self.get();");
    let snapshot = Snapshot::new(&shadow);
    assert!(!snapshot.diagnostics.is_empty());
    let use_at = shadow.find("self.get").unwrap() + 5;
    assert!(snapshot.symbol_at(use_at).is_none());
}

#[test]
fn typed_value_receiver_source_check_accepts_real_method_and_rejects_wrong_owner() {
    let source = "#[copy]struct A{x:u64}impl A{pub fn get(self)->u64{return self.x;}}fn make()->A{return A{x:42};}fn main()->u64{return make().get();}";
    let snapshot = Snapshot::new(source);
    assert!(
        snapshot.diagnostics.is_empty(),
        "{:?}",
        snapshot.diagnostics
    );
    let bad = source.replace("make().get()", "42.get()");
    assert!(!Snapshot::new(&bad).diagnostics.is_empty());
}

#[test]
fn generic_extern_parameter_shadows_global_and_resolves_both_signature_sites() {
    let source = "struct T{value:u64}resource Handle<T>;extern fn reserve<T>(x:T)->Handle<T>;fn main()->u64{return 42;}";
    let snapshot = Snapshot::new(source);
    let decl = source.find("reserve<T>").unwrap() + "reserve<".len();
    for offset in [
        decl,
        source.find("x:T").unwrap() + 2,
        source.find("->Handle<T>").unwrap() + "->Handle<".len(),
    ] {
        assert_eq!(
            snapshot
                .symbol_at(offset)
                .map(|i| snapshot.symbols[i].name.start),
            Some(decl)
        );
    }
}

#[test]
fn where_clause_keeps_editor_source_check_and_no_invented_trait_navigation(){
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/where-bounded.nk");
    let snapshot=Snapshot::new(source);
    assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
    let bound=source.find("where T: Value").unwrap()+"where T: ".len();
    // The current index has no resolved trait-declaration navigation; a
    // normalized bound is not a nominal type reference to invent one.
    assert!(snapshot.symbol_at(bound).is_none());
    let unresolved=source.replace("where T: Value","where T: Missing");
    let snapshot=Snapshot::new(&unresolved);
    assert!(snapshot.diagnostics.iter().any(|d|d.message.contains("unknown trait bound")),"{:?}",snapshot.diagnostics);
}

#[test]
fn associated_item_source_diagnostics_and_no_invented_projection_navigation(){
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/associated-item.nk");
    let snapshot=Snapshot::new(source);
    assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
    assert!(snapshot.symbol_at(source.find("Self::Item").unwrap()+"Self::".len()).is_none());
    let invalid=source.replace("Self::Item","Self::Missing");
    let snapshot=Snapshot::new(&invalid);
    assert!(snapshot.diagnostics.iter().any(|d|d.message.contains("unknown associated type projection")),"{:?}",snapshot.diagnostics);
}

#[test]
fn bounded_projection_source_diagnostics_preserve_exact_declared_contract(){
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/associated-projection.nk");
    let snapshot=Snapshot::new(source);
    assert!(snapshot.diagnostics.is_empty(),"{:?}",snapshot.diagnostics);
    assert!(snapshot.symbol_at(source.find("T::Item").unwrap()+"T::".len()).is_none());
    let invalid=source.replace("T::Item","T::Missing");
    let snapshot=Snapshot::new(&invalid);
    assert!(snapshot.diagnostics.iter().any(|d|d.message.contains("associated type is not in required trait")),"{:?}",snapshot.diagnostics);
}
