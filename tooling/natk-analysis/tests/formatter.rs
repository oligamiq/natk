use natk_analysis::indent_edits;

fn format(source: &str, width: u32, tabs: bool) -> Option<String> {
    let mut output = source.to_owned();
    let mut edits = indent_edits(source, width, tabs)?;
    edits.sort_by_key(|edit| edit.range.start);
    for edit in edits.into_iter().rev() {
        output.replace_range(edit.range, &edit.text);
    }
    Some(output)
}

#[test]
fn one_line_nontrivial_source_is_reformatted() {
    let source = "fn  main( )->u64{let x:u64=2;let y:u64=3;return x+y;}";
    let expected =
        "fn main() -> u64 {\n    let x: u64 = 2;\n    let y: u64 = 3;\n    return x + y;\n}\n";
    assert_eq!(format(source, 4, false).as_deref(), Some(expected));
    assert_eq!(format(expected, 4, false).as_deref(), Some(expected));
}

#[test]
fn preserves_exact_comments_strings_unicode_and_crlf() {
    let source = "fn main()->u64{/* 日本語\n  raw */let é:u64=2;// 👋\r\nlet s:str16=\"/* literal */ // \\\"\";return é;}\r\n";
    let output = format(source, 2, false).expect("valid source");
    assert!(output.contains("/* 日本語\n  raw */"));
    assert!(output.contains("// 👋\r\n"));
    assert!(output.contains("\"/* literal */ // \\\"\""));
    assert!(output.contains("  let é: u64 = 2;"));
    assert!(output.ends_with("\r\n"));
    assert_eq!(format(&output, 2, false).as_deref(), Some(output.as_str()));
}

#[test]
fn formats_nested_blocks_attributes_ranges_and_unary_binary_operators() {
    let source = "#[require(no_alloc,no_suspend)]fn main()->u64{let x:u64=2;let mut y:u64=-x+3;while y<7{if y==3{y=y-1;}else{y=y+1;}}return match y{0..=3|5=>1,_=>2};}";
    let output = format(source, 1, true).expect("valid source");
    assert!(
        output.starts_with(
            "#[require(no_alloc, no_suspend)]\nfn main() -> u64 {\n\tlet x: u64 = 2;\n"
        )
    );
    assert!(output.contains("\tlet mut y: u64 = -x + 3;"));
    assert!(output.contains("\twhile y < 7 {\n\t\tif y == 3 {\n\t\t\ty = y - 1;\n\t\t} else {"));
    assert!(output.contains("0..=3 | 5 => 1,"));
    assert!(output.contains("\n\t\t_ => 2\n\t};"));
    assert_eq!(format(&output, 1, true).as_deref(), Some(output.as_str()));
}

#[test]
fn retains_lex_identity_and_comments_across_current_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/codes");
    for path in std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "nk"))
    {
        let source = std::fs::read_to_string(&path).unwrap();
        let output = format(&source, 4, false)
            .unwrap_or_else(|| panic!("failed format of {}", path.display()));
        let before = natk_core::lex(&source).unwrap();
        let after = natk_core::lex(&output).unwrap();
        let raw =
            |text: &str, tokens: &[natk_core::Spanned<natk_core::Token<'_>>]| -> Vec<String> {
                tokens
                    .iter()
                    .map(|t| text[t.span.start..t.span.end].to_owned())
                    .collect()
            };
        assert_eq!(
            raw(&source, &before),
            raw(&output, &after),
            "{}",
            path.display()
        );
        assert!(natk_core::parse(&output).is_ok(), "{}", path.display());
        assert_eq!(
            format(&output, 4, false).as_deref(),
            Some(output.as_str()),
            "{}",
            path.display()
        );
    }
}

#[test]
fn invalid_input_gets_no_edits() {
    assert!(format("fn main(){let x=", 4, false).is_none());
    assert!(format("fn main(){return \"unterminated;}", 4, false).is_none());
}

#[test]
fn actual_select2_module_and_state_match_are_formatted() {
    // Git may check this fixture out as LF or CRLF. Exercise both styles
    // explicitly; formatting must retain the input line endings in either case.
    let select = include_str!("../../../library/std/task/select2_async.nk").replace("\r\n", "\n");
    for eol in ["\n", "\r\n"] {
        let source = select.replace("\n", eol);
        let output = format(&source, 4, false).unwrap();
        assert!(output.contains("use std::task::test::TestPair;"));
        assert!(
            output.contains(
                &"pub async fn select2(p: TestPair) -> SelectStep {\n    match select2_step(p) {"
                    .replace("\n", eol)
            )
        );
        assert!(
            output.contains(
                &"SelectStep::Left(w) => {\n            return SelectStep::Left(w);\n        },"
                    .replace("\n", eol)
            )
        );
        assert!(output.contains("let mut pair: TestPair = await wait_owned_pair(p);"));
        assert!(output.contains("observe_pair(&mut pair);"));
        assert!(
            !output.replace(eol, "").contains(['\r', '\n']),
            "mixed line endings"
        );
        assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
    }
    let machine = "enum State{First,Body}fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},};}";
    let output = format(machine, 4, false).unwrap();
    assert!(output.contains("return 'parse: match state {\n        State::First => {\n            continue 'parse State::Body;"));
    assert!(output.contains("break 'parse true;"));
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

#[test]
fn generic_formatting_preserves_real_wasm_execution() {
    use natk_core::{BuildProfile, Value, compile_with_profile, execute, verify_memoryless};
    let source = "fn id<T>(x:T)->T{return x;}fn outer<T>(x:T)->T{return id<T>(x);}fn main()->u64{if outer<bool>(true) {return outer<u64>(id<u64>(84>>1));}return 0;}";
    let out = format(source, 4, false).expect("generic source must format");
    assert!(out.contains("fn id<T>(x: T) -> T"), "{out}");
    assert!(out.contains("return id<T>(x);"), "{out}");
    assert!(
        out.contains("return outer<u64>(id<u64>(84 >> 1));"),
        "{out}"
    );
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let before = compile_with_profile(source, profile).unwrap();
        let after = compile_with_profile(&out, profile).unwrap();
        for artifact in [&before, &after] {
            verify_memoryless(artifact.wasm()).unwrap();
            assert_eq!(execute(artifact, 100_000).unwrap(), Value::U64(42));
        }
    }
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}
#[test]
fn distinguishes_actual_type_angles_from_comparisons_and_shift() {
    let source = "struct Pair<T,U>{first:T,second:U}enum Option<T>{None,Some(T)}fn keep<T>(value:Option<Pair<T,bool>>)->(Option<Pair<T,bool> >,u64){M::reserve<Option<Pair<T,bool>>>(value)}fn cmp(a:u64,b:u64,c:u64)->bool{a < b > (c)}";
    let out = format(source, 4, false).unwrap();
    assert!(out.contains("struct Pair<T, U> {"), "{out}");
    assert!(out.contains("enum Option<T> {"), "{out}");
    assert!(out.contains("value: Option<Pair<T, bool>>"), "{out}");
    assert!(out.contains("-> (Option<Pair<T, bool> >, u64)"), "{out}");
    assert!(
        out.contains("M::reserve<Option<Pair<T, bool>>>(value)"),
        "{out}"
    );
    assert!(out.contains("a < b > (c)"), "{out}");
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn tuple_formatting_preserves_real_wasm_execution() {
    use natk_core::{Value, compile, execute};
    let source = "fn pair()->(u64,bool){return (42,true);}fn main()->u64{let (x,flag)=pair();if flag{return x;}return 0;}";
    let output = format(source, 4, false).expect("tuple source must format");
    assert!(output.contains("(42, true)"), "{output}");
    assert!(output.contains("let (x, flag) = pair();"), "{output}");
    for s in [source, output.as_str()] {
        assert_eq!(
            execute(&compile(s).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

#[test]
fn named_variants_preserve_real_wasm_execution() {
    use natk_core::{Value, compile, execute};
    let source = "enum Item{Pair{x:u64,y:u64},Empty}fn main()->u64{let v:Item=Item::Pair{y:2,x:40};match v{Item::Pair{x,y:z}=>{return x+z;},Item::Empty=>{return 0;},}}";
    let output = format(source, 4, false).expect("named variant must format");
    for s in [source, output.as_str()] {
        assert_eq!(
            execute(&compile(s).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

#[test]
fn nominal_match_expression_format_preserves_execution_and_early_return() {
    use natk_core::{Value, compile, execute};
    let source = "enum Result{Ok(u64),Err(u64)}fn choose(flag:bool)->Result{if flag{return Ok(42);}return Err(7);}fn main()->u64{let n=match choose(true){Ok(v)=>v,Err(e)=>return e,};return n;}";
    let output = format(source, 4, false).expect("nominal match expression must format");
    for s in [source, output.as_str()] {
        assert_eq!(
            execute(&compile(s).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

#[test]
fn generic_opaque_resource_declarations_preserve_type_keys_and_execution() {
    use natk_core::{Value, compile, execute};
    let source = "resource Handle<T,U>;fn pass(h:Handle<u64,bool>)->Handle<u64,bool>{return h;}fn main()->u64{return 42;}";
    let output = format(source, 4, false).expect("generic resource must format");
    for candidate in [source, output.as_str()] {
        assert_eq!(
            execute(&compile(candidate).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

#[test]
fn concrete_impl_associated_generic_formatter_preserves_execution() {
    use natk_core::{Value, compile, execute};
    let source = "#[copy] struct Toolbox{marker:u64}impl Toolbox{pub fn echo<T>(x:T)->T{return x;}}fn through<M>(x:u64)->u64{return M::echo<u64>(x);}fn main()->u64{return through<Toolbox>(42);}";
    let output = format(source, 4, false).expect("associated impl must format");
    assert!(output.contains("impl Toolbox {"), "{output}");
    assert!(output.contains("M::echo<u64>(x)"), "{output}");
    for candidate in [source, output.as_str()] {
        assert_eq!(
            execute(&compile(candidate).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

#[test]
fn ordinary_static_self_formatting_preserves_checked_execution() {
    use natk_core::{Value, compile, execute};
    let source = "#[copy] struct A{marker:u64}impl A{pub fn new(x:u64)->Self{return Self{marker:x};}pub fn result(x:Self)->u64{return x.marker;}}fn main()->u64{return A::result(A::new(42));}";
    let out = format(source, 4, false).expect("static Self source must format");
    for s in [source, out.as_str()] {
        assert_eq!(
            execute(&compile(s).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn generic_impl_owner_and_method_angles_preserve_checked_execution() {
    use natk_core::{Value, compile, execute};
    let source = "#[copy]struct Box<T>{v:T}impl<U> Box<U>{pub fn new(x:U)->Self{return Self{v:x};}pub fn get(x:Self)->U{return x.v;}pub fn with<V>(x:Self,v:V)->(Self,V){return (x,v);}}fn build<V,P>(x:V)->P{return P::new(x);}fn read<V,P>(x:P)->V{return P::get(x);}fn main()->u64{let b:Box<u64> = build<u64,Box<u64>>(42);return read<u64,Box<u64>>(b);}";
    let out = format(source, 4, false).expect("generic impl formats");
    for s in [source, out.as_str()] {
        assert_eq!(
            execute(&compile(s).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn by_value_receiver_source_formatting_preserves_local_mutability_and_copy() {
    use natk_core::{Value, compile, execute};
    let source = "#[copy]struct A{x:u64}impl A{pub fn add(mut self,v:u64)->Self{self.x=self.x+v;return self;}pub fn get(self)->u64{return self.x;}}fn main()->u64{let a:A=A{x:14};let b=A::add(a,14);return A::get(a)+A::get(b);}";
    let out = format(source, 4, false).expect("receiver source formats");
    for s in [source, out.as_str()] {
        assert_eq!(
            execute(&compile(s).unwrap(), 100_000).unwrap(),
            Value::U64(42)
        );
    }
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn lexical_receiver_dot_formatting_preserves_execution() {
    let source = "#[copy]struct A{x:u64}impl A{fn get(self)->u64{return self.x;}pub fn relay(self)->u64{return self.get();}}fn main()->u64{let a:A=A{x:42};return A::relay(a);}";
    let formatted = format(source, 4, false).expect("lexical receiver source formats");
    let artifact = natk_core::compile(&formatted).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    assert_eq!(
        format(&formatted, 4, false).as_deref(),
        Some(formatted.as_str())
    );
}

#[test]
fn typed_chained_value_receiver_formatting_preserves_actual_execution() {
    let source = "#[copy]struct A{x:u64}impl A{pub fn add(mut self,v:u64)->Self{self.x=self.x+v;return self;}pub fn get(self)->u64{return self.x;}}fn make()->A{return A{x:40};}fn main()->u64{return make().add(2).get();}";
    let formatted = format(source, 4, false).expect("typed receiver source formats");
    assert_eq!(
        natk_core::execute(&natk_core::compile(&formatted).unwrap(), 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    assert_eq!(
        format(&formatted, 4, false).as_deref(),
        Some(formatted.as_str())
    );
}

#[test]
fn field_selector_formatting_preserves_distinct_syntax_without_inventing_owner() {
    let source = "fn main()->u64{slot.init_field(.value,42);return 0;}";
    let formatted = format(source, 4, false).expect("field selector source parses and formats");
    assert!(formatted.contains("init_field(.value, 42)"), "{formatted}");
    assert_eq!(format(&formatted, 4, false).as_deref(), Some(formatted.as_str()));
    assert!(natk_core::compile(&formatted).is_err());
}

#[test]
fn generic_extern_format_keeps_angle_list_attached() {
    let source =
        "resource Handle<T>;#[host(typed_reserve)] extern fn reserve<T>(x:Handle<T>)->Handle<T>;";
    let out = format(source, 4, false).expect("generic host declaration parses");
    assert!(
        out.contains("extern fn reserve<T>(x: Handle<T>) -> Handle<T>;"),
        "{out}"
    );
    assert!(natk_core::parse(&out).is_ok());
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn explicit_region_signature_format_preserves_binder_and_id_marker() {
    let s =
        "fn same<T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}fn elide(x:T @ id)->T @ id{return x;}";
    let out = format(s, 4, false).expect("new signature parses without a physical backend");
    assert!(
        out.contains("fn same<T, 'a>(x: T @ id<'a>) -> T @ id<'a>"),
        "{out}"
    );
    assert!(out.contains("fn elide(x: T @ id) -> T @ id"), "{out}");
    assert!(natk_core::parse(&out).is_ok());
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn nominal_region_format_preserves_manager_binder_and_field_argument() {
    let source = "struct Store<'a>{size:u64}struct Node{value:u64}struct List<'a>{nodes:Store<'a>,head:Node @ id<'a>}fn keep<'a>(x:List<'a>)->List<'a>{return x;}";
    let out = format(source, 4, false).expect("nominal region source parses");
    assert!(out.contains("struct Store<'a>"), "{out}");
    assert!(out.contains("nodes: Store<'a>"), "{out}");
    assert!(out.contains("head: Node @ id<'a>"), "{out}");
    assert!(out.contains("fn keep<'a>(x: List<'a>) -> List<'a>"), "{out}");
    assert!(natk_core::parse(&out).is_ok());
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn nested_region_field_format_keeps_adjacent_angle_closers() {
    let source = "enum Option<T>{None,Some(T)}struct List<'a>{head:Option<(u64 @ id<'a>,Option<u64 @ id<'a>>)>}";
    let out = format(source, 4, false).expect("recursive field source parses");
    assert!(out.contains("head: Option<(u64 @ id<'a>, Option<u64 @ id<'a>>)>"), "{out}");
    assert!(natk_core::parse(&out).is_ok());
    assert_eq!(format(&out, 4, false).as_deref(), Some(out.as_str()));
}

#[test]
fn existential_result_format_preserves_distinct_binders_and_tuple_gap() {
    let source="struct Arena<'a>{size:u64}fn make()->exists<'x,'y>(Arena<'x>,Arena<'y>){return 0;}";
    let out=format(source,4,false).expect("existential result source syntax parses");
    assert!(out.contains("fn make() -> exists<'x, 'y> (Arena<'x>, Arena<'y>)"),"{out}");
    assert!(natk_core::parse(&out).is_ok());
    assert_eq!(format(&out,4,false).as_deref(),Some(out.as_str()));
}

#[test]
fn inline_trait_bound_formatting_preserves_checked_execution() {
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/bounded.nk");
    let output=format(source,4,false).expect("trait source format");
    assert!(output.contains("read<T: Value>"),"{output}");
    assert_eq!(format(&output,4,false).as_deref(),Some(output.as_str()));
    let artifact=natk_core::compile(&output).unwrap();
    assert_eq!(natk_core::execute(&artifact,100_000).unwrap(),natk_core::Value::U64(42));
}

#[test]
fn where_trait_bound_formatting_preserves_inline_and_deferred_proof(){
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/where-bounded.nk");
    let output=format(source,4,false).expect("where trait source format");
    assert!(output.contains("read<T>(x: T) -> u64 where T: Value"),"{output}");
    assert_eq!(format(&output,4,false).as_deref(),Some(output.as_str()));
    let artifact=natk_core::compile(&output).unwrap();assert_eq!(natk_core::execute(&artifact,100_000).unwrap(),natk_core::Value::U64(42));
    let mixed="trait A{}trait B{}fn f<T:A,U>(x:T,y:U)->u64 where U:B{return 42;}fn main()->u64{return 42;}";
    let out=format(mixed,4,false).expect("mixed inline/where bounds");
    assert!(out.contains("f<T: A, U>"),"{out}");assert!(out.contains("where U: B"),"{out}");
    assert_eq!(format(&out,4,false).as_deref(),Some(out.as_str()));
}

#[test]
fn associated_item_formatter_preserves_source_contract_and_execution(){
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/associated-item.nk");
    let out=format(source,4,false).expect("associated type formatting");
    assert!(out.contains("type Item;"),"{out}");
    assert!(out.contains("type Item = u64;"),"{out}");
    assert!(out.contains("Self::Item"),"{out}");
    assert_eq!(format(&out,4,false).as_deref(),Some(out.as_str()));
    assert_eq!(natk_core::execute(&natk_core::compile(&out).unwrap(),100_000).unwrap(),natk_core::Value::U64(42));
}

#[test]
fn bounded_associated_projection_formatter_preserves_actual_execution(){
    let source=include_str!("../../../natk-core/tests/fixtures/trait-foundation/associated-projection.nk");
    let out=format(source,4,false).expect("bounded associated projection formatting");
    assert!(out.contains("read<T: Select>(x: T) -> T::Item"),"{out}");
    assert_eq!(format(&out,4,false).as_deref(),Some(out.as_str()));
    assert_eq!(natk_core::execute(&natk_core::compile(&out).unwrap(),100_000).unwrap(),natk_core::Value::U64(42));
}
