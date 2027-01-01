//! Source-only region relations. Region variable ordinals are scoped to the
//! declaration, not runtime region IDs, allocation identities or permissions.
use crate::*;
use std::collections::{HashMap, HashSet};

type Checked<T> = Result<T, Vec<Diagnostic>>;

fn fail<T>(span: Span, message: &str) -> Checked<T> {
    Err(vec![Diagnostic {
        phase: Phase::Resolve,
        span,
        message: message.into(),
    }])
}

pub(crate) fn has_region(f: &Function<'_>) -> bool {
    !f.region_parameters.is_empty()
        || f.result_existential.is_some()
        || f.parameters
            .iter()
            .map(|p| &p.value.ty)
            .chain(f.result.iter())
            .any(|t| region_type(&t.value))
}

fn region_type(ty: &Type<'_>) -> bool {
    match ty {
        Type::RegionId { .. } | Type::RegionApplied { .. } => true,
        Type::Applied { arguments, .. } | Type::Tuple(arguments) =>
            arguments.iter().any(|t| region_type(&t.value)),
        Type::Frozen(inner) | Type::Reference { inner, .. } => region_type(&inner.value),
        Type::Named(_) => false,
    }
}
fn region_struct(s: &StructDecl<'_>) -> bool {
    !s.region_parameters.is_empty() || s.fields.iter().any(|f| region_type(&f.value.ty.value))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Logical<'src> {
    Scalar(&'src str),
    Nominal(&'src str),
    Parameter {
        declaration: &'src str,
        name: &'src str,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fact<'src> {
    Leaf { logical: Logical<'src>, region: Option<usize> },
    Applied { nominal: &'src str, children: Vec<Fact<'src>> },
    Tuple(Vec<Fact<'src>>),
}
impl<'src> Fact<'src> {
    fn leaf(logical: Logical<'src>, region: Option<usize>) -> Self {
        Self::Leaf { logical, region }
    }

    // Logical identity is structural, independently of region substitutions.
    fn same_shape(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Leaf { logical: a, .. }, Self::Leaf { logical: b, .. }) => a == b,
            (Self::Applied { nominal: a, children: x }, Self::Applied { nominal: b, children: y }) =>
                a == b && Self::same_children(x, y),
            (Self::Tuple(x), Self::Tuple(y)) => Self::same_children(x, y),
            _ => false,
        }
    }
    fn same_children(x: &[Self], y: &[Self]) -> bool {
        x.len() == y.len() && x.iter().zip(y).all(|(a,b)| a.same_shape(b))
    }

    fn unify(&self, actual: &Self, mapping: &mut HashMap<usize,usize>, span: Span) -> Checked<()> {
        if !self.same_shape(actual) {
            return fail(span, "region call logical type mismatch");
        }
        match (self, actual) {
            (Self::Leaf { region: formal, .. }, Self::Leaf { region: actual, .. }) => {
                match (formal, actual) {
                    (Some(f), Some(a)) => {
                        if mapping.insert(*f,*a).is_some_and(|old| old != *a) {
                            return fail(span, "region call requires the same input region");
                        }
                    }
                    (None,None) => {},
                    _ => return fail(span, "region call identity kind mismatch"),
                }
            }
            (Self::Applied { children: x, .. }, Self::Applied { children: y, .. })
            | (Self::Tuple(x), Self::Tuple(y)) => {
                for (f,a) in x.iter().zip(y) { f.unify(a,mapping,span)?; }
            }
            _ => return fail(span, "region call logical type mismatch"),
        }
        Ok(())
    }

    fn substitute(&self, mapping: &HashMap<usize,usize>, span: Span) -> Checked<Self> {
        match self {
            Self::Leaf { logical, region } => {
                let region = region.map(|r| mapping.get(&r).copied().ok_or_else(||
                    fail::<()>(span, "region call result has no input relation").unwrap_err())).transpose()?;
                Ok(Self::leaf(*logical,region))
            }
            Self::Applied { nominal, children } => Ok(Self::Applied {
                nominal, children: children.iter().map(|c| c.substitute(mapping,span)).collect::<Checked<_>>()?,
            }),
            Self::Tuple(children) => Ok(Self::Tuple(children.iter().map(|c| c.substitute(mapping,span)).collect::<Checked<_>>()?)),
        }
    }
}

#[derive(Debug)]
struct Signature<'src> {
    parameters: Vec<Fact<'src>>,
    result: Fact<'src>,
}

fn logical_type<'src>(
    ty: &Spanned<Type<'src>>,
    types: &HashSet<&str>,
    f: &Function<'src>,
) -> Checked<Logical<'src>> {
    let Type::Named(name) = ty.value else {
        return fail(
            ty.span,
            "unsupported compound logical type in region signature",
        );
    };
    if f.type_parameters.iter().any(|p| p.value == name) {
        Ok(Logical::Parameter {
            declaration: f.name.value,
            name,
        })
    } else if matches!(name, "bool" | "u64" | "str16") {
        Ok(Logical::Scalar(name))
    } else if types.contains(name) {
        Ok(Logical::Nominal(name))
    } else {
        fail(ty.span, "unknown logical type in region signature")
    }
}

struct SignatureBuilder<'a,'src> {
    function: &'a Function<'src>,
    types: &'a HashSet<&'src str>,
    nominal_regions: &'a HashSet<&'src str>,
    ordinary_generics: &'a HashMap<&'src str,usize>,
    declared: HashMap<&'src str,usize>,
    input_regions: HashSet<usize>,
    hidden_regions: HashSet<usize>,
    used_hidden: HashSet<usize>,
    next: usize,
}
impl<'src> SignatureBuilder<'_, 'src> {
    fn region(&mut self, name: Option<&Spanned<&'src str>>, span: Span, result: bool) -> Checked<usize> {
        let variable = if let Some(name) = name {
            *self.declared.get(name.value).ok_or_else(|| fail::<()>(name.span, "undeclared explicit region binder").unwrap_err())?
        } else if result {
            if self.input_regions.len() != 1 {
                return fail(span, "ambiguous output region; exactly one input region is required for elision");
            }
            *self.input_regions.iter().next().unwrap()
        } else {
            let i=self.next; self.next+=1; i
        };
        if result {
            if self.hidden_regions.contains(&variable) {
                self.used_hidden.insert(variable);
            } else if !self.input_regions.contains(&variable) {
                return fail(span, "return-only region requires a separate generative owner relation");
            }
        } else {
            self.input_regions.insert(variable);
        }
        Ok(variable)
    }

    fn fact(&mut self, ty: &Spanned<Type<'src>>, result: bool, depth: usize) -> Checked<Fact<'src>> {
        if depth > 64 { return fail(ty.span, "signature type nesting exceeds source proof limit"); }
        match &ty.value {
            Type::RegionId { logical, region, .. } => {
                let l = logical_type(logical,self.types,self.function)?;
                let r = self.region(region.as_ref(),ty.span,result)?;
                Ok(Fact::leaf(l,Some(r)))
            }
            Type::RegionApplied { name, region } => {
                if !self.nominal_regions.contains(name.value) {
                    return fail(ty.span, "invalid nominal region application");
                }
                let r=self.region(Some(region),ty.span,result)?;
                Ok(Fact::leaf(Logical::Nominal(name.value),Some(r)))
            }
            Type::Applied { name, arguments } => {
                if self.function.type_parameters.iter().any(|p| p.value == name.value)
                    || self.ordinary_generics.get(name.value) != Some(&arguments.len()) {
                    return fail(ty.span, "ordinary generic signature arity or kind mismatch");
                }
                let children = arguments.iter().map(|a| self.fact(a,result,depth+1)).collect::<Checked<_>>()?;
                Ok(Fact::Applied { nominal: name.value,children })
            }
            Type::Tuple(items) => Ok(Fact::Tuple(items.iter().map(|a| self.fact(a,result,depth+1)).collect::<Checked<_>>()?)),
            _ => {
                let l=logical_type(ty,self.types,self.function)?;
                if !matches!(l,Logical::Scalar(_)) {
                    return fail(ty.span,"ordinary owner types in region functions require separate ownership proof");
                }
                Ok(Fact::leaf(l,None))
            }
        }
    }
}
fn region_signature<'src>(
    f: &Function<'src>,
    types: &HashSet<&'src str>,
    nominal_regions: &HashSet<&'src str>,
    ordinary_generics: &HashMap<&'src str,usize>,
) -> Checked<Signature<'src>> {
    let mut type_parameters = HashSet::new();
    for p in &f.type_parameters {
        if matches!(p.value, "u64" | "bool" | "str16") || !type_parameters.insert(p.value) {
            return fail(p.span, "duplicate/reserved logical type binder");
        }
    }
    let mut declared = HashMap::new();
    for (i,p) in f.region_parameters.iter().enumerate() {
        if declared.insert(p.value,i).is_some() {
            return fail(p.span,"duplicate explicit region binder");
        }
    }
    let next=declared.len();
    let mut b=SignatureBuilder {
        function:f,types,nominal_regions,ordinary_generics,declared,input_regions:HashSet::new(),
        hidden_regions:HashSet::new(),used_hidden:HashSet::new(),next,
    };
    let parameters=f.parameters.iter().map(|p| b.fact(&p.value.ty,false,0)).collect::<Checked<_>>()?;
    let Some(result)=&f.result else {
        return fail(f.name.span,"unsupported region function without a result");
    };
    // Hidden binders are not present while checking inputs. Do not add them
    // to input_regions: elision and ordinary provenance are unchanged.
    if let Some(existential) = &f.result_existential {
        for region in &existential.value.regions {
            if b.declared.contains_key(region.value) {
                return fail(region.span,"duplicate or captured existential region binder");
            }
            let variable=b.next;b.next+=1;
            b.declared.insert(region.value,variable);
            b.hidden_regions.insert(variable);
        }
    }
    let result=b.fact(result,true,0)?;
    if let Some(existential) = &f.result_existential {
        for region in &existential.value.regions {
            if !b.used_hidden.contains(&b.declared[region.value]) {
                return fail(region.span,"unused existential result region binder");
            }
        }
    }
    Ok(Signature{parameters,result})
}

// A bounded, single-invocation witness. The trusted linker role is the
// authority; no source spelling or region binder itself denotes allocation.
fn owner_witness(f: &Function<'_>, module: &Module<'_>) -> bool {
    let Some(hidden) = &f.result_existential else { return false };
    if hidden.value.regions.len()!=1 || !f.type_parameters.is_empty() || !f.region_parameters.is_empty() {
        return false;
    }
    let Some(Spanned {value: Type::RegionApplied {name,region},..}) = &f.result else { return false };
    if region.value != hidden.value.regions[0].value { return false; }
    let Some(owner) = module.items.iter().find_map(|i| match &i.value {
        Item::Struct(s) if s.name.value==name.value => Some(s),
        _=>None,
    }) else { return false };
    if !owner.attributes.is_empty() { return false; }
    let mut params = HashMap::new();
    for p in &f.parameters {
        let Type::Named(ty @ ("u64"|"bool"|"str16"))=p.value.ty.value else { return false };
        if params.insert(p.value.name.value,ty).is_some() { return false; }
    }
    let scalar = |value: &Spanned<Expr<'_>>, ty: &str| -> bool {
        match &value.value {
            Expr::Name(n)=>params.get(n)==Some(&ty),
            Expr::Number(raw)=>ty=="u64"&&crate::compiler::literal_u64(raw,value.span).is_ok(),
            Expr::Bool(_)=>ty=="bool",
            _=>false,
        }
    };
    let opened = |e: &Spanned<Expr<'_>>| -> Option<&str> {
        let Expr::Call{callee,arguments}=&e.value else {return None};
        let Expr::Name(n)=callee.value else{return None};
        if params.contains_key(n)||arguments.len()!=1||!scalar(&arguments[0],"u64"){return None;}
        module.items.iter().find_map(|i|match &i.value {
            Item::Host(h) if h.name.value==n && h.typed_storage==Some(crate::ast::TypedStorageHost::Open)=>
                match &h.result {Some(Spanned{value:Type::Named(ty),..})=>Some(*ty),_=>None},
            _=>None,
        })
    };
    let statements=&f.body.value.statements;
    let (local, result) = match (statements.as_slice(),&f.body.value.tail) {
        ([ret],None)=>match &ret.value {Statement::Return(Some(e))=>(None,e),_=>return false},
        ([],Some(e))=>(None,e.as_ref()),
        ([binding,ret],None)=>{
            let Statement::Let{mutable:false,name,ty:None,value}=&binding.value else{return false};
            if params.contains_key(name.value){return false;}
            let Some(resource)=opened(value) else{return false};
            let Statement::Return(Some(e))=&ret.value else{return false};
            (Some((name.value,resource)),e)
        }
        ([binding],Some(e))=>{
            let Statement::Let{mutable:false,name,ty:None,value}=&binding.value else{return false};
            if params.contains_key(name.value){return false;}
            let Some(resource)=opened(value) else{return false};
            (Some((name.value,resource)),e.as_ref())
        }
        _=>return false,
    };
    let Expr::StructLiteral{name:nominal,fields}=&result.value else{return false};
    if nominal.value!=owner.name.value||fields.len()!=owner.fields.len(){return false;}
    let mut seen=HashSet::new();
    let mut roots=0;
    for (field,value) in fields {
        if !seen.insert(field.value){return false;}
        let Some(decl)=owner.fields.iter().find(|d|d.value.name.value==field.value) else{return false};
        if owner.source_module!=f.source_module&&!decl.value.public{return false;}
        let Type::Named(ty)=decl.value.ty.value else{return false};
        if matches!(ty,"u64"|"bool"|"str16"){
            if !scalar(value,ty){return false;}
        } else {
            let resource=match local {
                Some((n,r)) if matches!(value.value,Expr::Name(v) if v==n)=>Some(r),
                Some(_)=>None,
                None=>opened(value),
            };
            if resource!=Some(ty){return false;}
            roots+=1;
        }
    }
    roots==1
}

// A package owner is not an ordinary immutable region alias. Its brand
// is local to this acyclic invocation; it is never a runtime identifier.
#[derive(Clone, Copy)]
struct OwnerFact<'src> { nominal: &'src str, brand: u64 }

fn single_package<'src>(f: &Function<'src>) -> Option<&'src str> {
    let hidden=f.result_existential.as_ref()?;
    if hidden.value.regions.len()!=1||!f.type_parameters.is_empty()||!f.region_parameters.is_empty(){return None;}
    let Type::RegionApplied{name,region}=&f.result.as_ref()?.value else{return None};
    (region.value==hidden.value.regions[0].value).then_some(name.value)
}

fn prove_owner<'src>(
    f: &Function<'src>, module: &Module<'src>,
    packages: &HashMap<&'src str,&Function<'src>>,
    active: &mut HashSet<&'src str>, depth: usize,
) -> bool {
    if depth>32||!active.insert(f.name.value){return false;}
    let valid=owner_witness(f,module)||repack_witness(f,module,packages,active,depth);
    active.remove(f.name.value);
    valid
}

fn repack_witness<'src>(
    f: &Function<'src>, module: &Module<'src>,
    packages: &HashMap<&'src str,&Function<'src>>,
    active: &mut HashSet<&'src str>, depth: usize,
) -> bool {
    let Some(nominal)=single_package(f) else{return false};
    let mut params=HashMap::new();
    for p in &f.parameters {
        let Type::Named(ty @ ("u64"|"bool"|"str16"))=p.value.ty.value else{return false};
        if params.insert(p.value.name.value,ty).is_some(){return false;}
    }
    let scalar=|value:&Spanned<Expr<'src>>,ty:&str|match &value.value{
        Expr::Name(n)=>params.get(n)==Some(&ty),
        Expr::Number(raw)=>ty=="u64"&&crate::compiler::literal_u64(raw,value.span).is_ok(),
        Expr::Bool(_)=>ty=="bool",
        _=>false,
    };
    let mut slots:HashMap<&'src str,Option<OwnerFact<'src>>>=HashMap::new();
    let mut minted=0u64;
    let mut take=|e:&Spanned<Expr<'src>>,slots:&mut HashMap<&'src str,Option<OwnerFact<'src>>>,minted:&mut u64|->Option<OwnerFact<'src>>{
        match &e.value {
            // Taking a name invalidates that exact old slot.
            Expr::Name(n)=>slots.get_mut(n)?.take(),
            Expr::Call{callee,arguments}=>{
                let Expr::Name(n)=callee.value else{return None};
                // This slice has no owner destruction: a second given
                // package cannot be settled by the single result.
                if *minted!=0||params.contains_key(n)||slots.contains_key(n){return None;}
                let callee=packages.get(n)?;
                let nominal=single_package(callee)?;
                if arguments.len()!=callee.parameters.len(){return None;}
                for (argument,p) in arguments.iter().zip(&callee.parameters) {
                    let Type::Named(ty @ ("u64"|"bool"|"str16"))=p.value.ty.value else{return None};
                    if !scalar(argument,ty){return None;}
                }
                if !prove_owner(callee,module,packages,active,depth+1){return None;}
                *minted+=1;
                Some(OwnerFact{nominal,brand:*minted})
            }
            _=>None,
        }
    };
    let statements=&f.body.value.statements;
    if statements.len()+usize::from(f.body.value.tail.is_some())>64{return false;}
    let mut returned=None;
    for (i,stmt) in statements.iter().enumerate() {
        match &stmt.value{
            Statement::Let{mutable:false,name,ty:None,value}=>{
                if params.contains_key(name.value)||slots.contains_key(name.value){return false;}
                let Some(fact)=take(value,&mut slots,&mut minted) else{return false};
                slots.insert(name.value,Some(fact));
            }
            Statement::Return(Some(e)) if i+1==statements.len()&&f.body.value.tail.is_none()=>{
                returned=take(e,&mut slots,&mut minted);
            }
            _=>return false,
        }
    }
    if let Some(e)=&f.body.value.tail{returned=take(e,&mut slots,&mut minted);}
    let Some(fact)=returned else{return false};
    minted==1&&fact.brand==minted&&fact.nominal==nominal&&slots.values().all(Option::is_none)
}

// Signature collection completes before body checking so calls use resolved
// declaration identity, including forward references. No runtime ID exists here.
fn declaring_module(
    mut errors: Vec<Diagnostic>,
    source: Option<usize>,
    registry: &[SourceModule<'_>],
) -> Vec<Diagnostic> {
    if let Some(index) = source.and_then(|i| i.checked_sub(1)) {
        if let Some(module) = registry.get(index) {
            for error in &mut errors {
                error.message = format!("module {}: {}", module.path, error.message);
            }
        }
    }
    errors
}
fn check_field(
    ty: &Spanned<Type<'_>>,
    types: &HashSet<&str>,
    nominal_regions: &HashSet<&str>,
    ordinary_generics: &HashMap<&str, usize>,
    declared: &HashSet<&str>,
    depth: usize,
) -> Checked<()> {
    if depth > 64 {
        return fail(ty.span, "field type nesting exceeds source proof limit");
    }
    let region = match &ty.value {
        Type::Applied { name, arguments } => {
            if ordinary_generics.get(name.value) != Some(&arguments.len()) {
                return fail(ty.span, "ordinary generic field arity or kind mismatch");
            }
            for argument in arguments {
                check_field(argument, types, nominal_regions, ordinary_generics, declared, depth + 1)?;
            }
            None
        }
        Type::Tuple(items) => {
            for item in items {
                check_field(item, types, nominal_regions, ordinary_generics, declared, depth + 1)?;
            }
            None
        }
        Type::RegionApplied { name, region } => {
            if !nominal_regions.contains(name.value) {
                return fail(ty.span, "invalid nominal region application");
            }
            Some(region)
        }
        Type::RegionId { logical, region, .. } => {
            if !matches!(logical.value, Type::Named(n) if types.contains(n) || matches!(n,"u64"|"bool"|"str16")) {
                return fail(logical.span, "unsupported logical field type in nominal region declaration");
            }
            let Some(region) = region else {
                return fail(ty.span, "aggregate field needs an explicit region binder");
            };
            Some(region)
        }
        Type::Named(n) if types.contains(n) || matches!(*n,"u64"|"bool"|"str16") => None,
        _ => return fail(ty.span, "unsupported field type in nominal region declaration"),
    };
    if let Some(region) = region {
        if !declared.contains(region.value) {
            return fail(region.span, "undeclared explicit region binder");
        }
    }
    Ok(())
}

fn check_struct(s: &StructDecl<'_>, types: &HashSet<&str>, nominal_regions: &HashSet<&str>, ordinary_generics: &HashMap<&str, usize>) -> Checked<()> {
    let mut declared = HashSet::new();
    for region in &s.region_parameters {
        if !declared.insert(region.value) {
            return fail(region.span, "duplicate explicit region binder");
        }
    }
    if declared.len() > 1 || !s.type_parameters.is_empty() || !s.attributes.is_empty() {
        return fail(s.name.span, "unsupported nominal region declaration shape");
    }
    let mut fields = HashSet::new();
    for field in &s.fields {
        if !fields.insert(field.value.name.value) {
            return fail(field.value.name.span, "duplicate field in nominal region declaration");
        }
        check_field(&field.value.ty, types, nominal_regions, ordinary_generics, &declared, 0)?;
    }
    Ok(())
}

type Site = (Span, Option<usize>);
pub(crate) fn check(module: &Module<'_>, registry: &[SourceModule<'_>]) -> Checked<Option<Site>> {
    if !module.items.iter().any(|i| match &i.value {
        Item::Function(f) => has_region(f),
        Item::Struct(s) => region_struct(s),
        Item::Impl(i) => i.methods.iter().any(|m| has_region(&m.value)),
        _ => false,
    }) {
        return Ok(None);
    }
    // Match Native's source-only typed-base admission: the root must
    // explicitly enter region checking before the canonical private library
    // can participate. Imported-only producers are not ordinary callable
    // authority. General caller discovery is a separate proof stage.
    if module.items.iter().any(|i| matches!(&i.value,
        Item::Host(h) if h.typed_storage == Some(crate::ast::TypedStorageHost::Open)))
        && !module.items.iter().any(|i| matches!(&i.value,
            Item::Function(f) if f.source_module.is_none_or(|m|m==0) && has_region(f))) {
        return fail((0..0).into(),"typed owner source requires a region-bearing root function");
    }
    let types = module
        .items
        .iter()
        .filter_map(|i| match &i.value {
            Item::Struct(t) if t.type_parameters.is_empty() && t.region_parameters.is_empty() => Some(t.name.value),
            Item::Enum(t) if t.type_parameters.is_empty() => Some(t.name.value),
            Item::Resource(t) if t.type_parameters.is_empty() => Some(t.name.value),
            _ => None,
        })
        .collect::<HashSet<_>>();
    let nominal_regions = module.items.iter().filter_map(|item| match &item.value {
        Item::Struct(s) if s.region_parameters.len() == 1 && s.type_parameters.is_empty() => Some(s.name.value),
        _ => None
    }).collect::<HashSet<_>>();
    // Keys are linked declaration identities, not source spelling. A bare
    // region argument is never an ordinary type argument.
    let ordinary_generics = module.items.iter().filter_map(|item| match &item.value {
        Item::Struct(s) if !region_struct(s) && !s.type_parameters.is_empty() =>
            Some((s.name.value, s.type_parameters.len())),
        Item::Enum(e) if !e.type_parameters.is_empty() => Some((e.name.value, e.type_parameters.len())),
        _ => None,
    }).collect::<HashMap<_,_>>();
    let mut signatures = HashMap::new();
    let mut packages = HashMap::new();
    let mut first = None;
    let mut names = HashSet::new();
    for item in &module.items {
        let declaration = match &item.value {
            Item::Function(f) => Some(&f.name),
            Item::Struct(t) => Some(&t.name),
            Item::Enum(t) => Some(&t.name),
            Item::Resource(t) => Some(&t.name),
            Item::Host(h) => Some(&h.name),
            _ => None,
        };
        if let Some(name) = declaration {
            if matches!(name.value, "u64" | "bool" | "str16") || !names.insert(name.value) {
                return fail(name.span, "duplicate/reserved module-level name");
            }
        }
        match &item.value {
            Item::Function(f) => {
                if !has_region(f) {
                    continue;
                }
                let signature = (|| -> Checked<Signature<'_>> {
                    if f.associated_member.is_some()
                        || f.is_async
                        || !f.attributes.is_empty()
                        || f.name.value == "main"
                    {
                        return fail(f.name.span, "unsupported region function shape");
                    }
                    region_signature(f, &types, &nominal_regions, &ordinary_generics)
                })()
                .map_err(|e| declaring_module(e, f.source_module, registry))?;
                if f.result_existential.is_some() {
                    // Only the separate owner proof may open/repack these.
                    packages.insert(f.name.value,f);
                } else {
                    signatures.insert(f.name.value, (signature, !f.type_parameters.is_empty()));
                }
                first.get_or_insert((f.name.span, f.source_module));
            }
            Item::Struct(s) if region_struct(s) => {
                check_struct(s, &types, &nominal_regions, &ordinary_generics)
                    .map_err(|e| declaring_module(e, s.source_module, registry))?;
                first.get_or_insert((s.name.span,s.source_module));
            }
            Item::Impl(i) if i.methods.iter().any(|m| has_region(&m.value)) => {
                let method = i.methods.iter().find(|m| has_region(&m.value)).unwrap();
                return fail(
                    item.span,
                    "associated region signatures are not supported by source relation proof",
                )
                .map_err(|e| declaring_module(e, method.value.source_module, registry));
            }
            _ => {}
        }
    }
    for item in &module.items {
        let Item::Function(f) = &item.value else {
            continue;
        };
        if let Some(hidden)=&f.result_existential {
            if !prove_owner(f,module,&packages,&mut HashSet::new(),0) {
                return fail(hidden.span,"existential result owner construction or packing not established")
                    .map_err(|e|declaring_module(e,f.source_module,registry));
            }
            continue;
        }
        let Some((signature, _)) = signatures.get(f.name.value) else {
            continue;
        };
        (|| -> Checked<()> {
            let mut body = Body {
                signatures: &signatures,
                scopes: vec![HashMap::new()],
                result: signature.result.clone(),
            };
            for (p, fact) in f.parameters.iter().zip(&signature.parameters) {
                body.bind(&p.value.name, fact.clone())?;
            }
            if !body.block(&f.body, true)? {
                return fail(f.body.span, "region function does not return on every path");
            }
            Ok(())
        })()
        .map_err(|e| declaring_module(e, f.source_module, registry))?;
    }
    Ok(first)
}

pub(crate) fn reject_unlowered(module: &Module<'_>, registry: &[SourceModule<'_>]) -> Checked<()> {
    if let Some((span, source)) = check(module, registry)? {
        return fail(span,"region signature source checked; public representation and owner provenance are not established").map_err(|e|declaring_module(e,source,registry));
    }
    Ok(())
}

struct Body<'sig, 'src> {
    signatures: &'sig HashMap<&'src str, (Signature<'src>, bool)>,
    scopes: Vec<HashMap<&'src str, Fact<'src>>>,
    result: Fact<'src>,
}
impl<'src> Body<'_, 'src> {
    fn lookup(&self, name: &str) -> Option<Fact<'src>> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }
    fn bind(&mut self, name: &Spanned<&'src str>, fact: Fact<'src>) -> Checked<()> {
        if self
            .scopes
            .last_mut()
            .unwrap()
            .insert(name.value, fact)
            .is_some()
        {
            return fail(name.span, "duplicate binding in region source");
        }
        Ok(())
    }
    fn expr(&self, e: &Spanned<Expr<'src>>) -> Checked<Fact<'src>> {
        match &e.value {
            Expr::Name(n) => self
                .lookup(n)
                .ok_or_else(|| fail::<()>(e.span, "unknown region value binding").unwrap_err()),
            Expr::Group(x) => self.expr(x),
            Expr::Bool(_) => Ok(Fact::leaf(Logical::Scalar("bool"),None)),
            Expr::Number(raw) => {
                crate::compiler::literal_u64(raw, e.span).map_err(|d| vec![d])?;
                Ok(Fact::leaf(Logical::Scalar("u64"),None))
            }
            Expr::Call { callee, arguments } => {
                let Expr::Name(n) = callee.value else {
                    return fail(callee.span, "unsupported region call target");
                };
                if self.lookup(n).is_some() {
                    return fail(callee.span, "local value is not a region function");
                }
                let Some((sig, generic)) = self.signatures.get(n) else {
                    return fail(callee.span, "call requires a checked region signature");
                };
                if *generic {
                    return fail(
                        callee.span,
                        "generic region calls require concrete logical instantiation",
                    );
                }
                if arguments.len() != sig.parameters.len() {
                    return fail(e.span, "region call argument count");
                }
                let mut mapping = HashMap::new();
                for (arg, formal) in arguments.iter().zip(&sig.parameters) {
                    let actual = self.expr(arg)?;
                    formal.unify(&actual,&mut mapping,arg.span)?;
                }
                sig.result.substitute(&mapping,e.span)
            }
            _ => fail(e.span, "unsupported expression in region source proof"),
        }
    }
    fn returned(&self, e: &Spanned<Expr<'src>>) -> Checked<()> {
        let got = self.expr(e)?;
        if !got.same_shape(&self.result) {
            return fail(e.span, "return logical type mismatch");
        }
        if got != self.result {
            return fail(e.span, "return region relation mismatch");
        }
        Ok(())
    }
    // Lexical immutable aliases mean branch scopes can be discarded without
    // merging mutable bindings. Every reachable return is checked; unsupported
    // unreachable code is not silently treated as a checked operation.
    fn block(&mut self, b: &Spanned<Block<'src>>, function_tail: bool) -> Checked<bool> {
        self.scopes.push(HashMap::new());
        let mut returned = false;
        for s in &b.value.statements {
            let r = self.stmt(s)?;
            returned |= r;
        }
        if let Some(e) = &b.value.tail {
            if !function_tail {
                return fail(e.span, "nested block tail unsupported in region proof");
            }
            self.returned(e)?;
            returned = true;
        }
        self.scopes.pop();
        Ok(returned)
    }
    fn stmt(&mut self, s: &Spanned<Statement<'src>>) -> Checked<bool> {
        match &s.value {
            Statement::Let {
                mutable: false,
                name,
                ty: None,
                value,
            } => {
                let fact = self.expr(value)?;
                self.bind(name, fact)?;
                Ok(false)
            }
            Statement::Return(Some(e)) => {
                self.returned(e)?;
                Ok(true)
            }
            Statement::Block(b) => self.block(b, false),
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                let c = self.expr(condition)?;
                if c != Fact::leaf(Logical::Scalar("bool"),None) {
                    return fail(condition.span, "region branch condition must be bool");
                }
                let yes = self.block(then_block, false)?;
                let no = match otherwise {
                    Some(s) => self.stmt(s)?,
                    None => false,
                };
                Ok(yes && no)
            }
            _ => fail(s.span, "unsupported statement in region source proof"),
        }
    }
}
