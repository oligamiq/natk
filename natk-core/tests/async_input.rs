use natk_core::{
    Value, compile, execute_with_input_and_report, execute_with_report, verify_artifact,
};
const SOURCE: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
async fn main()->u64{
    let acquired:Open=acquire();
    let n:u64=await test::pending_once(2);
    match acquired {
        Open::Ok(input)=>{
            let size:u64=length(&input);
            let first:u64=byte(&input,0);
            release(input);
            return size+first+n;
        },
        Open::Err(e)=>{return e;},
    }
}
"#;
#[test]
fn actual_authorized_input_owner_survives_pending_and_settles_after_resume() {
    let a = compile(SOURCE).unwrap();
    verify_artifact(&a).unwrap();
    assert!(a.requires_input());
    assert!(execute_with_report(&a, 100_000).is_err());
    let (v, report) = execute_with_input_and_report(&a, 100_000, vec![7, 8, 9]).unwrap();
    assert_eq!(report.saved_scalar_lanes, 2);
    assert_eq!(report.restored_scalar_lanes, 2);
    assert_eq!(report.pending, 1);
    assert_eq!(report.resumes, 1);
    assert_eq!(
        execute_with_input_and_report(&a, 100_000, vec![19, 20])
            .unwrap()
            .0,
        Value::U64(23)
    );
    assert!(execute_with_input_and_report(&a, 100_000, vec![]).is_err());
    assert_eq!(v, Value::U64(12));
    assert!(compile(&SOURCE.replace("release(input);", "")).is_err());
    assert!(compile(&SOURCE.replace("release(input);", "release(input);release(input);")).is_err());
}
