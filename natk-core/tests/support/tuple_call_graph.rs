pub fn assert_single_input_byte_path(bytes: &[u8]) {
    use wasmparser::{Parser, Payload, TypeRef};
    let mut imported = 0u32;
    let mut chosen = None;
    let mut entry = None;
    let mut calls = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ImportSection(section) => {
                for item in section.into_imports() {
                    let i = item.unwrap();
                    if matches!(i.ty, TypeRef::Func(_)) {
                        if i.name == "input_byte" || i.name == "byte" {
                            chosen = Some(imported);
                        }
                        imported += 1;
                    }
                }
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        entry = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => calls.push(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .map(|x| x.unwrap())
                    .filter_map(|op| {
                        if let wasmparser::Operator::Call { function_index } = op {
                            Some(function_index)
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => {}
        }
    }
    fn count(n: u32, imported: u32, target: u32, calls: &[Vec<u32>], depth: u32) -> u32 {
        assert!(depth < 32);
        if n < imported {
            return u32::from(n == target);
        }
        calls[(n - imported) as usize]
            .iter()
            .map(|i| count(*i, imported, target, calls, depth + 1))
            .sum()
    }
    assert_eq!(
        count(
            entry.unwrap(),
            imported,
            chosen.expect("real input byte import"),
            &calls,
            0
        ),
        1
    );
}
