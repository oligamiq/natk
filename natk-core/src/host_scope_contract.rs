//! Exact ordinary accountable-scope typed-test host contract. Resource
//! identities are discovered from actual resolved acquisition declarations,
//! never source type spelling, module path, or merely a matching ABI width.
use super::*;

const POOL: usize = 0;
const OP: usize = 1;
const SCOPE: usize = 2;
const OFFER: usize = 3;
const RECEIPT: usize = 4;
const TASK: usize = 5;
const TICKET: usize = 6;
#[derive(Default)]
pub(super) struct Roles {
    roles: [Option<ScalarType>; 7],
}
impl Roles {
    pub(super) fn discover(
        &mut self,
        primitive: &str,
        result: ScalarType,
        enums: &[EnumDef<'_>],
        span: Span,
    ) -> CResult<()> {
        let role = match primitive {
            "scoped_pool_open" => POOL,
            "scoped_op_new" => OP,
            "scoped_scope_open" => SCOPE,
            "scoped_scope_accept" => OFFER,
            "scoped_task_transfer" => RECEIPT,
            "scoped_task_spawn" => TASK,
            "scoped_task_prepare_join" => TICKET,
            _ => return Ok(()),
        };
        let Some(id) = result.enum_id() else {
            return fail(span, "scoped acquisition requires owned nominal result");
        };
        let def = &enums[id as usize];
        let Some((_, resource @ ScalarType::Resource(_))) = def.variants.first().copied() else {
            return fail(
                span,
                "scoped acquisition must return actual opaque resource role",
            );
        };
        if !def.noncopy || def.variants.len() != 2 || self.roles[role].replace(resource).is_some() {
            return fail(span, "invalid scoped acquisition role");
        }
        Ok(())
    }
    pub(super) fn complete(&self, span: Span) -> CResult<()> {
        if self.roles.iter().any(Option::is_none)
            || self
                .roles
                .iter()
                .any(|a| self.roles.iter().filter(|b| *b == a).count() != 1)
        {
            return fail(
                span,
                "scoped resource roles must be complete and nominally distinct",
            );
        }
        Ok(())
    }
    fn role(&self, role: usize) -> ScalarType {
        self.roles[role].expect("validated scoped role group")
    }
    pub(super) fn task_roots(&self) -> [ScalarType; 5] {
        [
            self.role(OP),
            self.role(SCOPE),
            self.role(RECEIPT),
            self.role(TASK),
            self.role(TICKET),
        ]
    }
    pub(super) fn valid(
        &self,
        primitive: &str,
        params: &[ScalarType],
        refs: &[Option<bool>],
        result: ScalarType,
        enums: &[EnumDef<'_>],
    ) -> bool {
        use ScalarType::{Bool, U64, Unit};
        let [pool, op, scope, offer, receipt, task, ticket] = std::array::from_fn(|i| self.role(i));
        let shape = |variants: &[(&str, ScalarType)], noncopy| {
            result.enum_id().is_some_and(|id| {
                let d = &enums[id as usize];
                d.noncopy == noncopy
                    && d.try_tags.is_none()
                    && d.variants.iter().copied().eq(variants.iter().copied())
            })
        };
        let transfer_result = || {
            result.enum_id().is_some_and(|id| {
                let d = &enums[id as usize];
                d.noncopy
                    && d.try_tags.is_none()
                    && d.variants.len() == 2
                    && d.variants[0] == ("Transferred", receipt)
                    && d.variants[1].0 == "Refused"
                    && matches!(d.variants[1].1,ScalarType::Product{id,fields:2} if {
                        let p=&enums[id as usize];
                        p.noncopy&&p.fields.is_some()&&p.product_types==[task,offer]
                    })
            })
        };
        match primitive {
            "scoped_pool_open" => {
                params.is_empty() && refs.is_empty() && shape(&[("Ok", pool), ("Err", U64)], true)
            }
            "scoped_pool_close" => {
                params == [pool]
                    && refs == [None]
                    && shape(&[("Closed", Unit), ("Busy", pool)], true)
            }
            "scoped_op_new" => {
                params == [pool, Bool, U64]
                    && refs == [Some(true), None, None]
                    && shape(&[("Ok", op), ("Err", U64)], true)
            }
            "scoped_op_stop" => params == [op] && refs == [Some(true)] && result == Unit,
            "scoped_op_take" => {
                params == [op]
                    && refs == [None]
                    && shape(
                        &[
                            ("Value", U64),
                            ("Cancelled", Unit),
                            ("HostFailure", Unit),
                            ("Refused", op),
                        ],
                        true,
                    )
            }
            "scoped_scope_open" => {
                params == [pool, U64]
                    && refs == [Some(true), None]
                    && shape(&[("Opened", scope), ("Refused", U64)], true)
            }
            "scoped_scope_wait_parent_async" => {
                params == [scope]
                    && refs == [None]
                    && shape(&[("Observed", scope), ("ParentStopped", scope)], true)
            }
            "scoped_scope_close" => {
                params == [scope]
                    && refs == [None]
                    && shape(&[("Closed", Unit), ("Busy", scope)], true)
            }
            "scoped_task_spawn" => {
                params == [scope, op]
                    && refs == [Some(true), None]
                    && shape(&[("Spawned", task), ("Refused", op)], true)
            }
            "scoped_scope_accept" => {
                params == [scope, scope, task]
                    && refs == [Some(true), Some(false), Some(false)]
                    && shape(&[("Accepted", offer), ("Refused", U64)], true)
            }
            "scoped_offer_dispose" => params == [offer] && refs == [None] && result == Unit,
            "scoped_task_transfer" => {
                params == [scope, task, offer]
                    && refs == [Some(true), None, None]
                    && transfer_result()
            }
            "scoped_scope_claim" => {
                params == [scope, receipt]
                    && refs == [Some(true), None]
                    && shape(&[("Claimed", task), ("Refused", receipt)], true)
            }
            "scoped_task_request_cancel"
            | "scoped_test_task_release"
            | "scoped_test_task_terminal" => {
                params == [scope, task] && refs == [Some(false), Some(true)] && result == Bool
            }
            "scoped_test_ticket_release" | "scoped_test_ticket_terminal" => {
                params == [scope, ticket] && refs == [Some(false), Some(true)] && result == Bool
            }
            "scoped_task_prepare_join" => {
                params == [scope, task]
                    && refs == [Some(true), None]
                    && shape(&[("Prepared", ticket), ("Refused", task)], true)
            }
            "scoped_task_poll_join" => {
                params == [scope, ticket]
                    && refs == [Some(false), Some(true)]
                    && shape(
                        &[("Pending", Unit), ("Ready", Unit), ("Refused", Unit)],
                        false,
                    )
            }
            "scoped_task_take_join" => {
                params == [scope, ticket]
                    && refs == [Some(true), None]
                    && shape(
                        &[
                            ("Completed", U64),
                            ("Cancelled", Unit),
                            ("HostFailure", Unit),
                            ("Refused", ticket),
                        ],
                        true,
                    )
            }
            _ => false,
        }
    }
}
