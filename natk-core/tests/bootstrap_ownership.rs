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
use bootstrap::ownership::OwnerResult;
use bootstrap::ownership::bind_local;
use bootstrap::ownership::find_local;
use bootstrap::ownership::local_type;
use bootstrap::ownership::local_mode;
use bootstrap::ownership::local_index;
use bootstrap::ownership::local_mutable;
use bootstrap::ownership::local_depth;
use bootstrap::ownership::local_live;
use bootstrap::ownership::local_state;
use bootstrap::ownership::local_noncopy;
use bootstrap::ownership::use_value;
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
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::ownership",
        source: include_str!("../../bootstrap/ownership.nk"),
    });
    let art = compile_with_modules(&DRIVER.replace("QUERY", query), &registry).unwrap();
    match execute_with_input_and_storage(&art, 100_000_000, b"a a b c d".to_vec(), 512).unwrap() {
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
