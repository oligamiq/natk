"""Bootstrap-only compiler feature resolution and item-level cfg rendering.

Compiler build features are independent of a compiled program's target and
release/debug profile. This trusted stage-0 bridge recognizes a deliberately
bounded cfg syntax at item boundaries. It keeps source spans and refuses
malformed or unsupported cfg rather than approximating statement semantics.
"""
from __future__ import annotations

from dataclasses import dataclass
from typing import Iterable


class FeatureError(ValueError):
    pass


# Internal feature dependencies are not separately advertised as user targets.
TARGETS = ("core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3")
DEPENDENCIES = {
    "core-memoryless": (),
    "wasi-p1": ("wasi-adapter-support",),
    "wasi-p2": ("component-adapter",),
    "wasi-p3": ("component-adapter",),
    "component-adapter": ("wasi-adapter-support",),
    "wasi-adapter-support": (),
}
PROFILES = {"full": TARGETS, "browser": TARGETS[:1]}


@dataclass(frozen=True)
class Composition:
    features: tuple[str, ...]
    targets: tuple[str, ...]


def resolve(profile: str = "full", *, enable: Iterable[str] = (),
            disable: Iterable[str] = ()) -> Composition:
    if profile not in PROFILES:
        raise FeatureError(f"unknown compiler profile: {profile}")
    requested, forbidden = set(enable), set(disable)
    unknown = (requested | forbidden) - DEPENDENCIES.keys()
    if unknown:
        raise FeatureError(f"unknown compiler feature: {', '.join(sorted(unknown))}")
    conflict = requested & forbidden
    if conflict:
        raise FeatureError(f"conflicting compiler feature: {', '.join(sorted(conflict))}")
    if "core-memoryless" in forbidden:
        raise FeatureError("core-memoryless is mandatory")
    selected = (set(PROFILES[profile]) | requested) - forbidden
    pending = sorted(selected)
    while pending:
        feature = pending.pop()
        for dependency in DEPENDENCIES[feature]:
            if dependency in forbidden:
                raise FeatureError(f"{feature} requires disabled feature {dependency}")
            if dependency not in selected:
                selected.add(dependency)
                pending.append(dependency)
    # All compiler components must be justified by a supported target.
    if not ({"wasi-p2", "wasi-p3"} & selected) and "component-adapter" in selected:
        raise FeatureError("component-adapter requires an enabled component target")
    if not ({"wasi-p1", "wasi-p2", "wasi-p3"} & selected) and "wasi-adapter-support" in selected:
        raise FeatureError("wasi-adapter-support requires an enabled WASI target")
    return Composition(tuple(sorted(selected)), tuple(t for t in TARGETS if t in selected))


@dataclass(frozen=True)
class Token:
    text: bytes
    start: int
    end: int


def _tokens(source: bytes) -> list[Token]:
    # Byte offsets are intentional: native compiler diagnostics are byte spans.
    source.decode("utf-8", errors="strict")
    result = []
    n = len(source)
    i = 0
    while i < n:
        start = i
        c = source[i]
        if c in b" \t\r\n":
            i += 1
            continue
        if source.startswith(b"//", i):
            newline = source.find(b"\n", i + 2)
            i = n if newline < 0 else newline
            continue
        if source.startswith(b"/*", i):
            i += 2
            depth = 1
            while depth and i < n:
                if source.startswith(b"/*", i):
                    depth += 1
                    i += 2
                elif source.startswith(b"*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
            if depth:
                raise FeatureError(f"unterminated block comment at byte {start}")
            continue
        if c == 34:  # quoted string
            i += 1
            while i < n and source[i] != c:
                i += 2 if source[i] == 92 else 1
            if i >= n:
                raise FeatureError(f"unterminated string at byte {start}")
            i += 1
        elif c == 39:
            # Lifetimes begin with an apostrophe but do not end with one.
            # A char literal consumes a single codepoint (or escape).
            j = i + 1
            if j < n and source[j] == 92:
                j += 2
            elif j < n:
                j += 1
                while j < n and source[j] & 0xC0 == 0x80:
                    j += 1
            i = j + 1 if j < n and source[j] == 39 else i + 1
        elif c >= 128 or chr(c).isalnum() or c == 95:
            i += 1
            while i < n and (source[i] >= 128 or chr(source[i]).isalnum() or source[i] == 95):
                i += 1
        else:
            i += 1
        result.append(Token(source[start:i], start, i))
    return result


PAIRS = {b"(": b")", b"[": b"]", b"{": b"}"}


def _match(tokens: list[Token], index: int) -> int:
    stack = []
    for i in range(index, len(tokens)):
        t = tokens[i].text
        if t in PAIRS:
            stack.append(PAIRS[t])
        elif t in PAIRS.values():
            if not stack or stack.pop() != t:
                raise FeatureError(f"unbalanced delimiter at byte {tokens[i].start}")
            if not stack:
                return i
    raise FeatureError(f"unclosed delimiter at byte {tokens[index].start}")


def _cfg_value(tokens: list[Token], selected: Composition) -> bool:
    words = [t.text for t in tokens]
    negative = words[:3] == [b"cfg", b"(", b"not"]
    if negative:
        if words[3:4] != [b"("] or words[-2:] != [b")", b")"]:
            raise FeatureError("expected cfg(not(feature = \"name\"))")
        words = [b"cfg", b"(", *words[4:-2], b")"]
    if len(words) != 6 or words[:4] != [b"cfg", b"(", b"feature", b"="] or words[-1] != b")":
        raise FeatureError('expected cfg(feature = "name")')
    quoted = words[4]
    if len(quoted) < 2 or not quoted.startswith(b'"') or not quoted.endswith(b'"'):
        raise FeatureError("cfg feature must be a quoted feature name")
    try:
        feature = quoted[1:-1].decode("ascii")
    except UnicodeDecodeError as exc:
        raise FeatureError("cfg feature must be a known ASCII name") from exc
    if feature not in DEPENDENCIES:
        raise FeatureError(f"unknown compiler feature: {feature}")
    present = feature in selected.features
    return not present if negative else present


def _is_attr(tokens: list[Token], i: int) -> bool:
    return i + 1 < len(tokens) and tokens[i].text == b"#" and tokens[i + 1].text == b"["


def _is_cfg(tokens: list[Token], i: int) -> bool:
    return _is_attr(tokens, i) and i + 2 < len(tokens) and tokens[i + 2].text == b"cfg"


def _item_end(tokens: list[Token], index: int) -> int:
    """Find the full supported declaration item, never silently a statement."""
    i = index
    if i < len(tokens) and tokens[i].text == b"pub":
        i += 1
    if i == len(tokens):
        raise FeatureError("cfg annotation must precede an item")
    kind = tokens[i].text
    if kind not in (b"fn", b"use", b"struct", b"enum"):
        raise FeatureError(f"cfg is unsupported on item kind {kind!r}")
    i += 1
    while i < len(tokens):
        token = tokens[i]
        if _is_cfg(tokens, i):
            raise FeatureError("nested cfg is unsupported")
        if token.text == b";":
            if kind == b"use":
                return i
            raise FeatureError("cfg declaration needs a body")
        if token.text == b"{" and kind != b"use":
            end = _match(tokens, i)
            if any(_is_cfg(tokens, j) for j in range(i + 1, end)):
                raise FeatureError("nested cfg is unsupported")
            return end
        if token.text in PAIRS:
            i = _match(tokens, i)
        i += 1
    raise FeatureError("unterminated cfg item")


def render_module(source: bytes, selected: Composition) -> bytes:
    tokens = _tokens(source)
    if not any(_is_cfg(tokens, i) for i in range(len(tokens))):
        return source  # exact legacy bytes for unannotated source.
    output = bytearray(source)

    def blank(start: int, end: int) -> None:
        for j in range(start, end):
            if output[j] not in b"\r\n":
                output[j] = 32

    i = 0
    item_boundary = True
    while i < len(tokens):
        if _is_attr(tokens, i):
            # Collect all attrs on one item; preserve non-cfg attrs if enabled.
            start = i
            enabled = True
            spans = []
            while _is_attr(tokens, i):
                end = _match(tokens, i + 1)
                if _is_cfg(tokens, i):
                    if not item_boundary:
                        raise FeatureError("cfg must appear at an item boundary")
                    enabled = _cfg_value(tokens[i + 2:end], selected) and enabled
                    spans.append((tokens[i].start, tokens[end].end))
                i = end + 1
            if spans:
                end = _item_end(tokens, i)
                if enabled:
                    for start_byte, end_byte in spans:
                        blank(start_byte, end_byte)
                else:
                    blank(tokens[start].start, tokens[end].end)
                i = end + 1
                item_boundary = True
                continue
            # Ordinary attributes do not remove the item boundary.
            continue
        token = tokens[i]
        if token.text in PAIRS:
            end = _match(tokens, i)
            if any(_is_cfg(tokens, j) for j in range(i + 1, end)):
                raise FeatureError("nested cfg is unsupported")
            item_boundary = token.text == b"{"
            i = end + 1
            continue
        item_boundary = token.text == b";"
        i += 1
    return bytes(output)
