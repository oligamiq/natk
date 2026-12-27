// Explicit caller-authorized byte source backing. No path is accepted by the
// guest; the caller provides exactly one owned byte buffer.
use super::*;
use wasmi::{Caller, Config, Engine, Error, Linker, Module as WasmiModule, Store};
pub(super) const ABI: &str = "natk.input.v1";
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
const HANDLE: i64 = 1;
pub(super) fn primitive(name: &str) -> bool {
    matches!(
        name,
        "input_open" | "input_len" | "input_byte" | "input_close"
    )
}
pub(super) fn verify_imports(bytes: &[u8]) -> Result<(), String> {
    use wasmparser::{Parser, Payload, TypeRef, ValType as V};
    let mut types = Vec::new();
    let mut names = std::collections::HashSet::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.map_err(|e| e.to_string())?;
                    types.push((t.params().to_vec(), t.results().to_vec()));
                }
            }
            Payload::ImportSection(s) => {
                for imp in s.into_imports() {
                    let imp = imp.map_err(|e| e.to_string())?;
                    let TypeRef::Func(index) = imp.ty else {
                        return Err("input ABI must import functions only".into());
                    };
                    let signature = match imp.name {
                        "input_open" => (vec![], vec![V::I64; 2]),
                        "input_len" => (vec![V::I64], vec![V::I64; 2]),
                        "input_byte" => (vec![V::I64; 2], vec![V::I64; 2]),
                        "input_close" => (vec![V::I64], vec![]),
                        _ => return Err("unrecognized input capability import".into()),
                    };
                    if imp.module != ABI
                        || !names.insert(imp.name)
                        || types.get(index as usize) != Some(&signature)
                    {
                        return Err("input capability ABI mismatch".into());
                    }
                }
            }
            _ => {}
        }
    }
    if names.len() != 4 {
        return Err("input ABI requires the complete explicit owner protocol".into());
    }
    Ok(())
}
struct State {
    bytes: Vec<u8>,
    live: bool,
    opened: bool,
}
impl State {
    fn check(&self, handle: i64) -> Result<(), Error> {
        if !self.live || handle != HANDLE {
            return Err(Error::new("invalid or expired input owner"));
        }
        Ok(())
    }
}
pub(super) fn execute(artifact: &Artifact, fuel: u64, bytes: Vec<u8>) -> Result<Value, String> {
    if artifact.host != HostKind::Input {
        return Err("artifact does not request explicit input".into());
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Err("authorized input exceeds 64 MiB bound".into());
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = WasmiModule::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(
        &engine,
        State {
            bytes,
            live: false,
            opened: false,
        },
    );
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<State>::new(&engine);
    linker
        .func_wrap(ABI, "input_open", |mut c: Caller<'_, State>| {
            let s = c.data_mut();
            if s.opened {
                (1i64, 1i64)
            } else {
                s.opened = true;
                s.live = true;
                (0i64, HANDLE)
            }
        })
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_len",
            |c: Caller<'_, State>, handle: i64| -> Result<(i64, i64), Error> {
                c.data().check(handle)?;
                Ok((c.data().bytes.len() as i64, handle))
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_byte",
            |c: Caller<'_, State>, handle: i64, index: i64| -> Result<(i64, i64), Error> {
                c.data().check(handle)?;
                let byte = c
                    .data()
                    .bytes
                    .get(
                        usize::try_from(index as u64)
                            .map_err(|_| Error::new("input offset out of bounds"))?,
                    )
                    .ok_or_else(|| Error::new("input offset out of bounds"))?;
                Ok((i64::from(*byte), handle))
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_close",
            |mut c: Caller<'_, State>, handle: i64| -> Result<(), Error> {
                c.data().check(handle)?;
                c.data_mut().live = false;
                Ok(())
            },
        )
        .map_err(|e| e.to_string())?;
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    let result = instance
        .get_typed_func::<(), i64>(&store, ENTRY)
        .map_err(|e| e.to_string())?
        .call(&mut store, ())
        .map_err(|e| e.to_string())?;
    if store.data().live {
        return Err("input owner was not settled".into());
    }
    Ok(Value::U64(result as u64))
}
