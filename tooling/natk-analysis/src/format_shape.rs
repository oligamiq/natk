//! AST-based angle roles and span-independent syntax equivalence.
//!
//! An adjacent generic callee and a spaced comparison can have equal public
//! lexer tokens. Formatting therefore uses parsed roles and checks the parsed
//! tree itself, not merely token identity.
use crate::FormatError;
use natk_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Angles {
    pub(crate) opens: BTreeSet<usize>,
    pub(crate) closes: BTreeMap<usize, usize>,
    pub(crate) existential_closes: BTreeSet<usize>,
}
type Result<T> = std::result::Result<T, FormatError>;

struct Context<'a, 'src> {
    tokens: &'a [Spanned<Token<'src>>],
    angles: Angles,
}
impl Context<'_, '_> {
    fn angle_list<T>(&mut self, owner: Span, arguments: &[Spanned<T>]) -> Result<()> {
        let (Some(first), Some(last)) = (arguments.first(), arguments.last()) else {
            return Ok(());
        };
        let open = self
            .tokens
            .get(self.tokens.partition_point(|t| t.span.end <= owner.end))
            .ok_or(FormatError::UnsafeOutput)?;
        if open.value != Token::Symbol("<") || open.span.start >= first.span.start {
            return Err(FormatError::UnsafeOutput);
        }
        self.angles.opens.insert(open.span.start);

        // The parser splits maximal-munch >> into independent closers.
        // Its inner span may therefore end in the middle of a raw token.
        let mut index = self.tokens.partition_point(|t| t.span.end <= last.span.end);
        if self
            .tokens
            .get(index)
            .is_some_and(|t| t.value == Token::Symbol(","))
        {
            index += 1;
        }
        let close = self.tokens.get(index).ok_or(FormatError::UnsafeOutput)?;
        if !matches!(close.value, Token::Symbol(">" | ">>")) {
            return Err(FormatError::UnsafeOutput);
        }
        *self.angles.closes.entry(close.span.start).or_default() += 1;
        Ok(())
    }
}

// Every AST value is kept; only source coordinates are neutralized. Exhaustive
// matches make new syntax variants a compile-time update of this pass.
trait Visit {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()>;
}
impl<T: Visit> Visit for Spanned<T> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        self.value.visit(ctx)?;
        self.span = (0..0).into();
        Ok(())
    }
}
impl<T: Visit> Visit for Vec<T> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        for value in self {
            value.visit(ctx)?;
        }
        Ok(())
    }
}
impl<T: Visit> Visit for Box<T> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        (**self).visit(ctx)
    }
}
impl<T: Visit> Visit for Option<T> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        if let Some(value) = self {
            value.visit(ctx)?;
        }
        Ok(())
    }
}
impl<A: Visit, B: Visit> Visit for (A, B) {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        self.0.visit(ctx)?;
        self.1.visit(ctx)
    }
}
impl Visit for &str {
    fn visit(&mut self, _: &mut Context<'_, '_>) -> Result<()> {
        Ok(())
    }
}

macro_rules! visit_fields {
    ($($field:expr),+; $ctx:expr) => {{
        $($field.visit($ctx)?;)+
        Ok(())
    }};
}
macro_rules! product {
    ($name:ident, $($field:ident),+) => {
        impl Visit for $name<'_> {
            fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
                visit_fields!($(self.$field),+; ctx)
            }
        }
    };
}
product!(Module, items);
impl Visit for ResourceDecl<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        ctx.angle_list(self.name.span, &self.type_parameters)?;
        visit_fields!(self.name, self.type_parameters; ctx)
    }
}
impl Visit for HostDecl<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        ctx.angle_list(self.name.span, &self.type_parameters)?;
        visit_fields!(self.attributes, self.name, self.type_parameters, self.parameters, self.result; ctx)
    }
}
product!(ImportDecl, path, alias);
product!(Field, name, ty);
product!(ImplParameter, name, bound);
product!(Variant, name, payload, named_fields);
product!(MatchArm, enum_name, variant, binding, named_bindings, body);
product!(
    NominalExprArm,
    enum_name,
    variant,
    binding,
    named_bindings,
    value
);
product!(FiniteArm, patterns, body);
product!(StateArm, patterns, label, value);
product!(Attribute, name, arguments);
product!(Parameter, name, ty);
product!(Block, statements, tail);

impl Visit for EnumDecl<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        ctx.angle_list(self.name.span, &self.type_parameters)?;
        visit_fields!(self.attributes, self.name, self.type_parameters, self.variants; ctx)
    }
}
impl Visit for StructDecl<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        let mut binders: Vec<_> = self.type_parameters.iter().chain(self.region_parameters.iter()).cloned().collect();
        binders.sort_by_key(|p| p.span.start);
        ctx.angle_list(self.name.span, &binders)?;
        visit_fields!(self.attributes, self.name, self.type_parameters, self.region_parameters, self.fields; ctx)
    }
}
impl Visit for Function<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        let mut binders: Vec<_> = self
            .type_parameters
            .iter()
            .chain(self.region_parameters.iter())
            .cloned()
            .collect();
        // Only an inline bound shares its declaration binder's raw
        // identifier span. A normalized where clause has a later span and
        // must not extend the generic angle list through the function body.
        for bound in &self.type_bounds {
            if let Some(binder)=binders.iter_mut().find(|p|p.span==bound.value.parameter.span) {
                binder.span=bound.span;
            }
        }
        binders.sort_by_key(|p| p.span.start);
        ctx.angle_list(self.name.span, &binders)?;
        visit_fields!(self.attributes, self.name, self.type_parameters, self.type_bounds, self.region_parameters, self.parameters, self.result_existential, self.result, self.body; ctx)
    }
}
impl Visit for TypeParamBound<'_> {
    fn visit(&mut self, ctx:&mut Context<'_, '_>) -> Result<()> {
        visit_fields!(self.parameter,self.contract;ctx)
    }
}
impl Visit for ExistentialRegionBinder<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        ctx.angle_list(self.marker.span,&self.regions)?;
        let last=self.regions.last().ok_or(FormatError::UnsafeOutput)?;
        let mut index=ctx.tokens.partition_point(|t|t.span.end<=last.span.end);
        if ctx.tokens.get(index).is_some_and(|t|t.value==Token::Symbol(",")) {index+=1;}
        let close=ctx.tokens.get(index).ok_or(FormatError::UnsafeOutput)?;
        ctx.angles.existential_closes.insert(close.span.start);
        visit_fields!(self.marker,self.regions;ctx)
    }
}
impl Visit for Type<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        match self {
            Type::Named(_) => Ok(()),
            Type::Projection{owner,member}=>visit_fields!(owner,member;ctx),
            Type::RegionApplied { name, region } => {
                ctx.angle_list(name.span, std::slice::from_ref(region))?;
                visit_fields!(name, region; ctx)
            }
            Type::Applied { name, arguments } => {
                ctx.angle_list(name.span, arguments)?;
                visit_fields!(name, arguments; ctx)
            }
            Type::Tuple(elements) => elements.visit(ctx),
            Type::Frozen(inner) | Type::Reference { inner, .. } => inner.visit(ctx),
            Type::RegionId {
                logical,
                marker,
                region,
            } => {
                if let Some(name) = region.as_ref() {
                    ctx.angle_list(marker.span, std::slice::from_ref(name))?;
                }
                visit_fields!(logical,marker,region;ctx)
            }
        }
    }
}
impl Visit for ImplDecl<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        ctx.angle_list(self.keyword.span, &self.parameters)?;
        ctx.angle_list(self.target.span, &self.arguments)?;
        visit_fields!(self.keyword,self.trait_name,self.parameters,self.target,self.arguments,self.methods,self.associated_types;ctx)
    }
}
impl Visit for TraitDecl<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        visit_fields!(self.name,self.methods,self.associated_types;ctx)
    }
}
impl Visit for AssociatedTypeDeclaration<'_> {
    fn visit(&mut self,ctx:&mut Context<'_, '_>)->Result<()> {visit_fields!(self.name;ctx)}
}
impl Visit for AssociatedTypeDefinition<'_> {
    fn visit(&mut self,ctx:&mut Context<'_, '_>)->Result<()> {visit_fields!(self.name,self.ty;ctx)}
}
impl Visit for TraitMethod<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        visit_fields!(self.name,self.parameters,self.result;ctx)
    }
}
impl Visit for Item<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        match self {
            Item::Function(v) => v.visit(ctx),
            Item::Impl(v) => v.visit(ctx),
            Item::Trait(v) => v.visit(ctx),
            Item::Use(v) => v.visit(ctx),
            Item::Resource(v) => v.visit(ctx),
            Item::Host(v) => v.visit(ctx),
            Item::Enum(v) => v.visit(ctx),
            Item::Struct(v) => v.visit(ctx),
            Item::Statement(v) => v.visit(ctx),
        }
    }
}
impl Visit for FinitePattern<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        match self {
            Self::Number { first, last } => visit_fields!(first, last; ctx),
            Self::Nominal { enum_name, variant } => visit_fields!(enum_name, variant; ctx),
            Self::Bool(_) | Self::Wildcard => Ok(()),
        }
    }
}
impl Visit for Statement<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        match self {
            Self::Attributed {
                attributes,
                statement,
            } => visit_fields!(attributes, statement; ctx),
            Self::Let {
                name, ty, value, ..
            } => visit_fields!(name, ty, value; ctx),
            Self::LetTuple {
                bindings,
                ty,
                value,
                ..
            } => visit_fields!(bindings, ty, value; ctx),
            Self::Assign { target, value } => visit_fields!(target, value; ctx),
            Self::While { condition, body } => visit_fields!(condition, body; ctx),
            Self::If {
                condition,
                then_block,
                otherwise,
            } => visit_fields!(condition, then_block, otherwise; ctx),
            Self::Match { value, arms } => visit_fields!(value, arms; ctx),
            Self::Expr(v) => v.visit(ctx),
            Self::Block(v) => v.visit(ctx),
            Self::Return(v) => v.visit(ctx),
            Self::Panic(operand) => match operand {
                PanicOperand::Template(t) => visit_fields!(t.literal,t.references; ctx),
                PanicOperand::Error(e) => e.visit(ctx),
            },
            Self::Break | Self::Continue => Ok(()),
        }
    }
}
impl Visit for Expr<'_> {
    fn visit(&mut self, ctx: &mut Context<'_, '_>) -> Result<()> {
        match self {
            Self::StateMatch { label, value, arms } => visit_fields!(label, value, arms; ctx),
            Self::FiniteMatch { label, value, arms } => visit_fields!(label, value, arms; ctx),
            Self::NominalMatch { value, arms } => visit_fields!(value, arms; ctx),
            Self::StructLiteral { name, fields } => visit_fields!(name, fields; ctx),
            Self::NamedVariant {
                namespace: _,
                name,
                fields,
            } => visit_fields!(name, fields; ctx),
            Self::GenericApply { callee, arguments } => {
                ctx.angle_list(callee.span, arguments)?;
                visit_fields!(callee, arguments; ctx)
            }
            Self::Try(v) | Self::Group(v) => v.visit(ctx),
            Self::Tuple(items) => items.visit(ctx),
            Self::Unary { operand, .. } => operand.visit(ctx),
            Self::Binary { lhs, rhs, .. } => visit_fields!(lhs, rhs; ctx),
            Self::Call { callee, arguments } => visit_fields!(callee, arguments; ctx),
            Self::Index { value, index } => visit_fields!(value, index; ctx),
            Self::Member { value, name } => visit_fields!(value, name; ctx),
            Self::FieldSelector { field } => field.visit(ctx),
            Self::Path { name, .. } => name.visit(ctx),
            Self::Name(_) | Self::Number(_) | Self::Bool(_) | Self::StringLiteral(_) => Ok(()),
        }
    }
}

pub(crate) fn normalize_shape(
    module: &mut Module<'_>,
    tokens: &[Spanned<Token<'_>>],
) -> Result<Angles> {
    let mut ctx = Context {
        tokens,
        angles: Angles::default(),
    };
    module.visit(&mut ctx)?;
    Ok(ctx.angles)
}
