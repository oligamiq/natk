//! Borrowed syntax tree. Spans are half-open UTF-8 byte offsets into the source.

pub type Span = chumsky::span::SimpleSpan<usize>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module<'src> {
    pub items: Vec<Spanned<Item<'src>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item<'src> {
    Function(Function<'src>),
    Impl(ImplDecl<'src>),
    Trait(TraitDecl<'src>),
    Use(ImportDecl<'src>),
    Resource(ResourceDecl<'src>),
    Host(HostDecl<'src>),
    Enum(EnumDecl<'src>),
    Struct(StructDecl<'src>),
    Statement(Statement<'src>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplDecl<'src> {
    pub keyword: Spanned<&'src str>,
    pub trait_name: Option<Spanned<&'src str>>,
    pub parameters: Vec<Spanned<ImplParameter<'src>>>,
    pub target: Spanned<&'src str>,
    pub arguments: Vec<Spanned<Type<'src>>>,
    pub methods: Vec<Spanned<Function<'src>>>,
    pub associated_types: Vec<Spanned<AssociatedTypeDefinition<'src>>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplParameter<'src> {
    pub name: Spanned<&'src str>,
    /// A declared bound must be resolved and verified; it is not erased.
    pub bound: Option<Spanned<&'src str>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitDecl<'src> {
    pub public: bool,
    pub name: Spanned<&'src str>,
    pub methods: Vec<Spanned<TraitMethod<'src>>>,
    pub associated_types: Vec<Spanned<AssociatedTypeDeclaration<'src>>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssociatedTypeDeclaration<'src> {
    pub name: Spanned<&'src str>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssociatedTypeDefinition<'src> {
    pub name: Spanned<&'src str>,
    pub ty: Spanned<Type<'src>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitMethod<'src> {
    pub name: Spanned<&'src str>,
    pub parameters: Vec<Spanned<Parameter<'src>>>,
    pub result: Option<Spanned<Type<'src>>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceDecl<'src> {
    pub public: bool,
    pub name: Spanned<&'src str>,
    /// Type arguments distinguish opaque owner identities, not guest lanes.
    pub type_parameters: Vec<Spanned<&'src str>>,
    /// Concrete opaque instance identity, supplied by specialization.
    pub(crate) generic_origin: Option<&'src str>,
    pub(crate) concrete_arguments: Vec<&'src str>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TypedStorageHost {
    Open,
    Reserve,
    ReleaseEmpty,
    Close,
    InitField,
    RollbackField,
    Commit,
    ReadField,
    WriteField,
    TakeField,
    ReleaseOutstate,
    OwnerNew,
    OwnerSettle,
    InitOwnerField,
    TakeOwnerField,
    RollbackOwnerField,
    MemberMint,
    MemberValidate,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypedStorageTestMode {
    Copy,
    Owner,
    Member,
}
impl TypedStorageHost {
    pub(crate) fn test_member(self) -> bool {
        matches!(self, Self::MemberMint | Self::MemberValidate)
    }
    pub(crate) fn test_owner(self) -> bool {
        matches!(
            self,
            Self::OwnerNew
                | Self::OwnerSettle
                | Self::InitOwnerField
                | Self::TakeOwnerField
                | Self::RollbackOwnerField
        )
    }
    pub(crate) fn selector(self) -> Option<usize> {
        match self {
            Self::InitField
            | Self::RollbackField
            | Self::ReadField
            | Self::WriteField
            | Self::TakeField
            | Self::InitOwnerField
            | Self::TakeOwnerField
            | Self::RollbackOwnerField => Some(1),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDecl<'src> {
    pub public: bool,
    pub is_async: bool,
    pub attributes: Vec<Spanned<Attribute<'src>>>,
    pub name: Spanned<&'src str>,
    pub type_parameters: Vec<Spanned<&'src str>>,
    pub parameters: Vec<Spanned<Parameter<'src>>>,
    pub result: Option<Spanned<Type<'src>>>,
    /// Only the linker can grant a trusted exact standard-library role.
    pub(crate) typed_storage: Option<TypedStorageHost>,
    pub(crate) concrete_arguments: Vec<&'src str>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDecl<'src> {
    pub path: Vec<Spanned<&'src str>>,
    pub alias: Option<Spanned<&'src str>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDecl<'src> {
    /// Internal declaring source unit; linker sets this before specialization.
    pub(crate) source_module: Option<usize>,
    pub public: bool,
    pub attributes: Vec<Spanned<Attribute<'src>>>,
    pub name: Spanned<&'src str>,
    pub type_parameters: Vec<Spanned<&'src str>>,
    /// Internal concrete-instance provenance. Source parsing always sets None.
    pub generic_origin: Option<&'src str>,
    pub variants: Vec<Spanned<Variant<'src>>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDecl<'src> {
    /// Internal declaring source unit; linker sets this before specialization.
    pub(crate) source_module: Option<usize>,
    pub public: bool,
    pub attributes: Vec<Spanned<Attribute<'src>>>,
    pub name: Spanned<&'src str>,
    pub type_parameters: Vec<Spanned<&'src str>>,
    /// Caller-visible nominal region parameters, separate from ordinary type
    /// parameters. Declaring one does not generate a manager identity.
    pub region_parameters: Vec<Spanned<&'src str>>,
    /// Internal concrete-instance provenance. Source parsing always sets None.
    pub generic_origin: Option<&'src str>,
    /// Internal structural tuple layout; cannot be named by source syntax.
    pub tuple_layout: bool,
    pub fields: Vec<Spanned<Field<'src>>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field<'src> {
    pub public: bool,
    pub name: Spanned<&'src str>,
    pub ty: Spanned<Type<'src>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant<'src> {
    pub name: Spanned<&'src str>,
    pub payload: Option<Spanned<Type<'src>>>,
    /// Named payload fields retain their declaration order and source types.
    /// Never encode them as a user-visible tuple or nominal type name.
    pub named_fields: Vec<Spanned<Field<'src>>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm<'src> {
    pub enum_name: Option<Spanned<&'src str>>,
    pub variant: Spanned<&'src str>,
    pub binding: Option<Spanned<&'src str>>,
    /// (declared field, local binding) including shorthand where both spans
    /// name the same source token.
    pub named_bindings: Option<Vec<(Spanned<&'src str>, Spanned<&'src str>)>>,
    pub body: Spanned<Block<'src>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NominalExprArm<'src> {
    pub enum_name: Option<Spanned<&'src str>>,
    pub variant: Spanned<&'src str>,
    pub binding: Option<Spanned<&'src str>>,
    pub named_bindings: Option<Vec<(Spanned<&'src str>, Spanned<&'src str>)>>,
    pub returns: bool,
    pub value: Spanned<Expr<'src>>,
}
/// A finite scalar pattern keeps exact source spelling and bounds until typed lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinitePattern<'src> {
    Number {
        first: Spanned<&'src str>,
        last: Option<Spanned<&'src str>>,
    },
    Bool(bool),
    Wildcard,
    Nominal {
        enum_name: Spanned<&'src str>,
        variant: Spanned<&'src str>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiniteArm<'src> {
    pub patterns: Vec<Spanned<FinitePattern<'src>>>,
    pub body: Spanned<Expr<'src>>,
}

/// One direct labeled transfer is a typed replacement or terminal value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateArm<'src> {
    pub patterns: Vec<Spanned<FinitePattern<'src>>>,
    pub label: Spanned<&'src str>,
    pub redispatch: bool,
    pub value: Spanned<Expr<'src>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute<'src> {
    pub name: Spanned<&'src str>,
    pub arguments: Vec<Spanned<&'src str>>,
}

/// Explicit existential region names scoped to a function's result only.
/// This is source syntax, not an allocation or owner witness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistentialRegionBinder<'src> {
    pub marker: Spanned<&'src str>,
    pub regions: Vec<Spanned<&'src str>>,
}

// Private typed-test provenance, produced only by the actual linked
// concrete specialization registry. Not a source annotation or public API.
#[cfg(all(test, unix))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConcreteFunctionInstance<'src> {
    pub(crate) declaration: &'src str,
    pub(crate) instance: &'src str,
    pub(crate) arguments: Vec<&'src str>,
    pub(crate) bounded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function<'src> {
    /// Internal declaring source unit; linker sets this before specialization.
    pub(crate) source_module: Option<usize>,
    // Original source associated member identity, assigned only by the linker
    // before template expansion. Method arity excludes owner binders.
    pub(crate) associated_member: Option<(&'src str, usize)>,
    #[cfg(all(test, unix))]
    pub(crate) concrete_instance: Option<ConcreteFunctionInstance<'src>>,
    pub public: bool,
    pub is_async: bool,
    pub attributes: Vec<Spanned<Attribute<'src>>>,
    pub name: Spanned<&'src str>,
    pub type_parameters: Vec<Spanned<&'src str>>,
    pub type_bounds: Vec<Spanned<TypeParamBound<'src>>>,
    /// Explicit signature-local region binders, separate from logical
    /// type parameters and physical representation.
    pub region_parameters: Vec<Spanned<&'src str>>,
    pub parameters: Vec<Spanned<Parameter<'src>>>,
    pub result_existential: Option<Spanned<ExistentialRegionBinder<'src>>>,
    pub result: Option<Spanned<Type<'src>>>,
    pub body: Spanned<Block<'src>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParamBound<'src> {
    pub parameter: Spanned<&'src str>,
    pub contract: Spanned<&'src str>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter<'src> {
    pub name: Spanned<&'src str>,
    pub ty: Spanned<Type<'src>>,
    /// Source receiver syntax. Both modes are ordinary by-value Self
    /// parameters; mutability affects only the callee's local binding.
    pub receiver: Option<ReceiverMode>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverMode {
    Value,
    MutableValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type<'src> {
    Named(&'src str),
    /// Static associated type projection, not a physical layout.
    Projection { owner: Spanned<&'src str>, member: Spanned<&'src str> },
    Applied {
        name: Spanned<&'src str>,
        arguments: Vec<Spanned<Self>>,
    },
    /// Single explicit region argument to a nominal type (source proof only).
    RegionApplied {
        name: Spanned<&'src str>,
        region: Spanned<&'src str>,
    },
    Tuple(Vec<Spanned<Self>>),
    Frozen(Box<Spanned<Self>>),
    /// Nonowning logical identity type. No runtime representation or
    /// permission is implied by parsing the optional named region.
    RegionId {
        logical: Box<Spanned<Self>>,
        marker: Spanned<&'src str>,
        region: Option<Spanned<&'src str>>,
    },
    Reference {
        mutable: bool,
        inner: Box<Spanned<Self>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block<'src> {
    pub statements: Vec<Spanned<Statement<'src>>>,
    pub tail: Option<Box<Spanned<Expr<'src>>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement<'src> {
    Attributed {
        attributes: Vec<Spanned<Attribute<'src>>>,
        statement: Box<Spanned<Self>>,
    },
    Let {
        mutable: bool,
        name: Spanned<&'src str>,
        ty: Option<Spanned<Type<'src>>>,
        value: Spanned<Expr<'src>>,
    },
    LetTuple {
        mutable: bool,
        bindings: Vec<Spanned<&'src str>>,
        ty: Option<Spanned<Type<'src>>>,
        value: Spanned<Expr<'src>>,
    },
    Assign {
        target: Spanned<Expr<'src>>,
        value: Spanned<Expr<'src>>,
    },
    Expr(Spanned<Expr<'src>>),
    While {
        condition: Spanned<Expr<'src>>,
        body: Spanned<Block<'src>>,
    },
    If {
        condition: Spanned<Expr<'src>>,
        then_block: Spanned<Block<'src>>,
        otherwise: Option<Box<Spanned<Statement<'src>>>>,
    },
    Match {
        value: Spanned<Expr<'src>>,
        arms: Vec<Spanned<MatchArm<'src>>>,
    },
    Block(Spanned<Block<'src>>),
    Return(Option<Spanned<Expr<'src>>>),
    Panic(PanicOperand<'src>),
    Break,
    Continue,
}

/// A panic terminator has no normal result lane. A directly written template
/// remains borrowed source metadata; other operands require an Error contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanicOperand<'src> {
    Template(PanicTemplate<'src>),
    Error(Spanned<Expr<'src>>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanicTemplate<'src> {
    pub literal: Spanned<&'src str>,
    /// Every lexical reference, including repeated occurrences, in source order.
    pub references: Vec<Spanned<&'src str>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr<'src> {
    NominalMatch {
        value: Box<Spanned<Self>>,
        arms: Vec<Spanned<NominalExprArm<'src>>>,
    },
    StateMatch {
        label: Spanned<&'src str>,
        value: Box<Spanned<Self>>,
        arms: Vec<Spanned<StateArm<'src>>>,
    },
    FiniteMatch {
        label: Option<Spanned<&'src str>>,
        value: Box<Spanned<Self>>,
        arms: Vec<Spanned<FiniteArm<'src>>>,
    },
    Name(&'src str),
    StructLiteral {
        name: Spanned<&'src str>,
        fields: Vec<(Spanned<&'src str>, Spanned<Self>)>,
    },
    NamedVariant {
        namespace: &'src str,
        name: Spanned<&'src str>,
        fields: Vec<(Spanned<&'src str>, Spanned<Self>)>,
    },
    Path {
        namespace: &'src str,
        name: Spanned<&'src str>,
    },
    /// Explicit type arguments on an associated callee, before specialization.
    GenericApply {
        callee: Box<Spanned<Self>>,
        arguments: Vec<Spanned<Type<'src>>>,
    },
    Try(Box<Spanned<Self>>),
    Group(Box<Spanned<Self>>),
    Tuple(Vec<Spanned<Self>>),
    /// Keep the original literal text: no premature size/rounding decision.
    Number(&'src str),
    Bool(bool),
    /// Complete raw literal spelling, including delimiters/escape sequences.
    StringLiteral(&'src str),
    Unary {
        op: UnaryOp,
        operand: Box<Spanned<Self>>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Spanned<Self>>,
        rhs: Box<Spanned<Self>>,
    },
    Call {
        callee: Box<Spanned<Self>>,
        arguments: Vec<Spanned<Self>>,
    },
    Index {
        value: Box<Spanned<Self>>,
        index: Box<Spanned<Self>>,
    },
    Member {
        value: Box<Spanned<Self>>,
        name: Spanned<&'src str>,
    },
    /// A source field selector, resolved only by a typed field operation.
    /// This is not an ordinary value or an implicit member of self.
    FieldSelector {
        field: Spanned<&'src str>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Await,
    Neg,
    Not,
    BitNot,
    Frozen,
    Ref,
    RefMut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    BitAnd,
    BitOr,
    BitXor,
    And,
    Or,
}

/// Contextual constructors are language-resolved names, not implicit functions.
pub(crate) fn contextual_variant_name(name: &str) -> bool {
    matches!(name, "Some" | "None" | "Ok" | "Err")
}
