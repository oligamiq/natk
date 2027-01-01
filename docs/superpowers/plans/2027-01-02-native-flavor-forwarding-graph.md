# Native Flavor Forwarding Graph Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax.

**Goal:** Stop repeated native re-analysis of already checked forwarding declarations.
**Architecture:** Temporary bounded graph rows after existing signature records, exact same typed checker and closed host leaves; erase scratch and fall back to prior checked traversal if capacity refuses.
**Tech Stack:** Natk bootstrap, actual Native Wasm + Node backing, unchanged Rust compiler.
**Spec:** docs/superpowers/specs/2027-01-02-native-flavor-forwarding-graph.md

## Global Constraints
No new public syntax, ABI, proof relation, external trust, or saved summaries. Preserve existing signature-table capacity behavior, indexes, diagnostic and cost policy. One existing build target.

## Review Focus
Reverse ordered chain and shared base; cycle and unproved/missing base; changed actual dependency and distinct selected cost/alias; exact tight scratch capacity fallback + original table restored; prior ordinary/host/private/region/trait/Web output.

## Task 1
- [x] Create tools/test_native_flavor_graph.mjs: actual 4,8,16 forward/reverse semantically equal chains, all 42; 16 reverse compiler host calls and input-byte reads <=125% forward (original exceeds both), runtime physical host calls and Wasm size preserved. Negative changed body, cycle, missing certificate and actual linked alias. Test favorable/unfavorable cost separately.
- [x] RED: run Node with exact frozen stage3 from previous Native bounded projections. Record actual failed performance assertion, not wall time threshold.
- [x] Add tight-capacity signature-table probe compiled from actual Natk code, check success/nonpublication and record count/index preservation versus roomy table on same valid/invalid source.
- [x] Implement only bootstrap/signatures.nk: capture checked forwarding edge and cost once, temporary metadata row and bounded graph lookup/path propagation; fallback old closed scan iff scratch capacity refusal, erase scratch before return. Preserve original flags and indices.
- [x] Compile strict current Rust Stage0, actual Native stages 1/2/3, validate exact fixed point; run graph benchmark, probe, prior Flavor/host/private/region/trait/Web regressions and variants. Compare raw compiler sizes, actual work/cost/bytes.
- [ ] Exact scoped review and commit.
