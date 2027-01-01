# Typed contiguous area S2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax.

**Goal:** Stable private occupant keys with nonwrapping physical generation.
**Architecture:** Add one accounted generation header word and observe actual area allocation/occupant identity, independent of the rotating bearer.
**Tech Stack:** Rust existing TypedStorage, actual ParkedOp host workers.
**Spec:** docs/superpowers/specs/2027-01-02-typed-contiguous-area-s2.md

## Global Constraints
Private only, no guest or source API/ABI. No unbounded allocation, no owner duplication or destruction on refusal. No duplicate worktree/target. Existing S1 capacity and free-list neutrality preserved.

## Review Focus
Untouched same-area keys survive rotations; own removal and replacement reject. Cross-instance/domain/layout/allocation reject. Maximum generation permits drainage and refuses new occupant atomically; no new hidden metadata. Existing independent single-slot word accounting stays exact.

## Task 1
- [x] Test first: typed_area_member_keys_survive_other_entries, typed_area_member_keys_reject_foreign_areas, typed_area_generation_exhaustion_preserves_owner_and_allows_drain. Adjust existing S1 header budget only.
- [x] RED: cargo test --locked -p natk-core --lib typed_area_ (missing mint/validate interface).
- [x] Implement private AreaMemberId, mint_area_member(&self,AreaId,usize), validate_area_member(&self,AreaId,AreaMemberId)->Result<(),StorageError> in typed_storage_area.rs; third header accounted by existing reserve. Checked generation computed before token acquisition and owner movement.
- [x] GREEN: focused and complete engine/private-source/frozen-native runtime/ordinary owner regressions; strict current Stage0 and actual selfcompile identical to previous fixed point (all three if bytes differ).
- [ ] Review exact scope and commit. Separate existing CI job targeted test after approval.
