use natk_core::{
    Value, compile, execute_with_input_and_report, execute_with_report, verify_artifact,
};
use wasmparser::{BlockType, Operator, Parser, Payload, ValType};

/// A terminal discriminator sits below a single result block and is never
/// reachable from its scalar computation. Inspect actual published Wasm.
fn protected_arms(bytes: &[u8]) -> Vec<i64> {
    let mut tags = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        let Payload::CodeSectionEntry(b) = p.unwrap() else {
            continue;
        };
        let ops = b
            .get_operators_reader()
            .unwrap()
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        for i in 0..ops.len().saturating_sub(1) {
            let Operator::I64Const {
                value: tag @ (0 | 1),
            } = ops[i]
            else {
                continue;
            };
            if !matches!(
                ops[i + 1],
                Operator::Block {
                    blockty: BlockType::Type(ValType::I64)
                }
            ) {
                continue;
            }
            let mut depth = 1;
            let mut end = None;
            for (j, op) in ops.iter().enumerate().skip(i + 2) {
                match op {
                    Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } => {
                        depth += 1
                    }
                    Operator::End => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                    }
                    Operator::Return => panic!("return before protected scalar result"),
                    _ => {}
                }
            }
            let end = end.expect("protected result missing End");
            match tag {
                0 => assert!(matches!(ops.get(end + 1), Some(Operator::Return))),
                1 => {
                    assert!(matches!(
                        ops.get(end + 1),
                        Some(Operator::Call { function_index: 0 })
                    ));
                    assert!(matches!(ops.get(end + 2), Some(Operator::Return)));
                }
                _ => unreachable!(),
            }
            tags.push(tag);
        }
    }
    tags
}

#[test]
fn terminal_tail_and_branch_tags_are_protected() {
    for (source, tags, pending, expected) in [
        (
            "async fn main()->u64{let n:u64=40;return await test::pending_once(n+2);}",
            vec![1],
            1,
            42,
        ),
        (
            "async fn main()->u64{let mut n:u64=4;if n==4{return await test::pending_once(n+38);}else{return await test::pending_once(n);}}",
            vec![1, 1],
            1,
            42,
        ),
        (
            "async fn main()->u64{let mut n:u64=4;if n==4{return await test::pending_once(n+38);}else{return n+4;}}",
            vec![1, 0],
            1,
            42,
        ),
        (
            "async fn main()->u64{let mut n:u64=4;if n==5{return await test::pending_once(n+38);}else{return n+4;}}",
            vec![1, 0],
            0,
            8,
        ),
        (
            "async fn main()->u64{let mut n:u64=4;let mut answer:u64=0;if n==4{answer=await test::pending_once(n+36);}else{answer=n;}return answer+2;}",
            vec![1, 0],
            1,
            42,
        ),
        (
            "async fn main()->u64{let mut n:u64=4;let mut answer:u64=0;if n==5{answer=await test::pending_once(n+36);}else{answer=n;}return answer+2;}",
            vec![1, 0],
            0,
            6,
        ),
    ] {
        let a = compile(source).unwrap();
        verify_artifact(&a).unwrap();
        assert_eq!(protected_arms(a.wasm()), tags, "{source}");
        let (value, report) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(
            (
                value,
                report.pending,
                report.saved_scalar_lanes,
                report.restored_scalar_lanes
            ),
            (Value::U64(expected), pending, 0, 0)
        );
    }
}

#[test]
fn authorized_input_and_sync_helper_inside_protected_terminal_result() {
    let source = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::release;
fn size()->u64{
    match acquire() {
        Open::Ok(input)=>{let n:u64=length(&input);release(input);return n;},
        Open::Err(e)=>{return e;},
    }
}
async fn main()->u64{
    let mut choice:u64=1;
    if choice==1{return await test::pending_once(size());}
    else{return size();}
}
"#;
    for (src, stages) in [
        (source.to_owned(), 1),
        (source.replace("choice==1", "choice==0"), 0),
    ] {
        let a = compile(&src).unwrap();
        verify_artifact(&a).unwrap();
        assert_eq!(protected_arms(a.wasm()), [1, 0]);
        let (v, r) = execute_with_input_and_report(&a, 100_000, vec![1, 2, 3]).unwrap();
        assert_eq!(
            (v, r.pending, r.saved_scalar_lanes, r.restored_scalar_lanes),
            (Value::U64(3), stages, 0, 0)
        );
    }
}
