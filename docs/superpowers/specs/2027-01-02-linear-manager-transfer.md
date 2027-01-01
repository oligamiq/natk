# E3c: linear manager transfer

A universal identity function over a nominal region-bearing owner may transfer an already-proved existential owner, rather than mint a brand:
```natk
fn pass<'a>(a: Arena<'a>) -> Arena<'a> {
    let b = a;
    return b;
}
```
A caller with one live owner from an E2/E3a producer can move it through an exact linked function with one nominal region input and the same nominal region result. The transfer contract accepts only immutable name moves and a terminal returned name; no fresh allocation, alias copy, arbitrary effects or additional inputs. The original owner binding becomes moved, the result retains the caller-local brand and original no-reserve witness. The ordinary universal region checker alone is insufficient, because its facts represent aliases. A rejected transfer cannot publish output. Existing package result and actual close proofs are unchanged, with source-only gate 119, unproved owner 122. Do not extend public grammar, runtime identity, physical emission, general inputs, or statement transformations. Imported declarations retain exact linked nominal/callee identity.
