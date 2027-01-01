use natk_core::*;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Parameter,
    TypeParameter,
    Local,
    Struct,
    Enum,
    Resource,
    Field,
    Variant,
    Import,
}

#[derive(Clone, Debug)]
pub struct Symbol {
    pub kind: SymbolKind,
    pub name: Range<usize>,
    pub extent: Range<usize>,
    pub detail: Option<Range<usize>>,
    pub scope: Range<usize>,
    pub visible_from: usize,
    pub depth: usize,
    pub parent: Option<usize>,
    pub public: bool,
}
#[derive(Clone, Debug)]
pub struct Reference {
    pub span: Range<usize>,
    pub symbol: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub diagnostics: Vec<Diagnostic>,
    pub symbols: Vec<Symbol>,
    pub references: Vec<Reference>,
    pub partial: bool,
    pub coverage: Option<EditorCheckCoverage>,
    pub(crate) shorthand_bindings: HashSet<usize>,
    receiver_symbols: HashSet<usize>,
    associated_symbols: HashSet<usize>,
}
fn range(s: Span) -> Range<usize> {
    s.start..s.end
}
fn range_has(r: &Range<usize>, offset: usize) -> bool {
    r.start <= offset && offset < r.end
}
impl Snapshot {
    pub fn new(source: &str) -> Self {
        Self::with_modules(source, STANDARD_MODULES)
    }
    pub fn with_modules(source: &str, modules: &[SourceModule<'_>]) -> Self {
        match parse(source) {
            Ok(module) => {
                let mut snapshot = Index::build(&module, source.len()).snapshot;
                match check_editor_parsed(module, modules) {
                    Ok(coverage) => snapshot.coverage = Some(coverage),
                    Err(errors) => snapshot.diagnostics = errors,
                }
                snapshot
            }
            Err(diagnostics) => {
                // Reparse only complete prefixes with the official frontend.
                // No repaired/synthetic source is used for semantic features.
                let prefix = complete_prefix(source, &diagnostics);
                let mut result = prefix
                    .and_then(|m| parse(m).ok())
                    .map(|m| Index::build(&m, source.len()).snapshot)
                    .unwrap_or_default();
                result.diagnostics = diagnostics;
                result.partial = true;
                result
            }
        }
    }
    pub fn is_receiver_symbol(&self, id: usize) -> bool {
        self.receiver_symbols.contains(&id)
    }
    pub fn symbol_at(&self, offset: usize) -> Option<usize> {
        self.references
            .iter()
            .find(|r| range_has(&r.span, offset))
            .map(|r| r.symbol)
            .or_else(|| self.symbols.iter().position(|s| range_has(&s.name, offset)))
            .or_else(|| {
                self.references
                    .iter()
                    .find(|r| r.span.end == offset)
                    .map(|r| r.symbol)
            })
            .or_else(|| self.symbols.iter().position(|s| s.name.end == offset))
    }
    pub fn occurrence_at(&self, offset: usize) -> Option<Range<usize>> {
        if let Some(r) = self.references.iter().find(|r| range_has(&r.span, offset)) {
            return Some(r.span.clone());
        }
        if let Some(s) = self.symbols.iter().find(|s| range_has(&s.name, offset)) {
            return Some(s.name.clone());
        }
        self.references
            .iter()
            .find(|r| r.span.end == offset)
            .map(|r| r.span.clone())
            .or_else(|| {
                self.symbols
                    .iter()
                    .find(|s| s.name.end == offset)
                    .map(|s| s.name.clone())
            })
    }
    pub fn occurrences(&self, symbol: usize, include_decl: bool) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        if include_decl && let Some(s) = self.symbols.get(symbol) {
            out.push(s.name.clone())
        }
        out.extend(
            self.references
                .iter()
                .filter(|r| r.symbol == symbol)
                .map(|r| r.span.clone()),
        );
        out.sort_unstable_by_key(|r| (r.start, r.end));
        out.dedup();
        out
    }
    pub fn visible(&self, source: &str, offset: usize) -> Vec<usize> {
        let mut available: Vec<_> = self
            .symbols
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.kind != SymbolKind::Field
                    && s.kind != SymbolKind::Variant
                    && !self.associated_symbols.contains(i)
                    && s.scope.start <= offset
                    && offset <= s.scope.end
                    && s.visible_from <= offset
            })
            .collect();
        available.sort_by_key(|(_, s)| std::cmp::Reverse((s.depth, s.visible_from)));
        let mut names = HashSet::new();
        available
            .into_iter()
            .filter_map(|(i, s)| {
                let name = source.get(s.name.clone())?;
                names.insert(name).then_some(i)
            })
            .collect()
    }
}
/// Resolve the textual alias to its declared module and exported spelling.
/// Requires the actual parsed import; does not infer package conventions.
pub fn import_target<'src>(
    source: &'src str,
    name_span: &Range<usize>,
) -> Option<(String, &'src str)> {
    let module = parse(source).ok()?;
    for i in module.items {
        if let Item::Use(u) = i.value {
            let local = u.alias.as_ref().or_else(|| u.path.last())?;
            if range(local.span) == *name_span {
                let (name, prefix) = u.path.split_last()?;
                return Some((
                    prefix
                        .iter()
                        .map(|s| s.value)
                        .collect::<Vec<_>>()
                        .join("::"),
                    name.value,
                ));
            }
        }
    }
    None
}
fn complete_prefix<'a>(source: &'a str, diagnostics: &[Diagnostic]) -> Option<&'a str> {
    let max = diagnostics
        .iter()
        .map(|d| d.span.start)
        .min()
        .unwrap_or(source.len())
        .min(source.len());
    let limit = (0..=max).rev().find(|&i| source.is_char_boundary(i))?;
    let tokens = lex(&source[..limit]).ok().or_else(|| lex(source).ok())?;
    let mut depth = 0i32;
    let mut cuts = vec![];
    for t in tokens {
        if t.span.end > limit {
            break;
        }
        if let Token::Symbol(sym) = t.value {
            match sym {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" => depth -= 1,
                _ => {}
            }
            if depth == 0 && matches!(sym, "}" | ";") {
                cuts.push(t.span.end)
            }
            if depth < 0 {
                break;
            }
        }
    }
    cuts.into_iter().rev().take(32).find_map(|end| {
        let text = &source[..end];
        parse(text).is_ok().then_some(text)
    })
}

struct Frame<'a> {
    names: HashMap<&'a str, usize>,
    range: Range<usize>,
}
struct Index<'a> {
    snapshot: Snapshot,
    scopes: Vec<Frame<'a>>,
    globals: HashMap<&'a str, usize>,
    type_parameters: Vec<HashMap<&'a str, usize>>,
    members: HashMap<(usize, &'a str), usize>,
    associated: HashMap<(usize, &'a str), usize>,
    plain_associated: HashMap<(usize, &'a str), usize>,
    receiver_methods: HashSet<usize>,
    associated_owner: Option<usize>,
    parent: Option<usize>,
}
impl<'a> Index<'a> {
    fn build(module: &Module<'a>, len: usize) -> Self {
        let mut this = Self {
            snapshot: Snapshot::default(),
            scopes: vec![Frame {
                names: HashMap::new(),
                range: 0..len,
            }],
            globals: HashMap::new(),
            type_parameters: Vec::new(),
            members: HashMap::new(),
            associated: HashMap::new(),
            plain_associated: HashMap::new(),
            receiver_methods: HashSet::new(),
            associated_owner: None,
            parent: None,
        };
        for item in &module.items {
            match &item.value {
                Item::Function(f) => {
                    this.global(
                        &f.name,
                        item.span,
                        SymbolKind::Function,
                        Some(item.span.start..f.body.span.start),
                        f.public,
                    );
                }
                Item::Host(f) => {
                    this.global(
                        &f.name,
                        item.span,
                        SymbolKind::Function,
                        Some(range(item.span)),
                        f.public,
                    );
                }
                Item::Resource(r) => {
                    this.global(
                        &r.name,
                        item.span,
                        SymbolKind::Resource,
                        Some(range(item.span)),
                        r.public,
                    );
                }
                Item::Struct(s) => {
                    this.global(&s.name, item.span, SymbolKind::Struct, None, s.public);
                }
                Item::Enum(e) => {
                    this.global(&e.name, item.span, SymbolKind::Enum, None, e.public);
                }
                Item::Use(u) => {
                    if let Some(name) = u.alias.as_ref().or_else(|| u.path.last()) {
                        this.global(
                            name,
                            item.span,
                            SymbolKind::Import,
                            Some(range(item.span)),
                            false,
                        );
                    }
                }
                _ => {}
            }
        }
        for item in &module.items {
            match &item.value {
                Item::Impl(block) if block.trait_name.is_none() => {
                    let parent = this.globals.get(block.target.value).copied();
                    for method in &block.methods {
                        let f = &method.value;
                        this.parent = parent;
                        let id = this.add(
                            &f.name,
                            method.span,
                            SymbolKind::Function,
                            Some(method.span.start..f.body.span.start),
                            0,
                            f.public,
                        );
                        this.snapshot.associated_symbols.insert(id);
                        if f.parameters
                            .first()
                            .is_some_and(|p| p.value.receiver.is_some())
                        {
                            this.receiver_methods.insert(id);
                        }
                        if let Some(parent) = parent {
                            this.associated.insert((parent, f.name.value), id);
                            if f.type_parameters.is_empty() {
                                this.plain_associated.insert((parent, f.name.value), id);
                            }
                        }
                    }
                }
                Item::Struct(s) => {
                    let parent = this.globals.get(s.name.value).copied();
                    for f in &s.fields {
                        this.parent = parent;
                        let id = this.add(
                            &f.value.name,
                            f.span,
                            SymbolKind::Field,
                            Some(range(f.value.ty.span)),
                            0,
                            f.value.public,
                        );
                        if let Some(parent) = parent {
                            this.members.insert((parent, f.value.name.value), id);
                        }
                    }
                }
                Item::Enum(e) => {
                    let parent = this.globals.get(e.name.value).copied();
                    for v in &e.variants {
                        this.parent = parent;
                        let id = this.add(
                            &v.value.name,
                            v.span,
                            SymbolKind::Variant,
                            v.value.payload.as_ref().map(|p| range(p.span)),
                            0,
                            e.public,
                        );
                        if let Some(parent) = parent {
                            this.members.insert((parent, v.value.name.value), id);
                        }
                        this.parent = Some(id);
                        for field in &v.value.named_fields {
                            let field_id = this.add(
                                &field.value.name,
                                field.span,
                                SymbolKind::Field,
                                Some(range(field.value.ty.span)),
                                0,
                                e.public,
                            );
                            this.members.insert((id, field.value.name.value), field_id);
                        }
                    }
                }
                _ => {}
            }
        }
        this.parent = None;
        for item in &module.items {
            match &item.value {
                Item::Impl(block) if block.trait_name.is_none() => {
                    let parent = this.global_ref(block.target.value, block.target.span);
                    this.associated_owner = parent;
                    this.parent = parent;
                    let parameters: Vec<_> = block
                        .parameters
                        .iter()
                        .map(|p| p.value.name.clone())
                        .collect();
                    this.begin_type_parameters(&parameters, item.span);
                    for parameter in &block.parameters {
                        if let Some(bound) = &parameter.value.bound {
                            this.type_ref(bound.value, bound.span);
                        }
                    }
                    for argument in &block.arguments {
                        this.ty(argument);
                    }
                    for method in &block.methods {
                        let f = &method.value;
                        this.parent = parent
                            .and_then(|owner| this.associated.get(&(owner, f.name.value)).copied());
                        this.function_contents(f, method.span);
                    }
                    this.end_type_parameters();
                    this.associated_owner = None;
                    this.parent = None;
                }
                Item::Function(f) => {
                    this.parent = this.globals.get(f.name.value).copied();
                    this.function_contents(f, item.span);
                }
                Item::Host(f) => {
                    this.parent = this.globals.get(f.name.value).copied();
                    this.begin_type_parameters(&f.type_parameters, item.span);
                    for p in &f.parameters {
                        this.ty(&p.value.ty)
                    }
                    if let Some(t) = &f.result {
                        this.ty(t)
                    }
                    this.end_type_parameters();
                    this.parent = None;
                }
                Item::Resource(r) => {
                    this.parent = this.globals.get(r.name.value).copied();
                    this.begin_type_parameters(&r.type_parameters, item.span);
                    this.end_type_parameters();
                    this.parent = None;
                }
                Item::Struct(s) => {
                    this.parent = this.globals.get(s.name.value).copied();
                    this.begin_type_parameters(&s.type_parameters, item.span);
                    for f in &s.fields {
                        this.ty(&f.value.ty)
                    }
                    this.end_type_parameters();
                    this.parent = None;
                }
                Item::Enum(e) => {
                    this.parent = this.globals.get(e.name.value).copied();
                    this.begin_type_parameters(&e.type_parameters, item.span);
                    for v in &e.variants {
                        if let Some(t) = &v.value.payload {
                            this.ty(t)
                        }
                        for field in &v.value.named_fields {
                            this.ty(&field.value.ty);
                        }
                    }
                    this.end_type_parameters();
                    this.parent = None;
                }
                Item::Statement(s) => this.stmt(s, item.span),
                _ => {}
            }
        }
        this
    }
    fn function_contents(&mut self, f: &Function<'a>, extent: Span) {
        self.begin_type_parameters(&f.type_parameters, extent);
        for p in &f.parameters {
            if p.value.receiver.is_none() {
                self.ty(&p.value.ty);
            }
        }
        if let Some(t) = &f.result {
            self.ty(t);
        }
        self.push(range(f.body.span));
        for p in &f.parameters {
            self.local(
                &p.value.name,
                p.span,
                SymbolKind::Parameter,
                p.value.receiver.is_none().then(|| range(p.value.ty.span)),
                f.body.span.start,
            );
            if p.value.receiver.is_some()
                && let Some(id) = self.lookup(p.value.name.value)
            {
                self.snapshot.receiver_symbols.insert(id);
            }
        }
        self.block_contents(&f.body.value);
        self.pop();
        self.end_type_parameters();
        self.parent = None;
    }
    fn add(
        &mut self,
        name: &Spanned<&'a str>,
        extent: Span,
        kind: SymbolKind,
        detail: Option<Range<usize>>,
        visible_from: usize,
        public: bool,
    ) -> usize {
        let id = self.snapshot.symbols.len();
        self.snapshot.symbols.push(Symbol {
            kind,
            name: range(name.span),
            extent: range(extent),
            detail,
            scope: self.scopes.last().unwrap().range.clone(),
            visible_from,
            depth: self.scopes.len() - 1,
            parent: self.parent,
            public,
        });
        id
    }
    fn global(
        &mut self,
        n: &Spanned<&'a str>,
        extent: Span,
        k: SymbolKind,
        d: Option<Range<usize>>,
        public: bool,
    ) {
        let id = self.add(n, extent, k, d, 0, public);
        self.globals.entry(n.value).or_insert(id);
        self.scopes[0].names.entry(n.value).or_insert(id);
    }
    fn local(
        &mut self,
        n: &Spanned<&'a str>,
        extent: Span,
        k: SymbolKind,
        d: Option<Range<usize>>,
        from: usize,
    ) {
        let id = self.add(n, extent, k, d, from, false);
        self.scopes.last_mut().unwrap().names.insert(n.value, id);
    }
    fn push(&mut self, range: Range<usize>) {
        self.scopes.push(Frame {
            names: HashMap::new(),
            range,
        });
    }
    fn pop(&mut self) {
        self.scopes.pop();
    }
    fn lookup(&self, name: &str) -> Option<usize> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.names.get(name).copied())
    }
    fn reference(&mut self, n: &str, span: Span) {
        if let Some(id) = self.lookup(n) {
            self.snapshot.references.push(Reference {
                span: range(span),
                symbol: id,
            })
        }
    }
    fn global_ref(&mut self, n: &str, span: Span) -> Option<usize> {
        let id = self.globals.get(n).copied()?;
        self.snapshot.references.push(Reference {
            span: range(span),
            symbol: id,
        });
        Some(id)
    }
    fn member_ref(&mut self, parent: usize, n: &str, span: Span) {
        if let Some(&id) = self.members.get(&(parent, n)) {
            self.snapshot.references.push(Reference {
                span: range(span),
                symbol: id,
            })
        }
    }
    fn begin_type_parameters(&mut self, parameters: &[Spanned<&'a str>], extent: Span) {
        let mut frame = HashMap::new();
        if !parameters.is_empty() {
            self.push(range(extent));
        }
        for parameter in parameters {
            let id = self.add(
                parameter,
                parameter.span,
                SymbolKind::TypeParameter,
                None,
                extent.start,
                false,
            );
            frame.insert(parameter.value, id);
        }
        self.type_parameters.push(frame);
    }
    fn end_type_parameters(&mut self) {
        if self
            .type_parameters
            .pop()
            .is_some_and(|frame| !frame.is_empty())
        {
            self.pop();
        }
    }
    fn nominal_ref(&mut self, name: &str, span: Span) -> Option<usize> {
        if name == "Self"
            && let Some(owner) = self.associated_owner
        {
            self.snapshot.references.push(Reference {
                span: range(span),
                symbol: owner,
            });
            return Some(owner);
        }
        if let Some(&id) = self
            .type_parameters
            .iter()
            .rev()
            .find_map(|frame| frame.get(name))
        {
            self.snapshot.references.push(Reference {
                span: range(span),
                symbol: id,
            });
            // Template parameter identity is known; its actual associated
            // methods/fields require a concrete specialization.
            return None;
        }
        self.global_ref(name, span)
    }
    fn type_ref(&mut self, name: &str, span: Span) {
        self.nominal_ref(name, span);
    }
    fn ty(&mut self, t: &Spanned<Type<'a>>) {
        match &t.value {
            Type::Named(n) => self.type_ref(n, t.span),
            // Trait projections are not nominal symbols; no fabricated target.
            Type::Projection{..}=>{},
            Type::RegionApplied { name, .. } => self.type_ref(name.value, name.span),
            Type::Applied { name, arguments } => {
                self.type_ref(name.value, name.span);
                for a in arguments {
                    self.ty(a);
                }
            }
            Type::Tuple(items) => {
                for a in items {
                    self.ty(a);
                }
            }
            Type::Frozen(inner)
            | Type::Reference { inner, .. }
            | Type::RegionId { logical: inner, .. } => self.ty(inner),
        }
    }
    fn block(&mut self, b: &Spanned<Block<'a>>) {
        self.push(range(b.span));
        self.block_contents(&b.value);
        self.pop();
    }
    fn block_contents(&mut self, b: &Block<'a>) {
        for s in &b.statements {
            self.stmt(&s.value, s.span)
        }
        if let Some(e) = &b.tail {
            self.expr(e)
        }
    }
    fn stmt(&mut self, s: &Statement<'a>, span: Span) {
        match s {
            Statement::Attributed { statement, .. } => self.stmt(&statement.value, statement.span),
            Statement::Let {
                name, ty, value, ..
            } => {
                if let Some(t) = ty {
                    self.ty(t)
                }
                self.expr(value);
                self.local(
                    name,
                    span,
                    SymbolKind::Local,
                    ty.as_ref().map(|t| range(t.span)),
                    span.end,
                );
            }
            Statement::LetTuple {
                bindings,
                ty,
                value,
                ..
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(value);
                for name in bindings {
                    if name.value != "_" {
                        self.local(name, span, SymbolKind::Local, None, span.end);
                    }
                }
            }
            Statement::Assign { target, value } => {
                self.expr(target);
                self.expr(value);
            }
            Statement::Expr(e) => self.expr(e),
            Statement::While { condition, body } => {
                self.expr(condition);
                self.block(body)
            }
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                self.expr(condition);
                self.block(then_block);
                if let Some(other) = otherwise {
                    self.stmt(&other.value, other.span)
                }
            }
            Statement::Match { value, arms } => {
                self.expr(value);
                for a in arms {
                    let a = &a.value;
                    let mut variant_id = None;
                    if let Some(namespace) = &a.enum_name {
                        if let Some(parent) = self.nominal_ref(namespace.value, namespace.span) {
                            self.member_ref(parent, a.variant.value, a.variant.span);
                            variant_id = self.members.get(&(parent, a.variant.value)).copied();
                        }
                    }
                    self.push(range(a.body.span));
                    if let Some(b) = &a.binding {
                        self.local(b, b.span, SymbolKind::Local, None, a.body.span.start)
                    }
                    if let Some(fields) = &a.named_bindings {
                        for (field, b) in fields {
                            if field.span != b.span
                                && let Some(id) = variant_id
                            {
                                self.member_ref(id, field.value, field.span);
                            }
                            if b.value != "_" {
                                self.local(b, b.span, SymbolKind::Local, None, a.body.span.start);
                                if field.span == b.span {
                                    self.snapshot
                                        .shorthand_bindings
                                        .insert(self.snapshot.symbols.len() - 1);
                                }
                            }
                        }
                    }
                    self.block_contents(&a.body.value);
                    self.pop();
                }
            }
            Statement::Block(b) => self.block(b),
            Statement::Return(e) => {
                if let Some(e) = e {
                    self.expr(e)
                }
            }
            Statement::Panic(operand) => match operand {
                natk_core::PanicOperand::Template(t) => {
                    for reference in &t.references {
                        self.reference(reference.value, reference.span);
                    }
                }
                // Named Error is intentionally not semantically checked in
                // P1, and errors disable rename in the snapshot.
                natk_core::PanicOperand::Error(e) => self.expr(e),
            },
            Statement::Break | Statement::Continue => {}
        }
    }
    // Finite patterns do not bind a lexical local. Only a resolved nominal
    // pattern contributes enum/variant references. Labels are a separate
    // source namespace and intentionally not indexed as identifiers yet.
    fn finite_pattern(&mut self, pattern: &FinitePattern<'a>) {
        if let FinitePattern::Nominal { enum_name, variant } = pattern {
            let Some(parent) = self.nominal_ref(enum_name.value, enum_name.span) else {
                return;
            };
            if !matches!(
                self.snapshot.symbols[parent].kind,
                SymbolKind::Enum | SymbolKind::Import
            ) {
                return;
            }
            self.member_ref(parent, variant.value, variant.span);
        }
    }
    fn expr(&mut self, e: &Spanned<Expr<'a>>) {
        match &e.value {
            Expr::NominalMatch { value, arms } => {
                self.expr(value);
                for arm in arms {
                    let a = &arm.value;
                    let mut variant_id = None;
                    if let Some(namespace) = &a.enum_name {
                        if let Some(parent) = self.nominal_ref(namespace.value, namespace.span) {
                            self.member_ref(parent, a.variant.value, a.variant.span);
                            variant_id = self.members.get(&(parent, a.variant.value)).copied();
                        }
                    }
                    self.push(range(a.value.span));
                    if let Some(b) = &a.binding {
                        self.local(b, b.span, SymbolKind::Local, None, a.value.span.start);
                    }
                    if let Some(fields) = &a.named_bindings {
                        for (field, b) in fields {
                            if field.span != b.span
                                && let Some(id) = variant_id
                            {
                                self.member_ref(id, field.value, field.span);
                            }
                            if b.value != "_" {
                                self.local(b, b.span, SymbolKind::Local, None, a.value.span.start);
                                if field.span == b.span {
                                    self.snapshot
                                        .shorthand_bindings
                                        .insert(self.snapshot.symbols.len() - 1);
                                }
                            }
                        }
                    }
                    self.expr(&a.value);
                    self.pop();
                }
            }
            Expr::FiniteMatch { value, arms, .. } => {
                self.expr(value);
                for arm in arms {
                    for pattern in &arm.value.patterns {
                        self.finite_pattern(&pattern.value);
                    }
                    self.expr(&arm.value.body);
                }
            }
            Expr::StateMatch { value, arms, .. } => {
                self.expr(value);
                for arm in arms {
                    for pattern in &arm.value.patterns {
                        self.finite_pattern(&pattern.value);
                    }
                    // Both continue replacement and break result operands
                    // participate in ordinary expression identity.
                    self.expr(&arm.value.value);
                }
            }
            Expr::Name(n) => self.reference(n, e.span),
            Expr::Tuple(items) => {
                for item in items {
                    self.expr(item);
                }
            }
            Expr::StructLiteral { name, fields } => {
                let parent = self.nominal_ref(name.value, name.span);
                for (field, v) in fields {
                    if let Some(parent) = parent {
                        self.member_ref(parent, field.value, field.span)
                    }
                    self.expr(v)
                }
            }
            Expr::NamedVariant {
                namespace,
                name,
                fields,
            } => {
                let ns: Span = (e.span.start..e.span.start + namespace.len()).into();
                let mut variant_id = None;
                if let Some(parent) = self.nominal_ref(namespace, ns) {
                    self.member_ref(parent, name.value, name.span);
                    variant_id = self.members.get(&(parent, name.value)).copied();
                }
                for (field, value) in fields {
                    if let Some(id) = variant_id {
                        self.member_ref(id, field.value, field.span);
                    }
                    self.expr(value);
                }
            }
            Expr::Path { namespace, name } => {
                let ns: Span = (e.span.start..e.span.start + namespace.len()).into();
                if let Some(parent) = self.nominal_ref(namespace, ns) {
                    self.member_ref(parent, name.value, name.span);
                }
            }
            Expr::GenericApply { callee, arguments } => {
                if let Expr::Path { namespace, name } = &callee.value {
                    let ns: Span = (callee.span.start..callee.span.start + namespace.len()).into();
                    if let Some(owner) = self.nominal_ref(namespace, ns)
                        && let Some(&id) = self.associated.get(&(owner, name.value))
                    {
                        self.snapshot.references.push(Reference {
                            span: range(name.span),
                            symbol: id,
                        });
                    }
                } else {
                    self.expr(callee);
                }
                for ty in arguments {
                    self.ty(ty);
                }
            }
            Expr::Try(inner) | Expr::Group(inner) | Expr::Unary { operand: inner, .. } => {
                self.expr(inner)
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs)
            }
            Expr::Call { callee, arguments } => {
                if let Expr::Path { namespace, name } = &callee.value {
                    let ns: Span = (callee.span.start..callee.span.start + namespace.len()).into();
                    if let Some(parent) = self.nominal_ref(namespace, ns) {
                        if let Some(&id) = self.plain_associated.get(&(parent, name.value)) {
                            self.snapshot.references.push(Reference {
                                span: range(name.span),
                                symbol: id,
                            });
                        } else {
                            self.member_ref(parent, name.value, name.span);
                        }
                    }
                } else if let Expr::Member { value, name } = &callee.value {
                    self.expr(value);
                    // Only the exact lexical receiver symbol confers
                    // associated-member identity. Do not guess general
                    // value receiver types or resolve a shadow by spelling.
                    if let Expr::Name(n) = value.value
                        && self
                            .lookup(n)
                            .is_some_and(|id| self.snapshot.is_receiver_symbol(id))
                        && let Some(owner) = self.associated_owner
                        && let Some(&id) = self.plain_associated.get(&(owner, name.value))
                        && self.receiver_methods.contains(&id)
                    {
                        self.snapshot.references.push(Reference {
                            span: range(name.span),
                            symbol: id,
                        });
                    }
                } else {
                    self.expr(callee);
                }
                for a in arguments {
                    self.expr(a)
                }
            }
            Expr::Index { value, index } => {
                self.expr(value);
                self.expr(index)
            }
            Expr::Member { value, .. } => self.expr(value), // No inferred field identity without type evidence.
            Expr::FieldSelector { .. } => {} // No owner context in ordinary source indexing.
            Expr::Number(_) | Expr::Bool(_) | Expr::StringLiteral(_) => {}
        }
    }
}
