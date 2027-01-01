use natk_core::{
    Artifact, Item, STANDARD_MODULES, SourceModule, Span, Token, Value, compile_with_modules,
    execute_with_input, lex, parse,
};

#[path = "support/syntax_oracle.rs"]
mod syntax_oracle;

const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer",
        source: include_str!("../../bootstrap/lexer.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer_input",
        source: include_str!("../../bootstrap/lexer_input.nk"),
    },
    SourceModule {
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
];
fn artifact(source: &str) -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(source, &registry).unwrap()
}
fn run(art: &Artifact, source: &str) -> u64 {
    let Value::U64(value) =
        execute_with_input(art, 500_000_000, source.as_bytes().to_vec()).unwrap()
    else {
        panic!("expected u64")
    };
    value
}

const META: &str = r#"
use std::io::input::Input;use std::io::input::Open;
use std::io::input::acquire;use std::io::input::release;use std::io::input::length;
use bootstrap::lexer::Token;use bootstrap::lexer_input::next;
use bootstrap::module_parser::item;use bootstrap::syntax::Parsed;
fn roll(h:u64,x:u64)->u64{return ((h<<7)|(h>>57))^x;}
fn metadata(input:&Input)->u64 {
    let limit:u64=length(&input);
    let mut at:u64=0;
    let mut h:u64=0;
    while at<limit {
        match next(&input,at) {
            Token::End(p)=>{return h;},
            Token::Identifier(p)=>{},Token::Keyword(p)=>{},Token::Number(p)=>{},
            Token::String(p)=>{},Token::Symbol(p)=>{},Token::Error(p)=>{return 18446744073709551615;},
        }
        match item(&input,at,limit){
            Parsed::Ok(n)=>{
                h=roll(h,n.kind);h=roll(h,n.start);h=roll(h,n.end);
                h=roll(h,n.name_start);h=roll(h,n.name_end);h=roll(h,n.body_start);h=roll(h,n.body_end);
                h=roll(h,n.count);h=roll(h,n.aux);at=n.end;
            },
            Parsed::Err(e)=>{return 18446744073709551615;},
        }
    }
    return h;
}
fn main()->u64 {match acquire(){Open::Ok(input)=>{let result:u64=metadata(&input);release(input);return result;},Open::Err(e)=>{return e;},}}
"#;

fn metadata_oracle(source: &str) -> u64 {
    let module = parse(source).unwrap();
    let tokens = lex(source).unwrap();
    let mut hash = 0u64;
    for entry in module.items {
        let s = entry.span;
        let delim = |from: usize, symbol: &str| -> Span {
            tokens
                .iter()
                .find(|t| {
                    t.span.start >= from
                        && t.span.end <= s.end
                        && matches!(t.value,Token::Symbol(x) if x==symbol)
                })
                .unwrap()
                .span
        };
        let (kind, name, body, count, aux) = match entry.value {
            Item::Function(f) => (
                60,
                (f.name.span.start, f.name.span.end),
                (f.body.span.start, f.body.span.end),
                f.parameters.len(),
                usize::from(f.public)
                    + 2 * usize::from(f.is_async)
                    + 8 * usize::from(!f.type_parameters.is_empty())
                    + 64 * usize::from(region_signature(&f)),
            ),
            Item::Impl(v) => {
                (
                    if v.trait_name.is_some() { 72 } else { 68 },
                    (v.target.span.start, v.target.span.end),
                    (delim(v.target.span.end, "{").end, s.end - 1),
                    v.methods.len() + v.associated_types.len(),
                    8 * usize::from(!v.parameters.is_empty()),
                )
            }
            Item::Trait(v) => {
                (
                    71,
                    (v.name.span.start, v.name.span.end),
                    (delim(v.name.span.end, "{").end, s.end - 1),
                    v.methods.len() + v.associated_types.len(),
                    usize::from(v.public),
                )
            }
            Item::Use(d) => {
                let first = d.path.first().unwrap().span;
                let last = d.path.last().unwrap().span;
                (
                    61,
                    (last.start, last.end),
                    (first.start, last.end),
                    d.path.len(),
                    4 * usize::from(d.alias.is_some()),
                )
            }
            Item::Resource(r) => (
                62,
                (r.name.span.start, r.name.span.end),
                (0, 0),
                0,
                usize::from(r.public) + 8 * usize::from(!r.type_parameters.is_empty()),
            ),
            Item::Host(h) => {
                let open = delim(h.name.span.end, "(");
                let close = delim(open.end, ")");
                (
                    63,
                    (h.name.span.start, h.name.span.end),
                    (open.start, close.end),
                    h.parameters.len(),
                    usize::from(h.public) + 2 * usize::from(h.is_async),
                )
            }
            Item::Enum(e) => (
                64,
                (e.name.span.start, e.name.span.end),
                (delim(e.name.span.end, "{").start, s.end),
                e.variants.len(),
                usize::from(e.public) + 8 * usize::from(!e.type_parameters.is_empty()),
            ),
            Item::Struct(st) => (
                65,
                (st.name.span.start, st.name.span.end),
                (delim(st.name.span.end, "{").start, s.end),
                st.fields.len(),
                usize::from(st.public) + 8 * usize::from(!st.type_parameters.is_empty())
                    + 64 * usize::from(!st.region_parameters.is_empty() || st.fields.iter().any(|f| syntax_oracle::region_type(&f.value.ty.value))),
            ),
            Item::Statement(_) => (66, (0, 0), (s.start, s.end), 0, 0),
        };
        for n in [
            kind, s.start, s.end, name.0, name.1, body.0, body.1, count, aux,
        ] {
            hash = hash.rotate_left(7) ^ n as u64;
        }
    }
    hash
}
fn module_span(p: Span) -> u64 {
    ((p.start as u64) << 32) ^ p.end as u64
}
fn roll(a: u64, b: u64) -> u64 {
    a.rotate_left(7) ^ b
}
fn region_signature(f: &natk_core::Function<'_>) -> bool {
    !f.region_parameters.is_empty()
        || f.result_existential.is_some()
        || f.parameters
            .iter()
            .map(|p| &p.value.ty)
            .chain(f.result.iter())
            .any(|t| syntax_oracle::region_type(&t.value))
}

fn function_hash(
    f: &natk_core::Function<'_>,
    span: Span,
    at: usize,
    tokens: &[natk_core::Spanned<Token<'_>>],
) -> u64 {
    use syntax_oracle::{attrs, block, make, ty};
    let mut prefix = if f.attributes.is_empty() {
        make(40, (at..at).into(), 0, 0, 0, 0)
    } else {
        attrs(&f.attributes)
    };
    if !f.type_parameters.is_empty() || !f.region_parameters.is_empty() {
        let first = tokens
            .iter()
            .find(|t| {
                t.span.start >= f.name.span.end
                    && t.span.end <= span.end
                    && matches!(t.value, Token::Symbol("<"))
            })
            .unwrap()
            .span;
        let last = tokens
            .iter()
            .find(|t| {
                t.span.start >= first.end
                    && t.span.end <= span.end
                    && matches!(t.value, Token::Symbol(">"))
            })
            .unwrap()
            .span;
        let mut binders: Vec<_> = f
            .type_parameters
            .iter()
            .chain(f.region_parameters.iter())
            .collect();
        binders.sort_by_key(|p| p.span.start);
        let digest = binders.into_iter().fold(0, |h, t| {
            let inline = f.type_bounds.iter().find(|bound| {
                bound.value.parameter.span == t.span && bound.span.end <= last.start
            });
            roll(h, module_span(inline.map_or(t.span, |bound| {
                (bound.value.parameter.span.start..bound.value.contract.span.end).into()
            })))
        });
        prefix = roll(
            prefix,
            make(
                26,
                (first.start..last.end).into(),
                f.type_parameters.len() as u64,
                f.region_parameters.len() as u64,
                digest,
                0,
            ),
        );
    }
    // Deferred bounds preserve their actual source location (rather than
    // reconstructing a different inline token sequence for the oracle).
    let mut deferred: Vec<_> = f.type_bounds.iter().filter(|bound| {
        !f.type_parameters.iter().any(|t| t.span == bound.value.parameter.span)
    }).collect();
    if !deferred.is_empty() {
        deferred.sort_by_key(|bound| bound.value.parameter.span.start);
        let first = deferred[0].value.parameter.span.start;
        let where_at = tokens.iter().rev().find(|t| {
            t.span.start >= f.name.span.end && t.span.end <= first
                && matches!(t.value, Token::Ident("where"))
        }).unwrap().span.start;
        let end = deferred.last().unwrap().value.contract.span.end;
        let digest=deferred.iter().fold(0, |h,bound| roll(h,module_span(
            (bound.value.parameter.span.start..bound.value.contract.span.end).into())));
        prefix=roll(prefix,make(26,(where_at..end).into(),deferred.len() as u64,0,digest,0));
    }
    let params = f.parameters.iter().fold(0u64, |h, a| {
        let value = if let Some(mode) = a.value.receiver {
            let mode = if mode == natk_core::ReceiverMode::MutableValue {
                2
            } else {
                1
            };
            make(70, a.span, 0, mode, module_span(a.value.name.span), 0)
        } else {
            ty(&a.value.ty)
        };
        roll(h, roll(module_span(a.value.name.span), value))
    });
    let result_hash = f.result.as_ref().map(|result|{
        let result_hash=ty(result);
        let Some(binder)=&f.result_existential else{return result_hash;};
        let open=tokens.iter().find(|t|t.span.start>=binder.value.marker.span.end&&t.span.end<=binder.span.end&&matches!(t.value,Token::Symbol("<"))).unwrap().span;
        let digest=binder.value.regions.iter().fold(0,|h,r|roll(h,module_span(r.span)));
        let binders=make(26,(open.start..binder.span.end).into(),0,binder.value.regions.len() as u64,digest,0);
        make(28,(binder.span.start..result.span.end).into(),binder.value.regions.len() as u64,0,binders,result_hash)
    }).unwrap_or(0);
    let header = roll(roll(roll(prefix,module_span(f.name.span)),params),result_hash);
    make(
        60,
        span,
        f.parameters.len() as u64,
        u64::from(f.public)
            + 2 * u64::from(f.is_async)
            + 8 * u64::from(!f.type_parameters.is_empty())
            + 64 * u64::from(region_signature(f))
            + 16 * u64::from(
                f.parameters
                    .first()
                    .is_some_and(|p| p.value.receiver.is_some()),
            )
            + 32 * u64::from(
                f.parameters.first().is_some_and(|p| {
                    p.value.receiver == Some(natk_core::ReceiverMode::MutableValue)
                }),
            ),
        header,
        block(&f.body),
    )
}
// Native trait_method wraps a semicolon-terminated header node (63)
// in its own non-callable node (73). The prefix is zero, not the
// ordinary item attribute-group fingerprint.
fn trait_method_hash(method: &natk_core::Spanned<natk_core::TraitMethod<'_>>) -> u64 {
    use syntax_oracle::{make, ty};
    let m = &method.value;
    let params = m.parameters.iter().fold(0u64, |h, p| {
        let value = if let Some(mode) = p.value.receiver {
            let mode = if mode == natk_core::ReceiverMode::MutableValue { 2 } else { 1 };
            make(70, p.span, 0, mode, module_span(p.value.name.span), 0)
        } else {
            ty(&p.value.ty)
        };
        roll(h, roll(module_span(p.value.name.span), value))
    });
    let flags = 16 * u64::from(m.parameters.first().is_some_and(|p| p.value.receiver.is_some()))
        + 32 * u64::from(m.parameters.first().is_some_and(|p|
            p.value.receiver == Some(natk_core::ReceiverMode::MutableValue)));
    let result = m.result.as_ref().map(ty).unwrap_or(0);
    let header = roll(roll(roll(0, module_span(m.name.span)), params), result);
    let count = m.parameters.len() as u64;
    let host = make(63, method.span, count, flags, header, 0);
    make(73, method.span, count, flags, host, 0)
}

fn structural_oracle(source: &str) -> u64 {
    use syntax_oracle::{attrs, make, stmt, ty};
    let mut hash = 0u64;
    let mut at = 0;
    let tokens = lex(source).unwrap();
    for entry in parse(source).unwrap().items {
        let p = entry.span;
        let empty_attrs = make(40, (at..at).into(), 0, 0, 0, 0);
        let attr_hash = |a: &[natk_core::Spanned<natk_core::Attribute<'_>>]| {
            if a.is_empty() { empty_attrs } else { attrs(a) }
        };
        let item_hash = match entry.value {
            Item::Use(d) => {
                let path = d
                    .path
                    .iter()
                    .fold(0u64, |h, p| roll(h, module_span(p.span)));
                let alias = d.alias.as_ref().map(|p| module_span(p.span)).unwrap_or(0);
                make(
                    61,
                    p,
                    d.path.len() as u64,
                    4 * u64::from(d.alias.is_some()),
                    path,
                    alias,
                )
            }
            Item::Resource(r) => {
                let mut generic_hash = 0;
                if !r.type_parameters.is_empty() {
                    let first = tokens
                        .iter()
                        .find(|t| {
                            t.span.start >= r.name.span.end
                                && t.span.end <= p.end
                                && matches!(t.value, Token::Symbol("<"))
                        })
                        .unwrap()
                        .span;
                    let last = tokens
                        .iter()
                        .find(|t| {
                            t.span.start >= first.end
                                && t.span.end <= p.end
                                && matches!(t.value, Token::Symbol(">"))
                        })
                        .unwrap()
                        .span;
                    let digest = r
                        .type_parameters
                        .iter()
                        .fold(0, |h, t| roll(h, module_span(t.span)));
                    generic_hash = make(
                        26,
                        (first.start..last.end).into(),
                        r.type_parameters.len() as u64,
                        0,
                        digest,
                        0,
                    );
                }
                make(
                    62,
                    p,
                    0,
                    u64::from(r.public) + 8 * u64::from(!r.type_parameters.is_empty()),
                    module_span(r.name.span),
                    generic_hash,
                )
            }
            Item::Function(f) => function_hash(&f, p, at, &tokens),
            Item::Trait(v) => {
                let mut members: Vec<_> = v.methods.iter().map(|m| (m.span.start, trait_method_hash(m))).collect();
                members.extend(v.associated_types.iter().map(|m| (m.span.start,
                    make(74, m.span, 0, 0, module_span(m.value.name.span), 0))));
                members.sort_by_key(|m| m.0);
                let digest = members.into_iter().fold(0u64, |h,(_, m)| roll(h,m));
                make(71, p, (v.methods.len()+v.associated_types.len()) as u64, u64::from(v.public), module_span(v.name.span), digest)
            }
            Item::Impl(v) => {
                let mut method_at = tokens
                    .iter()
                    .find(|t| {
                        t.span.start >= v.target.span.end
                            && t.span.end <= p.end
                            && matches!(t.value, Token::Symbol("{"))
                    })
                    .unwrap()
                    .span
                    .end;
                let mut members: Vec<_> = v.methods.iter().map(|m| (m.span.start, Some(m), None)).collect();
                members.extend(v.associated_types.iter().map(|m| (m.span.start, None, Some(m))));
                members.sort_by_key(|m| m.0);
                let mut digest = 0;
                for (_, method, ty_def) in members {
                    if let Some(m) = method {
                        digest = roll(digest, function_hash(&m.value, m.span, method_at, &tokens));
                        method_at = m.span.end;
                    } else if let Some(d) = ty_def {
                        digest = roll(digest,make(75,d.span,0,0,module_span(d.value.name.span),ty(&d.value.ty)));
                        method_at = d.span.end;
                    }
                }
                let mut head = module_span(v.target.span);
                let mut flags = 0;
                if !v.parameters.is_empty() {
                    flags = 8;
                    let open = tokens
                        .iter()
                        .find(|t| {
                            t.span.start >= v.keyword.span.end
                                && matches!(t.value, Token::Symbol("<"))
                        })
                        .unwrap()
                        .span;
                    let close = tokens
                        .iter()
                        .find(|t| {
                            t.span.start >= v.parameters.last().unwrap().span.end
                                && matches!(t.value, Token::Symbol(">"))
                        })
                        .unwrap()
                        .span;
                    let binder_hash = v.parameters.iter().fold(0, |h, b| {
                        roll(
                            h,
                            make(
                                69,
                                b.span,
                                0,
                                u64::from(b.value.bound.is_some()),
                                module_span(b.value.name.span),
                                b.value
                                    .bound
                                    .as_ref()
                                    .map(|v| module_span(v.span))
                                    .unwrap_or(0),
                            ),
                        )
                    });
                    let params_hash = make(
                        26,
                        (open.start..close.end).into(),
                        v.parameters.len() as u64,
                        0,
                        binder_hash,
                        0,
                    );
                    let close = tokens
                        .iter()
                        .find(|t| {
                            t.span.start >= v.arguments.last().unwrap().span.end
                                && matches!(t.value, Token::Symbol(">"))
                        })
                        .unwrap()
                        .span;
                    let target = natk_core::Spanned {
                        value: natk_core::Type::Applied {
                            name: v.target.clone(),
                            arguments: v.arguments.clone(),
                        },
                        span: (v.target.span.start..close.end).into(),
                    };
                    head = roll(roll(head, params_hash), ty(&target));
                }
                let kind = if let Some(trait_name) = &v.trait_name {
                    assert!(v.parameters.is_empty() && v.arguments.is_empty(),
                        "Native trait implementations currently require concrete nominal targets");
                    head = roll(module_span(trait_name.span), head);
                    72
                } else {
                    68
                };
                make(kind, p, (v.methods.len()+v.associated_types.len()) as u64, flags, head, digest)
            }
            Item::Host(f) => {
                let params = f.parameters.iter().fold(0u64, |h, a| {
                    roll(h, roll(module_span(a.value.name.span), ty(&a.value.ty)))
                });
                let header = roll(
                    roll(
                        roll(attr_hash(&f.attributes), module_span(f.name.span)),
                        params,
                    ),
                    f.result.as_ref().map(ty).unwrap_or(0),
                );
                make(
                    63,
                    p,
                    f.parameters.len() as u64,
                    u64::from(f.public) + 2 * u64::from(f.is_async),
                    header,
                    0,
                )
            }
            Item::Struct(v) => {
                let children = v.fields.iter().fold(0u64, |h, a| {
                    roll(
                        h,
                        roll(
                            roll(module_span(a.value.name.span), u64::from(a.value.public)),
                            ty(&a.value.ty),
                        ),
                    )
                });
                let mut prefix = attr_hash(&v.attributes);
                if !v.type_parameters.is_empty() || !v.region_parameters.is_empty() {
                    let first = tokens.iter().find(|t| t.span.start >= v.name.span.end && t.span.end <= p.end && matches!(t.value,Token::Symbol("<"))).unwrap().span;
                    let last = tokens.iter().find(|t| t.span.start >= first.end && t.span.end <= p.end && matches!(t.value,Token::Symbol(">"))).unwrap().span;
                    let mut binders: Vec<_> = v.type_parameters.iter().chain(v.region_parameters.iter()).collect();
                    binders.sort_by_key(|b| b.span.start);
                    let digest = binders.into_iter().fold(0, |h,b| roll(h,module_span(b.span)));
                    prefix = roll(prefix,make(26,(first.start..last.end).into(),v.type_parameters.len() as u64,v.region_parameters.len() as u64,digest,0));
                }
                make(
                    65,
                    p,
                    v.fields.len() as u64,
                    u64::from(v.public) + 8 * u64::from(!v.type_parameters.is_empty())
                    + 64 * u64::from(!v.region_parameters.is_empty() || v.fields.iter().any(|f| syntax_oracle::region_type(&f.value.ty.value))),
                    roll(prefix, module_span(v.name.span)),
                    children,
                )
            }
            Item::Enum(v) => {
                let children = v.variants.iter().fold(0u64, |h, a| {
                    let head = roll(module_span(a.value.name.span), 0);
                    roll(
                        h,
                        if a.value.named_fields.is_empty() {
                            a.value
                                .payload
                                .as_ref()
                                .map(|t| roll(head, ty(t)))
                                .unwrap_or(head)
                        } else {
                            let fields = a.value.named_fields.iter().fold(0u64, |h, f| {
                                roll(h, roll(module_span(f.value.name.span), ty(&f.value.ty)))
                            });
                            roll(head, roll(256, fields))
                        },
                    )
                });
                make(
                    64,
                    p,
                    v.variants.len() as u64,
                    u64::from(v.public),
                    roll(attr_hash(&v.attributes), module_span(v.name.span)),
                    children,
                )
            }
            Item::Statement(s) => make(
                66,
                p,
                0,
                0,
                stmt(&natk_core::Spanned { value: s, span: p }),
                0,
            ),
        };
        hash = roll(hash, item_hash);
        at = p.end;
    }
    hash
}
#[test]
fn module_items_match_stage0_kind_exact_ranges_and_counts() {
    let art = artifact(META);
    let source = r#"
    // leading trivia
    use bootstrap::syntax::SyntaxNode as Node;
    pub resource Input;
    pub resource Handle<T, U>;
    #[host(input)] pub extern async fn read(s:&mut Input,offset:u64,)->u64;
    #[copy] pub struct 構造 { pub a:u64, b:frozen Value, }
    pub enum Option {Some(Value), None,}
    #[copy] async fn f(s:&Input)->u64 {if true {return 1;} else {return s.length;}}
    fn empty(){}
    impl 構造 { pub fn echo<T>(x:T)->T{return x;} }
    impl<T,M:Memory> List<T,M>{pub fn result<U>(x:Self,y:U)->T{return x.value;}}
    let a:u64=1+2;
    // trailing trivia
    "#;
    assert_eq!(run(&art, source), metadata_oracle(source));
    assert_eq!(
        run(&art, "use a::b; use a::c as q;"),
        metadata_oracle("use a::b; use a::c as q;")
    );
}
#[test]
fn native_concrete_trait_declaration_and_impl_match_stage0_oracles() {
    let source = r#"
    trait Error {}
    pub trait Value {
        fn value(x:Self)->u64;
        fn enabled(self)->bool;
        fn increment(mut self)->Self;
        fn sink(x:Self,flag:bool,);
    }
    #[copy]struct Counter{count:u64}
    impl Value for Counter {
        fn value(x:Self)->u64{return x.count;}
        fn enabled(self)->bool{return self.count>0;}
        fn increment(mut self)->Self{self.count=self.count+1;return self;}
        fn sink(x:Self,flag:bool,){return;}
    }
    impl Error for Counter{}
    "#;
    let meta = artifact(META);
    let structural = artifact(include_str!("../../examples/codes/bootstrap-module-file.nk"));
    assert_eq!(run(&meta, source), metadata_oracle(source));
    assert_eq!(run(&structural, source), structural_oracle(source));
}

#[test]
fn native_associated_type_members_match_stage0_oracles() {
    let source = r#"
    trait A { fn read(x:Self)->Self::Item; type Item; type Pair; fn pair(x:Self,y:Self::Item)->(Self::Pair,u64); }
    #[copy]struct Counter{count:u64}
    impl A for Counter { type Pair=u64; fn read(x:Self)->u64{return x.count;} type Item=u64; fn pair(x:Self,y:u64)->(u64,u64){return(x.count,y);} }
    "#;
    let meta = artifact(META);
    let structural = artifact(include_str!("../../examples/codes/bootstrap-module-file.nk"));
    assert_eq!(run(&meta, source), metadata_oracle(source));
    assert_eq!(run(&structural, source), structural_oracle(source));
}
#[test]
fn native_bounded_projection_header_matches_stage0_oracles() {
    let source = r#"
    trait A { type Item; fn pair(x:Self,y:Self::Item)->(Self::Item,u64); }
    fn pair<T:A>(x:T,y:T::Item)->(T::Item,u64) { return T::pair(x,y); }
    fn relay<U>(x:U,y:U::Item)->(U::Item,u64) where U:A { return pair<U>(x,y); }
    "#;
    let meta = artifact(META);
    let structural = artifact(include_str!("../../examples/codes/bootstrap-module-file.nk"));
    assert_eq!(run(&meta, source), metadata_oracle(source));
    assert_eq!(run(&structural, source), structural_oracle(source));
}
#[test]
fn module_parser_accepts_actual_bootstrap_files_and_rejects_malformed() {
    let art = artifact(include_str!(
        "../../examples/codes/bootstrap-module-file.nk"
    ));
    for source in [
        "",
        "// comment only\n",
        include_str!("../../bootstrap/lexer.nk"),
        include_str!("../../bootstrap/lexer_input.nk"),
        include_str!("../../bootstrap/parser.nk"),
        include_str!("../../bootstrap/syntax.nk"),
        include_str!("../../bootstrap/module_parser.nk"),
        include_str!("../../examples/codes/bootstrap-module-file.nk"),
        "fn foo(x:u64)->u64 {x+1}",
        "trait A{}trait B{}fn foo<T:A,U>(x:T,y:U)->u64 where U:B{return 42;}",
        "trait A{}fn foo<T>(x:T) where T:A{return;}",
        "trait A{}fn foo<T>(where:T)->T where T:A{return where;}",
        "struct where{v:u64}fn where(x:where)->where{return x;}",
        "fn same<'a>(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}",
        "fn same<T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}fn elide(x:Counter @ id)->Counter @ id{return x;}",
        "struct Store<'a>{size:u64}struct Node{value:u64}struct List<'a>{nodes:Store<'a>,head:Node @ id<'a>}fn keep<'a>(x:List<'a>)->List<'a>{return x;}",
        "impl A { pub fn echo<T>(x:T)->T{return x;} fn next<T,U>(x:T,y:U)->T{return x;} }",
        "impl A{}",
        "impl A{pub fn read(self)->u64{return self.x;}pub fn mutate(mut self,v:u64)->Self{self.x=v;return self;}}",
        "impl<T> A<T>{pub fn value<U>(x:Self,y:U)->(T,U){return (x.v,y);}}",
        "impl<T,M:Memory,> List<T,M,>{fn empty()->Self{return Self{value:42};}}",
        "pub resource Handle<T, U,>; resource Different<B>;",
        "#[copy] struct Empty{} enum E{} extern fn f();",
        "enum Ends{Empty,NonEmpty{head:u64,tail:bool,}} fn make()->Ends{return Ends::NonEmpty{tail:true,head:42};}",
    ] {
        parse(source).unwrap();
        let a = run(&art, source);
        assert_ne!(
            a,
            u64::MAX,
            "module rejected: {}",
            &source[..source.len().min(100)]
        );
        assert_eq!(run(&art, source), a);
        assert_eq!(
            a,
            structural_oracle(source),
            "structural AST differential: {}",
            &source[..source.len().min(60)]
        );
    }
    for source in [
        "impl A{extern fn f();}",
        "pub impl A{}",
        "fn f(self){}",
        "impl A{fn f(a:u64,self){}}",
        "impl A<B>{}",
        "use a;",
        "use a::;",
        "use a::b as;",
        "struct S{x:}",
        "enum E{X()}",
        "fn f(x:u64,,){}",
        "fn f<T>(x:T) where T:A,{}",
        "fn f<T>(x:T) where T:A+B{}",
        "fn f<T>(x:T) where T:{}",
        "fn f()->{}",
        "fn f(){",
        "pub resource R",
        "#[copy] resource R;",
        "extern fn x() {}",
        "async extern fn q();",
        "fn f(){let x=;}",
        "x +",
    ] {
        assert!(parse(source).is_err(), "stage0 accepted {source}");
        assert_eq!(run(&art, source), u64::MAX, "module accepted {source}");
    }
}

#[test]
fn actual_native_explicit_region_signature_syntax() {
    let art = artifact(META);
    for source in [
        "fn choose<'a>(a:Counter @ id<'a>,b:Counter @ id<'a>,left:bool)->Counter @ id<'a>{if left{return a;}return b;}",
        "fn same(x:Counter @ id)->Counter @ id{return x;}",
        "fn same<T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}",
        "struct Store<'a>{size:u64}struct Node{value:u64}struct List<'a>{nodes:Store<'a>,head:Node @ id<'a>}fn keep<'a>(x:List<'a>)->List<'a>{return x;}",
        "enum Option<T>{None,Some(T)}struct Store<'a>{size:u64}struct List<'a>{node:Option<(u64 @ id<'a>,Option<Store<'a>>)>}",
        "struct Bare{head:Option<u64 @ id<'a>>}",
        "fn nested(x:Option<u64 @ id<'a>>)->Option<u64 @ id<'a>>{return x;}",
        "struct Arena<'r>{size:u64}fn make()->exists<'x,'y> (Arena<'x>,Arena<'y>){return 0;}",
        "struct exists<'a>{size:u64}fn keep<'a>(x:exists<'a>)->exists<'a>{return x;}",
    ] {
        assert_eq!(
            run(&art, source),
            metadata_oracle(source),
            "native actual parser metadata differs {source}"
        );
    }
    for source in [
        "fn f<'>(x:Counter @ id)->Counter @ id{return x;}",
        "fn f<'a>(x:Counter @ id<a>)->Counter @ id{return x;}",
        "fn f<'a>(x:Counter @ id<'a,'b>)->Counter @ id{return x;}",
        "fn f(x:Counter @ token)->Counter @ id{return x;}",
        "fn f(x:Counter @ id @ id)->Counter @ id{return x;}",
        "fn f(x:u64)->u64{return x @ token;}",
        "extern fn make()->exists<'a> Arena<'a>;",
        "fn bad(x:exists<'a> Arena<'a>)->u64{return 0;}",
        "struct Bad<'a>{value:exists<'a> Arena<'a>}",
        "fn bad()->exists<T> Arena<'a>{return 0;}",
        "fn bad()->exists<> Arena<'a>{return 0;}",
    ] {
        assert_eq!(
            run(&art, source),
            u64::MAX,
            "native accepted malformed or unapproved syntax {source}"
        );
    }
}
