use natk_core::{
    BinaryOp, Expr, Item, STANDARD_MODULES, SourceModule, Spanned, Statement, UnaryOp, Value,
    compile_with_modules, execute_with_input, parse,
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
];
fn artifact() -> natk_core::Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-parser-file.nk"),
        &registry,
    )
    .unwrap()
}
fn sym(s: &str) -> u64 {
    let mut n = 0;
    for (i, &b) in s.as_bytes().iter().enumerate() {
        n |= u64::from(b) << (8 * i);
    }
    n
}
fn seal(kind: u64, op: u64, start: usize, end: usize, arity: u64, left: u64, right: u64) -> u64 {
    (kind << 56)
        ^ (op << 40)
        ^ ((start as u64) << 20)
        ^ end as u64
        ^ (arity << 8)
        ^ left.rotate_left(13)
        ^ right.rotate_left(31)
}
fn leaf(kind: u64, start: usize, end: usize) -> u64 {
    seal(kind, 0, start, end, 0, 0, 0)
}
fn ast(e: &Spanned<Expr<'_>>) -> u64 {
    let start = e.span.start;
    let end = e.span.end;
    let (kind, op, n, l, r) = match &e.value {
        Expr::Number(_) => (1, 0, 0, 0, 0),
        Expr::StringLiteral(_) => (2, 0, 0, 0, 0),
        Expr::Name(_) => (3, 0, 0, 0, 0),
        Expr::Bool(v) => (4, u64::from(*v), 0, 0, 0),
        Expr::Path { namespace, name } => (
            5,
            0,
            2,
            leaf(3, start, start + namespace.len()),
            leaf(3, name.span.start, name.span.end),
        ),
        Expr::Group(x) => (6, 0, 1, ast(x), 0),
        Expr::Unary { op, operand } => (
            7,
            match op {
                UnaryOp::Await => 1001,
                UnaryOp::Frozen => 1002,
                UnaryOp::RefMut => 1003,
                UnaryOp::Neg => 45,
                UnaryOp::Not => 33,
                UnaryOp::BitNot => 126,
                UnaryOp::Ref => 38,
            },
            1,
            ast(operand),
            0,
        ),
        Expr::Binary { op, lhs, rhs } => (
            8,
            sym(match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Rem => "%",
                BinaryOp::Shl => "<<",
                BinaryOp::Shr => ">>",
                BinaryOp::Lt => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Ge => ">=",
                BinaryOp::Eq => "==",
                BinaryOp::Ne => "!=",
                BinaryOp::BitAnd => "&",
                BinaryOp::BitOr => "|",
                BinaryOp::BitXor => "^",
                BinaryOp::And => "&&",
                BinaryOp::Or => "||",
            }),
            2,
            ast(lhs),
            ast(rhs),
        ),
        Expr::Call { callee, arguments } => (
            9,
            0,
            arguments.len() as u64,
            ast(callee),
            arguments
                .iter()
                .fold(0u64, |h, v| h.rotate_left(7) ^ ast(v)),
        ),
        Expr::Index { value, index } => (10, 0, 2, ast(value), ast(index)),
        Expr::Member { value, name } => (
            11,
            0,
            2,
            ast(value),
            leaf(3, name.span.start, name.span.end),
        ),
        Expr::Try(x) => (12, 0, 1, ast(x), 0),
        Expr::StructLiteral { name, fields } => (
            13,
            0,
            fields.len() as u64,
            leaf(3, name.span.start, name.span.end),
            fields.iter().fold(0u64, |h, (n, v)| {
                h.rotate_left(7) ^ leaf(3, n.span.start, n.span.end) ^ ast(v).rotate_left(17)
            }),
        ),
    };
    seal(kind, op, start, end, n, l, r)
}
#[test]
fn natk_pratt_parser_matches_stage0_expression_ast_shapes() {
    let art = artifact();
    for source in [
        "1+2*3",
        "a-b-c",
        "(a+b)*c",
        "true && false || true",
        "~a>>3",
        "a<<b+c",
        "a!=b && c<=d",
        "-x*y",
        "R::Ok(a)",
        "foo(1,2+3,).bar[0]?",
        "await send(&mut s)",
        "frozen a",
        "Pair{y:2+3,x:1}.x",
        "日本語+αβ",
        "\"竹\"",
        "f()",
    ] {
        let text = format!("{source};");
        let parsed = parse(&text).unwrap();
        let Item::Statement(Statement::Expr(expr)) = &parsed.items[0].value else {
            panic!("stage0 expression");
        };
        let expected = ast(expr);
        assert_eq!(
            execute_with_input(&art, 50_000_000, source.as_bytes().to_vec()).unwrap(),
            Value::U64(expected),
            "{source}"
        );
    }
}
#[test]
fn malformed_expression_returns_source_error_not_success() {
    let art = artifact();
    for source in [
        "1+", "(2*3", "f(1,,2)", "x[ ]", "Pair{x:}", "a b", "x.", "R::",
    ] {
        assert_eq!(
            execute_with_input(&art, 1_000_000, source.as_bytes().to_vec()).unwrap(),
            Value::U64(u64::MAX),
            "{source}"
        );
    }
}
#[test]
fn actual_child_span_can_be_revisited_without_a_copied_source_tree() {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let source = r#"
use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;
use bootstrap::parser::Parse;use bootstrap::parser::parse_whole;use bootstrap::parser::expression;
fn child(input:&Input)->u64{
    match parse_whole(&input){
        Parse::Ok(n)=>{
            if n.kind!=8||n.op!=43||n.left_start!=0||n.left_end!=1||n.right_start!=4||n.right_end!=9{return 0;}
            match expression(&input,n.right_start,1,n.right_end){Parse::Ok(r)=>{return r.hash;},Parse::Err(e)=>{return 0;},}
        },
        Parse::Err(e)=>{return 0;},
    }
}
fn main()->u64{match acquire(){Open::Ok(input)=>{let result:u64=child(&input);release(input);return result;},Open::Err(e)=>{return 0;},}}
"#;
    let artifact = compile_with_modules(source, &registry).unwrap();
    let parsed = parse("a + b * c;").unwrap();
    let Item::Statement(Statement::Expr(expr)) = &parsed.items[0].value else {
        panic!()
    };
    let Expr::Binary { rhs, .. } = &expr.value else {
        panic!()
    };
    assert_eq!(
        execute_with_input(&artifact, 10_000_000, b"a + b * c".to_vec()).unwrap(),
        Value::U64(ast(rhs))
    );
}
