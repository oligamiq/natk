use natk_core::{
    OptimizationStatus, Phase, Value, compile, execute_with_input, execute_with_storage,
};
use wasmparser::{Operator, Parser, Payload};

#[test]
fn input_backing_has_no_semantic_allocation_or_async_continuation() {
    let source = include_str!("../../examples/codes/input-checksum.nk")
        .replace("fn sum(", "#[require(no_alloc,no_suspend,async_suspend,async_save,async_restore,async_state_transition)] fn sum(")
        .replace("#[require_eliminated(guest_memory,guest_alloc)]", "#[require(no_alloc,no_suspend)]");
    let artifact = compile(&source).unwrap();
    assert_eq!(
        execute_with_input(&artifact, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(294)
    );
    assert_eq!(artifact.optimization_report().len(), 8);
    for proof in artifact.optimization_report() {
        assert_eq!(proof.status, OptimizationStatus::Verified);
        assert!(proof.module_wide_proof);
        assert!(!proof.byte_ranges.is_empty());
        assert!(
            proof
                .byte_ranges
                .iter()
                .all(|r| r.start < r.end && r.end <= artifact.wasm().len())
        );
    }
}
#[test]
fn storage_scope_no_allocation_proof_is_transitive_and_local() {
    let source = include_str!("../../examples/codes/storage.nk")
        .replace("fn fill(", "#[require(no_alloc,no_suspend,async_suspend,async_save,async_restore,async_state_transition)] fn fill(")
        .replace("let result:u64=fill(&mut owner);", "#[require(no_alloc)] let result:u64=fill(&mut owner);")
        .replace("fn settle(p:Provider)", "#[require(no_alloc,no_suspend)] fn settle(p:Provider)")
        .replace("#[require_eliminated(guest_memory,guest_alloc)]", "#[require(no_suspend,async_save,async_restore)] #[expect(no_alloc)]");
    let artifact = compile(&source).unwrap();
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 3).unwrap(),
        Value::U64(33)
    );
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 2).unwrap(),
        Value::U64(1001)
    );
    let report = artifact.optimization_report();
    for proof in report.iter().filter(|p| p.property == "no_alloc") {
        if proof.function == "main" {
            assert_eq!(proof.status, OptimizationStatus::Retained);
            assert!(!proof.module_wide_proof);
            assert!(proof.witness.as_deref().unwrap().contains("block_alloc"));
        } else {
            assert_eq!(proof.status, OptimizationStatus::Verified);
            assert!(
                !proof.module_wide_proof,
                "allocation elsewhere must not claim module-wide absence"
            );
        }
    }
    assert_eq!(
        report.iter().filter(|p| p.property == "no_alloc").count(),
        4
    );
    assert!(
        report
            .iter()
            .filter(|p| p.property != "no_alloc")
            .all(|p| p.status == OptimizationStatus::Verified && p.module_wide_proof)
    );
    let bad = source.replace("expect(no_alloc)", "require(no_alloc)");
    let diagnostic = compile(&bad).unwrap_err().remove(0);
    assert_eq!(diagnostic.phase, Phase::Verify);
    assert!(diagnostic.message.contains("retained"));
    assert!(diagnostic.message.contains("block_alloc"));
    assert_eq!(
        &bad[diagnostic.span.start as usize..diagnostic.span.end as usize],
        "no_alloc"
    );
}
#[test]
fn final_call_graph_witness_identifies_indirect_source_allocation() {
    let source = include_str!("../../examples/codes/storage.nk")
        .replace(
            "fn work(p:&Provider)->u64 {",
            "fn allocate_leaf(p:&Provider)->u64 {",
        )
        .replace(
            "fn settle(p:Provider)",
            "fn work(p:&Provider)->u64{return allocate_leaf(&p);}\nfn settle(p:Provider)",
        )
        .replace(
            "#[require_eliminated(guest_memory,guest_alloc)]",
            "#[expect(no_alloc)]",
        );
    let artifact = compile(&source).unwrap();
    let evidence = &artifact.optimization_report()[0];
    assert_eq!(evidence.status, OptimizationStatus::Retained);
    assert!(evidence.witness.as_deref().unwrap().contains("block_alloc"));
    let mut import_index = 0;
    let mut block_alloc = None;
    let mut direct_call = None;
    for payload in Parser::new(0).parse_all(artifact.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(s) => {
                for item in s.into_imports() {
                    let item = item.unwrap();
                    if item.module == "natk.storage.v1" && item.name == "block_alloc" {
                        block_alloc = Some(import_index);
                    }
                    import_index += 1;
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut reader = body.get_operators_reader().unwrap();
                while !reader.eof() {
                    let start = reader.original_position();
                    if let Operator::Call { function_index } = reader.read().unwrap()
                        && Some(function_index) == block_alloc
                    {
                        direct_call = Some(start..reader.original_position());
                    }
                }
            }
            _ => {}
        }
    }
    let leaf = direct_call.unwrap();
    assert!(
        evidence
            .byte_ranges
            .iter()
            .any(|r| r.start <= leaf.start && r.end >= leaf.end),
        "final evidence does not include transitive allocation call: {evidence:?}"
    );
}
