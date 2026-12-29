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
                        (host_source::ABI, "source_open") if host.source_files() => {
                            (vec![V::I64; 3], vec![V::I64; 2])
                        }
                        (host_source::ABI, "source_read") if host.source_files() => {
                            (vec![V::I64; 3], vec![V::I64; 4])
                        }
                        (host_source::ABI, "source_close") if host.source_files() => {
                            (vec![V::I64], vec![])
                        }
                        (host_storage::ABI, "provider_open") if host.storage() => {
                            (vec![], vec![V::I64; 2])
                        }
                        (
                            host_storage::ABI,
                            "block_alloc" | "block_get" | "block_push" | "block_truncate",
                        ) if host.storage() => (vec![V::I64; 2], vec![V::I64; 3]),
                        (host_storage::ABI, "block_len" | "provider_close") if host.storage() => {
                            (vec![V::I64], vec![V::I64; 2])
                        }
                        (host_storage::ABI, "block_set") if host.storage() => {
                            (vec![V::I64; 3], vec![V::I64; 3])
                        }
                        (host_storage::OUTPUT_ABI, "block_publish") if host.output() => {
                            (vec![V::I64], vec![V::I64; 2])
                        }
                        (host_storage::DIAG_ABI, "block_report") if host.diagnostics() => {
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
            + 3 * usize::from(host.source_files())
            + 8 * usize::from(host.storage())
            + usize::from(names.contains(&(host_storage::ABI, "block_truncate")))
            + usize::from(host.output())
            + usize::from(host.diagnostics())
        || host.diagnostics()
            && (!host.input()
                || !host.storage()
                || !host.output()
                || !names.contains(&(host_storage::DIAG_ABI, "block_report"))
                || !names.contains(&(host_storage::OUTPUT_ABI, "block_publish")))
    {
        return Err("incomplete explicit backing owner protocol".into());
    }
    Ok(())
}
/// One execution's explicitly authorized, uniquely owned input backing.
/// The original byte vector is moved into the state, never copied; no path
/// or filesystem authority is stored here or exposed by the guest ABI.
pub(super) struct InputOwner {
    bytes: Option<Vec<u8>>,
    live: bool,
    opened: bool,
}
impl InputOwner {
    pub(super) fn new(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err("authorized input exceeds 64 MiB bound".into());
        }
        Ok(Self {
            bytes: Some(bytes),
            live: false,
            opened: false,
        })
    }
    pub(super) fn optional(bytes: Option<Vec<u8>>) -> Result<Self, String> {
        match bytes {
            Some(bytes) => Self::new(bytes),
            None => Ok(Self {
                bytes: None,
                live: false,
                opened: false,
            }),
        }
    }
    pub(super) fn settled(&self) -> bool {
        !self.live
    }
    // Retain only an authorized source length for diagnostic span validation;
    // a settled Input no longer exposes bytes through the guest ABI.
    fn authorized_len(&self) -> Option<usize> {
        self.bytes.as_ref().map(Vec::len)
    }
    fn check(&self, handle: i64) -> Result<&[u8], Error> {
        if !self.live || handle != HANDLE {
            return Err(Error::new("invalid or expired input owner"));
        }
        self.bytes
            .as_deref()
            .ok_or_else(|| Error::new("input not authorized"))
    }
    fn open(&mut self) -> (i64, i64) {
        if self.opened || self.bytes.is_none() {
            (1, 1)
        } else {
            self.opened = true;
            self.live = true;
            (0, HANDLE)
        }
    }
    fn len(&self, handle: i64) -> Result<(i64, i64), Error> {
        Ok((self.check(handle)?.len() as i64, handle))
    }
    fn byte(&self, handle: i64, index: i64) -> Result<(i64, i64), Error> {
        let bytes = self.check(handle)?;
        let byte = bytes
            .get(
                usize::try_from(index as u64)
                    .map_err(|_| Error::new("input offset out of bounds"))?,
            )
            .ok_or_else(|| Error::new("input offset out of bounds"))?;
        Ok((i64::from(*byte), handle))
    }
    fn close(&mut self, handle: i64) -> Result<(), Error> {
        self.check(handle)?;
        self.live = false;
        Ok(())
    }
}

/// Register the exact same input protocol for any execution state containing
/// an InputOwner. The accessor selects only that execution's owned backing.
pub(super) fn register_input<S: 'static>(
    linker: &mut Linker<S>,
    access: fn(&mut S) -> &mut InputOwner,
) -> Result<(), String> {
    linker
        .func_wrap(ABI, "input_open", move |mut c: Caller<'_, S>| {
            access(c.data_mut()).open()
        })
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_len",
            move |mut c: Caller<'_, S>, handle: i64| -> Result<(i64, i64), Error> {
                access(c.data_mut()).len(handle)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_byte",
            move |mut c: Caller<'_, S>, handle: i64, index: i64| -> Result<(i64, i64), Error> {
                access(c.data_mut()).byte(handle, index)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "input_close",
            move |mut c: Caller<'_, S>, handle: i64| -> Result<(), Error> {
                access(c.data_mut()).close(handle)
            },
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

struct State {
    input: InputOwner,
    storage: Option<host_storage::Storage>,
    sources: Option<host_source::Sources>,
}
impl State {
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
) -> Result<(Value, Option<PublishedBytes>, Option<PublishedDiagnostics>), String> {
    execute_backing(artifact, fuel, bytes, words, output, None)
}
pub(super) fn execute_backing(
    artifact: &Artifact,
    fuel: u64,
    bytes: Option<Vec<u8>>,
    words: Option<usize>,
    output: bool,
    sources: Option<Vec<SourceBinding>>,
) -> Result<(Value, Option<PublishedBytes>, Option<PublishedDiagnostics>), String> {
    if !artifact.host.backing()
        || artifact.host.source_files() != sources.is_some()
        || artifact.host.input() != bytes.is_some()
        || artifact.host.storage() != words.is_some()
        || artifact.host.output() != output
    {
        return Err("explicit input/storage authorizations must match the artifact".into());
    }
    let input = InputOwner::optional(bytes)?;
    let storage = words.map(host_storage::Storage::new).transpose()?;
    let sources = sources.map(host_source::Sources::new).transpose()?;
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = WasmiModule::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(
        &engine,
        State {
            input,
            storage,
            sources,
        },
    );
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<State>::new(&engine);
    register_input(&mut linker, |s| &mut s.input)?;
    if artifact.host.source_files() {
        linker
            .func_wrap(
                host_source::ABI,
                "source_open",
                |mut c: Caller<'_, State>,
                 len: i64,
                 lo: i64,
                 hi: i64|
                 -> Result<(i64, i64), Error> {
                    c.data_mut()
                        .sources
                        .as_mut()
                        .ok_or_else(|| Error::new("source authority not authorized"))?
                        .open(len, lo, hi)
                        .map_err(Error::new)
                },
            )
            .map_err(|e| e.to_string())?;
        linker
            .func_wrap(
                host_source::ABI,
                "source_read",
                |mut c: Caller<'_, State>,
                 file: i64,
                 block: i64,
                 count: i64|
                 -> Result<(i64, i64, i64, i64), Error> {
                    let state = c.data_mut();
                    let sources = state
                        .sources
                        .as_mut()
                        .ok_or_else(|| Error::new("source authority not authorized"))?;
                    let storage = state
                        .storage
                        .as_mut()
                        .ok_or_else(|| Error::new("storage not authorized"))?;
                    sources
                        .read(storage, file, block, count)
                        .map_err(Error::new)
                },
            )
            .map_err(|e| e.to_string())?;
        linker
            .func_wrap(
                host_source::ABI,
                "source_close",
                |mut c: Caller<'_, State>, file: i64| -> Result<(), Error> {
                    c.data_mut()
                        .sources
                        .as_mut()
                        .ok_or_else(|| Error::new("source authority not authorized"))?
                        .close(file)
                        .map_err(Error::new)
                },
            )
            .map_err(|e| e.to_string())?;
    }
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
            "block_truncate",
            |mut c: Caller<'_, State>, b: i64, len: i64| -> Result<(i64, i64, i64), Error> {
                c.data_mut()
                    .storage_mut()?
                    .block_truncate(b, len)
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
    let diagnostics = artifact.host.diagnostics() && output;
    linker
        .func_wrap(
            host_storage::DIAG_ABI,
            "block_report",
            move |mut c: Caller<'_, State>, block: i64| -> Result<(i64, i64), Error> {
                if !diagnostics {
                    return Err(Error::new("diagnostic output not authorized"));
                }
                let input_len = c
                    .data()
                    .input
                    .authorized_len()
                    .ok_or_else(|| Error::new("diagnostic source input not authorized"))?;
                c.data_mut()
                    .storage_mut()?
                    .publish_diagnostics(block, input_len)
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
    if !store.data().input.settled()
        || store.data().storage.as_ref().is_some_and(|s| !s.settled())
        || store.data().sources.as_ref().is_some_and(|s| !s.settled())
    {
        return Err("explicit backing owner/domain was not settled".into());
    }
    let publication = store
        .data_mut()
        .storage
        .as_mut()
        .map(host_storage::Storage::take_publication)
        .transpose()?
        .flatten();
    let diagnostics = store
        .data_mut()
        .storage
        .as_mut()
        .map(host_storage::Storage::take_diagnostics)
        .transpose()?
        .flatten();
    Ok((Value::U64(result as u64), publication, diagnostics))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reusable_input_owner_enforces_single_open_and_exact_handle() {
        let mut owner = InputOwner::new(vec![9, 27]).unwrap();
        assert!(owner.settled());
        assert!(owner.len(HANDLE).is_err());
        assert_eq!(owner.open(), (0, HANDLE));
        assert!(!owner.settled());
        assert_eq!(owner.open(), (1, 1));
        assert!(owner.len(HANDLE + 1).is_err());
        assert_eq!(owner.len(HANDLE).unwrap(), (2, HANDLE));
        assert_eq!(owner.byte(HANDLE, 1).unwrap(), (27, HANDLE));
        assert!(owner.byte(HANDLE, -1).is_err());
        assert!(owner.byte(HANDLE, 2).is_err());
        assert!(owner.close(HANDLE + 1).is_err());
        assert!(!owner.settled());
        owner.close(HANDLE).unwrap();
        assert!(owner.settled());
        assert!(owner.close(HANDLE).is_err());
        assert_eq!(owner.open(), (1, 1));
    }

    #[test]
    fn exact_imports_register_in_an_independent_execution_state() {
        struct OtherState {
            input: InputOwner,
            marker: u64,
        }
        let engine = Engine::default();
        let mut linker = Linker::<OtherState>::new(&engine);
        register_input(&mut linker, |state| &mut state.input).unwrap();
        let module = WasmiModule::new(
            &engine,
            wat::parse_str(
                r#"(module
                    (import "natk.input.v1" "input_open" (func $open (result i64 i64)))
                    (import "natk.input.v1" "input_len" (func $len (param i64) (result i64 i64)))
                    (import "natk.input.v1" "input_byte" (func $byte (param i64 i64) (result i64 i64)))
                    (import "natk.input.v1" "input_close" (func $close (param i64)))
                    (func (export "run") (result i64) (local $handle i64) (local $n i64)
                        call $open local.set $handle drop
                        local.get $handle call $len local.set $handle local.set $n
                        local.get $handle i64.const 0 call $byte local.set $handle
                        local.get $n i64.add
                        local.get $handle call $close))"#,
            )
            .unwrap(),
        )
        .unwrap();
        let mut store = Store::new(
            &engine,
            OtherState {
                input: InputOwner::new(vec![80, 90]).unwrap(),
                marker: 7,
            },
        );
        let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
        assert_eq!(
            instance
                .get_typed_func::<(), i64>(&store, "run")
                .unwrap()
                .call(&mut store, ())
                .unwrap(),
            82
        );
        assert!(store.data().input.settled());
        assert_eq!(store.data().marker, 7);
    }

    #[test]
    fn absent_input_authority_stays_settled() {
        let mut owner = InputOwner::optional(None).unwrap();
        assert_eq!(owner.open(), (1, 1));
        assert!(owner.settled());
        assert!(owner.byte(HANDLE, 0).is_err());
    }
}
