//! Fail-closed bounded proof of initialized slot state in the actual linked,
//! specialized source. The ordinary Body checker separately validates all
//! value types, evaluation, owner consumption, exhaustive matches and code.
//! No dynamic mask lane or untyped guest proof is manufactured here.
use super::region_dependencies::{
    AllocationOrigin, DependencyRoots, RegionDependency, RegionOrigin,
};
use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotPhase {
    Init,
    Live,
    Residual,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fact {
    Plain,
    Moved,
    // Only a resolved trusted open in this checked acyclic invocation
    // assigns a known origin. Body still enforces actual Memory ownership.
    Domain {
        origin: RegionOrigin,
    },
    Closing {
        origin: RegionOrigin,
    },
    // Local Copy identity fact, deliberately not an owning Slot.
    Member {
        layout: usize,
        dependency: RegionDependency,
        stale: bool,
    },
    Slot {
        layout: usize,
        acquired: AllocationOrigin,
        domain: Option<RegionOrigin>,
        mask: u16,
        phase: SlotPhase,
    },
    Reserved {
        layout: usize,
        acquired: AllocationOrigin,
        domain: Option<RegionOrigin>,
    },
    Tuple(Vec<Fact>),
    // Exact named Copy product, local nonowning identity only.
    Product {
        ty: ScalarType,
        fields: Vec<Fact>,
    },
    // A bounded named non-Copy product has exactly one real manager
    // field. Other fields are plain scalars; no partial slot/ID is hidden.
    OwnerProduct {
        ty: ScalarType,
        owner_ordinal: u32,
        origin: RegionOrigin,
    },
    // Explicit concrete Copy enum containing a member identity type.
    // The actual known declaration tag, never an inferred potential
    // payload, controls which arm receives the nonowning proof.
    Enum {
        ty: ScalarType,
        tag: usize,
        payload: Box<Fact>,
    },
}
impl Fact {
    fn active(&self) -> bool {
        match self {
            Self::Slot { .. } | Self::Reserved { .. } => true,
            Self::Tuple(facts) => facts.iter().any(Self::active),
            _ => false,
        }
    }
    fn contains_member(&self) -> bool {
        match self {
            Self::Member { .. } | Self::Enum { .. } => true,
            Self::Tuple(facts) | Self::Product { fields: facts, .. } => {
                facts.iter().any(Self::contains_member)
            }
            _ => false,
        }
    }
    fn plain(&self) -> bool {
        !self.active() && !self.contains_member() && *self != Self::Moved
    }
    fn observe_dependency(
        &self,
        dependency: RegionDependency,
        layout: usize,
        full: u16,
        roots: &mut DependencyRoots,
    ) {
        match self {
            Self::Domain { origin } | Self::OwnerProduct { origin, .. } => roots.observe_manager(dependency, *origin),
            Self::Slot {
                layout: actual,
                acquired,
                domain: Some(region),
                mask,
                phase: SlotPhase::Live,
            } if *actual == layout && *mask == full => roots.observe_allocation(
                dependency,
                RegionDependency {
                    region: *region,
                    allocation: *acquired,
                },
            ),
            Self::Tuple(facts) => {
                for fact in facts {
                    fact.observe_dependency(dependency, layout, full, roots);
                }
            }
            // A pending Closing result is not a proven usable manager.
            // Only the actual Busy binding restores the independent root.
            _ => {}
        }
    }
    fn invalidate_members(&mut self, domain: RegionOrigin, acquisition: Option<AllocationOrigin>) {
        match self {
            Self::Member {
                dependency, stale, ..
            } if dependency.region == domain
                && acquisition.is_none_or(|a| a == dependency.allocation) =>
            {
                *stale = true
            }
            Self::Tuple(facts) | Self::Product { fields: facts, .. } => {
                for f in facts {
                    f.invalidate_members(domain, acquisition);
                }
            }
            Self::Enum { payload, .. } => payload.invalidate_members(domain, acquisition),
            _ => {}
        }
    }
    // Domain/Closing provenance is not partial-slot ownership, but
    // lexical transfer must preserve it only on the actual moved value.
    fn tracked(&self) -> bool {
        match self {
            Self::Domain { .. } | Self::Closing { .. } | Self::OwnerProduct { .. } => true,
            Self::Tuple(facts) => facts.iter().any(Self::tracked),
            _ => self.active(),
        }
    }
    fn domain_origin(&self) -> Option<RegionOrigin> {
        match self {
            Self::Domain { origin } => Some(*origin),
            _ => None,
        }
    }
}
type Scope<'a> = HashMap<&'a str, Fact>;
// Actual caller proof and exact original declaration determine one bounded
// unique external placement instance. No source spelling confers authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PlacementCall<'a> {
    pub caller: &'a str,
    pub callee: &'a str,
    pub callee_span: Span,
    pub layout: usize,
    pub parameter: usize,
    pub reads: bool,
    pub writes: bool,
}
struct Check<'a, 'b> {
    scopes: Vec<Scope<'a>>,
    signatures: &'b HashMap<&'a str, Signature>,
    enums: &'b [EnumDef<'a>],
    reservations: &'b [Reservation],
    roles: &'b HashMap<&'a str, (Role, Option<usize>)>,
    module: Option<usize>,
    functions: &'b HashMap<&'a str, &'b Function<'a>>,
    current: &'a str,
    placed: Option<Fact>,
    // The actual first argument of a trusted validation has moved out
    // of lexical bindings but remains a live owner during evaluation of
    // its ID argument. Only that exact temporary region may witness it.
    inflight_region: Option<RegionOrigin>,
    reads: bool,
    writes: bool,
    calls: Vec<PlacementCall<'a>>,
}
impl<'a, 'b> Check<'a, 'b> {
    fn ordinary(&self, fact: Fact, span: Span) -> CResult<()> {
        if fact.contains_member() {
            return fail(
                span,
                "member identity cannot escape into ordinary value or call in this bounded lifetime proof",
            );
        }
        if fact.plain() {
            Ok(())
        } else {
            fail(
                span,
                "typed slot state cannot escape through an ordinary value or call",
            )
        }
    }
    fn check_member_use(&self, fact: &Fact, span: Span) -> CResult<()> {
        match fact {
            Fact::Member {
                layout,
                dependency,
                stale,
            } => {
                let mut roots = DependencyRoots::default();
                if let Some(region) = self.inflight_region {
                    roots.observe_manager(*dependency, region);
                }
                for fact in self.scopes.iter().flat_map(|s| s.values()) {
                    fact.observe_dependency(
                        *dependency,
                        *layout,
                        self.reservations[*layout].full,
                        &mut roots,
                    );
                    if roots.manager && roots.allocation {
                        break;
                    }
                }
                if *stale || !roots.allocation {
                    return fail(
                        span,
                        "member identity is stale or has no matching live allocation",
                    );
                }
                if !roots.manager {
                    return fail(
                        span,
                        "member identity has no verified live region owner root",
                    );
                }
            }
            Fact::Tuple(facts) | Fact::Product { fields: facts, .. } => {
                for f in facts {
                    self.check_member_use(f, span)?;
                }
            }
            Fact::Enum { payload, .. } => self.check_member_use(payload, span)?,
            _ => {}
        }
        Ok(())
    }
    fn invalidate_members(&mut self, domain: RegionOrigin, acquisition: Option<AllocationOrigin>) {
        for fact in self.scopes.iter_mut().flat_map(|s| s.values_mut()) {
            fact.invalidate_members(domain, acquisition);
        }
    }
    fn lookup(&mut self, name: &str, span: Span) -> CResult<Fact> {
        let Some(index) = self.scopes.iter().rposition(|s| s.contains_key(name)) else {
            // An actual ordinary name is checked independently by Body.
            return Ok(Fact::Plain);
        };
        let fact = self.scopes[index].get(name).unwrap().clone();
        if fact == Fact::Moved {
            return fail(span, "typed slot state was already moved");
        }
        self.check_member_use(&fact, span)?;
        if fact.tracked() {
            *self.scopes[index].get_mut(name).unwrap() = Fact::Moved;
        }
        Ok(fact)
    }
    fn bind(&mut self, name: &Spanned<&'a str>, fact: Fact) -> CResult<()> {
        if name.value == "_" {
            return self.ordinary(fact, name.span);
        }
        if self
            .scopes
            .last_mut()
            .unwrap()
            .insert(name.value, fact)
            .is_some()
        {
            return fail(name.span, "duplicate typed proof binding");
        }
        Ok(())
    }
    fn check_exit(&self, span: Span) -> CResult<()> {
        if self
            .scopes
            .iter()
            .flat_map(|s| s.values())
            .any(Fact::active)
        {
            return fail(
                span,
                "live typed slot must be explicitly released before return",
            );
        }
        Ok(())
    }
    fn scope_exit(&mut self, span: Span) -> CResult<()> {
        if self.scopes.pop().unwrap().values().any(Fact::active) {
            return fail(span, "live typed slot cannot leave lexical scope");
        }
        Ok(())
    }
    fn field(&self, layout: usize, expr: &Spanned<Expr<'a>>, value: ScalarType) -> CResult<u16> {
        let Expr::FieldSelector { field } = &expr.value else {
            return fail(
                expr.span,
                "typed operation requires compile-time .field selector",
            );
        };
        let body = Body::new(self.signatures, self.enums, None, self.module);
        let resolved = body.resolve_product_field(
            self.reservations[layout].ty,
            field,
            "unknown typed storage field",
        )?;
        require_type(field.span, resolved.value, value)?;
        1u16.checked_shl(resolved.ordinal)
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span: expr.span,
                message: "typed field mask bound".into(),
            })
    }
    // A placed field is a direct physical access to a named current
    // owner, not evaluation of (or consumption of) the whole logical value.
    fn placed_member(
        &self,
        value: &Spanned<Expr<'a>>,
        field: &Spanned<&'a str>,
    ) -> CResult<Option<Fact>> {
        let Some(expected) = self.placed.as_ref() else {
            return Ok(None);
        };
        let Expr::Name(name) = value.value else {
            return Ok(None);
        };
        let Some(actual) = self.scopes.iter().rev().find_map(|s| s.get(name)) else {
            return Ok(None);
        };
        if actual == expected {
            let Fact::Slot { layout, .. } = actual else {
                return fail(value.span, "invalid placed field owner");
            };
            let body = Body::new(self.signatures, self.enums, None, self.module);
            let resolved = body.resolve_product_field(
                self.reservations[*layout].ty,
                field,
                "unknown placed logical field",
            )?;
            require_type(field.span, resolved.value, ScalarType::U64)?;
            return Ok(Some(actual.clone()));
        }
        Ok(None)
    }

    fn verify_placed_body(
        &self,
        name: &'a str,
        input: &Fact,
        parameter: usize,
        span: Span,
    ) -> CResult<(bool, bool)> {
        let f = self.functions.get(name).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span,
            message: "placement requires actual ordinary source declaration".into(),
        })?;
        if parameter >= f.parameters.len() {
            return fail(span, "placement parameter is outside the exact declaration");
        }
        let mut check = Check {
            scopes: vec![HashMap::new()],
            signatures: self.signatures,
            enums: self.enums,
            reservations: self.reservations,
            roles: self.roles,
            module: f.source_module,
            functions: self.functions,
            current: name,
            placed: Some(input.clone()),
            inflight_region: None,
            reads: false,
            writes: false,
            calls: Vec::new(),
        };
        for (index, param) in f.parameters.iter().enumerate() {
            let fact = if index == parameter {
                input.clone()
            } else {
                Fact::Plain
            };
            check.bind(&param.value.name, fact)?;
        }
        if !check.block_contents(&f.body)? {
            return fail(
                f.body.span,
                "placed return must explicitly return the same input-derived owner",
            );
        }
        check.check_exit(f.body.span)?;
        if !check.calls.is_empty() {
            return fail(
                f.body.span,
                "nested placed calls are not admitted in this slice",
            );
        }
        Ok((check.reads, check.writes))
    }

    // A concrete ordinary signature does not by itself preserve an owner.
    // Accept only the actual linked declaration whose bounded body moves
    // one input along distinct immutable bindings and returns that value.
    fn owner_product_transfer(&self,name:&str,ty:ScalarType)->bool{
        let Some(sig)=self.signatures.get(name) else{return false;};
        let Some(f)=self.functions.get(name) else{return false;};
        // Only the actual linked specialization registry supplies this
        // metadata. The ordinary concrete signature/body still prove the
        // exact linear owner move; names by themselves confer nothing.
        if let Some(instance)=&f.concrete_instance {
            if instance.bounded||instance.instance!=name||instance.declaration==name||instance.declaration.is_empty()
                ||instance.arguments.is_empty()||instance.arguments.len()>16
                ||instance.arguments.iter().any(|arg|scalar(&Spanned{value:Type::Named(arg),span:f.name.span},self.enums).is_err()){
                return false;
            }
        }
        if sig.parameters.as_slice()!=[ty]||sig.result!=ty||sig.refs.iter().any(Option::is_some)||sig.is_async||sig.receiver.is_some()||sig.flavor.is_some()
            ||f.is_async||f.associated_member.is_some()||!f.attributes.is_empty()||!f.type_parameters.is_empty()||!f.type_bounds.is_empty()||!f.region_parameters.is_empty()||f.result_existential.is_some(){return false;}
        let [parameter]=f.parameters.as_slice() else{return false;};
        let mut current=parameter.value.name.value;
        if current=="_"{return false;}
        let mut used=HashSet::from([current]);
        let statements=&f.body.value.statements;
        if statements.len()+usize::from(f.body.value.tail.is_some())>64{return false;}
        for (i,s) in statements.iter().enumerate(){
            match &s.value{
                Statement::Let{mutable:false,name,ty:None,value} if matches!(value.value,Expr::Name(n) if n==current)=>{
                    if name.value=="_"||!used.insert(name.value){return false;}current=name.value;
                }
                Statement::Return(Some(e)) if i+1==statements.len()&&f.body.value.tail.is_none()&&matches!(e.value,Expr::Name(n) if n==current)=>return true,
                _=>return false,
            }
        }
        f.body.value.tail.as_ref().is_some_and(|e|matches!(e.value,Expr::Name(n) if n==current))
    }

    // A fresh constructor is a source witness, not a signature or a
    // declaration-wide origin. Only scalar literal/parameter operands and
    // one exact canonical Open (optionally bound once) may produce its field.
    fn owner_product_constructor(&self, name: &str, args: &[Fact], span: Span) -> Option<Fact> {
        let sig = self.signatures.get(name)?;
        let f = self.functions.get(name)?;
        if f.concrete_instance.is_some() || sig.parameters.len() != args.len()
            || !args.iter().all(|fact| *fact == Fact::Plain)
            || !sig.parameters.iter().all(|ty| matches!(ty,ScalarType::U64|ScalarType::Bool|ScalarType::Str16))
            || !matches!(sig.result, ScalarType::Product { .. })
            || sig.refs.iter().any(Option::is_some) || sig.is_async || sig.receiver.is_some() || sig.flavor.is_some()
            || f.is_async || f.associated_member.is_some() || !f.attributes.is_empty() || !f.type_parameters.is_empty()
            || !f.type_bounds.is_empty() || !f.region_parameters.is_empty() || f.result_existential.is_some() {
            return None;
        }
        if f.parameters.len() != args.len() { return None; }
        let param_type = |name: &str| f.parameters.iter().position(|p| p.value.name.value == name).map(|i| sig.parameters[i]);
        let scalar = |expr: &Spanned<Expr<'a>>, expected: ScalarType| match expr.value {
            Expr::Name(n) => param_type(n) == Some(expected),
            Expr::Number(_) => expected == ScalarType::U64,
            Expr::Bool(_) => expected == ScalarType::Bool,
            Expr::StringLiteral(_) => expected == ScalarType::Str16,
            _ => false,
        };
        let opens = |expr: &Spanned<Expr<'a>>| {
            let Expr::Call{callee,arguments} = &expr.value else {return false;};
            let Expr::Name(n) = callee.value else {return false;};
            let [budget] = arguments.as_slice() else {return false;};
            param_type(n).is_none()
                && self.roles.get(n).is_some_and(|(role,_)| *role == Role::Open)
                && scalar(budget,ScalarType::U64)
        };
        let statements = f.body.value.statements.as_slice();
        let (local, remaining) = match statements {
            [first, rest @ ..] => match &first.value {
                Statement::Let{mutable:false,name,ty:None,value} if name.value != "_" && param_type(name.value).is_none() && opens(value) => (Some(name.value),rest),
                _ => (None,statements),
            },
            [] => (None, statements),
        };
        let result = match (remaining, &f.body.value.tail) {
            ([statement],None) => match &statement.value { Statement::Return(Some(expr)) => expr, _ => return None },
            ([],Some(expr)) => expr,
            _ => return None,
        };
        let Expr::StructLiteral{name,fields} = &result.value else {return None;};
        let body = Body::new(self.signatures,self.enums,None,f.source_module);
        let ty = body.product_context(name, Some(sig.result)).ok()?;
        if ty != sig.result {return None;}
        let mut values = Vec::with_capacity(fields.len());
        let mut opened = false;
        let memory = self.manager_type()?;
        for (field,expr) in fields {
            let selected = body.resolve_product_field(ty,field,"unknown constructor field").ok()?;
            let actual_open = match local {
                Some(n) => matches!(expr.value,Expr::Name(v) if v==n),
                None => opens(expr),
            };
            if actual_open && selected.value == memory && !opened {
                opened = true;
                values.push(Fact::Domain { origin: RegionOrigin(span.start) });
            } else if scalar(expr,selected.value) {
                values.push(Fact::Plain);
            } else {
                return None;
            }
        }
        if !opened {return None;}
        // Reuse the exact existing packing proof under the declaration's
        // module identity, not the caller's private-field visibility.
        let check = Check { scopes: Vec::new(), signatures:self.signatures, enums:self.enums, reservations:self.reservations,
            roles:self.roles,module:f.source_module,functions:self.functions,current:f.name.value,placed:None,inflight_region:None,
            reads:false,writes:false,calls:Vec::new() };
        check.owner_product(name,fields,values,result.span,Some(sig.result)).ok()
    }

    fn call(
        &mut self,
        callee: &Spanned<Expr<'a>>,
        args: &[Spanned<Expr<'a>>],
        span: Span,
    ) -> CResult<Fact> {
        if let Expr::Name(name) = callee.value {
            if self.scopes.iter().any(|scope| scope.contains_key(name)) {
                return fail(
                    callee.span,
                    "a lexical value cannot authorize a typed or placement call",
                );
            }
        }
        let signature = match callee.value {
            Expr::Name(name) => self.signatures.get(name),
            _ => None,
        };
        let role = match callee.value {
            Expr::Name(name) => self.roles.get(name).copied(),
            _ => None,
        };
        let Some((role, layout)) = role else {
            // Restricted to ordinary named/path calls, as checked by Body.
            if !matches!(callee.value, Expr::Name(_) | Expr::Path { .. }) {
                return fail(
                    callee.span,
                    "typed storage source slice does not support indirect or receiver calls",
                );
            }
            let facts = args
                .iter()
                .map(|a| self.expr(a))
                .collect::<CResult<Vec<_>>>()?;
            if let ([fact @ Fact::OwnerProduct{ty,..}],Expr::Name(name))=(facts.as_slice(),&callee.value){
                if self.placed.is_none()&&self.owner_product_transfer(name,*ty){
                    // The argument evaluation already consumed the actual
                    // owner binding. Preserve the original manager root and
                    // concrete field identity; do not mint a new origin.
                    return Ok(fact.clone());
                }
            }
            if self.placed.is_none() {
                if let Expr::Name(name) = callee.value {
                    if let Some(fact) = self.owner_product_constructor(name,&facts,span) {
                        return Ok(fact);
                    }
                }
            }
            if facts.iter().any(Fact::active) {
                let mut active = facts.iter().enumerate().filter(|(_, fact)| fact.active());
                let Some((
                    parameter,
                    fact @ Fact::Slot {
                        layout,
                        mask,
                        phase: SlotPhase::Live,
                        ..
                    },
                )) = active.next()
                else {
                    return fail(span, "placement requires a fully Live external owner");
                };
                if active.next().is_some() {
                    return fail(
                        span,
                        "multiple external owners are outside this placement slice",
                    );
                }
                for (index, (arg, sibling)) in args.iter().zip(&facts).enumerate() {
                    if index != parameter {
                        self.ordinary(sibling.clone(), arg.span)?;
                    }
                }
                if self.placed.is_some() {
                    return fail(span, "nested placed calls are not admitted in this slice");
                }
                let Expr::Name(name) = callee.value else {
                    return fail(callee.span, "placement requires exact ordinary callee");
                };
                let r = &self.reservations[*layout];
                let sig = signature.ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span: callee.span,
                    message: "missing ordinary logical callee".into(),
                })?;
                if r.owner_bearing
                    || *mask != r.full
                    || r.outstate.is_none()
                    || sig.parameters.len() != facts.len()
                    || sig.parameters.get(parameter) != Some(&r.ty)
                    || sig.result != r.ty
                    || sig.refs.iter().any(Option::is_some)
                    || sig.is_async
                    || sig.receiver.is_some()
                {
                    return fail(
                        span,
                        "incompatible logical type or unsupported external placement signature",
                    );
                }
                let (reads, writes) = self.verify_placed_body(name, fact, parameter, span)?;
                self.calls.push(PlacementCall {
                    caller: self.current,
                    callee: name,
                    callee_span: callee.span,
                    layout: *layout,
                    parameter,
                    reads,
                    writes,
                });
                return Ok(fact.clone());
            }
            for (a, x) in args.iter().zip(facts) {
                self.ordinary(x, a.span)?;
            }
            return Ok(Fact::Plain);
        };
        if self.placed.is_some() {
            return fail(
                span,
                "explicit typed host calls are outside a placed logical function",
            );
        }
        match role {
            Role::Open => {
                let [budget] = args else {
                    return fail(span, "open requires exact budget");
                };
                let value = self.expr(budget)?;
                self.ordinary(value, budget.span)?;
                Ok(Fact::Domain {
                    origin: RegionOrigin(span.start),
                })
            }
            Role::Close => {
                let [domain] = args else {
                    return fail(span, "close requires exact domain");
                };
                let value = self.expr(domain)?;
                self.ordinary(value.clone(), domain.span)?;
                Ok(match value {
                    Fact::Domain { origin } => Fact::Closing { origin },
                    _ => Fact::Plain,
                })
            }
            Role::OwnerNew | Role::OwnerSettle => {
                for a in args {
                    let x = self.expr(a)?;
                    self.ordinary(x, a.span)?;
                }
                Ok(Fact::Plain)
            }
            Role::Reserve => {
                let [domain] = args else {
                    return fail(span, "reserve requires exact domain");
                };
                let value = self.expr(domain)?;
                self.ordinary(value.clone(), domain.span)?;
                let origin = value.domain_origin();
                let returned = origin.map_or(Fact::Plain, |origin| Fact::Domain { origin });
                Ok(Fact::Tuple(vec![
                    returned,
                    Fact::Reserved {
                        layout: layout.expect("verified reserve"),
                        acquired: AllocationOrigin(span.start),
                        domain: origin,
                    },
                ]))
            }
            Role::ReleaseEmpty | Role::ReleaseOutstate => {
                let [domain, slot] = args else {
                    return fail(span, "release requires domain and slot");
                };
                let value = self.expr(domain)?;
                self.ordinary(value.clone(), domain.span)?;
                let origin = value.domain_origin();
                let required = if role == Role::ReleaseEmpty {
                    SlotPhase::Init
                } else {
                    SlotPhase::Residual
                };
                match self.expr(slot)? {
                    Fact::Slot {
                        layout: actual,
                        mask: 0,
                        phase,
                        domain: acquired_domain,
                        ..
                    } if Some(actual) == layout && phase == required => {
                        if let (Some(expected), Some(given)) = (acquired_domain, origin) {
                            if expected != given {
                                return fail(
                                    domain.span,
                                    "release domain origin differs from actual acquired slot domain origin",
                                );
                            }
                        }
                        // Unknown helper boundaries do not invent a brand;
                        // the existing host still validates the real domain.
                        Ok(origin.map_or(Fact::Plain, |origin| Fact::Domain { origin }))
                    }
                    Fact::Slot { mask, .. } if mask != 0 => {
                        fail(slot.span, "release requires empty initialized-field mask")
                    }
                    _ => fail(
                        slot.span,
                        "release requires actual matching acquired slot proof",
                    ),
                }
            }
            Role::MemberMint => {
                let [memory, slot] = args else {
                    return fail(span, "member mint requires exact domain and live owner");
                };
                let m = self.expr(memory)?;
                let Fact::Domain { origin } = m else {
                    return fail(memory.span, "member mint requires known domain origin");
                };
                let current = self.expr(slot)?;
                let Fact::Slot {
                    layout: actual,
                    acquired,
                    domain: Some(domain),
                    mask,
                    phase: SlotPhase::Live,
                } = current
                else {
                    return fail(
                        slot.span,
                        "member mint requires known fully live acquired slot origin",
                    );
                };
                let r = &self.reservations[actual];
                if Some(actual) != layout
                    || r.member.is_none()
                    || mask != r.full
                    || domain != origin
                {
                    return fail(
                        span,
                        "member mint domain origin or exact live layout differs",
                    );
                }
                Ok(Fact::Tuple(vec![
                    Fact::Domain { origin },
                    Fact::Slot {
                        layout: actual,
                        acquired,
                        domain: Some(domain),
                        mask,
                        phase: SlotPhase::Live,
                    },
                    Fact::Member {
                        layout: actual,
                        dependency: RegionDependency {
                            region: domain,
                            allocation: acquired,
                        },
                        stale: false,
                    },
                ]))
            }
            Role::MemberValidate => {
                let [memory, id] = args else {
                    return fail(span, "member validation requires exact domain and identity");
                };
                let m = self.expr(memory)?;
                let Fact::Domain { origin } = m else {
                    return fail(
                        memory.span,
                        "member validation requires known domain origin",
                    );
                };
                let previous = self.inflight_region.replace(origin);
                let member = self.expr(id);
                self.inflight_region = previous;
                let Fact::Member {
                    layout: actual,
                    dependency,
                    stale: false,
                } = member?
                else {
                    return fail(
                        id.span,
                        "member validation requires actual nonowning identity proof",
                    );
                };
                if Some(actual) != layout || origin != dependency.region {
                    return fail(
                        span,
                        "member validation domain origin or exact layout differs",
                    );
                }
                Ok(Fact::Tuple(vec![Fact::Domain { origin }, Fact::Plain]))
            }
            Role::Commit => {
                let [slot] = args else {
                    return fail(span, "commit requires exact acquired InitSlot");
                };
                let Fact::Slot {
                    layout: actual,
                    acquired,
                    domain,
                    mask,
                    phase: SlotPhase::Init,
                } = self.expr(slot)?
                else {
                    return fail(slot.span, "commit requires actual acquired InitSlot proof");
                };
                if Some(actual) != layout {
                    return fail(slot.span, "commit requires exact concrete slot identity");
                }
                if mask != self.reservations[actual].full {
                    return fail(slot.span, "commit requires complete initialized-field mask");
                }
                Ok(Fact::Slot {
                    layout: actual,
                    acquired,
                    domain,
                    mask,
                    phase: SlotPhase::Live,
                })
            }
            Role::InitField
            | Role::RollbackField
            | Role::ReadField
            | Role::WriteField
            | Role::TakeField
            | Role::InitOwnerField
            | Role::TakeOwnerField
            | Role::RollbackOwnerField => {
                let (slot, selector, value) = match (role, args) {
                    (
                        Role::InitField | Role::InitOwnerField | Role::WriteField,
                        [slot, selector, value],
                    ) => (slot, selector, Some(value)),
                    (
                        Role::RollbackField
                        | Role::ReadField
                        | Role::TakeField
                        | Role::RollbackOwnerField
                        | Role::TakeOwnerField,
                        [slot, selector],
                    ) => (slot, selector, None),
                    _ => return fail(span, "typed field operation arity"),
                };
                let Fact::Slot {
                    layout: actual,
                    acquired,
                    domain,
                    mask,
                    phase,
                } = self.expr(slot)?
                else {
                    return fail(
                        slot.span,
                        "typed field operation requires actual acquired slot proof",
                    );
                };
                if Some(actual) != layout {
                    return fail(
                        slot.span,
                        "typed field operation wrong concrete slot identity",
                    );
                }
                let valid_phase = match role {
                    Role::InitField
                    | Role::RollbackField
                    | Role::InitOwnerField
                    | Role::RollbackOwnerField => phase == SlotPhase::Init,
                    Role::ReadField | Role::WriteField => phase == SlotPhase::Live,
                    Role::TakeField | Role::TakeOwnerField => {
                        matches!(phase, SlotPhase::Live | SlotPhase::Residual)
                    }
                    _ => false,
                };
                if !valid_phase {
                    return fail(
                        slot.span,
                        if role == Role::ReadField && phase == SlotPhase::Residual {
                            "typed slot read requires fully live committed state, not residual after take"
                        } else {
                            "typed field operation requires matching slot phase"
                        },
                    );
                }
                let expected = signature
                    .and_then(|sig| sig.typed_field.as_ref())
                    .ok_or_else(|| Diagnostic {
                        phase: Phase::Type,
                        span: selector.span,
                        message: "missing verified typed field parameter".into(),
                    })?
                    .value;
                let bit = self.field(actual, selector, expected)?;
                if let Some(value) = value {
                    if role == Role::WriteField {
                        let full = self
                            .reservations
                            .iter()
                            .find(|r| r.layout == actual as u64)
                            .map(|r| r.full);
                        if full != Some(mask) || mask & bit == 0 {
                            return fail(
                                selector.span,
                                "typed live write requires fully initialized field",
                            );
                        }
                    } else if mask & bit != 0 {
                        return fail(selector.span, "typed slot field already initialized");
                    }
                    let x = self.expr(value)?;
                    self.ordinary(x, value.span)?;
                    Ok(Fact::Slot {
                        layout: actual,
                        acquired,
                        domain,
                        mask: mask | bit,
                        phase,
                    })
                } else {
                    if mask & bit == 0 {
                        return fail(
                            selector.span,
                            match role {
                                Role::RollbackField | Role::RollbackOwnerField => {
                                    "typed slot rollback requires initialized field"
                                }
                                Role::ReadField => "typed slot read requires initialized field",
                                Role::TakeField | Role::TakeOwnerField => {
                                    "typed slot take requires initialized field"
                                }
                                _ => unreachable!("checked extraction"),
                            },
                        );
                    }
                    if phase == SlotPhase::Live
                        && matches!(role, Role::TakeField | Role::TakeOwnerField)
                    {
                        if let Some(origin) = domain {
                            self.invalidate_members(origin, Some(acquired));
                        }
                    }
                    Ok(Fact::Tuple(vec![
                        Fact::Slot {
                            layout: actual,
                            acquired,
                            domain,
                            mask: if role == Role::ReadField {
                                mask
                            } else {
                                mask & !bit
                            },
                            phase: if matches!(role, Role::TakeField | Role::TakeOwnerField) {
                                SlotPhase::Residual
                            } else {
                                phase
                            },
                        },
                        Fact::Plain,
                    ]))
                }
            }
        }
    }
    // Check facts against real concrete member/product identities rather
    // than a field spelling or a compatible machine-lane count.
    fn manager_type(&self)->Option<ScalarType>{
        self.roles.iter().find_map(|(name,(role,_))|{
            if *role==Role::Open{self.signatures.get(name).map(|s|s.result)}else{None}
        })
    }
    // Only the canonical trusted Open role can produce a Domain fact.
    // Exact linked product and field resolution retain existing privacy,
    // ownership and concrete type checks rather than guessing from spelling.
    fn owner_product(&self,name:&Spanned<&'a str>,fields:&[(Spanned<&'a str>,Spanned<Expr<'a>>)],values:Vec<Fact>,span:Span,expected:Option<ScalarType>)->CResult<Fact>{
        let body=Body::new(self.signatures,self.enums,None,self.module);
        let ty=body.product_context(name,expected)?;
        if expected.is_some_and(|exact| exact!=ty){return fail(name.span,"owner product requires exact contextual nominal instance");}
        let ScalarType::Product{id,..}=ty else{return fail(name.span,"owner product requires a named concrete product");};
        let def=&self.enums[id as usize];
        // A generic template spelling alone cannot select an owner
        // instance. The independent type checker already established the
        // declared concrete context; never search by layout or width.
        if !def.noncopy||def.tuple_layout||(def.generic_origin.is_some()&&expected.is_none())||def.product_types.len()!=fields.len(){
            return fail(span,"owner product requires exact named non-Copy product");
        }
        let memory=self.manager_type().ok_or_else(||Diagnostic{phase:Phase::Type,span,message:"owner product requires exact trusted manager type".into()})?;
        let mut seen=vec![false;fields.len()];
        let mut owner=None;
        for ((field,value),fact) in fields.iter().zip(values){
            let resolved=body.resolve_product_field(ty,field,"unknown owner product field")?;
            if std::mem::replace(&mut seen[resolved.ordinal as usize],true){return fail(field.span,"duplicate owner product field");}
            match fact{
                Fact::Domain{origin} if resolved.value==memory&&owner.is_none()=>{
                    owner=Some((resolved.ordinal,origin));
                }
                Fact::Plain if matches!(resolved.value,ScalarType::U64|ScalarType::Bool|ScalarType::Str16)=>{},
                _=>return fail(value.span,"owner product requires one exact manager and remaining plain scalar fields"),
            }
        }
        let Some((owner_ordinal,origin))=owner else{return fail(span,"owner product requires one actual manager root");};
        if !seen.iter().all(|v|*v){return fail(span,"owner product requires every exact field");}
        Ok(Fact::OwnerProduct{ty,owner_ordinal,origin})
    }
    fn member_fact_matches(&self, fact: &Fact, ty: ScalarType, depth: u8) -> bool {
        if depth >= 32 {
            return false;
        }
        match fact {
            Fact::Member { layout, .. } => self.reservations[*layout].member == Some(ty),
            Fact::Product { ty: actual, .. } | Fact::Enum { ty: actual, .. } => *actual == ty,
            Fact::Tuple(facts) => {
                let ScalarType::Product { id, .. } = ty else {
                    return false;
                };
                let def = &self.enums[id as usize];
                def.tuple_layout
                    && !def.noncopy
                    && facts.len() == def.product_types.len()
                    && facts
                        .iter()
                        .zip(&def.product_types)
                        .all(|(f, t)| self.member_fact_matches(f, *t, depth + 1))
            }
            Fact::Plain => !self.type_contains_member(ty),
            _ => false,
        }
    }
    fn type_contains_member(&self, ty: ScalarType) -> bool {
        let members: Vec<_> = self
            .enums
            .iter()
            .enumerate()
            .filter_map(|(id, def)| {
                (def.generic_origin == Some("alloc::typed::test_member::MemberId")
                    && def.fields.is_some())
                .then(|| ScalarType::Product {
                    id: id as u32,
                    fields: product_lane_count(def) as u8,
                })
            })
            .collect();
        !members.is_empty() && contains_partial(ty, self.enums, &members, 0)
    }
    // A source enum initializer has a real explicit concrete type
    // context. Resolve the actual variant with existing Body rules.
    // A typed alias already possessing a fact remains a separate case.
    fn member_enum_initializer(
        &mut self,
        value: &Spanned<Expr<'a>>,
        annotation: Option<&Spanned<Type<'a>>>,
    ) -> CResult<Option<Fact>> {
        let Some(annotation) = annotation else {
            return Ok(None);
        };
        let Ok(ty) = scalar(annotation, self.enums) else {
            return Ok(None);
        };
        if !self.type_contains_member(ty) {
            return Ok(None);
        }
        let mut node = value;
        while let Expr::Group(inner) = &node.value {
            node = inner;
        }
        if let Expr::NominalMatch { value: input, arms } = &node.value {
            return self
                .member_match_initializer(input, arms, ty, node.span)
                .map(Some);
        }
        self.member_enum_initializer_type(node, ty)
    }
    fn member_enum_initializer_type(
        &mut self,
        value: &Spanned<Expr<'a>>,
        ty: ScalarType,
    ) -> CResult<Option<Fact>> {
        let Some(id) = ty.enum_id() else {
            return Ok(None);
        };
        if self.enums[id as usize].noncopy {
            return fail(
                value.span,
                "member carrier requires explicit concrete Copy enum",
            );
        }
        let mut node = value;
        while let Expr::Group(inner) = &node.value {
            node = inner;
        }
        let (head, args): (&Spanned<Expr<'a>>, &[Spanned<Expr<'a>>]) = match &node.value {
            Expr::Call { callee, arguments } => (callee, arguments),
            _ => (node, &[]),
        };
        let body = Body::new(self.signatures, self.enums, None, self.module);
        let (actual, tag, payload_ty) = match &head.value {
            Expr::Path { namespace, name } => {
                body.enum_variant_context(namespace, name.value, head.span, Some(ty))?
            }
            Expr::Name(name)
                if !self.scopes.iter().any(|scope| scope.contains_key(name))
                    && !self.signatures.contains_key(name) =>
            {
                let Ok(resolved) = body.bare_variant(ty, name, head.span) else {
                    return Ok(None);
                };
                resolved
            }
            _ => return Ok(None),
        };
        let has_payload = body.variant_has_payload(actual, tag);
        if actual != ty
            || body.variant_is_named(actual, tag)
            || args.len() != usize::from(has_payload)
        {
            return fail(
                value.span,
                "member enum requires exact concrete enum variant and payload form",
            );
        }
        let payload = if let Some(arg) = args.first() {
            self.expr(arg)?
        } else {
            Fact::Plain
        };
        if payload.tracked() || !self.member_fact_matches(&payload, payload_ty, 0) {
            return fail(
                value.span,
                "member enum payload requires exact concrete identity and Copy type",
            );
        }
        Ok(Some(Fact::Enum {
            ty,
            tag,
            payload: Box::new(payload),
        }))
    }
    // Only explicitly typed local Copy results are admitted here. Check
    // every arm in its own lexical scope; ordinary Body independently
    // verifies exhaustive patterns and actual value typing. Neither a
    // plain pattern nor an unselected known variant can create identity.
    fn member_match_initializer(
        &mut self,
        input: &Spanned<Expr<'a>>,
        arms: &[Spanned<crate::NominalExprArm<'a>>],
        ty: ScalarType,
        span: Span,
    ) -> CResult<Fact> {
        if Body::new(self.signatures, self.enums, None, self.module).noncopy(ty) {
            return fail(span, "member match result requires concrete Copy type");
        }
        let scrutinee = self.expr(input)?;
        let base = self.scopes.clone();
        let mut common = None;
        for arm in arms {
            if arm.value.returns || arm.value.named_bindings.is_some() {
                return fail(arm.span, "unsupported member match result arm");
            }
            self.scopes = base.clone();
            self.scopes.push(HashMap::new());
            let payload = match &scrutinee {
                Fact::Plain => Fact::Plain,
                Fact::Enum { ty, tag, payload } => {
                    let body = Body::new(self.signatures, self.enums, None, self.module);
                    let (actual, selected, _) =
                        body.resolve_match_variant(NominalPattern::expression(&arm.value), *ty)?;
                    if actual != *ty || body.variant_is_named(actual, selected) {
                        return fail(
                            arm.span,
                            "member match expression requires exact positional variant",
                        );
                    }
                    if selected == *tag {
                        payload.as_ref().clone()
                    } else {
                        Fact::Plain
                    }
                }
                _ => return fail(input.span, "unsupported member match input"),
            };
            if let Some(binding) = &arm.value.binding {
                self.bind(binding, payload)?;
            } else {
                self.ordinary(payload, arm.span)?;
            }
            let result = if let Some(f) = self.member_enum_initializer_type(&arm.value.value, ty)? {
                f
            } else {
                self.expr(&arm.value.value)?
            };
            self.scope_exit(arm.span)?;
            // This bounded Copy merge permits no owner transfer in a
            // yielding arm. Equality to entry also prevents retaining a
            // result fact after the corresponding physical slot changed.
            if self.scopes != base {
                return fail(arm.span, "member match result changes owner state");
            }
            if result.tracked() || !self.member_fact_matches(&result, ty, 0) {
                return fail(
                    arm.span,
                    "member match result requires exact concrete identity",
                );
            }
            self.check_member_use(&result, arm.span)?;
            if common.as_ref().is_some_and(|first| first != &result) {
                return fail(arm.span, "member match results have unequal identity");
            }
            common = Some(result);
        }
        common.ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span,
            message: "member match has no yielding identity".into(),
        })
    }
    fn member_assignment_target(&self, target: &Spanned<Expr<'a>>) -> bool {
        match &target.value {
            Expr::Name(name) => self
                .scopes
                .iter()
                .rev()
                .find_map(|s| s.get(name))
                .is_some_and(Fact::contains_member),
            Expr::Member { value, .. } | Expr::Index { value, .. } | Expr::Group(value) => {
                self.member_assignment_target(value)
            }
            _ => false,
        }
    }
    fn expr(&mut self, node: &Spanned<Expr<'a>>) -> CResult<Fact> {
        self.expr_with_owner_context(node,None)
    }
    // Only direct product initializers use the exact explicit context; it
    // does not propagate to children, arbitrary calls or Copy carriers.
    fn expr_with_owner_context(&mut self, node: &Spanned<Expr<'a>>, expected: Option<ScalarType>) -> CResult<Fact> {
        match &node.value {
            Expr::Name(n) => self.lookup(n, node.span),
            Expr::Number(_) | Expr::Bool(_) | Expr::StringLiteral(_) | Expr::Path { .. } => {
                Ok(Fact::Plain)
            }
            Expr::Group(e) => self.expr(e),
            Expr::Tuple(items) => {
                let facts = items
                    .iter()
                    .map(|x| self.expr(x))
                    .collect::<CResult<Vec<_>>>()?;
                if facts.iter().any(Fact::contains_member) && facts.iter().any(Fact::tracked) {
                    return fail(
                        node.span,
                        "member tuple carrier must contain only local nonowning Copy values",
                    );
                }
                Ok(Fact::Tuple(facts))
            }
            Expr::Call { callee, arguments } => self.call(callee, arguments, node.span),
            Expr::Binary { op, lhs, rhs } => {
                let x = self.expr(lhs)?;
                self.ordinary(x, lhs.span)?;
                let skipped = matches!(op, crate::BinaryOp::And | crate::BinaryOp::Or)
                    .then(|| self.scopes.clone());
                let x = self.expr(rhs)?;
                self.ordinary(x, rhs.span)?;
                if skipped.is_some_and(|before| before != self.scopes) {
                    return fail(rhs.span, "short-circuit RHS changes typed slot state");
                }
                Ok(Fact::Plain)
            }
            Expr::Unary { operand, .. } => {
                let x = self.expr(operand)?;
                self.ordinary(x, operand.span)?;
                Ok(Fact::Plain)
            }
            Expr::Member { value, name } => {
                if self.placed_member(value, name)?.is_some() {
                    self.reads = true;
                    return Ok(Fact::Plain);
                }
                let x = self.expr(value)?;
                if let Fact::OwnerProduct{ty,owner_ordinal,origin}=x{
                    let body=Body::new(self.signatures,self.enums,None,self.module);
                    let resolved=body.resolve_product_field(ty,name,"unknown owner product field")?;
                    if resolved.ordinal!=owner_ordinal||Some(resolved.value)!=self.manager_type(){
                        return fail(name.span,"owner product permits only exact manager field move in this proof");
                    }
                    return Ok(Fact::Domain{origin});
                }
                if let Fact::Product { ty, fields } = x {
                    let body = Body::new(self.signatures, self.enums, None, self.module);
                    let resolved =
                        body.resolve_product_field(ty, name, "unknown member carrier field")?;
                    return fields
                        .get(resolved.ordinal as usize)
                        .cloned()
                        .ok_or_else(|| Diagnostic {
                            phase: Phase::Type,
                            span: name.span,
                            message: "invalid member carrier field proof".into(),
                        });
                }
                self.ordinary(x, value.span)?;
                Ok(Fact::Plain)
            }
            Expr::Index { value, index } => {
                let x = self.expr(value)?;
                self.ordinary(x, value.span)?;
                let x = self.expr(index)?;
                self.ordinary(x, index.span)?;
                Ok(Fact::Plain)
            }
            Expr::StructLiteral { name, fields } => {
                let values = fields
                    .iter()
                    .map(|(_, v)| self.expr(v))
                    .collect::<CResult<Vec<_>>>()?;
                if !values.iter().any(Fact::contains_member)&&values.iter().any(|f|matches!(f,Fact::Domain{..}|Fact::OwnerProduct{..})){
                    return self.owner_product(name,fields,values,node.span,expected);
                }
                if !values.iter().any(Fact::contains_member) {
                    for ((_, v), x) in fields.iter().zip(values) {
                        self.ordinary(x, v.span)?;
                    }
                    return Ok(Fact::Plain);
                }
                if values.iter().any(Fact::tracked) {
                    return fail(
                        node.span,
                        "member carrier must contain only local nonowning Copy values",
                    );
                }
                let body = Body::new(self.signatures, self.enums, None, self.module);
                let ty = body.product(name)?;
                let ScalarType::Product { id, .. } = ty else {
                    return fail(name.span, "member carrier requires concrete named product");
                };
                let def = &self.enums[id as usize];
                if def.noncopy
                    || def.tuple_layout
                    || def.generic_origin.is_some()
                    || def.product_types.len() != fields.len()
                {
                    return fail(
                        node.span,
                        "member carrier requires exact named Copy product",
                    );
                }
                let mut facts = vec![None; fields.len()];
                for ((field, v), fact) in fields.iter().zip(values) {
                    let resolved =
                        body.resolve_product_field(ty, field, "unknown member carrier field")?;
                    if !self.member_fact_matches(&fact, resolved.value, 0)
                        || facts[resolved.ordinal as usize].replace(fact).is_some()
                    {
                        return fail(
                            v.span,
                            "member carrier field must preserve exact concrete identity and type",
                        );
                    }
                }
                let Some(fields) = facts.into_iter().collect::<Option<Vec<_>>>() else {
                    return fail(node.span, "member carrier requires every exact field");
                };
                Ok(Fact::Product { ty, fields })
            }
            Expr::NamedVariant { fields, .. } => {
                for (_, v) in fields {
                    let x = self.expr(v)?;
                    self.ordinary(x, v.span)?;
                }
                Ok(Fact::Plain)
            }
            _ => fail(
                node.span,
                "typed storage bounded state proof does not support this expression",
            ),
        }
    }
    fn block(&mut self, block: &Spanned<Block<'a>>) -> CResult<bool> {
        self.scopes.push(HashMap::new());
        let terminal = self.block_contents(block)?;
        self.scope_exit(block.span)?;
        Ok(terminal)
    }
    fn block_contents(&mut self, block: &Spanned<Block<'a>>) -> CResult<bool> {
        for (index, stmt) in block.value.statements.iter().enumerate() {
            if self.stmt(stmt)? {
                if index + 1 != block.value.statements.len() || block.value.tail.is_some() {
                    return fail(
                        stmt.span,
                        "unreachable remainder is outside bounded typed slot proof",
                    );
                }
                return Ok(true);
            }
        }
        if let Some(tail) = &block.value.tail {
            let expected = (self.scopes.len()==1 && self.placed.is_none())
                .then(|| self.signatures[self.current].result);
            let x = self.expr_with_owner_context(tail,expected)?;
            self.ordinary(x, tail.span)?;
        }
        Ok(false)
    }
    fn join(
        &mut self,
        states: Vec<Vec<Scope<'a>>>,
        base: Vec<Scope<'a>>,
        span: Span,
    ) -> CResult<bool> {
        if let Some(first) = states.first() {
            if states.iter().any(|s| s != first) {
                return fail(span, "inconsistent typed slot state at control-flow join");
            }
            self.scopes = first.clone();
            Ok(false)
        } else {
            self.scopes = base;
            for scope in &mut self.scopes {
                for f in scope.values_mut() {
                    if f.tracked() {
                        *f = Fact::Moved;
                    }
                }
            }
            Ok(true)
        }
    }
    fn explicit_tuple(value: &Spanned<Expr<'a>>) -> bool {
        match &value.value {
            Expr::Tuple(_) => true,
            Expr::Group(x) => Self::explicit_tuple(x),
            _ => false,
        }
    }
    fn check_member_tuple_initializer(
        &self,
        value: &Spanned<Expr<'a>>,
        ty: Option<&Spanned<Type<'a>>>,
        fact: &Fact,
    ) -> CResult<()> {
        // Only an actual user tuple expression is subject to this Copy
        // carrier rule; the trusted mint's owner+ID return is distinct.
        if Self::explicit_tuple(value) && fact.contains_member() {
            let Some(ty) = ty else {
                return fail(
                    value.span,
                    "member tuple carrier requires explicit concrete Copy tuple type",
                );
            };
            let ty = scalar(ty, self.enums)?;
            if !self.member_fact_matches(fact, ty, 0) {
                return fail(
                    value.span,
                    "member tuple carrier requires explicit concrete Copy tuple type",
                );
            }
        }
        Ok(())
    }
    fn stmt(&mut self, node: &Spanned<Statement<'a>>) -> CResult<bool> {
        match &node.value {
            Statement::Let {
                name, value, ty, mutable,
            } => {
                let expected=if !*mutable && self.placed.is_none() {
                    ty.as_ref().and_then(|t| scalar(t,self.enums).ok())
                } else {None};
                let x = if let Some(fact) = self.member_enum_initializer(value, ty.as_ref())? {
                    fact
                } else {
                    self.expr_with_owner_context(value,expected)?
                };
                if let Some(ty) = ty.as_ref().and_then(|t| scalar(t, self.enums).ok()) {
                    if ty.enum_id().is_some()
                        && self.type_contains_member(ty)
                        && !self.member_fact_matches(&x, ty, 0)
                    {
                        return fail(
                            value.span,
                            "member enum requires exact known concrete variant or previously checked alias",
                        );
                    }
                }
                self.check_member_tuple_initializer(value, ty.as_ref(), &x)?;
                self.bind(name, x)?;
            }
            Statement::LetTuple {
                bindings,
                value,
                ty,
                ..
            } => {
                let fact = self.expr(value)?;
                self.check_member_tuple_initializer(value, ty.as_ref(), &fact)?;
                let fields = match fact {
                    Fact::Tuple(fields) if fields.len() == bindings.len() => fields,
                    Fact::Plain => vec![Fact::Plain; bindings.len()],
                    _ => return fail(value.span, "typed tuple proof shape mismatch"),
                };
                for (n, f) in bindings.iter().zip(fields) {
                    self.bind(n, f)?;
                }
            }
            Statement::Assign { target, value } => {
                if self.member_assignment_target(target) {
                    return fail(
                        target.span,
                        "mutable member carrier assignment is outside this bounded lifetime proof",
                    );
                }
                if let Expr::Member { value: owner, name } = &target.value {
                    if let Some(before) = self.placed_member(owner, name)? {
                        let rhs = self.expr(value)?;
                        self.ordinary(rhs, value.span)?;
                        if self.placed_member(owner, name)? != Some(before) {
                            return fail(
                                target.span,
                                "placed assignment owner changed during RHS evaluation",
                            );
                        }
                        self.writes = true;
                        return Ok(false);
                    }
                }
                let place = self.expr(target)?;
                self.ordinary(place, target.span)?;
                let rhs = self.expr(value)?;
                self.ordinary(rhs, value.span)?;
            }
            Statement::Expr(e) => {
                let x = self.expr(e)?;
                self.ordinary(x, e.span)?;
            }
            Statement::Return(e) => {
                if let Some(e) = e {
                    let expected=self.placed.is_none().then(|| self.signatures[self.current].result);
                    let x = self.expr_with_owner_context(e,expected)?;
                    if let Some(placed) = &self.placed {
                        if &x != placed {
                            return fail(
                                e.span,
                                "placed return is not derived from the original unique input",
                            );
                        }
                    } else {
                        self.ordinary(x, e.span)?;
                    }
                } else if self.placed.is_some() {
                    return fail(node.span, "placed return requires original input owner");
                }
                self.check_exit(node.span)?;
                return Ok(true);
            }
            Statement::Block(b) => return self.block(b),
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                let x = self.expr(condition)?;
                self.ordinary(x, condition.span)?;
                let base = self.scopes.clone();
                let mut states = Vec::new();
                if !self.block(then_block)? {
                    states.push(self.scopes.clone());
                }
                self.scopes = base.clone();
                if let Some(other) = otherwise {
                    if !self.stmt(other)? {
                        states.push(self.scopes.clone());
                    }
                } else {
                    states.push(base.clone());
                }
                return self.join(states, base, node.span);
            }
            Statement::Match { value, arms } => {
                let fact = self.expr(value)?;
                let base = self.scopes.clone();
                let mut states = Vec::new();
                for arm in arms {
                    self.scopes = base.clone();
                    self.scopes.push(HashMap::new());
                    let payload = match fact {
                        Fact::Reserved {
                            layout,
                            acquired,
                            domain,
                        } => match arm.value.variant.value {
                            "Ok" => Fact::Slot {
                                layout,
                                acquired,
                                domain,
                                mask: 0,
                                phase: SlotPhase::Init,
                            },
                            "Err" => Fact::Plain,
                            _ => {
                                return fail(
                                    arm.span,
                                    "reserve result must use actual Ok/Err variant",
                                );
                            }
                        },
                        Fact::Closing { origin } => match arm.value.variant.value {
                            "Busy" => Fact::Domain { origin },
                            "Closed" => {
                                self.invalidate_members(origin, None);
                                Fact::Plain
                            }
                            _ => {
                                return fail(
                                    arm.span,
                                    "domain close result requires exact Busy/Closed variant",
                                );
                            }
                        },
                        Fact::Enum {
                            ty,
                            tag,
                            ref payload,
                        } => {
                            let body = Body::new(self.signatures, self.enums, None, self.module);
                            let (actual, selected, _) = body.match_variant(&arm.value, ty)?;
                            if actual != ty || body.variant_is_named(actual, selected) {
                                return fail(
                                    arm.span,
                                    "member enum pattern requires exact concrete enum and positional variant",
                                );
                            }
                            // Still check every actual arm. An unselected
                            // variant has no member fact and no authority.
                            if selected == tag {
                                payload.as_ref().clone()
                            } else {
                                Fact::Plain
                            }
                        }
                        Fact::Plain => Fact::Plain,
                        _ => {
                            return fail(
                                value.span,
                                "typed slot state requires exact reserve result match",
                            );
                        }
                    };
                    if let Some(binding) = &arm.value.binding {
                        self.bind(binding, payload)?;
                    } else {
                        self.ordinary(payload, arm.span)?;
                    }
                    if let Some(fields) = &arm.value.named_bindings {
                        for (_, n) in fields {
                            self.bind(n, Fact::Plain)?;
                        }
                    }
                    let terminal = self.block(&arm.value.body)?;
                    self.scope_exit(arm.span)?;
                    if !terminal {
                        states.push(self.scopes.clone());
                    }
                }
                return self.join(states, base, node.span);
            }
            _ => {
                return fail(
                    node.span,
                    "typed storage bounded state proof does not support this statement",
                );
            }
        }
        Ok(false)
    }
}
// Opaque partial state cannot enter a user function or hide inside a
// nominal aggregate/tuple signature. Ordinary Body validates the actual shape.
fn contains_partial(
    ty: ScalarType,
    enums: &[EnumDef<'_>],
    partial: &[ScalarType],
    depth: u8,
) -> bool {
    if partial.contains(&ty) {
        return true;
    }
    if depth == 32 {
        return true;
    }
    match ty {
        ScalarType::Product { id, .. } => enums[id as usize]
            .product_types
            .iter()
            .any(|&t| contains_partial(t, enums, partial, depth + 1)),
        ScalarType::Enum(id) | ScalarType::EnumWide { id, .. } => enums[id as usize]
            .variants
            .iter()
            .any(|(_, t)| contains_partial(*t, enums, partial, depth + 1)),
        _ => false,
    }
}
pub(super) fn verify<'a>(
    module: &crate::Module<'a>,
    signatures: &HashMap<&'a str, Signature>,
    enums: &[EnumDef<'a>],
    reservations: &[Reservation],
    roles: &HashMap<&'a str, (Role, Option<usize>)>,
) -> CResult<Vec<PlacementCall<'a>>> {
    // Even a user signature with a non-reserved InitSlot<T> instance
    // must fail closed. Actual module links determine resource identity.
    let mut partial: Vec<_> = reservations.iter().map(|r| r.slot).collect();
    for item in &module.items {
        if let Item::Resource(r) = &item.value {
            if r.generic_origin.is_some_and(|origin| {
                matches!(origin, "alloc::typed::InitSlot" | "alloc::typed::Outstate")
            }) {
                if let Ok(ty) = scalar(
                    &Spanned {
                        value: Type::Named(r.name.value),
                        span: r.name.span,
                    },
                    enums,
                ) {
                    partial.push(ty);
                }
            }
        }
    }
    let members: Vec<_> = module
        .items
        .iter()
        .filter_map(|item| match &item.value {
            Item::Struct(s) if s.generic_origin == Some("alloc::typed::test_member::MemberId") => {
                scalar(
                    &Spanned {
                        value: Type::Named(s.name.value),
                        span: s.name.span,
                    },
                    enums,
                )
                .ok()
            }
            _ => None,
        })
        .collect();
    let functions: HashMap<_, _> = module
        .items
        .iter()
        .filter_map(|i| match &i.value {
            Item::Function(f) => Some((f.name.value, f)),
            _ => None,
        })
        .collect();
    let mut placements = Vec::new();
    for item in &module.items {
        if let Item::Function(f) = &item.value {
            let sig = &signatures[f.name.value];
            if sig
                .parameters
                .iter()
                .copied()
                .chain(std::iter::once(sig.result))
                .any(|ty| contains_partial(ty, enums, &partial, 0))
            {
                return fail(
                    f.name.span,
                    "typed partial slot cannot cross an ordinary function boundary",
                );
            }
            if !members.is_empty()
                && sig
                    .parameters
                    .iter()
                    .copied()
                    .chain(std::iter::once(sig.result))
                    .any(|ty| contains_partial(ty, enums, &members, 0))
            {
                return fail(
                    f.name.span,
                    "member identity cannot cross an ordinary function boundary in this bounded lifetime proof",
                );
            }
            let mut check = Check {
                scopes: vec![HashMap::new()],
                signatures,
                enums,
                reservations,
                roles,
                module: f.source_module,
                functions: &functions,
                current: f.name.value,
                placed: None,
                inflight_region: None,
                reads: false,
                writes: false,
                calls: Vec::new(),
            };
            for p in &f.parameters {
                check.bind(&p.value.name, Fact::Plain)?;
            }
            check.block_contents(&f.body)?;
            check.check_exit(f.body.span)?;
            placements.extend(check.calls);
        }
    }
    Ok(placements)
}
