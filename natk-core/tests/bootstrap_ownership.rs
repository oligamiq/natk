use natk_core::{
    STANDARD_MODULES, SourceModule, Value, compile_with_modules, execute_with_input_and_storage,
};
const DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::close;
use alloc::words::finish;
use alloc::words::length;
use alloc::words::set;
use alloc::words::Status;
use bootstrap::ownership::OwnerResult;
use bootstrap::ownership::bind_local;
use bootstrap::ownership::bind_probe;
use bootstrap::ownership::probe_depth;
use bootstrap::ownership::end_probe;
use bootstrap::ownership::find_local;
use bootstrap::ownership::local_type;
use bootstrap::ownership::local_mode;
use bootstrap::ownership::local_index;
use bootstrap::ownership::local_mutable;
use bootstrap::ownership::local_depth;
use bootstrap::ownership::local_live;
use bootstrap::ownership::local_state;
use bootstrap::ownership::local_noncopy;
use bootstrap::ownership::local_known;
use bootstrap::ownership::local_constant_value;
use bootstrap::ownership::mark_local_constant;
use bootstrap::ownership::local_field;
use bootstrap::ownership::remap_copy_index;
use bootstrap::ownership::virtualize_copy_index;
use bootstrap::ownership::use_value;
use bootstrap::ownership::use_product_field;
use bootstrap::ownership::can_restore_product_field;
use bootstrap::ownership::restore_product_field;
use bootstrap::ownership::borrow_local;
use bootstrap::ownership::restore_local;
use bootstrap::ownership::no_live_owned;
use bootstrap::ownership::leave_scope;
use bootstrap::ownership::can_assign;
use bootstrap::ownership::can_mutate;
use bootstrap::ownership::snapshot;
use bootstrap::ownership::restore_snapshot;
use bootstrap::ownership::join_snapshot;
use bootstrap::ownership::reset;
use bootstrap::ownership::release_snapshot;
use bootstrap::ownership::reset_snapshots;
fn set_test_word(b:&mut Block,index:u64,v:u64)->bool{match set(&mut b,index,v){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn inspect(s:&Input,b:&mut Block,state:&mut Block)->u64{
 QUERY
 return 0;
}
fn test(s:&Input,p:&Provider)->u64{
 match allocate(&p,256){
 BlockResult::Ok(x)=>{let mut b:Block=x;
 match allocate(&p,256){
 BlockResult::Ok(y)=>{let mut state:Block=y;let r:u64=inspect(&s,&mut b,&mut state);close(state);close(b);return r;},
 BlockResult::Err(e)=>{close(b);return 901;},
 }},
 BlockResult::Err(e)=>{return 900;},
 }
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn go(input:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let r:u64=test(&input,&p);return r+settle(p);},ProviderResult::Err(e)=>{return 902;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let r:u64=go(&s);release(s);return r;},Open::Err(e)=>{return 903;},}}
"#;
fn run(query: &str) -> u64 {
    run_sized(query, 256, 256)
}
fn run_sized(query: &str, locals: usize, states: usize) -> u64 {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::ownership",
        source: include_str!("../../bootstrap/ownership.nk"),
    });
    let source = DRIVER
        .replace("QUERY", query)
        .replace(
            "allocate(&p,256){\n BlockResult::Ok(x)",
            &format!("allocate(&p,{locals}){{\n BlockResult::Ok(x)"),
        )
        .replace(
            "allocate(&p,256){\n BlockResult::Ok(y)",
            &format!("allocate(&p,{states}){{\n BlockResult::Ok(y)"),
        );
    let art = compile_with_modules(&source, &registry).unwrap();
    match execute_with_input_and_storage(&art, 100_000_000, b"a a b c d".to_vec(), locals + states)
        .unwrap()
    {
        Value::U64(x) => x,
        other => panic!("{other:?}"),
    }
}
#[test]
fn unique_owners_move_and_roundtrip_and_scope_exit() {
    assert_eq!(
        run(r#"
  let a:OwnerResult=bind_local(&s,&mut b,0,1,42,0,1,1,7,1);
  if a.code!=0{return 101;}
  let row:u64=a.value;
  if find_local(&s,&b,2,3)!=row||local_type(&b,row)!=42||local_mode(&b,row)!=0||local_index(&b,row)!=7||local_mutable(&b,row)!=1||local_depth(&b,row)!=1||local_noncopy(&b,row)!=1||local_live(&b,row)!=1{return 102;}
  let duplicate:OwnerResult=bind_local(&s,&mut b,2,3,42,0,1,1,8,1);
  if duplicate.code==0{return 103;}
  let r:OwnerResult=borrow_local(&mut b,row,1);
  if r.code!=0||local_state(&b,row)!=3{return 104;}
  let second:OwnerResult=borrow_local(&mut b,row,1);
  if second.code==0{return 105;}
  let invalid:OwnerResult=restore_local(&mut b,row,2);
  if invalid.code==0{return 106;}
  let restore:OwnerResult=restore_local(&mut b,row,1);
  if restore.code!=0||local_state(&b,row)!=1{return 107;}
  let mut_loan:OwnerResult=borrow_local(&mut b,row,2);
  if mut_loan.code!=0||local_state(&b,row)!=4{return 108;}
  let restore_mut:OwnerResult=restore_local(&mut b,row,2);
  if restore_mut.code!=0{return 109;}
  let leaks:OwnerResult=leave_scope(&mut b,1);
  if leaks.code==0{return 110;}
  let replace:OwnerResult=can_assign(&b,row);
  if replace.code==0{return 111;}
  let moved:OwnerResult=use_value(&mut b,row);
  if moved.code!=0||local_state(&b,row)!=2{return 112;}
  let again:OwnerResult=use_value(&mut b,row);
  if again.code==0{return 113;}
  let end:OwnerResult=leave_scope(&mut b,1);
  if end.code!=0||find_local(&s,&b,0,1)!=18446744073709551615{return 114;}
 "#),
        0
    );
}
#[test]
fn branch_snapshots_preserve_unique_owner_state_and_scope_shadowing() {
    assert_eq!(
        run(r#"
 let a:OwnerResult=bind_local(&s,&mut b,0,1,42,0,0,1,0,1);
 if a.code!=0{return 201;}
 let initial:OwnerResult=snapshot(&b,&mut state);
 if initial.code!=0{return 202;}
 let inner:OwnerResult=bind_local(&s,&mut b,2,3,1,0,1,2,2,0);
 if inner.code!=0||find_local(&s,&b,0,1)!=inner.value{return 203;}
 let retired:OwnerResult=leave_scope(&mut b,2);
 if retired.code!=0||find_local(&s,&b,0,1)!=a.value{return 204;}
 let path1:OwnerResult=use_value(&mut b,a.value);
 if path1.code!=0{return 205;}
 let first:OwnerResult=snapshot(&b,&mut state);
 if first.code!=0{return 206;}
 let restart:OwnerResult=restore_snapshot(&mut b,&state,initial.value);
 if restart.code!=0||local_state(&b,a.value)!=1{return 207;}
 let mismatch:OwnerResult=join_snapshot(&b,&state,first.value);
 if mismatch.code==0{return 208;}
 let path2:OwnerResult=use_value(&mut b,a.value);
 if path2.code!=0{return 209;}
 let joined:OwnerResult=join_snapshot(&b,&state,first.value);
 if joined.code!=0{return 210;}
 let settled:OwnerResult=no_live_owned(&b);
 if settled.code!=0{return 211;}
 let cleared:OwnerResult=reset(&mut b);
 if cleared.code!=0||find_local(&s,&b,0,1)!=18446744073709551615{return 212;}
 "#),
        0
    );
}
#[test]
fn borrowed_parameters_reborrow_without_consuming_and_copy_mutation_is_checked() {
    assert_eq!(
        run(r#"
 let shared:OwnerResult=bind_local(&s,&mut b,0,1,42,1,0,0,0,1);
 let mutable:OwnerResult=bind_local(&s,&mut b,4,5,42,2,1,0,2,1);
 let copy:OwnerResult=bind_local(&s,&mut b,6,7,1,0,1,1,4,0);
 if shared.code!=0||mutable.code!=0||copy.code!=0{return 301;}
 let consume:OwnerResult=use_value(&mut b,shared.value);if consume.code==0{return 302;}
 let deny:OwnerResult=borrow_local(&mut b,shared.value,2);if deny.code==0{return 303;}
 let reborrow:OwnerResult=borrow_local(&mut b,mutable.value,1);if reborrow.code!=0{return 304;}
 let pending:OwnerResult=no_live_owned(&b);if pending.code==0{return 305;}
 let returned:OwnerResult=restore_local(&mut b,mutable.value,1);if returned.code!=0{return 306;}
 let mutation:OwnerResult=can_mutate(&b,mutable.value);if mutation.code!=0{return 307;}
 let readonly:OwnerResult=can_mutate(&b,shared.value);if readonly.code==0{return 308;}
 let can:OwnerResult=can_assign(&b,copy.value);if can.code!=0{return 309;}
 let copied:OwnerResult=use_value(&mut b,copy.value);if copied.code!=0||local_live(&b,copy.value)!=1{return 310;}
 let done:OwnerResult=no_live_owned(&b);if done.code!=0{return 311;}
 "#),
        0
    );
}

#[test]
fn snapshot_regions_reuse_caller_storage_and_reject_stale_checkpoints() {
    assert_eq!(
        run(r#"
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,0,0);
 if a.code!=0{return 401;}
 let outer:OwnerResult=snapshot(&b,&mut state);
 if outer.code!=0{return 402;}
 let mut i:u64=0;
 while i<100{
   let inner:OwnerResult=snapshot(&b,&mut state);
   if inner.code!=0{return 403;}
   let released:OwnerResult=release_snapshot(&mut state,inner.value);
   if released.code!=0{return 404;}
   let stale:OwnerResult=restore_snapshot(&mut b,&state,inner.value);
   if stale.code==0{return 405;}
   i=i+1;
 }
 let restored:OwnerResult=restore_snapshot(&mut b,&state,outer.value);
 if restored.code!=0{return 406;}
 let cleared:OwnerResult=reset_snapshots(&mut state);
 if cleared.code!=0{return 407;}
 let stale:OwnerResult=restore_snapshot(&mut b,&state,outer.value);
 if stale.code==0{return 408;}
 let new:OwnerResult=snapshot(&b,&mut state);
 if new.code!=0||new.value!=outer.value{return 409;}
 "#),
        0
    );
}

#[test]
fn immutable_row_constants_preserve_full_width_and_reject_ineligible_values() {
    assert_eq!(
        run(r#"
 let max:u64=18446744073709551615;
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,10,0);
 if a.code!=0||length(&b)!=11||local_known(&b,a.value){return 501;}
 if mark_local_constant(&mut b,a.value,2,1){return 502;}
 if !mark_local_constant(&mut b,a.value,1,max){return 503;}
 if !local_known(&b,a.value)||local_constant_value(&b,a.value)!=max||local_field(&b,a.value,9)!=1||local_field(&b,a.value,10)!=max{return 504;}
 if mark_local_constant(&mut b,a.value,1,1){return 505;}
 let copied:OwnerResult=use_value(&mut b,a.value);
 if copied.code!=0||!local_known(&b,a.value){return 506;}
 if !remap_copy_index(&mut b,a.value,99)||local_index(&b,a.value)!=99||local_constant_value(&b,a.value)!=max{return 507;}
 let t:OwnerResult=bind_local(&s,&mut b,4,5,2,0,0,1,11,0);
 if t.code!=0||mark_local_constant(&mut b,t.value,2,2)||local_known(&b,t.value){return 508;}
 if !mark_local_constant(&mut b,t.value,2,0)||!local_known(&b,t.value)||local_constant_value(&b,t.value)!=0{return 509;}
 let m:OwnerResult=bind_local(&s,&mut b,6,7,1,0,1,1,12,0);
 if m.code!=0||mark_local_constant(&mut b,m.value,1,42)||local_known(&b,m.value){return 510;}
 let own:OwnerResult=bind_local(&s,&mut b,8,9,1,0,0,1,13,1);
 if own.code!=0||mark_local_constant(&mut b,own.value,1,42)||local_known(&b,own.value){return 511;}
 let loan:OwnerResult=borrow_local(&mut b,own.value,1);
 if loan.code!=0||mark_local_constant(&mut b,own.value,1,42)||local_known(&b,own.value){return 512;}
 let returned:OwnerResult=restore_local(&mut b,own.value,1);
 if returned.code!=0{return 513;}
 let consumed:OwnerResult=use_value(&mut b,own.value);
 if consumed.code!=0||local_known(&b,own.value)||mark_local_constant(&mut b,own.value,1,42){return 514;}
 let ref:OwnerResult=bind_local(&s,&mut b,8,9,2,1,0,2,14,1);
 if ref.code!=0||mark_local_constant(&mut b,ref.value,2,1)||local_known(&b,ref.value){return 515;}
 if mark_local_constant(&mut b,max,1,max)||local_known(&b,max){return 516;}
 "#),
        0
    );
}
#[test]
fn known_metadata_survives_exact_snapshots_and_clears_on_lexical_reuse() {
    assert_eq!(
        run(r#"
 let max:u64=18446744073709551615;
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,10,0);
 if a.code!=0{return 601;}
 let initial:OwnerResult=snapshot(&b,&mut state);
 if initial.code!=0||length(&state)!=13{return 602;}
 if !mark_local_constant(&mut b,a.value,1,max){return 603;}
 let bad_flag:OwnerResult=join_snapshot(&b,&state,initial.value);
 if bad_flag.code==0{return 604;}
 let known:OwnerResult=snapshot(&b,&mut state);
 if known.code!=0||length(&state)!=25{return 605;}
 let restart:OwnerResult=restore_snapshot(&mut b,&state,initial.value);
 if restart.code!=0||local_known(&b,a.value){return 606;}
 if !mark_local_constant(&mut b,a.value,1,42){return 607;}
 let bad_value:OwnerResult=join_snapshot(&b,&state,known.value);
 if bad_value.code==0{return 608;}
 let restore:OwnerResult=restore_snapshot(&mut b,&state,known.value);
 if restore.code!=0||!local_known(&b,a.value)||local_constant_value(&b,a.value)!=max{return 609;}
 let joined:OwnerResult=join_snapshot(&b,&state,known.value);
 if joined.code!=0{return 610;}
 let shadow:OwnerResult=bind_local(&s,&mut b,2,3,2,0,0,2,11,0);
 if shadow.code!=0||!mark_local_constant(&mut b,shadow.value,2,1){return 611;}
 if find_local(&s,&b,0,1)!=shadow.value||local_constant_value(&b,shadow.value)!=1{return 612;}
 let retired:OwnerResult=leave_scope(&mut b,2);
 if retired.code!=0||local_known(&b,shadow.value)||local_field(&b,shadow.value,9)!=0||local_field(&b,shadow.value,10)!=0{return 613;}
 if find_local(&s,&b,2,3)!=a.value||local_constant_value(&b,a.value)!=max{return 614;}
 let reuse:OwnerResult=bind_local(&s,&mut b,4,5,1,0,0,2,12,0);
 if reuse.code!=0||reuse.value!=shadow.value||local_known(&b,reuse.value){return 615;}
 if !mark_local_constant(&mut b,reuse.value,1,99){return 616;}
 let restore2:OwnerResult=restore_snapshot(&mut b,&state,known.value);
 if restore2.code!=0||local_known(&b,reuse.value)||local_field(&b,reuse.value,9)!=0||local_field(&b,reuse.value,10)!=0{return 617;}
 if !local_known(&b,a.value)||local_constant_value(&b,a.value)!=max{return 618;}
 let cleared:OwnerResult=reset(&mut b);
 if cleared.code!=0||local_known(&b,a.value)||local_field(&b,a.value,9)!=0||local_field(&b,a.value,10)!=0{return 619;}
 "#),
        0
    );
}

#[test]
fn row_and_snapshot_require_their_explicit_initialized_capacity() {
    let insufficient = r#"
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,0,0);
 if a.code!=11||length(&b)!=10||local_known(&b,0)||mark_local_constant(&mut b,0,1,42){return 701;}
 let snap:OwnerResult=snapshot(&b,&mut state);
 if snap.code!=1{return 702;}
 "#;
    assert_eq!(run_sized(insufficient, 10, 13), 0);
    let exact = r#"
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,0,0);
 if a.code!=0||length(&b)!=11||!mark_local_constant(&mut b,a.value,1,42){return 703;}
 let snap:OwnerResult=snapshot(&b,&mut state);
 if snap.code!=0||length(&state)!=13{return 704;}
 if !local_known(&b,a.value)||local_constant_value(&b,a.value)!=42{return 705;}
 "#;
    assert_eq!(run_sized(exact, 11, 13), 0);
}

#[test]
fn virtual_known_copy_row_preserves_exact_value_and_snapshot_identity() {
    assert_eq!(
        run(r#"
 let max:u64=18446744073709551615;
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,10,0);
 if a.code!=0||virtualize_copy_index(&mut b,a.value){return 801;}
 if !mark_local_constant(&mut b,a.value,1,max){return 802;}
 let physical:OwnerResult=snapshot(&b,&mut state);
 if physical.code!=0{return 803;}
 if !virtualize_copy_index(&mut b,a.value)||!local_known(&b,a.value)||local_index(&b,a.value)!=max||local_constant_value(&b,a.value)!=max{return 804;}
 if !virtualize_copy_index(&mut b,a.value)||remap_copy_index(&mut b,a.value,max){return 805;}
 let used:OwnerResult=use_value(&mut b,a.value);
 if used.code!=0||local_live(&b,a.value)!=1{return 806;}
 let virtual_state:OwnerResult=snapshot(&b,&mut state);
 if virtual_state.code!=0{return 807;}
 let mismatch:OwnerResult=join_snapshot(&b,&state,physical.value);
 if mismatch.code==0{return 808;}
 let restored:OwnerResult=restore_snapshot(&mut b,&state,physical.value);
 if restored.code!=0||!local_known(&b,a.value)||local_index(&b,a.value)!=10||local_constant_value(&b,a.value)!=max{return 809;}
 let again:OwnerResult=restore_snapshot(&mut b,&state,virtual_state.value);
 if again.code!=0||!local_known(&b,a.value)||local_index(&b,a.value)!=max||local_constant_value(&b,a.value)!=max{return 810;}
 let joined:OwnerResult=join_snapshot(&b,&state,virtual_state.value);
 if joined.code!=0{return 811;}
 if !remap_copy_index(&mut b,a.value,99)||local_index(&b,a.value)!=99||local_constant_value(&b,a.value)!=max{return 812;}
 if !virtualize_copy_index(&mut b,a.value){return 813;}
 let cleared:OwnerResult=leave_scope(&mut b,1);
 if cleared.code!=0||virtualize_copy_index(&mut b,a.value)||local_known(&b,a.value){return 814;}
 let fresh_row:OwnerResult=bind_local(&s,&mut b,4,5,2,0,0,1,0,0);
 if fresh_row.code!=0||fresh_row.value!=a.value||local_index(&b,fresh_row.value)!=0||virtualize_copy_index(&mut b,fresh_row.value){return 815;}
 if !mark_local_constant(&mut b,fresh_row.value,2,1)||!virtualize_copy_index(&mut b,fresh_row.value)||local_constant_value(&b,fresh_row.value)!=1{return 816;}
 "#),
        0
    );
}

#[test]
fn virtual_index_rejects_unknown_mutable_owned_and_invalid_physical_bindings() {
    assert_eq!(
        run(r#"
 let max:u64=18446744073709551615;
 let invalid:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,max,0);
 if invalid.code==0||length(&b)!=0{return 901;}
 let a:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,7,0);
 if a.code!=0||virtualize_copy_index(&mut b,a.value)||local_index(&b,a.value)!=7||remap_copy_index(&mut b,a.value,max){return 902;}
 let m:OwnerResult=bind_local(&s,&mut b,4,5,1,0,1,1,8,0);
 if m.code!=0||virtualize_copy_index(&mut b,m.value)||local_index(&b,m.value)!=8{return 903;}
 let e:OwnerResult=bind_local(&s,&mut b,6,7,1,0,0,1,9,1);
 if e.code!=0||virtualize_copy_index(&mut b,e.value)||local_index(&b,e.value)!=9{return 904;}
 let loan:OwnerResult=borrow_local(&mut b,e.value,1);
 if loan.code!=0||virtualize_copy_index(&mut b,e.value){return 905;}
 let restore:OwnerResult=restore_local(&mut b,e.value,1);
 if restore.code!=0||virtualize_copy_index(&mut b,e.value){return 906;}
 let consumed:OwnerResult=use_value(&mut b,e.value);
 if consumed.code!=0||virtualize_copy_index(&mut b,e.value){return 907;}
 let ref:OwnerResult=bind_local(&s,&mut b,8,9,2,1,0,1,10,1);
 if ref.code!=0||virtualize_copy_index(&mut b,ref.value)||local_index(&b,ref.value)!=10{return 908;}
 if virtualize_copy_index(&mut b,max){return 909;}
 "#),
        0
    );
}
// Append to natk-core/tests/bootstrap_ownership.rs.
#[test]
fn task_owner_flags_are_distinct_and_snapshot_preserves_obligation() {
    assert_eq!(
        run(r#"
 let invalid:OwnerResult=bind_local(&s,&mut b,0,1,42,0,1,1,7,2);
 if invalid.code!=1{return 401;}
 let task:OwnerResult=bind_local(&s,&mut b,0,1,42,0,1,1,7,3);
 let ordinary:OwnerResult=bind_local(&s,&mut b,4,5,43,0,1,1,8,1);
 if task.code!=0||ordinary.code!=0{return 402;}
 let a:u64=task.value;let q:u64=ordinary.value;
 if local_noncopy(&b,a)!=1||local_field(&b,a,8)!=3||local_noncopy(&b,q)!=1||local_field(&b,q,8)!=1{return 403;}
 let leak:OwnerResult=no_live_owned(&b);if leak.code!=12{return 404;}
 let overwrite:OwnerResult=can_assign(&b,a);if overwrite.code!=12{return 405;}
 let ordinary_overwrite:OwnerResult=can_assign(&b,q);if ordinary_overwrite.code!=7{return 406;}
 let initial:OwnerResult=snapshot(&b,&mut state);if initial.code!=0{return 407;}
 let loan:OwnerResult=borrow_local(&mut b,a,2);if loan.code!=0{return 408;}
 let loan_loss:OwnerResult=no_live_owned(&b);if loan_loss.code!=12{return 409;}
 let settled_loan:OwnerResult=restore_local(&mut b,a,2);if settled_loan.code!=0||local_field(&b,a,8)!=3{return 410;}
 let moved:OwnerResult=use_value(&mut b,a);if moved.code!=0{return 411;}
 let again:OwnerResult=use_value(&mut b,a);if again.code!=12{return 412;}
 let path:OwnerResult=snapshot(&b,&mut state);if path.code!=0{return 413;}
 let restarted:OwnerResult=restore_snapshot(&mut b,&state,initial.value);if restarted.code!=0||local_field(&b,a,8)!=3||local_state(&b,a)!=1{return 414;}
 let mismatch:OwnerResult=join_snapshot(&b,&state,path.value);if mismatch.code!=12{return 415;}
 let scope_loss:OwnerResult=leave_scope(&mut b,1);if scope_loss.code!=12{return 416;}
 let transfer:OwnerResult=use_value(&mut b,a);if transfer.code!=0{return 417;}
 let pool_loss:OwnerResult=no_live_owned(&b);if pool_loss.code!=6{return 418;}
 let pool_transfer:OwnerResult=use_value(&mut b,q);if pool_transfer.code!=0{return 419;}
 let closed:OwnerResult=leave_scope(&mut b,1);if closed.code!=0{return 420;}
 "#),
        0
    );
}

#[test]
fn packed_product_masks_validate_partial_snapshot_and_reject_malformed_rows_atomically() {
    assert_eq!(
        run(r#"
 let flags:u64=3|(32769<<8)|(1<<24);
 let copy:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,3,0);
 if copy.code!=0{return 1001;}
 let bad_flags:OwnerResult=bind_local(&s,&mut b,4,5,42,0,0,1,7,flags|(1<<40));
 if bad_flags.code!=1||length(&b)!=11{return 1002;}
 let borrowed:OwnerResult=bind_local(&s,&mut b,4,5,42,1,0,1,7,flags);
 if borrowed.code!=4||length(&b)!=11{return 1003;}
 let init:OwnerResult=bind_local(&s,&mut b,4,5,42,0,1,1,7,flags);
 if init.code!=0||init.value!=1{return 1004;}
 let row:u64=init.value;
 let loan:OwnerResult=borrow_local(&mut b,row,2);
 if loan.code==0{return 1005;}
 let first:OwnerResult=use_product_field(&mut b,row,0);
 if first.code!=0||local_state(&b,row)!=1||local_field(&b,row,8)!=(flags|(1<<40)){return 1006;}
 let missing_task:OwnerResult=use_product_field(&mut b,row,0);
 if missing_task.code!=12{return 1007;}
 let incomplete:OwnerResult=no_live_owned(&b);if incomplete.code!=6{return 1008;}
 let whole:OwnerResult=use_value(&mut b,row);if whole.code==0{return 1009;}
 let partial:OwnerResult=snapshot(&b,&mut state);if partial.code!=0{return 1010;}
 let second:OwnerResult=use_product_field(&mut b,row,15);
 if second.code!=0||local_state(&b,row)!=1{return 1011;}
 let stamp:OwnerResult=use_product_field(&mut b,row,7);if stamp.code!=0{return 1012;}
 let clear:OwnerResult=no_live_owned(&b);if clear.code!=0{return 1013;}
 let mismatch:OwnerResult=join_snapshot(&b,&state,partial.value);if mismatch.code==0{return 1014;}
 let restore:OwnerResult=restore_snapshot(&mut b,&state,partial.value);
 if restore.code!=0||local_state(&b,row)!=1||local_field(&b,row,8)!=(flags|(1<<40)){return 1015;}
 let exact:OwnerResult=join_snapshot(&b,&state,partial.value);if exact.code!=0{return 1016;}
 let again:OwnerResult=use_product_field(&mut b,row,15);if again.code!=0{return 1017;}
 let fully_moved:u64=flags|(32769<<40);
 if local_field(&b,row,8)!=fully_moved{return 1018;}
 // Corrupt the second row in controlled private storage. Also change the
 // first row's physical index in the saved frame: a restore that mutates
 // rows before validating the entire snapshot would overwrite live index 3.
 let base:u64=partial.value+1+11;
 if !set_test_word(&mut state,partial.value+1+7,88){return 1019;}
 let mut case:u64=0;
 while case<8{
   let mut f:u64=flags|(1<<40);let mut st:u64=1;let mut mode:u64=0;
   if case==0{f=f|(1<<25);}
   if case==1{f=f|(1<<41);}
   if case==2{f=f|(1<<56);}
   if case==3{st=2;}
   if case==4{st=3;}
   if case==5{st=4;}
   if case==6{mode=1;}
   if case==7{mode=2;}
   if !set_test_word(&mut state,base,st)||!set_test_word(&mut state,base+4,mode)||!set_test_word(&mut state,base+8,f){return 1020;}
   let refused:OwnerResult=restore_snapshot(&mut b,&state,partial.value);
   if refused.code!=9||local_index(&b,copy.value)!=3||local_state(&b,row)!=1||local_mode(&b,row)!=0||local_field(&b,row,8)!=fully_moved{return 1021;}
   case=case+1;
 }
 if !set_test_word(&mut state,partial.value+1+7,3)||!set_test_word(&mut state,base,1)||!set_test_word(&mut state,base+4,0)||!set_test_word(&mut state,base+8,flags|(1<<40)){return 1022;}
 let valid:OwnerResult=restore_snapshot(&mut b,&state,partial.value);if valid.code!=0{return 1023;}
 let last:OwnerResult=use_product_field(&mut b,row,15);if last.code!=0{return 1024;}
 let leave:OwnerResult=leave_scope(&mut b,1);if leave.code!=0{return 1025;}
 "#),
        0
    );
}

#[test]
fn type_only_pattern_probe_shadowing_has_no_physical_value_or_owner() {
    assert_eq!(
        run(r#"
let outer:OwnerResult=bind_local(&s,&mut b,0,1,1,0,0,1,7,0);
if outer.code!=0{return 1;}
let d:u64=probe_depth(&b);
let inner:OwnerResult=bind_probe(&s,&mut b,2,3,2,d);
if inner.code!=0||find_local(&s,&b,0,1)!=inner.value{return 2;}
if local_type(&b,inner.value)!=2||local_live(&b,inner.value)!=0||local_index(&b,inner.value)!=18446744073709551615{return 3;}
if use_value(&mut b,inner.value).code==0||snapshot(&b,&mut state).code==0||no_live_owned(&b).code==0{return 4;}
let dup:OwnerResult=bind_probe(&s,&mut b,0,1,1,d);if dup.code==0{return 5;}
let d2:u64=probe_depth(&b);let nested:OwnerResult=bind_probe(&s,&mut b,0,1,1,d2);
if nested.code!=0||find_local(&s,&b,2,3)!=nested.value{return 6;}
if end_probe(&mut b,d2).code!=0||find_local(&s,&b,0,1)!=inner.value{return 7;}
if end_probe(&mut b,d).code!=0||find_local(&s,&b,0,1)!=outer.value||local_index(&b,outer.value)!=7{return 8;}
if snapshot(&b,&mut state).code!=0||no_live_owned(&b).code!=0{return 9;}
return 42;
"#),
        42
    );
}


#[test]
fn packed_field_restoration_clears_only_exact_moved_bit_and_preserves_snapshot(){
 assert_eq!(run(r#"
 let flags:u64=3|(32769<<8)|(1<<24);
 let readonly:OwnerResult=bind_local(&s,&mut b,0,1,42,0,0,1,3,flags);
 if readonly.code!=0||use_product_field(&mut b,readonly.value,0).code!=0{return 1097;}
 if restore_product_field(&mut b,readonly.value,0).code!=5{return 1098;}
 if use_product_field(&mut b,readonly.value,15).code!=0{return 1099;}
 let init:OwnerResult=bind_local(&s,&mut b,4,5,42,0,1,1,7,flags);
 if init.code!=0{return 1100;}
 let row:u64=init.value;
 if can_restore_product_field(&b,row,0).code==0{return 1101;}
 if restore_product_field(&mut b,row,0).code==0||local_field(&b,row,8)!=flags{return 1102;}
 if use_product_field(&mut b,row,0).code!=0||use_product_field(&mut b,row,15).code!=0{return 1103;}
 let partial:OwnerResult=snapshot(&b,&mut state);if partial.code!=0{return 1104;}
 if restore_product_field(&mut b,row,0).code!=0||local_field(&b,row,8)!=(flags|(32768<<40)){return 1105;}
 if restore_product_field(&mut b,row,0).code==0||restore_product_field(&mut b,row,7).code==0{return 1106;}
 if local_field(&b,row,8)!=(flags|(32768<<40))||use_value(&mut b,row).code==0{return 1107;}
 if join_snapshot(&b,&state,partial.value).code==0{return 1108;}
 if restore_snapshot(&mut b,&state,partial.value).code!=0||local_field(&b,row,8)!=(flags|(32769<<40)){return 1109;}
 if restore_product_field(&mut b,row,15).code!=0||local_field(&b,row,8)!=(flags|(1<<40)){return 1110;}
 if restore_product_field(&mut b,row,0).code!=0||local_field(&b,row,8)!=flags{return 1111;}
 if use_value(&mut b,row).code!=0||restore_product_field(&mut b,row,0).code==0{return 1112;}
 if local_field(&b,row,8)!=flags||local_state(&b,row)!=2{return 1113;}
 "#),0);
}
