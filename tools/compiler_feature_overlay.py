"""Reviewed, revision-pinned stage-0 feature composition for existing sources.

This bridge constructs actual restricted compiler *source* using explicit
top-level item identities and checked source spans. It never modifies live
bootstrap sources or pretends the existing Natk parser implements cfg.
The all-target composition is not transformed at all.
"""
from __future__ import annotations

from dataclasses import dataclass
import hashlib
from compiler_features import Composition, FeatureError, _tokens, _match, PAIRS

# E3a baseline plus reviewed Web stack/callback trace/reporting additions.
# The exact guarded target functions and gated adapter imports are unchanged.
# Any change to these sources requires re-auditing the overlay against the
# actual source and rerunning all restricted artifact acceptance tests.
REVIEWED_SOURCE_SHA256 = {
    "bootstrap::bundle_codegen": "53717f06831d1df8a3c9284877fd5c022b8a4208c4b671537806eacf42692f63",
    "bootstrap::wasi_adapter_p1": "5a8cff187a39e65505e7bd9f547d81332988e0c099e77d675bee219534b00c61",
    "bootstrap::wasi_adapter_component": "c3ed89dbe5a1065535613a951222b029de80dead2e87c157ee87de71ce4bb2d3",
    "bootstrap::wasi_adapter_support": "1de222b8fbb405f2bb6840a64628fe61a17e2da0fa3b072ff598d0c50f2d58f6",
}
P1 = "wasi-p1"
P2 = "wasi-p2"
P3 = "wasi-p3"


@dataclass(frozen=True)
class Item:
    kind: bytes
    name: bytes
    start: int
    end: int
    body_start: int | None


def items(source: bytes) -> list[Item]:
    """Identify actual top-level declarations with complete bounded spans.

    Bootstrap adapter and codegen modules contain only use, fn, struct and
    enum declarations. Refuse any new item form until explicitly audited.
    """
    ts = _tokens(source)
    result = []
    i = 0
    while i < len(ts):
        start = ts[i].start
        while i + 1 < len(ts) and ts[i].text == b"#" and ts[i+1].text == b"[":
            i = _match(ts, i+1)+1
        if i < len(ts) and ts[i].text == b"pub":
            i += 1
        if i+1 >= len(ts):
            raise FeatureError("incomplete reviewed declaration")
        kind, name = ts[i].text, ts[i+1].text
        if kind not in (b"use", b"fn", b"struct", b"enum"):
            raise FeatureError(f"unsupported reviewed declaration {kind!r}")
        i += 2
        while i < len(ts):
            t = ts[i]
            if kind == b"use" and t.text == b";":
                result.append(Item(kind, source[start:t.end], start, t.end, None))
                i += 1
                break
            if t.text == b"{" and kind != b"use":
                j = _match(ts, i)
                result.append(Item(kind, name, start, ts[j].end, t.start))
                i = j + 1
                break
            if t.text in PAIRS:
                i = _match(ts, i)
            i += 1
        else:
            raise FeatureError(f"unterminated reviewed declaration {name!r}")
    return result


def validate_revision(sources: dict[str, bytes]) -> None:
    for name, expected in REVIEWED_SOURCE_SHA256.items():
        if name not in sources:
            raise FeatureError(f"missing reviewed source: {name}")
        actual = hashlib.sha256(sources[name]).hexdigest()
        if actual != expected:
            raise FeatureError(f"reviewed feature overlay source changed: {name} ({actual}); re-audit overlay")


def _one(decls: list[Item], name: bytes) -> Item:
    matches = [d for d in decls if d.kind == b"fn" and d.name == name]
    if len(matches) != 1:
        raise FeatureError(f"expected exactly one reviewed function {name!r}, found {len(matches)}")
    return matches[0]


def _apply(source: bytes, edits: list[tuple[int,int,bytes]]) -> bytes:
    # Validate all spans before modification, then apply right-to-left.
    cursor = 0
    for a,b,_ in sorted(edits):
        if not cursor <= a <= b <= len(source):
            raise FeatureError("overlapping or invalid reviewed source edits")
        cursor = b
    for a,b,data in sorted(edits, reverse=True):
        source = source[:a]+data+source[b:]
    return source


def _cfg(feature: str, negative: bool = False) -> bytes:
    predicate = 'feature = "'+feature+'"'
    if negative:
        predicate = 'not('+predicate+')'
    return ('#[cfg('+predicate+')]\n').encode("ascii")


def _stub(source: bytes, item: Item) -> bytes:
    if item.body_start is None:
        raise FeatureError("expected reviewed function body")
    return source[item.start:item.body_start]+b"{return 108;}"


def _add_guard(source: bytes, item: Item, result: bytes) -> bytes:
    # Exact unique request_target declaration, verified at token level in
    # the reviewed function body. No matching source comments or strings.
    body = source[item.body_start:item.end]
    ts = _tokens(body)
    anchor = [t.text for t in _tokens(b"let target:u64=request_target(&s,&symbols);")]
    matches = []
    depth = 0
    for i,t in enumerate(ts):
        if t.text == b"{":
            depth += 1
        elif t.text == b"}":
            depth -= 1
        if depth == 1 and [v.text for v in ts[i:i+len(anchor)]] == anchor:
            matches.append(ts[i+len(anchor)-1].end)
    if len(matches) != 1:
        raise FeatureError(f"cannot locate unique top-level target anchor in {item.name!r}")
    at = matches[0]
    guard = b"\n    if !compiler_target_enabled(target){return "+result+b";}"
    return source[item.start:item.body_start]+body[:at]+guard+body[at:]


def _component(source: bytes, item: Item, phase: int) -> bytes:
    """Specialize the whole reviewed component emitter for only P2 or P3.

    Exactly two top-level select-if-else blocks in the reviewed function
    contain the adapter calls. Select matched branch bodies and retain the
    common source policy and independently verifying adapter tail.
    """
    body = source[item.body_start:item.end]
    ts = _tokens(body)
    branch = [b"if", b"target", b"=", b"=", b"2", b"{"]
    matches = []
    i = 1
    while i < len(ts)-1:
        if [t.text for t in ts[i:i+len(branch)]] == branch:
            open_index = i+len(branch)-1
            close_index = _match(ts, open_index)
            if [t.text for t in ts[close_index+1:close_index+3]] != [b"else",b"{"]:
                raise FeatureError("reviewed component conditional has no else")
            other_open = close_index+2
            other_close = _match(ts, other_open)
            a,b = (open_index,close_index) if phase == 2 else (other_open,other_close)
            matches.append((ts[i].start,ts[other_close].end,body[ts[a].end:ts[b].start]))
            i = other_close+1
            continue
        if ts[i].text in PAIRS:
            i = _match(ts, i)+1
        else:
            i += 1
    if len(matches) != 2:
        raise FeatureError(f"expected 2 component adapter alternatives, found {len(matches)}")
    guard = b"if target!=2&&target!=3{return 108;}"
    if body.count(guard) != 1:
        raise FeatureError("component target guard changed")
    start = body.index(guard)
    matches.append((start,start+len(guard),f"if target!={phase}{{return 108;}}".encode()))
    return source[item.start:item.body_start]+_apply(body,matches)


def _imports(decls: list[Item]) -> list[tuple[Item,str]]:
    group = []
    for item in decls:
        if item.kind != b"use":
            continue
        words = [t.text for t in _tokens(item.name)]
        if words[:4] != [b"use",b"bootstrap",b":",b":"]:
            continue
        if len(words)<9 or words[5:7] != [b":",b":"]:
            continue
        module, symbol = words[4], words[7]
        if module == b"wasi_adapter_p1" and symbol.startswith(b"p1_"):
            group.append((item,P1))
        elif module == b"wasi_adapter_component" and symbol.startswith(b"p2_"):
            group.append((item,P2))
        elif module == b"wasi_adapter_component" and symbol.startswith(b"p3_"):
            group.append((item,P3))
        elif module == b"wasi_adapter_support":
            if symbol == b"data_segment":
                group.append((item,P1))
            elif symbol in (b"AdapterState",b"no_adapter"):
                group.append((item,"component-adapter"))
            else:
                raise FeatureError(f"unknown adapter support import: {symbol!r}")
        elif module.startswith(b"wasi_adapter"):
            raise FeatureError(f"unknown adapter import: {item.name!r}")
    counts = {f:sum(feature==f for _,feature in group) for f in (P1,P2,P3,"component-adapter")}
    if counts != {P1:9,P2:6,P3:6,"component-adapter":2}:
        raise FeatureError(f"reviewed adapter import counts changed: {counts}")
    return group


def overlay_module(name: str, source: bytes, selected: Composition) -> bytes:
    if len(selected.targets) == 4:
        return source
    if name == "bootstrap::wasi_adapter_component":
        decls = items(source)
        funcs = [d for d in decls if d.kind == b"fn"]
        if len(funcs) != 216:
            raise FeatureError("reviewed component fragment declaration count changed")
        edits = []
        for item in funcs:
            phase = P2 if item.name.startswith(b"p2_") else P3 if item.name.startswith(b"p3_") else None
            if phase is None:
                raise FeatureError(f"unclassified component fragment {item.name!r}")
            edits.append((item.start,item.start,_cfg(phase)))
        return _apply(source,edits)
    if name != "bootstrap::bundle_codegen":
        return source
    decls = items(source)
    edits = [(d.start,d.start,_cfg(f)) for d,f in _imports(decls)]
    p1 = _one(decls,b"emit_wasi_p1")
    edits.append((p1.start,p1.end,_cfg(P1)+source[p1.start:p1.end]+b"\n"
                  +_cfg(P1,True)+_stub(source,p1)))
    component = _one(decls,b"emit_wasi_component")
    p2, p3 = (f in selected.features for f in (P2,P3))
    implementation = (source[component.start:component.end] if p2 and p3
                      else _component(source,component,2 if p2 else 3) if p2 or p3
                      else _stub(source,component))
    edits.append((component.start,component.end,implementation))
    for func, result in [(b"prepare_bundle_initial",b"initial_bad(108)"),
                         (b"compile_prepared_inner",b"compiled(108,false)")]:
        d = _one(decls,func)
        edits.append((d.start,d.end,_add_guard(source,d,result)))
    if any(d.name==b"compiler_target_enabled" for d in decls):
        raise FeatureError("generated predicate name collision")
    # Complementary cfg functions are resolved at the build boundary, not a
    # runtime feature flag. Retain private typed-mode target handling.
    generated = b"\n"
    for phase, feature in enumerate((P1,P2,P3),1):
        fn = f"fn compiler_wasi_p{phase}_enabled()->bool".encode()
        generated += _cfg(feature)+fn+b"{return true;}\n"
        generated += _cfg(feature,True)+fn+b"{return false;}\n"
    generated += b"fn compiler_target_enabled(target:u64)->bool{"
    generated += b"if target==1{return compiler_wasi_p1_enabled();}"
    generated += b"if target==2{return compiler_wasi_p2_enabled();}"
    generated += b"if target==3{return compiler_wasi_p3_enabled();}"
    generated += b"return target==0||target==4||target==5||target==6;}\n"
    edits.append((len(source),len(source),generated))
    return _apply(source,edits)
