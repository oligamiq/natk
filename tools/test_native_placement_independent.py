"""Actual independently placed argument selection and exact return origin."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-placement-independent.nk").read_text()
ORDINARY = (SOURCE[SOURCE.index("struct Counter"):SOURCE.index("fn finish")]
            .replace("return state;", "return y;") +
            "fn main()->u64{let z=increment(Counter{value:41,sentinel:19},Counter{value:7,sentinel:11});return z.value;}")

def examples() -> list[tuple[str, str]]:
    s = SOURCE
    right = (s.replace("fn increment(x:Counter,y:Counter)", "fn increment(y:Counter,x:Counter)")
             .replace("increment(Counter{value:41,sentinel:19},Counter{value:1,sentinel:11})",
                      "increment(Counter{value:1,sentinel:11},Counter{value:41,sentinel:19})")
             .replace("increment(out,Counter{value:1,sentinel:11})",
                      "increment(Counter{value:1,sentinel:11},out)"))
    return [("left",s),("right",right)]

def two_owners() -> str:
    s = SOURCE.replace("open(2)","open(4)")
    prefix, suffix = s.split("let updated=increment(out,Counter{value:1,sentinel:11});")
    body = suffix[:suffix.index("        },")]
    return prefix + """let(m2,r2)=reserve<Counter>(m1);
        match r2{
            ReserveResult::Err(e)=>{
                let(r,v)=take_field<Counter>(out,.value);
                let(empty,y)=take_field<Counter>(r,.sentinel);
                let m3=release_outstate<Counter>(m2,empty);
                return finish(m3)+1000+e+v+y;
            },
            ReserveResult::Ok(s)=>{
                let s1=init_field<Counter>(s,.value,1);
                let s2=init_field<Counter>(s1,.sentinel,11);
                let second=commit<Counter>(s2);
                let updated=increment(out,second);
""" + body.replace("(m1,empty)","(m2,empty)") + """
            },
        }
""" + suffix[suffix.index("        },"):]

def negative_cases() -> list[tuple[str, str]]:
    s = SOURCE
    return [
        ("wrong-origin",s.replace("increment(out,Counter{value:1,sentinel:11})",
                                  "increment(Counter{value:1,sentinel:11},out)")),
        ("ambiguous",s.replace("return state;","if y.value==1{return state;}else{return y;}")),
        ("new-value",s.replace("return state;","return Counter{value:42,sentinel:73};")),
        ("two-owners",two_owners()),
    ]

def main() -> None:
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("command",type=Path)
    p.add_argument("output",type=Path)
    args=p.parse_args()
    for profile,marker,plain in (("release","@typed-copy",""),("debug","@typed-copy-dbg","@core-debug")):
        for name,s in examples()+[("ordinary-y",ORDINARY)]:
            mode,modules=(plain,[]) if name=="ordinary-y" else (marker,[BASE])
            r=actual(args.command,bundle(mode,s.encode(),modules))
            assert r.returncode==0 and r.stdout,(name,profile,r)
            out=args.output/f"{name}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(out)],check=True)
            print(f"{name} {profile}: {out.stat().st_size} B")
        for name,s in negative_cases():
            payload=bundle(marker,s.encode(),[BASE])
            r=actual(args.command,payload)
            packed=int(r.stderr.strip())
            status=packed&1023
            start,end=(packed>>10)&134217727,(packed>>37)&134217727
            rejected=payload[start:end]
            expected={"wrong-origin":b"state","ambiguous":b"y",
                      "new-value":b"Counter{value:42,sentinel:73}","two-owners":b"second"}[name]
            assert r.returncode!=0 and not r.stdout and status==218 and rejected==expected,(name,profile,status,rejected,r.stderr)
            print(f"{name} {profile}: status={status} rejected={rejected!r} published=0")
    print("NATIVE_INDEPENDENT_PLACEMENT_GREEN")

if __name__=="__main__":
    main()
