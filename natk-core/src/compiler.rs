//! Initial scalar type checking and structured, direct Core Wasm lowering.
//! No guest memory, pointers, imports, implicit resource allocations or async paths.
use crate::{
    BinaryOp, Block, Diagnostic, Expr, Function, Item, Phase, Span, Spanned, Statement, Type,
    UnaryOp,
};
use std::collections::HashMap;
use wasm_encoder::{
    BlockType, CodeSection, ExportKind, ExportSection, FunctionSection, Instruction as I, Module,
    TypeSection, ValType,
};

const ENTRY: &str = "__natk_entry";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarType {
    U64,
    Bool,
    Unit,
}
impl ScalarType {
    fn wasm(self) -> Option<ValType> {
        match self {
            Self::U64 => Some(ValType::I64),
            Self::Bool => Some(ValType::I32),
            Self::Unit => None,
        }
    }
}
#[derive(Debug)]
pub struct Artifact {
    wasm: Vec<u8>,
    entry_type: ScalarType,
}
impl Artifact {
    pub fn wasm(&self) -> &[u8] {
        &self.wasm
    }
    pub fn entry_type(&self) -> ScalarType {
        self.entry_type
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    U64(u64),
    Bool(bool),
    Unit,
}

type CResult<T> = Result<T, Diagnostic>;
fn fail<T>(span: Span, message: impl Into<String>) -> CResult<T> {
    Err(Diagnostic {
        phase: Phase::Type,
        span,
        message: message.into(),
    })
}
fn scalar(ty: &Spanned<Type<'_>>) -> CResult<ScalarType> {
    match ty.value {
        Type::Named("u64") => Ok(ScalarType::U64),
        Type::Named("bool") => Ok(ScalarType::Bool),
        _ => fail(
            ty.span,
            "unsupported type in the initial scalar Wasm target",
        ),
    }
}
fn require_type(span: Span, actual: ScalarType, expected: ScalarType) -> CResult<()> {
    if actual == expected {
        Ok(())
    } else {
        fail(span, format!("expected {expected:?}, found {actual:?}"))
    }
}

fn literal_u64(raw: &str, span: Span) -> CResult<u64> {
    // No String copies or arbitrary precision allocation for fitting a literal
    // to the *already selected* u64 type. The parser holds its raw source.
    let (radix, digits) = if let Some(x) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))
    {
        (16, x)
    } else if let Some(x) = raw.strip_prefix("0b").or_else(|| raw.strip_prefix("0B")) {
        (2, x)
    } else if let Some(x) = raw.strip_prefix("0o").or_else(|| raw.strip_prefix("0O")) {
        (8, x)
    } else {
        (10, raw)
    };
    let mut result = 0u64;
    for c in digits.chars().filter(|&c| c != '_') {
        let Some(d) = c.to_digit(radix) else {
            return fail(
                span,
                "floating/suffixed literal unsupported in scalar u64 context",
            );
        };
        let Some(next) = result
            .checked_mul(u64::from(radix))
            .and_then(|v| v.checked_add(u64::from(d)))
        else {
            return fail(span, "integer literal does not fit u64");
        };
        result = next;
    }
    Ok(result)
}

#[derive(Debug, Clone)]
struct Signature {
    index: u32,
    parameters: Vec<ScalarType>,
    result: ScalarType,
}
#[derive(Debug, Clone, Copy)]
struct Binding {
    index: u32,
    ty: ScalarType,
    mutable: bool,
}
struct Body<'src, 'sig> {
    signatures: &'sig HashMap<&'src str, Signature>,
    scopes: Vec<HashMap<&'src str, Binding>>,
    locals: Vec<ValType>,
    params: u32,
    code: Vec<I<'static>>,
    scratch: Option<(u32, u32)>,
    depth: u32,
    loops: Vec<u32>,
    result: Option<ScalarType>,
}
impl<'src, 'sig> Body<'src, 'sig> {
    fn new(signatures: &'sig HashMap<&'src str, Signature>, result: Option<ScalarType>) -> Self {
        Self {
            signatures,
            scopes: vec![HashMap::new()],
            locals: Vec::new(),
            params: 0,
            code: Vec::new(),
            scratch: None,
            depth: 0,
            loops: Vec::new(),
            result,
        }
    }
    fn push(&mut self, instr: I<'static>) {
        self.code.push(instr);
    }
    fn fresh_local(&mut self, ty: ScalarType) -> u32 {
        let index = self.params + self.locals.len() as u32;
        self.locals.push(ty.wasm().expect("unit cannot be a local"));
        index
    }
    fn scratch(&mut self) -> (u32, u32) {
        if let Some(pair) = self.scratch {
            pair
        } else {
            let pair = (
                self.fresh_local(ScalarType::U64),
                self.fresh_local(ScalarType::U64),
            );
            self.scratch = Some(pair);
            pair
        }
    }
    fn lookup(&self, name: &str, span: Span) -> CResult<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name).copied())
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span,
                message: format!("unknown binding {name}"),
            })
    }
    fn bind(&mut self, name: &Spanned<&'src str>, binding: Binding) -> CResult<()> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name.value) {
            return fail(name.span, "duplicate binding in the same scope");
        }
        scope.insert(name.value, binding);
        Ok(())
    }
    fn signature(&self, callee: &Spanned<Expr<'src>>) -> CResult<&'sig Signature> {
        let Expr::Name(name) = callee.value else {
            return fail(callee.span, "only direct named function calls supported");
        };
        // A local binding must not silently turn into a direct function call.
        if self.scopes.iter().any(|s| s.contains_key(name)) {
            return fail(callee.span, "local values are not callable");
        }
        self.signatures.get(name).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: callee.span,
            message: format!("unknown function {name}"),
        })
    }
    // Infer information from typed references/calls, not from an arbitrary
    // default for contextless untyped integer literals.
    fn known(&self, expr: &Spanned<Expr<'src>>) -> CResult<Option<ScalarType>> {
        Ok(match &expr.value {
            Expr::Name(name) => Some(self.lookup(name, expr.span)?.ty),
            Expr::Group(inner) => self.known(inner)?,
            Expr::Number(_) => None,
            Expr::Bool(_) => Some(ScalarType::Bool),
            Expr::Call { callee, .. } => Some(self.signature(callee)?.result),
            Expr::Unary { op, operand } => match op {
                UnaryOp::Neg | UnaryOp::Not | UnaryOp::BitNot => self.known(operand)?,
                _ => return fail(expr.span, "ownership/reference lowering not implemented"),
            },
            Expr::Binary { op, lhs, rhs } => match op {
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::And
                | BinaryOp::Or => Some(ScalarType::Bool),
                _ => self.common_known(lhs, rhs)?,
            },
            _ => return fail(expr.span, "expression unsupported by scalar target"),
        })
    }
    fn common_known(
        &self,
        lhs: &Spanned<Expr<'src>>,
        rhs: &Spanned<Expr<'src>>,
    ) -> CResult<Option<ScalarType>> {
        let (a, b) = (self.known(lhs)?, self.known(rhs)?);
        if let (Some(a), Some(b)) = (a, b) {
            require_type(rhs.span, b, a)?;
        }
        Ok(a.or(b))
    }
    fn expr(
        &mut self,
        node: &Spanned<Expr<'src>>,
        expected: Option<ScalarType>,
    ) -> CResult<ScalarType> {
        let known = self.known(node)?;
        if let (Some(actual), Some(expected)) = (known, expected) {
            require_type(node.span, actual, expected)?;
        }
        let ty = known.or(expected).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: node.span,
            message: "untyped numeric expression has no resolved context".into(),
        })?;
        match &node.value {
            Expr::Number(raw) => {
                require_type(node.span, ty, ScalarType::U64)?;
                let bits = literal_u64(raw, node.span)?;
                self.push(I::I64Const(bits as i64));
            }
            Expr::Bool(value) => self.push(I::I32Const(i32::from(*value))),
            Expr::Name(name) => self.push(I::LocalGet(self.lookup(name, node.span)?.index)),
            Expr::Group(inner) => {
                self.expr(inner, Some(ty))?;
            }
            Expr::Call { callee, arguments } => {
                let sig = self.signature(callee)?;
                if sig.parameters.len() != arguments.len() {
                    return fail(node.span, "wrong argument count");
                }
                for (arg, arg_ty) in arguments.iter().zip(&sig.parameters) {
                    self.expr(arg, Some(*arg_ty))?;
                }
                self.push(I::Call(sig.index));
            }
            Expr::Unary { op, operand } => {
                self.expr(operand, Some(ty))?;
                match (op, ty) {
                    (UnaryOp::Not, ScalarType::Bool) => self.push(I::I32Eqz),
                    (UnaryOp::Not | UnaryOp::BitNot, ScalarType::U64) => {
                        self.push(I::I64Const(-1));
                        self.push(I::I64Xor);
                    }
                    (UnaryOp::Neg, ScalarType::U64) => {
                        // Only -0 fits an unsigned type under checked arithmetic.
                        self.push(I::I64Eqz);
                        self.push(I::I32Eqz);
                        self.trap_if();
                        self.push(I::I64Const(0));
                    }
                    _ => return fail(node.span, "unsupported unary operator/type"),
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, ty, node.span)?,
            _ => return fail(node.span, "unsupported expression"),
        }
        Ok(ty)
    }
    fn trap_if(&mut self) {
        self.push(I::If(BlockType::Empty));
        self.push(I::Unreachable);
        self.push(I::End);
    }
    fn binary(
        &mut self,
        op: BinaryOp,
        lhs: &Spanned<Expr<'src>>,
        rhs: &Spanned<Expr<'src>>,
        result: ScalarType,
        span: Span,
    ) -> CResult<()> {
        use BinaryOp::*;
        if matches!(op, And | Or) {
            require_type(span, result, ScalarType::Bool)?;
            self.expr(lhs, Some(ScalarType::Bool))?;
            self.push(I::If(BlockType::Result(ValType::I32)));
            if op == And {
                self.expr(rhs, Some(ScalarType::Bool))?;
                self.push(I::Else);
                self.push(I::I32Const(0));
            } else {
                self.push(I::I32Const(1));
                self.push(I::Else);
                self.expr(rhs, Some(ScalarType::Bool))?;
            }
            self.push(I::End);
            return Ok(());
        }
        let comparison = matches!(op, Eq | Ne | Lt | Le | Gt | Ge);
        let operands = if comparison {
            require_type(span, result, ScalarType::Bool)?;
            self.common_known(lhs, rhs)?.ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span,
                message: "comparison operands need a concrete type context".into(),
            })?
        } else {
            result
        };
        self.expr(lhs, Some(operands))?;
        self.expr(rhs, Some(operands))?;
        if operands == ScalarType::Bool {
            match op {
                Eq => self.push(I::I32Eq),
                Ne => self.push(I::I32Ne),
                _ => return fail(span, "operator unsupported on bool"),
            }
            return Ok(());
        }
        require_type(span, operands, ScalarType::U64)?;
        match op {
            Add | Sub | Mul => self.checked_arithmetic(op),
            Div => self.push(I::I64DivU),
            Rem => self.push(I::I64RemU),
            Shl => self.push(I::I64Shl),
            Shr => self.push(I::I64ShrU),
            BitAnd => self.push(I::I64And),
            BitOr => self.push(I::I64Or),
            BitXor => self.push(I::I64Xor),
            Eq => self.push(I::I64Eq),
            Ne => self.push(I::I64Ne),
            Lt => self.push(I::I64LtU),
            Le => self.push(I::I64LeU),
            Gt => self.push(I::I64GtU),
            Ge => self.push(I::I64GeU),
            And | Or => unreachable!(),
        }
        Ok(())
    }
    fn checked_arithmetic(&mut self, op: BinaryOp) {
        // Both operands were evaluated once, in source order. Scratch locals
        // are scalar Wasm locals, reused after nested expressions complete.
        let (a, b) = self.scratch();
        self.push(I::LocalSet(b));
        self.push(I::LocalSet(a));
        match op {
            BinaryOp::Add => {
                self.push(I::LocalGet(a));
                self.push(I::I64Const(-1));
                self.push(I::LocalGet(b));
                self.push(I::I64Sub);
                self.push(I::I64GtU);
                self.trap_if();
            }
            BinaryOp::Sub => {
                self.push(I::LocalGet(a));
                self.push(I::LocalGet(b));
                self.push(I::I64LtU);
                self.trap_if();
            }
            BinaryOp::Mul => {
                self.push(I::LocalGet(b));
                self.push(I::I64Eqz);
                self.push(I::I32Eqz);
                self.push(I::If(BlockType::Empty));
                self.push(I::LocalGet(a));
                self.push(I::I64Const(-1));
                self.push(I::LocalGet(b));
                self.push(I::I64DivU);
                self.push(I::I64GtU);
                self.trap_if();
                self.push(I::End);
            }
            _ => unreachable!(),
        }
        self.push(I::LocalGet(a));
        self.push(I::LocalGet(b));
        self.push(match op {
            BinaryOp::Add => I::I64Add,
            BinaryOp::Sub => I::I64Sub,
            BinaryOp::Mul => I::I64Mul,
            _ => unreachable!(),
        });
    }
    fn attributes(&self, attrs: &[Spanned<crate::Attribute<'src>>]) -> CResult<()> {
        for attr in attrs {
            if attr.value.name.value != "require" || attr.value.arguments.is_empty() {
                return fail(
                    attr.span,
                    "unsupported assertion: initial target only verifies require(no_alloc, no_suspend)",
                );
            }
            for arg in &attr.value.arguments {
                if !matches!(arg.value, "no_alloc" | "no_suspend") {
                    return fail(
                        arg.span,
                        "unsupported optimization assertion; not silently accepted",
                    );
                }
            }
        }
        // Verification is whole-module and performed on the final emitted bytes.
        Ok(())
    }
    // returns true only when every path through this statement terminates locally.
    fn stmt(&mut self, node: &Spanned<Statement<'src>>) -> CResult<bool> {
        self.stmt_value(&node.value, node.span)
    }
    fn stmt_value(&mut self, statement: &Statement<'src>, span: Span) -> CResult<bool> {
        match statement {
            Statement::Attributed {
                attributes,
                statement,
            } => {
                self.attributes(attributes)?;
                return self.stmt(statement);
            }
            Statement::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                let expected = ty.as_ref().map(scalar).transpose()?;
                let actual = self.expr(value, expected)?;
                if actual == ScalarType::Unit {
                    return fail(value.span, "unit cannot be stored in this scalar subset");
                }
                let binding = Binding {
                    index: self.fresh_local(actual),
                    ty: actual,
                    mutable: *mutable,
                };
                self.push(I::LocalSet(binding.index));
                self.bind(name, binding)?;
            }
            Statement::Assign { target, value } => {
                let Expr::Name(name) = target.value else {
                    return fail(target.span, "only named local assignments supported");
                };
                let bind = self.lookup(name, target.span)?;
                if !bind.mutable {
                    return fail(target.span, "assignment to immutable binding");
                }
                self.expr(value, Some(bind.ty))?;
                self.push(I::LocalSet(bind.index));
            }
            Statement::Expr(expr) => {
                if self.expr(expr, None)? != ScalarType::Unit {
                    self.push(I::Drop);
                }
            }
            Statement::Return(value) => {
                let Some(expected) = self.result else {
                    return fail(span, "return outside a function");
                };
                if let Some(value) = value {
                    self.expr(value, Some(expected))?;
                } else {
                    require_type(span, ScalarType::Unit, expected)?;
                }
                self.push(I::Return);
                return Ok(true);
            }
            Statement::Break | Statement::Continue => {
                let Some(&loop_depth) = self.loops.last() else {
                    return fail(span, "break/continue outside a loop");
                };
                let offset = u32::from(matches!(statement, Statement::Break));
                self.push(I::Br(self.depth - loop_depth + offset));
                return Ok(true);
            }
            Statement::Block(block) => return self.block(block, None),
            Statement::While { condition, body } => {
                self.push(I::Block(BlockType::Empty));
                self.push(I::Loop(BlockType::Empty));
                self.depth += 2;
                self.loops.push(self.depth);
                self.expr(condition, Some(ScalarType::Bool))?;
                self.push(I::I32Eqz);
                self.push(I::BrIf(1));
                self.block(body, None)?;
                self.push(I::Br(0));
                self.loops.pop();
                self.depth -= 2;
                self.push(I::End);
                self.push(I::End);
            }
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                self.expr(condition, Some(ScalarType::Bool))?;
                self.push(I::If(BlockType::Empty));
                self.depth += 1;
                let a = self.block(then_block, None)?;
                let b = if let Some(otherwise) = otherwise {
                    self.push(I::Else);
                    self.stmt(otherwise)?
                } else {
                    false
                };
                self.depth -= 1;
                self.push(I::End);
                return Ok(a && b);
            }
        }
        Ok(false)
    }
    fn block(&mut self, block: &Spanned<Block<'src>>, result: Option<ScalarType>) -> CResult<bool> {
        self.scopes.push(HashMap::new());
        let mut terminates = false;
        for stmt in &block.value.statements {
            terminates |= self.stmt(stmt)?;
        }
        if let Some(expr) = &block.value.tail {
            let ty = self.expr(expr, result)?;
            if result.is_none() && ty != ScalarType::Unit {
                self.push(I::Drop);
            }
        } else if let Some(ty) = result
            && ty != ScalarType::Unit
        {
            if !terminates {
                return fail(
                    block.span,
                    "non-unit function lacks a result on a reachable path",
                );
            }
            // Structured Wasm validation need not infer both if paths return.
            self.push(I::Unreachable);
        }
        self.scopes.pop();
        Ok(terminates)
    }
    fn finish(mut self) -> wasm_encoder::Function {
        self.push(I::End);
        let mut func = wasm_encoder::Function::new_with_locals_types(self.locals);
        for instr in &self.code {
            func.instruction(instr);
        }
        func
    }
}
fn direct_let<'src>(node: &Statement<'src>) -> Option<&'src str> {
    match node {
        Statement::Let { name, .. } => Some(name.value),
        Statement::Attributed { statement, .. } => direct_let(&statement.value),
        _ => None,
    }
}
fn lower_function<'src>(
    function: &Function<'src>,
    signatures: &HashMap<&'src str, Signature>,
) -> CResult<wasm_encoder::Function> {
    let sig = &signatures[function.name.value];
    let mut body = Body::new(signatures, Some(sig.result));
    body.attributes(&function.attributes)?;
    body.params = sig.parameters.len() as u32;
    for (index, param) in function.parameters.iter().enumerate() {
        body.bind(
            &param.value.name,
            Binding {
                index: index as u32,
                ty: sig.parameters[index],
                mutable: false,
            },
        )?;
    }
    body.block(&function.body, Some(sig.result))?;
    Ok(body.finish())
}
fn lower(module: &crate::Module<'_>) -> CResult<Artifact> {
    let mut sigs = HashMap::new();
    let mut types = TypeSection::new();
    let mut funcs = FunctionSection::new();
    let mut code = CodeSection::new();
    for item in &module.items {
        if let Item::Function(f) = &item.value {
            let parameters = f
                .parameters
                .iter()
                .map(|p| scalar(&p.value.ty))
                .collect::<CResult<Vec<_>>>()?;
            let result = f
                .result
                .as_ref()
                .map(scalar)
                .transpose()?
                .unwrap_or(ScalarType::Unit);
            let index = sigs.len() as u32;
            let sig = Signature {
                index,
                parameters,
                result,
            };
            if sigs.contains_key(f.name.value) {
                return fail(f.name.span, "duplicate function");
            }
            types.ty().function(
                sig.parameters
                    .iter()
                    .map(|p| p.wasm().expect("parameter is non-unit")),
                sig.result.wasm(),
            );
            funcs.function(index);
            sigs.insert(f.name.value, sig);
        }
    }
    let mut entry = Body::new(&sigs, None);
    let mut last = None;
    for item in &module.items {
        match &item.value {
            Item::Function(function) => {
                code.function(&lower_function(function, &sigs)?);
            }
            Item::Statement(stmt) => {
                entry.stmt_value(stmt, item.span)?;
                if let Some(name) = direct_let(stmt) {
                    last = Some(entry.lookup(name, item.span)?);
                }
            }
        }
    }
    let entry_type = last.map_or(ScalarType::Unit, |binding| {
        entry.push(I::LocalGet(binding.index));
        binding.ty
    });
    let index = sigs.len() as u32;
    types.ty().function([], entry_type.wasm());
    funcs.function(index);
    code.function(&entry.finish());
    let mut exports = ExportSection::new();
    exports.export(ENTRY, ExportKind::Func, index);
    let mut module = Module::new();
    module
        .section(&types)
        .section(&funcs)
        .section(&exports)
        .section(&code);
    let wasm = module.finish();
    Ok(Artifact { wasm, entry_type })
}
pub fn compile(source: &str) -> Result<Artifact, Vec<Diagnostic>> {
    let module = crate::parse(source)?;
    let artifact = lower(&module).map_err(|e| vec![e])?;
    verify_memoryless(&artifact.wasm).map_err(|message| {
        vec![Diagnostic {
            phase: Phase::Verify,
            span: (0..source.len()).into(),
            message,
        }]
    })?;
    Ok(artifact)
}

/// Independent final-byte validation for this strict scalar compiler subset.
/// The allowlist is intentional: a future opcode/section is not implicitly
/// considered safe or free of memory/suspension effects.
pub fn verify_memoryless(bytes: &[u8]) -> Result<(), String> {
    use wasmparser::{
        BlockType as B, Encoding, ExternalKind, Operator as O, Payload, ValType as V,
    };
    let allowed_type = |ty: V| matches!(ty, V::I32 | V::I64);
    wasmparser::Validator::new()
        .validate_all(bytes)
        .map_err(|e| e.to_string())?;
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| e.to_string())? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            }
            | Payload::FunctionSection(_)
            | Payload::CodeSectionStart { .. }
            | Payload::End(_) => {}
            Payload::TypeSection(types) => {
                for ty in types.into_iter_err_on_gc_types() {
                    let ty = ty.map_err(|e| e.to_string())?;
                    if !ty
                        .params()
                        .iter()
                        .chain(ty.results())
                        .copied()
                        .all(allowed_type)
                        || ty.results().len() > 1
                    {
                        return Err(
                            "non-scalar Wasm signature is outside the verified subset".into()
                        );
                    }
                }
            }
            Payload::ExportSection(exports) => {
                for export in exports {
                    if export.map_err(|e| e.to_string())?.kind != ExternalKind::Func {
                        return Err("non-function export is outside the verified subset".into());
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                for local in body.get_locals_reader().map_err(|e| e.to_string())? {
                    if !allowed_type(local.map_err(|e| e.to_string())?.1) {
                        return Err("non-scalar local is outside the verified subset".into());
                    }
                }
                for operator in body.get_operators_reader().map_err(|e| e.to_string())? {
                    match operator.map_err(|e| e.to_string())? {
                        O::Block { blockty } | O::Loop { blockty } | O::If { blockty } => {
                            if !matches!(blockty, B::Empty | B::Type(V::I32 | V::I64)) {
                                return Err("unsupported control-block type".into());
                            }
                        }
                        O::End
                        | O::Else
                        | O::Unreachable
                        | O::Drop
                        | O::Return
                        | O::Br { .. }
                        | O::BrIf { .. }
                        | O::Call { .. }
                        | O::LocalGet { .. }
                        | O::LocalSet { .. }
                        | O::I32Const { .. }
                        | O::I64Const { .. }
                        | O::I32Eqz
                        | O::I32Eq
                        | O::I32Ne
                        | O::I64Eqz
                        | O::I64Eq
                        | O::I64Ne
                        | O::I64LtU
                        | O::I64LeU
                        | O::I64GtU
                        | O::I64GeU
                        | O::I64Add
                        | O::I64Sub
                        | O::I64Mul
                        | O::I64DivU
                        | O::I64RemU
                        | O::I64And
                        | O::I64Or
                        | O::I64Xor
                        | O::I64Shl
                        | O::I64ShrU => {}
                        other => return Err(format!("unverified Wasm opcode: {other:?}")),
                    }
                }
            }
            other => return Err(format!("unverified Wasm section: {other:?}")),
        }
    }
    Ok(())
}

/// Actually execute the generated entry function in an import-free Wasmi
/// instance. Fuel is a host-side runaway guard, not a natk scheduling effect.
pub fn execute(artifact: &Artifact, fuel: u64) -> Result<Value, String> {
    use wasmi::{Config, Engine, Linker, Module, Store};
    verify_memoryless(artifact.wasm())?;
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(&engine, ());
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let linker = Linker::<()>::new(&engine);
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    match artifact.entry_type {
        ScalarType::U64 => instance
            .get_typed_func::<(), i64>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map(|n| Value::U64(n as u64))
            .map_err(|e| e.to_string()),
        ScalarType::Bool => {
            let value = instance
                .get_typed_func::<(), i32>(&store, ENTRY)
                .map_err(|e| e.to_string())?
                .call(&mut store, ())
                .map_err(|e| e.to_string())?;
            match value {
                0 => Ok(Value::Bool(false)),
                1 => Ok(Value::Bool(true)),
                _ => Err("noncanonical boolean result".into()),
            }
        }
        ScalarType::Unit => instance
            .get_typed_func::<(), ()>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map(|()| Value::Unit)
            .map_err(|e| e.to_string()),
    }
}
