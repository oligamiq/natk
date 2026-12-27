use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_input_and_storage,
};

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
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
];

fn driver(parser: &str) -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let source = r#"
use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;use std::io::input::length;
use bootstrap::syntax::attributes;use bootstrap::syntax::Parsed;
use bootstrap::semantic::bundle_effect_requirements;
fn inspect(input:&Input)->u64{
    let limit:u64=length(&input);
    match attributes(&input,0,limit){
        Parsed::Ok(a)=>{
            let r=bundle_effect_requirements(&input,a);
            return (r.code<<56)|(r.start<<36)|(r.end<<18)|r.value;
        },
        Parsed::Err(e)=>{return (255<<56)|(e.start<<36)|(e.end<<18);},
    }
}
fn main()->u64{match acquire(){Open::Ok(input)=>{let result:u64=inspect(&input);release(input);return result;},Open::Err(e)=>{return 18446744073709551615;},}}
"#.replace("bundle_effect_requirements", parser);
    compile_with_modules(&source, &registry).unwrap()
}

fn read(art: &Artifact, src: &str) -> u64 {
    let Value::U64(n) =
        execute_with_input_and_storage(art, 100_000_000, src.as_bytes().to_vec(), 1024).unwrap()
    else {
        panic!("expected packed requirement result");
    };
    n
}

#[test]
fn exact_effect_property_bits_and_aliases() {
    let art = driver("bundle_effect_requirements");
    let cases = [
        ("computation", 1),
        ("branch", 2),
        ("no_alloc", 4),
        ("allocation", 4),
        ("no_suspend", 8),
        ("async_suspend", 8),
        ("async_save", 16),
        ("async_restore", 32),
        ("async_state_transition", 64),
        ("memory", 128),
        ("memory_read", 256),
        ("memory_write", 512),
        ("dynamic_dispatch", 1024),
        ("guest_memory", 2048),
        ("guest_memory_growth", 4096),
        ("guest_alloc", 8192),
        ("guest_dynamic_alloc", 8192),
        ("guest_memory_read", 16384),
        ("guest_memory_write", 32768),
        ("guest_global_read", 65536),
        ("guest_global_write", 131072),
    ];
    for (property, expected) in cases {
        let source = format!("#[require({property})] fn main()->u64{{1}}");
        assert_eq!(read(&art, &source), expected, "{property}");
    }
    let all = cases.map(|(name, _)| name).join(",");
    let source = format!(
        "#[require({all})] #[require_eliminated(no_alloc,branch,async_save)] fn main()->u64{{1}}"
    );
    assert_eq!(read(&art, &source), (1 << 18) - 1);
}

#[test]
fn old_masks_and_precise_hard_syntax_are_preserved() {
    let detailed = driver("bundle_effect_requirements");
    let bundle = driver("bundle_require_attributes");
    let direct = driver("require_attributes");
    let ordinary = "#[require(no_alloc,no_suspend,async_state_transition,guest_global_read)] fn main()->u64{1}";
    assert_eq!(read(&direct, ordinary), 0);
    assert_eq!(read(&bundle, ordinary), 0);
    assert_eq!(read(&detailed, ordinary), 4 | 8 | 64 | 65536);
    let operations =
        "#[require(computation)] #[require_eliminated(branch,no_suspend)] fn main()->u64{1}";
    assert_eq!(read(&bundle, operations), 3);
    assert_eq!(read(&detailed, operations), 3 | 8);
    let invalid = [
        ("#[expect(no_alloc)]", "expect"),
        ("#[expect_eliminated(branch)]", "expect_eliminated"),
        ("#[require(no_suspend,unknown)]", "unknown"),
        (
            "#[require(guest_memory_growth_more)]",
            "guest_memory_growth_more",
        ),
        (
            "#[require(async_state_transition_more)]",
            "async_state_transition_more",
        ),
        ("#[require()]", "require"),
    ];
    for (source, bad) in invalid {
        let start = source.find(bad).unwrap() as u64;
        let end = start + bad.len() as u64;
        assert_eq!(
            read(&detailed, source),
            (2 << 56) | (start << 36) | (end << 18),
            "{source}"
        );
    }
}
