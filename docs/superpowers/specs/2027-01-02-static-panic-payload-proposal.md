# Static panic payload transport (P2 proposal, not approved ABI)

This is a design addendum to the static panic templates and Web runtime
diagnostics specifications. P1 Rust source checking (3945370) establishes
capture identity/type and terminal flow, but deliberately rejects artifact
production. Existing verified Web v1 builtin diagnostics transport a site ID
only. This proposal does not implement, approve, or advertise runtime user
panic support, named Error declarations, or a new language-level capture cap.

## Options

A. **Per-arity stateless imports** (recommended). Compile static field values
to one integer lane each. For every distinct *live* capture arity actually
required in one callback artifact, emit one import signature
`(i32 site, i64 × arity) -> ()`. Deduplicate by arity and order imports
deterministically. Prefer the same name `panic` in a single versioned
reporting namespace for these different signatures: Wasm can bind them all
to one host callable. No per-error or per-type namespace; the host dispatches
the actual ID using validated static map descriptors. Different names such as
`panic2` are an alternative if target policy requires unique names, not a
necessary protocol feature.

B. A single fixed-width signature with padded unused arguments. Simpler
import accounting, but every site pays for the chosen maximum number of
argument operands, including common zero-field sites. An arbitrary small
limit leaks host transport choices into language semantics. Not preferred.

C. A sequence of data registration/append callbacks or guest memory buffers.
Not suitable: introduces state, guest memory or runtime registration,
reentrancy and partial-transfer failure modes; conflicts with the approved
static message model. No pointer/length/string import.

The v1 ABI, verifier and exact builtin-only output remain unchanged.
A v2 schema/namespace is proposed, not yet ratified; old v1 hosts should
reject it, not reinterpret it. A single `executeWebReported(...)` Promise
can dispatch v1 or v2 after validating the artifact/map version. No additional
public host capability beyond the reporting callback is needed.

## Concrete example and size reasoning

```natk
fn check(index: u64, len: u64) -> u64 {
    if index >= len {
        panic "Index {index} outside {len}: index={index}";
    }
    return index;
}
```

Two distinct lexical bindings, captured at the statement's execution, not at
entry; repeated placeholder refers to the same field. Illustrative final
callback cold path (site 7 is artifact-local, not a persistent global ID):

```wat
i32.const 7
local.get $index
local.get $len
call $panic_arity2
unreachable
```

With small local/import/site indices, this is 9 body bytes versus a
one-byte terminal trap, +8 excluding type/import/section length changes
(estimate, not measured compiler output). Each boolean capture whose physical
lane is i32 adds one unsigned i64 extension. U64 uses its existing i64 bits;
JS uses BigInt.asUintN(64, value). Do not convert to Number. For fieldless
nominal enums, the current Rust representation actually contains tag and
unused payload lanes; transport only the proven discriminant. Display using
the concrete resolved variant list, reject out-of-range tags or noncanonical
bool. Do not infer enum identity from lane count or render mutable host data.

Zero fields: in a v2 callback artifact, use arity 0 for empty static messages
or existing builtins; no padding or dummy tuple. If only existing builtins
survive, retain v1 exactly. If no diagnostic sites survive, retain ordinary
bytes and no diagnostic import. Both v1/v2 callback paths must reach a real
Unreachable if the host returns. The strict pure runner still permits no
reporting imports. In stack/ordinary compilation an explicit user panic
would lower to an independently certified terminal trap. Stack can report
the static message and unknown fields if the physical first fault frame
matches; it cannot recover runtime values. Do not pretend otherwise.

## Target bounds (measured, not language semantics)

Synthetic memoryless Wasm import probes on Node v22.22.1 and actual Chrome
157.0.8103.78 both validate and invoke callbacks with 1000 parameters (site
plus 999 i64 fields); 1001 parameters fail V8 validation explicitly. A
returning host still reaches the actual terminal trap in these probes.
Differently typed imports with identical module/name successfully bind one
JS callable in Node; the maximum u64 bit pattern survives signed BigInt
transport. These are engine probes, not Natk codegen acceptance tests.

Propose an explicit diagnosed Web transport limit at the demonstrated engine
boundary (999 payload lanes, including one site parameter in the 1000-total
bound), independently of Natk's source capture semantics. Also enforce the
existing source, artifact, diagnostic, host and compiler budgets. Do not drop
fields or silently change modes. Other engines/targets must establish their
own verified compatible limit if different; this proposal is not a promise
of every engine's capacity. A future target with more fields may choose a
different verified transport without changing source-level panic syntax.

## Candidate map and verification obligations

Illustrative v2 extension to the exact hash-bound v1 external map:

```json
{
  "version": 2,
  "mode": "callback",
  "artifact_sha256": "<exact final artifact SHA256>",
  "code_sha256": "<SHA256 excluding only optional final map custom section>",
  "sources": [["<entry>", "<exact UTF-8 source SHA256>", 125]],
  "sites": [[7, 3, 144, 3, 0, 58, 105, 0]],
  "templates": [
    [["Index ", 0, " outside ", 1, ": index=", 0],
     [["index", "u64"], ["len", "u64"]]]
  ]
}
```

Values are illustrative (not a valid complete sequential-site map). Preserve
existing strict order/range/unique-ID checks; reason 3 here is a candidate
explicit-static-panic tag, with real source-unit span and a template index.
Field descriptors are resolved static type metadata (nominal enum identity
plus ordered variant names for enum, exact bool/u64 shape). The map can be
external by default or optionally embedded as a single trailing, uniquely
versioned custom section. Embedded code hash omits that section to avoid a
self-hash cycle; external hash is exact final bytes; if both supplied they
must agree. Validate bounded fragments, references, arity, source identity
and UTF-8 ranges, reject unknown or malformed versions/records. Hash binding
is an integrity check, not authentication of third-party artifacts.

P1 checks lexical binding indices and types in `checked_panic_fields`; those
are not final physical locals. Actual P2 compiler lowering must carry a
source-origin identity through emission, optimization, local/function
compaction and final serialization. Capture loads are explicit liveness
dependencies before local compaction; otherwise a capture-only local may
be eliminated. Distinct terminal source flow must not become a normal
Return/owner epilogue; all existing no-live-owner, borrow/transfer and
unsupported-context checks remain mandatory. The actual final physical
sequence is independently checked against origin, remapped local index and
type, argument order/tag/zero extension, matching import signature and
artifact-local site ID, immediate fallback trap and correct relocated calls
and exports. No arbitrary structural Unreachable or engine failure becomes
a user panic site. No extra imports or unlisted reporting calls. Required
optimization proofs remain fail-closed for affected scopes until independently
reproved on final physical code; no reuse of stale offsets. Stack remains
trap-only, with unknown values explicitly marked, and no hidden fallback
from a requested callback artifact.

Named `panic e;` remains gated on actual explicit Error contract and static
associated template/field metadata. Named declarations can later use the
same transport by flattening the verified static schema; no new grammar or
arbitrary Result Error constraint is approved here. No dynamic message
registration, runtime string allocation, evaluation of template expressions
or arbitrary guest host object. Render text safely (never insert as HTML).

## Evidence required before implementation can be called complete

- Actual Rust and self-host Native compiler artifacts in Debug/Release,
  real source-derived typed captures, local shadowing, repeated fields,
  capture-only local liveness, current-value capture after assignment,
  max u64 bit pattern, canonical bool and concrete fieldless enum tag.
- All-panic function and mixed sibling branch, dead/removed sites, zero fields,
  no-site artifact, linked source/module offsets and direct-call/export
  remapping across an actual LEB boundary with multiple import arities.
- Original builtin-only v1/ordinary bytes, ordinary strict import rejection,
  stack trap-only and explicit unknown values, callback typed error, host
  returns still trap, source-only unsupported scopes fail without artifact.
- Independent artifact/map forgery negatives: wrong source/hash/offset/ID,
  wrong arity/signature/local/type/tag conversion, reordered fields, extra
  calls/imports, missing fallback trap, structural trap falsely promoted,
  malformed embedded/external disagreement. Actual helper tests in Node
  and Chrome, exact native fixed-point and restricted profiles after any
  native integration, no redundant worktree/target.
- Target arity and budget violation diagnosed before artifact publication;
  no arbitrary language-level 4/8 field limit and no silent truncation.

**Review pending:** version/namespace and duplicate-name vs arity-named
imports, map tuple/schema and exact target-bound policy. This is a proposal
only, not evidence that P2 runtime emission works.
