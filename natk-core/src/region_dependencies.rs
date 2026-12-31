//! Internal semantic region dependency relation for the bounded typed-source
//! proof. These IDs are scoped to one checked invocation, not runtime values,
//! physical layouts, authority, or a public lifetime parameter syntax.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegionOrigin(pub(super) usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AllocationOrigin(pub(super) usize);

/// Independent edges of a nonowning value's dependency: the real manager and
/// its individual allocation. A layout is separately checked by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegionDependency {
    pub(super) region: RegionOrigin,
    pub(super) allocation: AllocationOrigin,
}

/// Query the current proof graph without duplicating its changing lexical
/// state. Neither a surviving allocation alone nor a manager of the same
/// layout establishes the other's liveness.
#[derive(Default)]
pub(super) struct DependencyRoots {
    pub(super) manager: bool,
    pub(super) allocation: bool,
}
impl DependencyRoots {
    pub(super) fn observe_manager(&mut self, required: RegionDependency, actual: RegionOrigin) {
        self.manager |= required.region == actual;
    }

    pub(super) fn observe_allocation(
        &mut self,
        required: RegionDependency,
        actual: RegionDependency,
    ) {
        self.allocation |= required == actual;
    }
}
