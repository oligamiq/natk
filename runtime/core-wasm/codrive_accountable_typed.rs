//! Typed-test ABI adaptation of the actual registered-scope provider.
//! All reference lanes roundtrip explicitly in source parameter order.
//! Issued offers have their own bounded one-shot custody, distinct from
//! recipient reservations which can be revoked. No guest syntax/ABI claim
//! for the separate older raw profiles.
use super::*;

struct TypedState {
    account: AccountableTaskState,
    issued: Vec<Option<Offer>>,
}

impl TypedState {
    fn new() -> Result<Self, ScopeError> {
        Ok(Self {
            account: AccountableTaskState::new()?,
            issued: vec![None; 2],
        })
    }
    fn new_configured(capacity: TypedScopeCapacity) -> Result<Self, ScopeError> {
        let account = AccountableTaskState::new_configured(capacity)?;
        let mut issued = Vec::new();
        issued
            .try_reserve_exact(capacity.offers)
            .map_err(|_| ScopeError::Full)?;
        issued.resize(capacity.offers, None);
        Ok(Self { account, issued })
    }
    fn finish(&self) -> Result<DriveReport, ScopeError> {
        if self.issued.iter().any(Option::is_some) {
            return Err(ScopeError::Busy);
        }
        self.account.finish()
    }
    fn pool_close(&mut self, pool: i64) -> Result<(i64, i64), Error> {
        self.account.check_mutation().map_err(raw_error)?;
        self.account.state.check_pool(pool)?;
        if self.issued.iter().any(Option::is_some) {
            return Ok((1, pool));
        }
        self.account.close_pool().map_err(raw_error)
    }
    fn scope_open(&mut self, pool: i64, capacity: i64) -> Result<(i64, i64, i64), Error> {
        self.account.check_mutation().map_err(raw_error)?;
        self.account.state.check_pool(pool)?;
        let Ok(capacity) = usize::try_from(capacity) else {
            return Ok((1, 1, pool));
        };
        if capacity == 0 || capacity > self.account.members.len() {
            return Ok((1, 1, pool));
        }
        match self.account.open_scope(capacity) {
            Ok(key) => Ok((0, self.account.scope(key).map_err(raw_error)?.raw, pool)),
            Err(ScopeError::Full | ScopeError::Exhausted) => Ok((1, 1, pool)),
            Err(e) => Err(raw_error(e)),
        }
    }
    fn scope_key(&self, raw: i64) -> Result<ScopeKey, Error> {
        self.account.key_for_raw(raw).map_err(raw_error)
    }
    // Validate global current role and real access authority before
    // checking the requested scope association. A valid owner in a
    // different scope is an ordinary refusal with its original token;
    // stale/forged/hidden mailbox/wrong-role token is abnormal.
    fn actual_owner(&self, token: i64, ticket: bool) -> Result<(usize, Member), Error> {
        self.account.check_mutation().map_err(raw_error)?;
        let index = self.account.state.index(token)?;
        let member = self.account.members[index]
            .filter(|m| m.token == token && m.mailbox.is_none())
            .ok_or_else(|| raw_error(ScopeError::Invalid))?;
        self.account.scope(member.scope).map_err(raw_error)?;
        let valid = if ticket {
            matches!(
                &self.account.state.entries[index],
                Some((_, Owned::JoinTicket(_)))
            )
        } else {
            matches!(
                &self.account.state.entries[index],
                Some((_, Owned::Task(_)))
            )
        };
        if !valid {
            return Err(raw_error(ScopeError::Invalid));
        }
        Ok((index, member))
    }
    fn issued_index(&self, token: i64) -> Result<usize, Error> {
        self.issued
            .iter()
            .position(|o| o.is_some_and(|o| o.nonce == token as u64))
            .ok_or_else(|| raw_error(ScopeError::Invalid))
    }
    fn scope_accept(
        &mut self,
        dest_raw: i64,
        source_raw: i64,
        task: i64,
    ) -> Result<(i64, i64, i64, i64, i64), Error> {
        let dest = self.scope_key(dest_raw)?;
        let source = self.scope_key(source_raw)?;
        let (_, member) = self.actual_owner(task, false)?;
        let refuse = || Ok((1, 1, dest_raw, source_raw, task));
        if member.scope != source || source == dest {
            return refuse();
        }
        // Preflight independent issued handle storage BEFORE mutating
        // actual destination acceptance. No leaked reservation if full.
        let Some(slot) = self.issued.iter().position(Option::is_none) else {
            return refuse();
        };
        match self.account.accept(dest, source, task) {
            Ok(offer) => {
                self.issued[slot] = Some(offer);
                Ok((0, offer.nonce as i64, dest_raw, source_raw, task))
            }
            Err(ScopeError::Full | ScopeError::Exhausted) => refuse(),
            Err(e) => Err(raw_error(e)),
        }
    }
    fn dispose_offer(&mut self, token: i64) -> Result<(), Error> {
        self.account.check_mutation().map_err(raw_error)?;
        let index = self.issued_index(token)?;
        let offer = self.issued[index].expect("validated issued owner");
        // A closed/replaced/cancelled destination may have no reservation.
        // The independently issued Offer still exists until this explicit
        // consuming call. Never touch a different generation's reservation.
        if self
            .account
            .scope(offer.destination)
            .is_ok_and(|s| s.accepted == Some(offer))
        {
            self.account
                .revoke(offer.destination, offer)
                .map_err(raw_error)?;
        }
        self.issued[index] = None;
        Ok(())
    }
    fn task_transfer(
        &mut self,
        scope_raw: i64,
        task: i64,
        offer_raw: i64,
    ) -> Result<(i64, i64, i64, i64), Error> {
        let source = self.scope_key(scope_raw)?;
        let (_, member) = self.actual_owner(task, false)?;
        let index = self.issued_index(offer_raw)?;
        let offer = self.issued[index].expect("validated issued owner");
        if member.scope != source {
            return Ok((1, task, offer_raw, scope_raw));
        }
        match self.account.transfer(source, task, offer) {
            Ok(receipt) => {
                self.issued[index] = None;
                Ok((0, receipt.nonce as i64, 0, scope_raw))
            }
            Err(TransferFailure::Refused { original, .. }) => {
                Ok((1, original, offer_raw, scope_raw))
            }
            Err(TransferFailure::InvalidSource) => Err(raw_error(ScopeError::Invalid)),
        }
    }
    fn scope_claim(&mut self, scope_raw: i64, receipt_raw: i64) -> Result<(i64, i64, i64), Error> {
        self.account.check_mutation().map_err(raw_error)?;
        let destination = self.scope_key(scope_raw)?;
        let entry = self
            .account
            .members
            .iter()
            .position(|m| m.is_some_and(|m| m.mailbox == Some(receipt_raw as u64)))
            .ok_or_else(|| raw_error(ScopeError::Invalid))?;
        let member = self.account.members[entry].expect("validated receipt");
        self.account.scope(member.scope).map_err(raw_error)?;
        if !matches!(&self.account.state.entries[entry],Some((token,Owned::Task(_))) if *token==member.token)
        {
            return Err(raw_error(ScopeError::Invalid));
        }
        if member.scope != destination {
            return Ok((1, receipt_raw, scope_raw));
        }
        match self.account.claim(
            destination,
            Receipt {
                destination,
                entry,
                nonce: receipt_raw as u64,
            },
        ) {
            Ok(task) => Ok((0, task, scope_raw)),
            Err(ScopeError::Exhausted) => Ok((1, receipt_raw, scope_raw)),
            Err(e) => Err(raw_error(e)),
        }
    }
    fn request_cancel(&self, scope_raw: i64, task: i64) -> Result<(i32, i64, i64), Error> {
        let scope = self.scope_key(scope_raw)?;
        let (_, member) = self.actual_owner(task, false)?;
        if member.scope != scope {
            return Ok((0, scope_raw, task));
        }
        self.account
            .request_cancel(scope, task)
            .map_err(raw_error)?;
        Ok((1, scope_raw, task))
    }
    fn prepare_join(&mut self, scope_raw: i64, task: i64) -> Result<(i64, i64, i64), Error> {
        let scope = self.scope_key(scope_raw)?;
        let (_, member) = self.actual_owner(task, false)?;
        if member.scope != scope {
            return Ok((1, task, scope_raw));
        }
        let ticket = self
            .account
            .prepare(scope, task, JoinPolicy::Ordinary)
            .map_err(raw_error)?;
        Ok((0, ticket, scope_raw))
    }
    fn poll_join(&mut self, scope_raw: i64, ticket: i64) -> Result<(i64, i64, i64, i64), Error> {
        let scope = self.scope_key(scope_raw)?;
        let (_, member) = self.actual_owner(ticket, true)?;
        if member.scope != scope {
            return Ok((2, 0, scope_raw, ticket));
        }
        let (ready, same) = self.account.poll_join(scope, ticket).map_err(raw_error)?;
        Ok((ready, 0, scope_raw, same))
    }
    fn take_join(&mut self, scope_raw: i64, ticket: i64) -> Result<(i64, i64, i64), Error> {
        let scope = self.scope_key(scope_raw)?;
        let (index, member) = self.actual_owner(ticket, true)?;
        if member.scope != scope {
            return Ok((3, ticket, scope_raw));
        }
        let Some((_, Owned::JoinTicket(t))) = &self.account.state.entries[index] else {
            unreachable!()
        };
        if !t.driven_ready || !t.operation.ready() {
            return Ok((3, ticket, scope_raw));
        }
        let (tag, value) = self.account.take_join(scope, ticket).map_err(raw_error)?;
        Ok((tag, value, scope_raw))
    }
    fn op_take(&mut self, op: i64) -> Result<(i64, i64), Error> {
        self.account.check_mutation().map_err(raw_error)?;
        let index = self.account.state.index(op)?;
        let Some((_, Owned::Op(operation))) = &self.account.state.entries[index] else {
            return Err(raw_error(ScopeError::Invalid));
        };
        if !operation.ready() {
            return Ok((3, op));
        }
        self.account.state.op_take(op)
    }
    fn test_event(
        &self,
        scope_raw: i64,
        token: i64,
        ticket: bool,
        release: bool,
    ) -> Result<(i32, i64, i64), Error> {
        let scope = self.scope_key(scope_raw)?;
        let (index, member) = self.actual_owner(token, ticket)?;
        if member.scope != scope {
            return Ok((0, scope_raw, token));
        }
        let op = match &self.account.state.entries[index] {
            Some((_, Owned::Task(op))) => op,
            Some((_, Owned::JoinTicket(t))) if !t.driven_ready => &t.operation,
            _ => return Ok((0, scope_raw, token)),
        };
        op.test_event(&self.account.state.driver, release)?;
        Ok((1, scope_raw, token))
    }
}

pub(super) fn has_namespace(bytes: &[u8]) -> Result<bool, String> {
    use wasmparser::{Parser, Payload};
    for p in Parser::new(0).parse_all(bytes) {
        if let Payload::ImportSection(s) = p.map_err(|e| e.to_string())? {
            for i in s.into_imports() {
                if matches!(
                    i.map_err(|e| e.to_string())?.module,
                    SCOPE_TYPED_ABI | SCOPE_TYPED_PARENT_GRAPH_ABI
                ) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
pub(super) fn verify_imports(bytes: &[u8]) -> Result<(), String> {
    inspect_imports(bytes).map(|_| ())
}
fn inspect_imports(bytes: &[u8]) -> Result<Option<Vec<wasmparser::ValType>>, String> {
    use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType as V};
    let mut types = vec![];
    let mut defs = vec![];
    let mut names = std::collections::HashSet::new();
    let mut entry = None;
    let mut resume = None;
    let mut marker: Option<(u32, Vec<V>)> = None;
    let mut calls = Vec::new();
    let mut body_count = 0u32;
    for p in Parser::new(0).parse_all(bytes) {
        match p.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    if i.module == SCOPE_TYPED_PARENT_GRAPH_ABI {
                        let TypeRef::Func(index) = i.ty else {
                            return Err("scope graph marker must be function".into());
                        };
                        let ty = types
                            .get(index as usize)
                            .ok_or("scope graph missing type")?;
                        let params = ty.params();
                        if i.name != "edge_0"
                            || marker.is_some()
                            || !(1..=17).contains(&params.len())
                            || params[0] != V::I64
                            || !params.iter().all(|v| matches!(v, V::I32 | V::I64))
                            || ty.results() != [V::I64]
                        {
                            return Err(
                                "typed accountable scope graph marker signature mismatch".into()
                            );
                        }
                        marker = Some((names.len() as u32, params.to_vec()));
                        continue;
                    }
                    if i.module != SCOPE_TYPED_ABI || !names.insert(i.name) {
                        return Err("mixed or duplicate typed accountable scope capability".into());
                    }
                    let TypeRef::Func(index) = i.ty else {
                        return Err("scope import must be function".into());
                    };
                    let (params, results) = match i.name {
                        "scoped_pool_open" => (vec![], vec![V::I64; 2]),
                        "scoped_pool_close" | "scoped_op_take" | "scoped_scope_close" => {
                            (vec![V::I64], vec![V::I64; 2])
                        }
                        "scoped_op_new" => (vec![V::I64, V::I32, V::I64], vec![V::I64; 3]),
                        "scoped_op_stop" => (vec![V::I64], vec![V::I64]),
                        "scoped_offer_dispose" => (vec![V::I64], vec![]),
                        "scoped_scope_open"
                        | "scoped_task_spawn"
                        | "scoped_scope_claim"
                        | "scoped_task_prepare_join"
                        | "scoped_task_take_join" => (vec![V::I64; 2], vec![V::I64; 3]),
                        "scoped_scope_accept" => (vec![V::I64; 3], vec![V::I64; 5]),
                        "scoped_task_transfer" => (vec![V::I64; 3], vec![V::I64; 4]),
                        "scoped_task_poll_join" => (vec![V::I64; 2], vec![V::I64; 4]),
                        "scoped_task_request_cancel"
                        | "scoped_test_task_release"
                        | "scoped_test_task_terminal"
                        | "scoped_test_ticket_release"
                        | "scoped_test_ticket_terminal" => {
                            (vec![V::I64; 2], vec![V::I32, V::I64, V::I64])
                        }
                        _ => return Err("unknown typed accountable scope import".into()),
                    };
                    if !types
                        .get(index as usize)
                        .is_some_and(|ty| ty.params() == params && ty.results() == results)
                    {
                        return Err("typed accountable scope ABI signature mismatch".into());
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    defs.push(f.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.kind != ExternalKind::Func {
                        return Err("scope exports must be functions".into());
                    }
                    match e.name {
                        ENTRY if entry.replace(e.index).is_none() => {}
                        "__natk_resume" if resume.replace(e.index).is_none() => {}
                        _ => return Err("typed accountable scope invalid exports".into()),
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                if let Some((index, _)) = &marker {
                    let caller = (names.len() as u32 + 1)
                        .checked_add(body_count)
                        .ok_or("scope body index overflow")?;
                    let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                    let mut armed = false;
                    while !reader.eof() {
                        let op = reader.read().map_err(|e| e.to_string())?;
                        if armed && !matches!(op, Operator::Return) {
                            return Err("scope marker must immediately Return".into());
                        }
                        armed = false;
                        if let Operator::Call { function_index } = op {
                            calls.push((caller, function_index));
                            armed = function_index == *index;
                        }
                    }
                    if armed {
                        return Err("scope marker missing Return".into());
                    }
                }
                body_count = body_count
                    .checked_add(1)
                    .ok_or("scope body count overflow")?;
            }
            _ => {}
        }
    }
    if names.len() != SCOPE_TYPED_NAMES.len() {
        return Err("incomplete typed accountable scope import group".into());
    }
    let imported = names.len() + usize::from(marker.is_some());
    let defined = |index: u32| {
        (index as usize)
            .checked_sub(imported)
            .and_then(|i| defs.get(i))
            .and_then(|i| types.get(*i as usize))
    };
    let entry = entry.ok_or("typed accountable scope defined entry required")?;
    let ty = defined(entry).ok_or("typed accountable scope defined entry required")?;
    if let Some((index, params)) = marker {
        let resume = resume.ok_or("scope graph resume missing")?;
        let res = defined(resume).ok_or("scope graph resume must be defined")?;
        let mut expected = params.clone();
        expected.push(V::I64);
        if entry == resume
            || !ty.params().is_empty()
            || ty.results() != [V::I32, V::I64]
            || res.params() != expected
            || res.results() != [V::I32, V::I64]
        {
            return Err("typed accountable scope graph stage mismatch".into());
        }
        let mut markers = 0;
        for (caller, callee) in calls {
            if callee == entry || callee == resume {
                return Err("scope graph stages only host invoked".into());
            }
            if callee == index {
                if caller != entry {
                    return Err("scope marker outside root".into());
                }
                markers += 1;
            }
        }
        if markers != 1 {
            return Err("scope graph requires exactly one actual marker".into());
        }
        Ok(Some(params))
    } else {
        if resume.is_some() || !ty.params().is_empty() || ty.results() != [V::I64] {
            return Err("typed accountable scope scalar entry signature mismatch".into());
        }
        Ok(None)
    }
}
pub(super) fn execute(
    artifact: &Artifact,
    fuel: u64,
    events: Option<VecDeque<TaskSetParentEvent>>,
    capacity: Option<TypedScopeCapacity>,
) -> Result<(Value, DriveReport), String> {
    if artifact.host != HostKind::CoDriveTest {
        return Err("explicit typed accountable scope test capability required".into());
    }
    let graph = inspect_imports(artifact.wasm())?;
    if graph.is_some() != events.is_some() {
        return Err("explicit typed accountable scope graph capability mismatch".into());
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = WasmiModule::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut state = match capacity {
        Some(capacity) => TypedState::new_configured(capacity),
        None => TypedState::new(),
    }
    .map_err(|e| format!("typed accountable scope configuration: {e:?}"))?;
    state.account.parent_events = events.unwrap_or_default();
    let mut store = Store::new(&engine, state);
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<TypedState>::new(&engine);
    macro_rules! host {
        ($name:literal,$f:expr) => {
            linker
                .func_wrap(SCOPE_TYPED_ABI, $name, $f)
                .map_err(|e| e.to_string())?;
        };
    }
    host!(
        "scoped_pool_open",
        |mut c: Caller<'_, TypedState>| -> Result<(i64, i64), Error> {
            if c.data().account.scope_frame.is_some() {
                return Err(invalid("typed accountable scope frame already transferred"));
            }
            Ok(c.data_mut().account.open_pool())
        }
    );
    host!(
        "scoped_pool_close",
        |mut c: Caller<'_, TypedState>, p: i64| c.data_mut().pool_close(p)
    );
    host!("scoped_op_new", |mut c: Caller<'_, TypedState>,
                            p: i64,
                            pending: i32,
                            v: i64|
     -> Result<(i64, i64, i64), Error> {
        c.data().account.check_mutation().map_err(raw_error)?;
        c.data_mut().account.state.new_op(p, pending, v)
    });
    host!("scoped_op_stop", |mut c: Caller<'_, TypedState>,
                             op: i64|
     -> Result<i64, Error> {
        c.data().account.check_mutation().map_err(raw_error)?;
        c.data_mut().account.state.op_stop(op)
    });
    host!("scoped_op_take", |mut c: Caller<'_, TypedState>,
                             op: i64| c
        .data_mut()
        .op_take(op));
    host!(
        "scoped_scope_open",
        |mut c: Caller<'_, TypedState>, p: i64, n: i64| c.data_mut().scope_open(p, n)
    );
    host!(
        "scoped_scope_close",
        |mut c: Caller<'_, TypedState>, scope: i64| c.data_mut().account.raw_scope_close(scope)
    );
    host!("scoped_task_spawn", |mut c: Caller<'_, TypedState>,
                                scope: i64,
                                op: i64|
     -> Result<(i64, i64, i64), Error> {
        let key = c.data().scope_key(scope)?;
        let (tag, owner) = c.data_mut().account.spawn(key, op).map_err(raw_error)?;
        Ok((tag, owner, scope))
    });
    host!(
        "scoped_scope_accept",
        |mut c: Caller<'_, TypedState>, d: i64, s: i64, t: i64| c.data_mut().scope_accept(d, s, t)
    );
    host!(
        "scoped_offer_dispose",
        |mut c: Caller<'_, TypedState>, o: i64| c.data_mut().dispose_offer(o)
    );
    host!(
        "scoped_task_transfer",
        |mut c: Caller<'_, TypedState>, s: i64, t: i64, o: i64| c.data_mut().task_transfer(s, t, o)
    );
    host!(
        "scoped_scope_claim",
        |mut c: Caller<'_, TypedState>, d: i64, r: i64| c.data_mut().scope_claim(d, r)
    );
    host!(
        "scoped_task_request_cancel",
        |c: Caller<'_, TypedState>, s: i64, t: i64| c.data().request_cancel(s, t)
    );
    host!(
        "scoped_task_prepare_join",
        |mut c: Caller<'_, TypedState>, s: i64, t: i64| c.data_mut().prepare_join(s, t)
    );
    host!(
        "scoped_task_poll_join",
        |mut c: Caller<'_, TypedState>, s: i64, t: i64| c.data_mut().poll_join(s, t)
    );
    host!(
        "scoped_task_take_join",
        |mut c: Caller<'_, TypedState>, s: i64, t: i64| c.data_mut().take_join(s, t)
    );
    host!(
        "scoped_test_task_release",
        |c: Caller<'_, TypedState>, s: i64, t: i64| c.data().test_event(s, t, false, true)
    );
    host!(
        "scoped_test_task_terminal",
        |c: Caller<'_, TypedState>, s: i64, t: i64| c.data().test_event(s, t, false, false)
    );
    host!(
        "scoped_test_ticket_release",
        |c: Caller<'_, TypedState>, s: i64, t: i64| c.data().test_event(s, t, true, true)
    );
    host!(
        "scoped_test_ticket_terminal",
        |c: Caller<'_, TypedState>, s: i64, t: i64| c.data().test_event(s, t, true, false)
    );
    if let Some(params) = &graph {
        let params = params.iter().map(|v| match v {
            wasmparser::ValType::I32 => wasmi::ValType::I32,
            wasmparser::ValType::I64 => wasmi::ValType::I64,
            _ => unreachable!("verified scalar frame"),
        });
        linker
            .func_new(
                SCOPE_TYPED_PARENT_GRAPH_ABI,
                "edge_0",
                wasmi::FuncType::new(params, [wasmi::ValType::I64]),
                |mut c: Caller<'_, TypedState>, args: &[wasmi::Val], results: &mut [wasmi::Val]| {
                    let token = c.data_mut().account.mark_scope(args)?;
                    results[0] = wasmi::Val::I64(token);
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    let value = if graph.is_some() {
        store.data_mut().account.graph_stage = Some(false);
        let (status, payload) = instance
            .get_typed_func::<(), (i32, i64)>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?;
        store.data_mut().account.graph_stage = None;
        store.data_mut().account.state.guest_start_returns += 1;
        match status {
            0 => {
                if store.data().account.scope_frame.is_some() {
                    return Err("scope graph terminal abandoned frozen frame".into());
                }
                payload
            }
            1 => {
                let (mut args, reason) = store
                    .data_mut()
                    .account
                    .drive_scope_after_return(payload, WATCHDOG)
                    .map_err(|e| e.to_string())?;
                args.push(wasmi::Val::I64(reason));
                let resume = instance
                    .get_func(&store, "__natk_resume")
                    .ok_or("missing scope graph resume")?;
                let mut returned = [wasmi::Val::I32(0), wasmi::Val::I64(0)];
                store.data_mut().account.graph_stage = Some(true);
                store.data_mut().account.state.guest_resume_calls += 1;
                resume
                    .call(&mut store, &args, &mut returned)
                    .map_err(|e| e.to_string())?;
                store.data_mut().account.graph_stage = None;
                let [wasmi::Val::I32(0), wasmi::Val::I64(value)] = returned else {
                    return Err("scope resume must terminate".into());
                };
                if store.data().account.scope_frame.is_some() {
                    return Err("scope resume abandoned frozen frame".into());
                }
                value
            }
            _ => return Err("invalid accountable scope graph status".into()),
        }
    } else {
        instance
            .get_typed_func::<(), i64>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?
    };
    let report = store
        .data()
        .finish()
        .map_err(|e| format!("typed accountable scope finish: {e:?}"))?;
    Ok((Value::U64(value as u64), report))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (TypedState, i64, i64) {
        let mut s = TypedState::new().unwrap();
        assert_eq!(s.account.open_pool(), (0, POOL));
        let (_, a, _) = s.scope_open(POOL, 2).unwrap();
        let (_, b, _) = s.scope_open(POOL, 2).unwrap();
        (s, a, b)
    }
    fn spawn(s: &mut TypedState, scope: i64, pending: i32, value: i64) -> i64 {
        let (tag, op, _) = s.account.state.new_op(POOL, pending, value).unwrap();
        assert_eq!(tag, 0);
        let key = s.scope_key(scope).unwrap();
        let (tag, t) = s.account.spawn(key, op).unwrap();
        assert_eq!(tag, 0);
        t
    }
    fn close(s: &mut TypedState, a: i64, b: i64) -> DriveReport {
        assert_eq!(s.account.raw_scope_close(a).unwrap(), (0, 0));
        assert_eq!(s.account.raw_scope_close(b).unwrap(), (0, 0));
        assert_eq!(s.pool_close(POOL).unwrap(), (0, 0));
        s.finish().unwrap()
    }
    fn prepare_and_take(s: &mut TypedState, scope: i64, task: i64) -> (i64, i64, i64) {
        let (tag, j, roundtrip) = s.prepare_join(scope, task).unwrap();
        assert_eq!((tag, roundtrip), (0, scope));
        assert_eq!(s.poll_join(scope, j).unwrap(), (1, 0, scope, j));
        s.take_join(scope, j).unwrap()
    }
    #[test]
    fn typed_scope_issued_offer_preflight_before_actual_reservation() {
        let (mut s, a, b) = setup();
        let t = spawn(&mut s, a, 0, 11);
        let (tag, o, _, _, _) = s.scope_accept(b, a, t).unwrap();
        assert_eq!(tag, 0);
        assert_eq!(s.account.raw_scope_close(b).unwrap(), (0, 0));
        let (_, b2, _) = s.scope_open(POOL, 2).unwrap();
        let (tag, o2, _, _, _) = s.scope_accept(b2, a, t).unwrap();
        assert_eq!(tag, 0);
        assert_eq!(s.account.raw_scope_close(b2).unwrap(), (0, 0));
        let (_, b3, _) = s.scope_open(POOL, 2).unwrap();
        assert_eq!(s.scope_accept(b3, a, t).unwrap(), (1, 1, b3, a, t));
        assert_eq!(
            s.account.scope(s.scope_key(b3).unwrap()).unwrap().accepted,
            None
        );
        assert_eq!(s.issued.iter().flatten().count(), 2);
        s.dispose_offer(o).unwrap();
        s.dispose_offer(o2).unwrap();
        let (tag, o3, _, _, _) = s.scope_accept(b3, a, t).unwrap();
        assert_eq!(tag, 0);
        let (tag, r, pad, scope) = s.task_transfer(a, t, o3).unwrap();
        assert_eq!((tag, pad, scope), (0, 0, a));
        assert!(s.issued.iter().all(Option::is_none));
        let (tag, owned, scope) = s.scope_claim(b3, r).unwrap();
        assert_eq!((tag, scope), (0, b3));
        assert_eq!(prepare_and_take(&mut s, b3, owned), (0, 11, b3));
        assert_eq!(close(&mut s, a, b3).workers_started, 0);
    }
    #[test]
    fn typed_scope_wrong_scope_and_pending_refuse_real_owners_with_exact_roundtrips() {
        let (mut s, a, b) = setup();
        let task = spawn(&mut s, a, 1, 91);
        assert_eq!(s.prepare_join(b, task).unwrap(), (1, task, b));
        assert_eq!(s.request_cancel(b, task).unwrap(), (0, b, task));
        let (tag, offer, rd, rs, rt) = s.scope_accept(b, a, task).unwrap();
        assert_eq!((tag, rd, rs, rt), (0, b, a, task));
        assert_eq!(
            s.task_transfer(b, task, offer).unwrap(),
            (1, task, offer, b)
        );
        let (tag, receipt, pad, scope) = s.task_transfer(a, task, offer).unwrap();
        assert_eq!((tag, pad, scope), (0, 0, a));
        assert!(s.task_transfer(a, task, offer).is_err());
        assert_eq!(s.scope_claim(a, receipt).unwrap(), (1, receipt, a));
        let (tag, t, scope) = s.scope_claim(b, receipt).unwrap();
        assert_eq!((tag, scope), (0, b));
        assert_ne!(t, task);
        let (tag, j, scope) = s.prepare_join(b, t).unwrap();
        assert_eq!((tag, scope), (0, b));
        assert_eq!(s.poll_join(a, j).unwrap(), (2, 0, a, j));
        assert_eq!(s.take_join(a, j).unwrap(), (3, j, a));
        assert_eq!(s.poll_join(b, j).unwrap(), (0, 0, b, j));
        assert_eq!(s.take_join(b, j).unwrap(), (3, j, b));
        assert_eq!(s.test_event(a, j, true, true).unwrap(), (0, a, j));
        assert_eq!(s.test_event(b, j, true, true).unwrap(), (1, b, j));
        assert_eq!(s.poll_join(b, j).unwrap(), (1, 0, b, j));
        assert_eq!(s.take_join(b, j).unwrap(), (0, 91, b));
        let report = close(&mut s, a, b);
        assert_eq!(
            (report.workers_started, report.stop_requests, report.settled),
            (1, 0, 1)
        );
    }
    #[test]
    fn typed_scope_revoked_offer_remains_explicitly_disposable_after_destination_close() {
        let (mut s, a, b) = setup();
        assert_eq!(s.scope_open(POOL, 0).unwrap(), (1, 1, POOL));
        assert_eq!(s.scope_open(POOL, -1).unwrap(), (1, 1, POOL));
        assert_eq!(s.scope_open(POOL, 3).unwrap(), (1, 1, POOL));
        let task = spawn(&mut s, a, 0, 66);
        let (tag, offer, _, _, _) = s.scope_accept(b, a, task).unwrap();
        assert_eq!(tag, 0);
        assert_eq!(s.account.raw_scope_close(b).unwrap(), (0, 0));
        assert_eq!(
            s.task_transfer(a, task, offer).unwrap(),
            (1, task, offer, a)
        );
        assert_eq!(prepare_and_take(&mut s, a, task), (0, 66, a));
        assert_eq!(s.account.raw_scope_close(a).unwrap(), (0, 0));
        assert_eq!(s.pool_close(POOL).unwrap(), (1, POOL));
        assert!(s.finish().is_err());
        s.dispose_offer(offer).unwrap();
        assert!(s.dispose_offer(offer).is_err());
        assert_eq!(s.pool_close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 0);
    }
    #[test]
    fn typed_scope_parent_revokes_reservation_not_issued_offer_or_other_scope_owner() {
        let (mut s, a, b) = setup();
        let source_task = spawn(&mut s, a, 0, 66);
        let dest_task = spawn(&mut s, b, 1, 91);
        let (tag, offer, _, _, _) = s.scope_accept(b, a, source_task).unwrap();
        assert_eq!(tag, 0);
        let (tag, ticket, scope) = s.prepare_join(b, dest_task).unwrap();
        assert_eq!((tag, scope), (0, b));
        let args = [
            wasmi::Val::I64(b),
            wasmi::Val::I64(offer),
            wasmi::Val::I64(ticket),
            wasmi::Val::I32(42),
        ];
        s.account.graph_stage = Some(false);
        assert_eq!(s.account.mark_scope(&args).unwrap(), b);
        assert!(s.dispose_offer(offer).is_err());
        assert!(s.poll_join(b, ticket).is_err());
        assert!(s.account.drive_scope_after_return(b, WATCHDOG).is_err());
        s.account.graph_stage = None;
        s.account.parent_events.push_back(TaskSetParentEvent::Stop);
        let (saved, reason) = s.account.drive_scope_after_return(b, WATCHDOG).unwrap();
        assert_eq!(reason, 1);
        assert_eq!(saved.len(), args.len());
        assert!(
            matches!(&saved[..], [wasmi::Val::I64(bs),wasmi::Val::I64(o),wasmi::Val::I64(j),wasmi::Val::I32(42)] if (*bs,*o,*j)==(b,offer,ticket))
        );
        assert_eq!(
            s.account.scope(s.scope_key(b).unwrap()).unwrap().accepted,
            None
        );
        assert!(s.issued[s.issued_index(offer).unwrap()].is_some());
        assert_eq!(
            s.task_transfer(a, source_task, offer).unwrap(),
            (1, source_task, offer, a)
        );
        assert_eq!(s.poll_join(b, ticket).unwrap(), (1, 0, b, ticket));
        assert_eq!(s.take_join(b, ticket).unwrap(), (1, 0, b));
        assert_eq!(prepare_and_take(&mut s, a, source_task), (0, 66, a));
        assert_eq!(s.account.raw_scope_close(a).unwrap(), (0, 0));
        assert_eq!(s.account.raw_scope_close(b).unwrap(), (0, 0));
        assert_eq!(s.pool_close(POOL).unwrap(), (1, POOL));
        s.dispose_offer(offer).unwrap();
        assert_eq!(s.pool_close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(
            (
                report.workers_started,
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.stop_requests,
                report.settled
            ),
            (1, 1, 1, 1, 1)
        );
    }
    fn configured(owners: usize, workers: usize, scopes: usize, offers: usize) -> TypedState {
        let mut s = TypedState::new_configured(TypedScopeCapacity {
            owners,
            workers,
            scopes,
            offers,
        })
        .unwrap();
        assert_eq!(s.account.open_pool(), (0, POOL));
        s
    }
    #[test]
    fn configured_typed_scope_bounds_real_worker_capacity_and_refused_cold_owner() {
        let invalid_configs = [
            TypedScopeCapacity {
                owners: 0,
                workers: 1,
                scopes: 1,
                offers: 0,
            },
            TypedScopeCapacity {
                owners: 1,
                workers: 0,
                scopes: 1,
                offers: 0,
            },
            TypedScopeCapacity {
                owners: 1,
                workers: 2,
                scopes: 1,
                offers: 0,
            },
            TypedScopeCapacity {
                owners: 1,
                workers: 1,
                scopes: 0,
                offers: 0,
            },
            TypedScopeCapacity {
                owners: 129,
                workers: 1,
                scopes: 1,
                offers: 0,
            },
            TypedScopeCapacity {
                owners: 1,
                workers: 1,
                scopes: 1,
                offers: 129,
            },
        ];
        for cap in invalid_configs {
            assert!(matches!(
                TypedState::new_configured(cap),
                Err(ScopeError::Invalid)
            ));
        }
        let mut s = configured(3, 1, 2, 0);
        assert_eq!(s.scope_open(POOL, 0).unwrap(), (1, 1, POOL));
        assert_eq!(s.scope_open(POOL, 4).unwrap(), (1, 1, POOL));
        let (_, a, _) = s.scope_open(POOL, 3).unwrap();
        let (_, b, _) = s.scope_open(POOL, 1).unwrap();
        assert_eq!(s.scope_open(POOL, 1).unwrap(), (1, 1, POOL));
        let task = spawn(&mut s, a, 1, 71);
        assert_eq!(s.scope_accept(b, a, task).unwrap(), (1, 1, b, a, task));
        assert!(
            s.account
                .scope(s.scope_key(b).unwrap())
                .unwrap()
                .accepted
                .is_none()
        );
        let (_, cold, _) = s.account.state.new_op(POOL, 1, 72).unwrap();
        let (_, extra, _) = s.account.state.new_op(POOL, 0, 73).unwrap();
        assert_eq!(s.account.state.new_op(POOL, 0, 74).unwrap(), (1, 1, POOL));
        let key = s.scope_key(a).unwrap();
        assert_eq!(s.account.spawn(key, cold).unwrap(), (1, cold));
        assert_eq!(s.account.state.driver.report().workers_started, 1);
        assert_eq!(s.test_event(a, task, false, true).unwrap(), (1, a, task));
        assert_eq!(prepare_and_take(&mut s, a, task), (0, 71, a));
        let (tag, retried) = s.account.spawn(key, cold).unwrap();
        assert_eq!(tag, 0);
        assert_eq!(
            s.test_event(a, retried, false, true).unwrap(),
            (1, a, retried)
        );
        assert_eq!(prepare_and_take(&mut s, a, retried), (0, 72, a));
        assert_eq!(s.account.state.op_stop(extra).unwrap(), extra);
        assert_eq!(s.op_take(extra).unwrap(), (1, 0));
        let report = close(&mut s, a, b);
        assert_eq!(
            (report.workers_started, report.stop_requests, report.settled),
            (2, 0, 2)
        );
    }

    #[test]
    fn configured_typed_scope_complete_five_members_mailbox_and_revoked_issued_reservation() {
        let mut s = configured(6, 6, 3, 4);
        let (_, a, _) = s.scope_open(POOL, 2).unwrap();
        let (_, b, _) = s.scope_open(POOL, 6).unwrap();
        let (_, c, _) = s.scope_open(POOL, 1).unwrap();
        let source = spawn(&mut s, a, 1, 200);
        let (tag, accepted, _, _, _) = s.scope_accept(b, a, source).unwrap();
        assert_eq!(tag, 0);
        let (tag, receipt, pad, roundtrip) = s.task_transfer(a, source, accepted).unwrap();
        assert_eq!((tag, pad, roundtrip), (0, 0, a));
        let task = spawn(&mut s, b, 1, 201);
        let task2 = spawn(&mut s, b, 1, 202);
        let (tag, ticket, _) = s.prepare_join(b, task2).unwrap();
        assert_eq!(tag, 0);
        let ready = spawn(&mut s, b, 0, 203);
        let task4 = spawn(&mut s, b, 1, 204);
        let independent = spawn(&mut s, c, 1, 205);
        let (tag, offer, _, _, _) = s.scope_accept(b, c, independent).unwrap();
        assert_eq!(tag, 0);
        let chosen = s.scope_key(b).unwrap();
        assert_eq!(s.account.member_count(chosen), 5);
        let before = s.account.members.clone();
        let args = [
            wasmi::Val::I64(b),
            wasmi::Val::I64(receipt),
            wasmi::Val::I64(offer),
            wasmi::Val::I64(ticket),
            wasmi::Val::I64(task),
            wasmi::Val::I64(ready),
            wasmi::Val::I64(task4),
            wasmi::Val::I64(independent),
        ];
        s.account.graph_stage = Some(false);
        assert_eq!(s.account.mark_scope(&args).unwrap(), b);
        assert_eq!(
            s.account
                .scope_frame
                .as_ref()
                .unwrap()
                .members
                .iter()
                .flatten()
                .count(),
            5
        );
        assert!(s.task_transfer(c, independent, offer).is_err());
        s.account.graph_stage = None;
        assert!(s.account.drive_scope_after_return(c, WATCHDOG).is_err());
        s.account.parent_events.push_back(TaskSetParentEvent::Stop);
        let (saved, reason) = s.account.drive_scope_after_return(b, WATCHDOG).unwrap();
        assert_eq!(saved.len(), args.len());
        assert_eq!(reason, 1);
        assert_eq!(s.account.members, before);
        assert_eq!(s.account.scope(chosen).unwrap().accepted, None);
        assert!(s.account.scope(chosen).unwrap().closing);
        assert!(s.issued[s.issued_index(offer).unwrap()].is_some());
        assert_eq!(
            s.task_transfer(c, independent, offer).unwrap(),
            (1, independent, offer, c)
        );
        let report = s.account.state.driver.report();
        assert_eq!(
            (
                report.workers_started,
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.stop_requests,
                report.settled
            ),
            (5, 1, 1, 4, 0)
        );
        assert_eq!(s.account.raw_scope_close(b).unwrap(), (1, b));
        let (tag, claimed, _) = s.scope_claim(b, receipt).unwrap();
        assert_eq!(tag, 0);
        assert_eq!(prepare_and_take(&mut s, b, claimed), (1, 0, b));
        assert_eq!(prepare_and_take(&mut s, b, task), (1, 0, b));
        assert_eq!(s.poll_join(b, ticket).unwrap(), (1, 0, b, ticket));
        assert_eq!(s.take_join(b, ticket).unwrap(), (1, 0, b));
        assert_eq!(prepare_and_take(&mut s, b, ready), (0, 203, b));
        assert_eq!(prepare_and_take(&mut s, b, task4), (1, 0, b));
        assert_eq!(
            s.test_event(c, independent, false, true).unwrap(),
            (1, c, independent)
        );
        assert_eq!(prepare_and_take(&mut s, c, independent), (0, 205, c));
        for scope in [a, b, c] {
            assert_eq!(s.account.raw_scope_close(scope).unwrap(), (0, 0));
        }
        assert_eq!(s.pool_close(POOL).unwrap(), (1, POOL));
        s.dispose_offer(offer).unwrap();
        assert_eq!(s.pool_close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!((report.stop_requests, report.settled), (4, 5));
    }

    #[test]
    fn configured_typed_scope_multiple_issued_revoked_offers_do_not_collapse() {
        let mut s = configured(3, 3, 2, 4);
        let (_, a, _) = s.scope_open(POOL, 1).unwrap();
        let task = spawn(&mut s, a, 0, 33);
        let mut prior = Vec::new();
        for _ in 0..4 {
            let (_, b, _) = s.scope_open(POOL, 1).unwrap();
            let (tag, offer, _, _, _) = s.scope_accept(b, a, task).unwrap();
            assert_eq!(tag, 0);
            assert_eq!(s.account.raw_scope_close(b).unwrap(), (0, 0));
            prior.push(offer);
        }
        assert_eq!(s.issued.iter().flatten().count(), 4);
        let (_, b, _) = s.scope_open(POOL, 1).unwrap();
        assert_eq!(s.scope_accept(b, a, task).unwrap(), (1, 1, b, a, task));
        assert!(
            s.account
                .scope(s.scope_key(b).unwrap())
                .unwrap()
                .accepted
                .is_none()
        );
        for o in prior {
            s.dispose_offer(o).unwrap();
        }
        assert_eq!(prepare_and_take(&mut s, a, task), (0, 33, a));
        assert_eq!(close(&mut s, a, b).workers_started, 0);
    }

    #[test]
    fn configured_typed_scope_empty_and_ready_set_retain_unused_event() {
        let mut s = configured(5, 5, 2, 1);
        let (_, a, _) = s.scope_open(POOL, 5).unwrap();
        s.account.parent_events.push_back(TaskSetParentEvent::Stop);
        s.account.graph_stage = Some(false);
        s.account.mark_scope(&[wasmi::Val::I64(a)]).unwrap();
        s.account.graph_stage = None;
        assert_eq!(
            s.account.drive_scope_after_return(a, WATCHDOG).unwrap().1,
            0
        );
        assert_eq!(s.account.parent_events.len(), 1);
        let tasks: Vec<_> = (0..5).map(|i| spawn(&mut s, a, 0, 90 + i)).collect();
        s.account.graph_stage = Some(false);
        s.account.mark_scope(&[wasmi::Val::I64(a)]).unwrap();
        s.account.graph_stage = None;
        assert_eq!(
            s.account.drive_scope_after_return(a, WATCHDOG).unwrap().1,
            0
        );
        assert_eq!(s.account.parent_events.len(), 1);
        for (i, t) in tasks.into_iter().enumerate() {
            assert_eq!(prepare_and_take(&mut s, a, t), (0, 90 + i as i64, a));
        }
        assert_eq!(s.account.raw_scope_close(a).unwrap(), (0, 0));
        assert_eq!(s.pool_close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(
            (
                report.workers_started,
                report.registrations,
                report.parent_stop_requests,
                report.parent_terminal_acks
            ),
            (0, 0, 0, 0)
        );
    }
    #[test]
    fn configured_typed_scope_complete_member_set_above_u64_mask() {
        for event in [TaskSetParentEvent::ReleaseAll, TaskSetParentEvent::Stop] {
            let mut s = configured(65, 65, 1, 0);
            let (_, scope, _) = s.scope_open(POOL, 65).unwrap();
            let tasks: Vec<_> = (0..65).map(|v| spawn(&mut s, scope, 1, 90 + v)).collect();
            assert_eq!(s.account.member_count(s.scope_key(scope).unwrap()), 65);
            s.account.graph_stage = Some(false);
            s.account.mark_scope(&[wasmi::Val::I64(scope)]).unwrap();
            s.account.graph_stage = None;
            s.account.parent_events.push_back(event);
            let (saved, reason) = s.account.drive_scope_after_return(scope, WATCHDOG).unwrap();
            let stopped = event == TaskSetParentEvent::Stop;
            assert_eq!((saved.len(), reason), (1, i64::from(stopped)));
            for (i, task) in tasks.into_iter().enumerate() {
                assert_eq!(
                    prepare_and_take(&mut s, scope, task),
                    if stopped {
                        (1, 0, scope)
                    } else {
                        (0, 90 + i as i64, scope)
                    }
                );
            }
            assert_eq!(s.account.raw_scope_close(scope).unwrap(), (0, 0));
            assert_eq!(s.pool_close(POOL).unwrap(), (0, 0));
            let r = s.finish().unwrap();
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests,
                    r.resumes,
                    r.settled
                ),
                (
                    65,
                    1,
                    u64::from(stopped),
                    u64::from(stopped),
                    if stopped { 65 } else { 0 },
                    65,
                    65
                )
            );
        }
    }
}
