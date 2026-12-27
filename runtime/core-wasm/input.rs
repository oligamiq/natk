// Explicit caller-authorized source and storage backing. Paths never cross
// the guest ABI. Resources are checked opaque tokens, not guest addresses.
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
pub(super) fn verify_imports(bytes: &[u8], host: HostKind) -> Result<(), String> {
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
                        return Err("backing ABI must import functions only".into());
                    };
                    let signature = match (imp.module, imp.name) {
                        (ABI, "input_open") if host.input() => (vec![], vec![V::I64; 2]),
                        (ABI, "input_len") if host.input() => (vec![V::I64], vec![V::I64; 2]),
                        (ABI, "input_byte") if host.input() => (vec![V::I64; 2], vec![V::I64; 2]),
                        (ABI, "input_close") if host.input() => (vec![V::I64], vec![]),
                        (host_storage::ABI, "provider_open") if host.storage() => {
                            (vec![], vec![V::I64; 2])
                        }
                        (host_storage::ABI, "block_alloc" | "block_get" | "block_push")
                            if host.storage() =>
                        {
                            (vec![V::I64; 2], vec![V::I64; 3])
                        }
                        (host_storage::ABI, "block_len" | "provider_close") if host.storage() => {
                            (vec![V::I64], vec![V::I64; 2])
                        }
                        (host_storage::ABI, "block_set") if host.storage() => {
                            (vec![V::I64; 3], vec![V::I64; 3])
                        }
                        (host_storage::OUTPUT_ABI, "block_publish") if host.output() => {
                            (vec![V::I64], vec![V::I64; 2])
                        }
                        (host_storage::ABI, "block_close") if host.storage() => {
                            (vec![V::I64], vec![])
                        }
                        _ => return Err("unrecognized backing capability import".into()),
                    };
                    if !names.insert((imp.module, imp.name))
                        || types.get(index as usize) != Some(&signature)
                    {
                        return Err("backing capability ABI mismatch".into());
                    }
                }
            }
            _ => {}
        }
    }
    if names.len()
        != 4 * usize::from(host.input())
            + 8 * usize::from(host.storage())
            + usize::from(host.output())
    {
        return Err("incomplete explicit backing owner protocol".into());
    }
    Ok(())
}
struct State {
    bytes: Option<Vec<u8>>,
    live: bool,
    opened: bool,
    storage: Option<host_storage::Storage>,
}
impl State {
    fn check(&self, handle: i64) -> Result<&[u8], Error> {
        if !self.live || handle != HANDLE {
            return Err(Error::new("invalid or expired input owner"));
        }
        self.bytes
            .as_deref()
            .ok_or_else(|| Error::new("input not authorized"))
    }
    fn storage(&self) -> Result<&host_storage::Storage, Error> {
        self.storage
            .as_ref()
            .ok_or_else(|| Error::new("storage not authorized"))
    }
    fn storage_mut(&mut self) -> Result<&mut host_storage::Storage, Error> {
        self.storage
            .as_mut()
            .ok_or_else(|| Error::new("storage not authorized"))
    }
}
pub(super) fn execute(
    artifact: &Artifact,
    fuel: u64,
    bytes: Option<Vec<u8>>,
    words: Option<usize>,
    output: bool,
) -> Result<(Value, Option<PublishedBytes>), String> {
    if !artifact.host.backing()
        || artifact.host.input() != bytes.is_some()
        || artifact.host.storage() != words.is_some()
        || artifact.host.output() != output
    {
        return Err("explicit input/storage authorizations must match the artifact".into());
    }
    if bytes.as_ref().is_some_and(|b| b.len() > MAX_INPUT_BYTES) {
        return Err("authorized input exceeds 64 MiB bound".into());
    }
    let storage = words.map(host_storage::Storage::new).transpose()?;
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
            storage,
        },
    );
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<State>::new(&engine);
    linker
        .func_wrap(ABI, "input_open", |mut c: Caller<'_, State>| {
            let s = c.data_mut();
            if s.opened || s.bytes.is_none() {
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
                Ok((c.data().check(handle)?.len() as i64, handle))
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_byte",
            |c: Caller<'_, State>, handle: i64, index: i64| -> Result<(i64, i64), Error> {
                let bytes = c.data().check(handle)?;
                let byte = bytes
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
    let abi = host_storage::ABI;
    linker
        .func_wrap(
            abi,
            "provider_open",
            |mut c: Caller<'_, State>| -> Result<(i64, i64), Error> {
                Ok(c.data_mut().storage_mut()?.provider_open())
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "block_alloc",
            |mut c: Caller<'_, State>, p: i64, n: i64| -> Result<(i64, i64, i64), Error> {
                c.data_mut()
                    .storage_mut()?
                    .block_alloc(p, n)
                    .map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "block_len",
            |c: Caller<'_, State>, b: i64| -> Result<(i64, i64), Error> {
                c.data().storage()?.block_len(b).map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "block_get",
            |c: Caller<'_, State>, b: i64, i: i64| -> Result<(i64, i64, i64), Error> {
                c.data().storage()?.block_get(b, i).map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "block_push",
            |mut c: Caller<'_, State>, b: i64, v: i64| -> Result<(i64, i64, i64), Error> {
                c.data_mut()
                    .storage_mut()?
                    .block_push(b, v)
                    .map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "block_set",
            |mut c: Caller<'_, State>, b: i64, i: i64, v: i64| -> Result<(i64, i64, i64), Error> {
                c.data_mut()
                    .storage_mut()?
                    .block_set(b, i, v)
                    .map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "block_close",
            |mut c: Caller<'_, State>, b: i64| -> Result<(), Error> {
                c.data_mut()
                    .storage_mut()?
                    .block_close(b)
                    .map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            abi,
            "provider_close",
            |mut c: Caller<'_, State>, p: i64| -> Result<(i64, i64), Error> {
                c.data_mut()
                    .storage_mut()?
                    .provider_close(p)
                    .map_err(Error::new)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            host_storage::OUTPUT_ABI,
            "block_publish",
            move |mut c: Caller<'_, State>, block: i64| -> Result<(i64, i64), Error> {
                if !output {
                    return Err(Error::new("artifact output not authorized"));
                }
                c.data_mut()
                    .storage_mut()?
                    .publish(block)
                    .map_err(Error::new)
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
    if store.data().live || store.data().storage.as_ref().is_some_and(|s| !s.settled()) {
        return Err("explicit backing owner/domain was not settled".into());
    }
    let publication = store
        .data_mut()
        .storage
        .as_mut()
        .map(host_storage::Storage::take_publication)
        .transpose()?
        .flatten();
    Ok((Value::U64(result as u64), publication))
}
