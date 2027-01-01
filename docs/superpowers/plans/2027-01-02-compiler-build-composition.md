# Compiler build composition implementation plan

1. RED/GREEN: profile resolution and source composition in
   `tools/compiler_features.py`, `tools/bundle_compiler_features.py`, and
   `tools/test_compiler_features.py`; preserve exact legacy full bundle bytes,
   deterministic dependency closure, and fail-closed feature config.
2. E3a baseline (89ea1c0) uses direct raw source in many Rust integration tests,
   CI, and bootstrap host tooling. Do **not** put unimplemented language cfg in
   those live files. Implement explicit revision-pinned structured stage-0
   overlay in `tools/compiler_feature_overlay.py` for restricted builds only:
   - Guard the requested target at native preparation and backend dispatch
     independently. Omitted target requests return 108, with no publication.
   - Classify adapter imports by exact module/symbol identity; cfg gate each.
   - Gate whole p1 emitter with a rejecting counterpart if omitted.
   - For a single component target, specialize the entire component emitter
     from its two checked top-level choice blocks, retaining the shared
     policy emission and selected adapter verifier. If both targets omitted,
     use a status108 emitter stub.
   - Annotate all 216 generated component fragment items by target and omit
     whole absent p1/component/support modules.
   - Validate exact relevant source SHA256, counts, item anchors and branch
     structure. Refuse unreviewed changes. Never silently pass a restricted
     manifest through unchanged full compiler code.
3. Using current reviewed full compiler artifact in the existing worktree and
   shared target, generate actual restricted and full source bundles. Compile
   with trusted full compiler, validate emitted Wasm, compare measured bytes,
   verify actual Core pure/IO parity and omitted target status108. Use
   `tools/test_compiler_feature_artifacts.mjs` with actual compiler outputs;
   test full and optional P3-only override, then broader native acceptance and
   fixed-point of restricted artifact using its own composed source bundle.
   No duplicate worktree/target/cache.
4. Document CLI/profile semantics, publish only verified artifacts and
   measured manifests. Source-composition JSON is not artifact capability
   proof. Parser-native cfg support and general conditional compilation
   semantics remain follow-on work; do not claim them complete.
