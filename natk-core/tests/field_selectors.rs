#[path = "support/field_selector_cases.rs"]
mod cases;
use natk_core::semantic_lowering::{FieldAccessKind, Operation};
use natk_core::{BuildProfile, Value};

#[test]
fn actual_checked_field_operations_report_exact_nominal_identity_and_lane_layout() {
    let (a, report) = natk_core::compile_with_modules_profile_and_lowering(
        cases::FIELDS, &[], BuildProfile::Debug,
    ).unwrap();
    let ordinary = natk_core::compile_with_modules_and_profile(cases::FIELDS, &[], BuildProfile::Debug).unwrap();
    assert_eq!(a.wasm(), ordinary.wasm());
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let fields: Vec<_> = report.functions.iter().flat_map(|f| &f.operations).filter_map(|op| {
        if let Operation::FieldAccess { kind, owner, field, ordinal, value, lane_offset, span } = op {
            Some((*kind, owner.nominal.as_str(), field.as_str(), *ordinal, value.nominal.as_str(), *lane_offset, *span))
        } else { None }
    }).collect();
    for kind in [FieldAccessKind::Initialize, FieldAccessKind::Write, FieldAccessKind::Read] {
        assert!(fields.iter().any(|f| f.0 == kind && f.1 == "A" && f.2 == "value" && f.3 == 1 && f.4 == "bool" && f.5 == 2));
    }
    assert!(fields.iter().any(|f| f.0 == FieldAccessKind::Read && f.1 == "B" && f.2 == "value" && f.3 == 1 && f.4 == "bool" && f.5 == 2));
    let generic_bool = fields.iter().find(|f| f.0 == FieldAccessKind::Read && f.2 == "value" && f.3 == 0 && f.4 == "bool" && f.5 == 0).unwrap();
    let generic_u64 = fields.iter().find(|f| f.0 == FieldAccessKind::Read && f.2 == "value" && f.3 == 0 && f.4 == "u64" && f.5 == 0).unwrap();
    assert_ne!(generic_bool.1, generic_u64.1);
    for field in fields {
        assert_eq!(&cases::FIELDS[field.6.0..field.6.1], field.2);
    }
}

#[test]
fn source_selector_cannot_supply_an_ordinary_value_or_guess_a_field_owner() {
    for source in cases::BAD_SELECTORS {
        assert!(natk_core::compile(source).is_err(), "{source}");
    }
}

#[path = "support/field_privacy_cases.rs"]
#[allow(dead_code)]
mod owner_cases;

#[test]
fn checked_field_move_report_tracks_real_noncopy_owner_and_settlement() {
    let source = format!("{}{}", owner_cases::REAL_OWNER_COMMON, owner_cases::REAL_OWNER_ROOT);
    let modules = owner_cases::owner_registry();
    let (a, report) = natk_core::compile_with_modules_and_lowering(&source, &modules).unwrap();
    let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
    assert!(report.functions.iter().flat_map(|f| &f.operations).any(|op| {
        matches!(op, Operation::FieldAccess { kind: FieldAccessKind::Move, owner, field, ordinal: 0, lane_offset: 0, value, .. }
            if owner.nominal.contains("Held") && field == "hidden" && value.nominal.contains("TestOp"))
    }));
}
