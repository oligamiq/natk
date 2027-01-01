// Exercise actual Natk-authored Native compiler source proofs in both profiles.
// Status119 means valid *bounded* relation proof but no public physical ABI.
// Rejections must not publish an artifact. No Rust fallback in this test.
import fs from 'node:fs/promises';
import assert from 'node:assert/strict';
import {createBacking} from '../playground/host.mjs';
const [path]=process.argv.slice(2);
if(!path)throw Error('usage: node tools/test_native_region_signatures.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(path));
const frame=(name,src)=>Buffer.from(name+'\n'+Buffer.byteLength(src)+'\n'+src+'\n@\n');
const nominal='struct Counter{value:u64}struct Other{value:u64}';
const choose="fn choose<'r>(a:Counter @ id<'r>,b:Counter @ id<'r>,left:bool)->Counter @ id<'r>{if left{return a;}else{return b;}}";
const cases=[
 ['named',nominal+choose,119,'choose'],
 ['elided',nominal+'fn same(x:Counter @ id)->Counter @ id{return x;}',119,'same'],
 ['unique repeated input',nominal+"fn same<'a>(x:Counter @ id<'a>,y:Counter @ id<'a>)->Counter @ id{return y;}",119,'same'],
 ['generic declaration', "fn same<T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}",119,'same'],
 ['forward call',nominal+"fn caller<'a>(x:Counter @ id<'a>,y:Counter @ id<'a>,flag:bool)->Counter @ id<'a>{let alias=choose(x,y,flag);return alias;}"+choose,119,'caller'],
 ['same actual independently repeated',nominal+'fn caller(x:Counter @ id)->Counter @ id{return choose(x,x,true);}'+choose,119,'caller'],
 ['nested control',nominal+"fn caller<'a>(x:Counter @ id<'a>,flag:bool)->Counter @ id<'a>{if flag{let v=x;return v;}else if false{return x;}return x;}",119,'caller'],
 ['tail',nominal+'fn same(x:Counter @ id)->Counter @ id{x}',119,'same'],
 ['distinct named returned',nominal+"fn same<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>)->Counter @ id<'b>{return y;}",119,'same'],
 ['duplicate binder',nominal+"fn bad<'a,'a>(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}",120,"'a"],
 ['undeclared input',nominal+"fn bad(x:Counter @ id<'a>)->Counter @ id{return x;}",121,"'a"],
 ['undeclared output',nominal+"fn bad<'a>(x:Counter @ id<'a>)->Counter @ id<'b>{return x;}",121,"'b"],
 ['ambiguous output',nominal+'fn bad(a:Counter @ id,b:Counter @ id)->Counter @ id{return a;}',123,'Counter @ id'],
 ['return-only',nominal+"fn bad<'a,'b>(a:Counter @ id<'a>)->Counter @ id<'b>{return a;}",124,"Counter @ id<'b>"],
 ['unknown logical','fn bad(x:Missing @ id)->Missing @ id{return x;}',125,'Missing'],
 ['duplicate type binder',"fn bad<T,T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}",125,'T'],
 ['abstract not nominal',"struct T{value:u64}fn keep(x:T @ id)->T @ id{return x;}fn bad<T,'a>(x:T @ id<'a>)->T @ id<'a>{return keep(x);}",127,'x'],
 ['wrong return region',nominal+"fn bad<'a,'b>(a:Counter @ id<'a>,b:Counter @ id<'b>)->Counter @ id<'a>{return b;}",126,'b'],
 ['wrong return type',nominal+"fn bad<'a>(a:Counter @ id<'a>,b:Other @ id<'a>)->Counter @ id<'a>{return b;}",126,'b'],
 ['wrong call region',nominal+"fn bad<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>)->Counter @ id<'a>{return choose(x,y,true);}"+choose,127,'y'],
 ['wrong call logical',nominal+"fn bad<'a>(x:Counter @ id<'a>,y:Other @ id<'a>)->Counter @ id<'a>{return choose(x,y,true);}"+choose,127,'y'],
 ['wrong branch',nominal+"fn bad<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>,flag:bool)->Counter @ id<'a>{if flag{return x;}return y;}",126,'y'],
 ['missing return',nominal+'fn bad(x:Counter @ id,flag:bool)->Counter @ id{if flag{return x;}}',128,'{if flag{return x;}}'],
 ['condition not bool',nominal+'fn bad(x:Counter @ id)->Counter @ id{if x{return x;}return x;}',129,'x'],
 ['shadowed callee',nominal+'fn bad(x:Counter @ id)->Counter @ id{let choose=x;return choose(x,x,true);}'+choose,127,'choose'],
 ['mutable alias',nominal+'fn bad(x:Counter @ id)->Counter @ id{let mut local=x;return local;}',129,'let mut local=x;'],
 ['escaped alias',nominal+'fn bad(x:Counter @ id)->Counter @ id{if true{let alias=x;}return alias;}',129,'alias'],
 ['unapproved field access',nominal+'fn bad(x:Counter @ id)->Counter @ id{return x.value;}',129,'x.value'],
 ['no new host ABI','extern fn bad(x:Counter @ id)->u64;',112,'@'],
 ['no new token grammar','fn bad(x:u64)->u64{return x @ token;}',112,'@'],
];
const modules=[
 ['sample',"pub struct Counter{value:u64}pub fn keep<'a>(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}"],
 ['other','pub struct Counter{value:u64}'],
];
const imports='use sample::Counter as C;use sample::keep;use other::Counter as D;';
cases.push(
 ['linked same nominal',imports+"fn forward<'a>(x:C @ id<'a>)->C @ id<'a>{return keep(x);}",119,'forward',modules],
 ['linked distinct nominal',imports+"fn forward<'a>(x:D @ id<'a>)->C @ id<'a>{return keep(x);}",127,'x',modules],
);
// A, first bounded nominal slice: logical brand only; no physical authority.
const manager="struct Store<'a>{size:u64}struct Node{value:u64}struct List<'a>{nodes:Store<'a>,head:Node @ id<'a>,tail:Node @ id<'a>}";
cases.push(
 ['manager nominal forward',manager+"fn keep<'a>(x:List<'a>)->List<'a>{return x;}",119,'Store'],
 ['unused region manager',manager,119,'Store'],
 ['manager wrong field region',"struct Store<'a>{size:u64}struct List<'a>{nodes:Store<'b>}",121,"'b"],
 ['manager duplicate region',"struct Store<'a,'a>{size:u64}",120,"'a"],
 ['manager mixed parameters deferred',"struct Store<T,'a>{size:u64}",125,'Store'],
 ['manager duplicate field',"struct Store<'a>{size:u64,size:u64}",125,'size'],
 ['aggregate missing region',"struct Node{value:u64}struct List<'a>{head:Node @ id}",125,'Node @ id'],
 ['aggregate unbound region',"struct Store<'a>{size:u64}struct List{nodes:Store<'a>}",121,"'a"],
 ['manager call mismatch',manager+"fn keep<'a>(x:Store<'a>,y:Node @ id<'a>)->Node @ id<'a>{return y;}fn bad<'a,'b>(x:Store<'a>,y:Node @ id<'b>)->Node @ id<'b>{return keep(x,y);}",127,'y'],
 ['manager return mismatch',manager+"fn bad<'a,'b>(x:List<'a>,y:List<'b>)->List<'a>{return y;}",126,'y'],
 ['manager return-only',"struct Store<'a>{size:u64}fn bad<'a,'b>(x:Store<'a>)->Store<'b>{return x;}",124,"Store<'b>"],
 ['ordinary nominal wrong region kind',"struct Store{size:u64}fn bad<'a>(x:Store<'a>)->Store<'a>{return x;}",125,"Store<'a>"],
);
const managerModules=[['left',"pub struct Store<'a>{size:u64}"],['right',"pub struct Store<'a>{size:u64}"]];
const managerImports="use left::Store as A;use right::Store as B;fn keep<'a>(x:A<'a>)->A<'a>{return x;}";
cases.push(
 ['linked nominal region',managerImports+"fn forward<'a>(x:A<'a>)->A<'a>{return keep(x);}",119,'keep',managerModules],
 ['distinct nominal region',managerImports+"fn forward<'a>(x:B<'a>)->A<'a>{return keep(x);}",127,'x',managerModules],
);
// A2: recursive field types, never flatten compound function facts.
const nested="enum Option<T>{None,Some(T)}struct Node{value:u64}";
const nestedList="struct Store<'a>{size:u64}struct List<'a>{nodes:Store<'a>,head:Option<Node @ id<'a>>,tail:Option<(Node @ id<'a>,Option<Store<'a>>)>}";
cases.push(
 ['nested fields',nested+nestedList+"fn keep<'a>(x:List<'a>)->List<'a>{return x;}",119,'Store'],
 ['nested undeclared region',nested+"struct List<'a>{head:Option<Node @ id<'b>>}",121,"'b"],
 ['nested elided region',nested+"struct List<'a>{head:Option<Node @ id>}",125,"Node @ id"],
 ['nested generic wrong arity',nested+"struct List<'a>{head:Option<Node @ id<'a>,u64>}",125,"Option<Node @ id<'a>,u64>"],
 ['nested nongeneric wrong arity',nested+"struct List<'a>{head:Node<Node @ id<'a>>}",125,"Node<Node @ id<'a>>"],
 ['nested wrong kind',nested+"struct List<'a>{head:Option<'a>}",125,"Option<'a>"],
 ['nested distinct tuple leaf',nested+"struct List<'a>{head:Option<(Node @ id<'a>,Node @ id<'b>)>}",121,"'b"],
 ['nested unbound field',nested+"struct Bare{head:Option<Node @ id<'a>>}",121,"'a"],
 ['nested compound forwarded',nested+"fn keep<'a>(x:Option<Node @ id<'a>>)->Option<Node @ id<'a>>{return x;}",119,'keep'],
);
const nestedModules=[['left','pub enum Option<T>{None,Some(T)}'],['right','pub enum Option<T,U>{None,Some((T,U))}']];
const nestedImports='use left::Option as A;use right::Option as B;struct Node{value:u64}';
cases.push(
 ['nested linked generic arity',nestedImports+"struct List<'a>{head:A<Node @ id<'a>>}",119,'List',nestedModules],
 ['nested linked generic wrong arity',nestedImports+"struct List<'a>{head:B<Node @ id<'a>>}",125,"B<Node @ id<'a>>",nestedModules],
);
// A3: exact distinct leaves, recursive call mappings, and output proof.
const compound=nested+'enum Other<T>{None,Some(T)}';
const keepCompound="fn keep<'a,'b>(x:(Option<Node @ id<'a>>,Node @ id<'b>))->(Option<Node @ id<'a>>,Node @ id<'b>){return x;}";
const repeatCompound="fn repeat<'a>(x:(Option<Node @ id<'a>>,Node @ id<'a>))->(Option<Node @ id<'a>>,Node @ id<'a>){return x;}";
cases.push(
 ['compound forward',compound+keepCompound+"fn forward<'x,'y>(x:(Option<Node @ id<'x>>,Node @ id<'y>))->(Option<Node @ id<'x>>,Node @ id<'y>){let alias=keep(x);return alias;}",119,'keep'],
 ['compound elision',compound+"fn keep<'a>(x:(Option<Node @ id<'a>>,Node @ id<'a>))->(Option<Node @ id>,Node @ id){return x;}",119,'keep'],
 ['compound two formal same actual',compound+keepCompound+"fn forward<'x>(x:(Option<Node @ id<'x>>,Node @ id<'x>))->(Option<Node @ id<'x>>,Node @ id<'x>){return keep(x);}",119,'keep'],
 ['compound swapped result',compound+keepCompound+"fn bad<'x,'y>(x:(Option<Node @ id<'x>>,Node @ id<'y>))->(Option<Node @ id<'y>>,Node @ id<'x>){return keep(x);}",126,'keep(x)'],
 ['compound repeated formal mismatch',compound+repeatCompound+"fn bad<'x,'y>(x:(Option<Node @ id<'x>>,Node @ id<'y>))->(Option<Node @ id<'x>>,Node @ id<'y>){return repeat(x);}",127,'x'],
 ['compound output ambiguity',compound+"fn bad<'a,'b>(x:(Option<Node @ id<'a>>,Node @ id<'b>))->(Option<Node @ id>,Node @ id<'b>){return x;}",123,"Node @ id"],
 ['compound return-only',compound+"fn bad<'a,'b>(x:Option<Node @ id<'a>>)->Option<Node @ id<'b>>{return x;}",124,"Node @ id<'b>"],
 ['compound undeclared nested',compound+"fn bad<'a>(x:Option<Node @ id<'b>>)->Option<Node @ id<'a>>{return x;}",121,"'b"],
 ['compound distinct nominal',compound+"fn bad<'a>(x:Option<Node @ id<'a>>)->Other<Node @ id<'a>>{return x;}",126,'x'],
 ['compound generic arity',compound+"fn bad<'a>(x:Option<Node @ id<'a>,u64>)->Option<Node @ id<'a>>{return x;}",125,"Option<Node @ id<'a>,u64>"],
 ['compound tuple is not nominal',compound+"fn bad<'a>(x:Option<Node @ id<'a>>)->(Node @ id<'a>,u64){return x;}",126,'x'],
 ['compound owner leaf deferred',compound+"fn bad<'a>(x:(Node @ id<'a>,Node))->(Node @ id<'a>,Node){return x;}",125,'Node'],
);
const pickCompound="fn pick<'a,'b>(x:Option<Node @ id<'a>>,y:Option<Node @ id<'b>>)->Option<Node @ id<'b>>{return y;}";
const repeatAcross="fn repeat<'a>(x:Option<Node @ id<'a>>,y:(Node @ id<'a>,u64))->Option<Node @ id<'a>>{return x;}";
const compoundModules=[['left',"pub enum Option<T>{None,Some(T)}pub struct Node{value:u64}pub fn keep<'a>(x:Option<Node @ id<'a>>)->Option<Node @ id<'a>>{return x;}"],['right','pub enum Option<T>{None,Some(T)}pub struct Node{value:u64}']];
const compoundImports='use left::Option as A;use right::Option as B;use left::Node as N;use right::Node as M;use left::keep;';
cases.push(
 ['compound nested call mapping',nested+pickCompound+"fn caller<'x,'y>(x:Option<Node @ id<'x>>,y:Option<Node @ id<'y>>)->Option<Node @ id<'x>>{let v=pick(x,pick(y,x));if true{return v;}return pick(y,v);}",119,'pick'],
 ['compound nested call wrong output',nested+pickCompound+"fn caller<'x,'y>(x:Option<Node @ id<'x>>,y:Option<Node @ id<'y>>)->Option<Node @ id<'y>>{return pick(x,pick(y,x));}",126,'pick(x,pick(y,x))'],
 ['compound repeat across arguments',nested+repeatAcross+"fn bad<'a,'b>(x:Option<Node @ id<'a>>,y:(Node @ id<'b>,u64))->Option<Node @ id<'a>>{return repeat(x,y);}",127,'y'],
 ['compound linked exact nominal',compoundImports+"fn forward<'a>(x:A<N @ id<'a>>)->A<N @ id<'a>>{return keep(x);}",119,'forward',compoundModules],
 ['compound linked different container',compoundImports+"fn bad<'a>(x:B<N @ id<'a>>)->A<N @ id<'a>>{return keep(x);}",127,'x',compoundModules],
 ['compound linked different leaf',compoundImports+"fn bad<'a>(x:A<M @ id<'a>>)->A<N @ id<'a>>{return keep(x);}",127,'x',compoundModules],
);
const deepSignature='Option<'.repeat(65)+"u64 @ id<'a>"+'>'.repeat(65);
cases.push(['compound signature depth',nested+"fn keep<'a>(x:"+deepSignature+")->u64 @ id<'a>{return x;}",125,"u64 @ id<'a>"]);
const existentialTypes="struct Arena<'a>{size:u64}struct Ordinary{size:u64}";
cases.push(
 ['existential return requires witness',existentialTypes+"fn new_arena()->exists<'r> Arena<'r>{return 0;}",122,"exists<'r>"],
 ['existential packing unproved',existentialTypes+"fn pack<'a>(x:Arena<'a>)->exists<'r> Arena<'r>{return x;}",122,"exists<'r>"],
 ['existential capture',existentialTypes+"fn bad<'a>(x:Arena<'a>)->exists<'a> Arena<'a>{return x;}",120,"'a"],
 ['existential duplicate',existentialTypes+"fn bad()->exists<'a,'a> Arena<'a>{return 0;}",120,"'a"],
 ['existential unused',existentialTypes+"fn bad()->exists<'a> u64{return 0;}",125,"'a"],
 ['existential unknown result',existentialTypes+"fn bad()->exists<'a> Arena<'b>{return 0;}",121,"'b"],
 ['existential input leakage',existentialTypes+"fn bad(x:Arena<'a>)->exists<'a> Arena<'a>{return x;}",121,"'a"],
 ['existential wrong nominal',existentialTypes+"fn bad()->exists<'a> Ordinary<'a>{return 0;}",125,"Ordinary<'a>"],
 ['universal output-only still rejected',existentialTypes+"fn bad<'r>()->exists<'a> (Arena<'a>,Arena<'r>){return 0;}",124,"Arena<'r>"],
 ['existential no input elision',existentialTypes+"fn bad()->exists<'a> (Arena<'a>,u64 @ id){return 0;}",123,"u64 @ id"],
 ['separate binder kinds',existentialTypes+"fn generic<a>()->exists<'a> Arena<'a>{return 0;}",122,"exists<'a>"],
 ['contextual exists nominal',"struct exists<'a>{size:u64}fn keep<'a>(x:exists<'a>)->exists<'a>{return x;}",119,'exists'],
);
const existentialNested="enum Option<T>{None,Some(T)}struct Arena<'a>{size:u64}struct Node{value:u64}";
const existentialModules=[['left',"pub struct Arena<'r>{size:u64}"],['right',"pub struct Arena{size:u64}"]];
const existentialImports='use left::Arena as A;use right::Arena as B;';
cases.push(
 ['existential two hidden nested',existentialNested+"fn new_pair()->exists<'x,'y> (Option<Arena<'x>>,Arena<'y>,Option<Node @ id<'x>>){return 0;}",122,"exists<'x,'y>"],
 ['existential unused second',existentialNested+"fn bad()->exists<'x,'y> (Arena<'x>,Node @ id<'x>){return 0;}",125,"'y"],
 ['existential imported exact region kind',existentialImports+"fn make()->exists<'r> A<'r>{return 0;}",122,"exists<'r>",existentialModules],
 ['existential imported wrong region kind',existentialImports+"fn make()->exists<'r> B<'r>{return 0;}",125,"B<'r>",existentialModules],
);
const typedSource=await fs.readFile(new URL('../library/alloc/typed.nk',import.meta.url),'utf8');
const typedModules=[['alloc::typed',typedSource]];
const ownerImports='use alloc::typed::Memory;use alloc::typed::open;';
cases.push(['existential canonical Open source witness',ownerImports+"struct Arena<'a>{raw:Memory}fn new_arena(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}",119,'Arena',typedModules]);
const aliasImports='use alloc::typed::Memory as Domain;use alloc::typed::open as start;use alloc::typed::close;use alloc::typed::reserve;';
const ownerType="struct Boxed<'a>{owner:Domain,size:u64}";
for (const body of ["return Boxed{size:budget,owner:start( budget, )};","let d=start(budget);return Boxed{owner:d,size:1};","Boxed{owner:start(budget),size:budget}","let d=start(budget);Boxed{owner:d,size:budget}"]) {
 cases.push(['existential alias/init '+body,aliasImports+ownerType+"fn make(budget:u64)->exists<'a> Boxed<'a>{"+body+"}",119,'Boxed',typedModules]);
}
for (const body of [
 "return Boxed{owner:0,size:budget};","return Boxed{owner:start(true),size:budget};","return Boxed{owner:start(budget),size:true};",
 "return Boxed{owner:start(budget),owner:start(budget)};","return Boxed{owner:start(budget)};","return Boxed{other:start(budget),size:budget};",
 "let d=start(budget);return Boxed{owner:start(budget),size:budget};","let d=start(budget);let copy=d;return Boxed{owner:copy,size:budget};",
 "let d=start(budget);close(d);return Boxed{owner:d,size:budget};","return Boxed{owner:close(start(budget)),size:budget};",
 "return Boxed{owner:reserve(start(budget)),size:budget};","if true{return Boxed{owner:start(budget),size:budget};}return Boxed{owner:start(budget),size:budget};"
]) {
 cases.push(['existential rejected '+body,aliasImports+ownerType+"fn make(budget:u64)->exists<'a> Boxed<'a>{"+body+"}",122,"exists<'a>",typedModules]);
}
cases.push(
 ['existential duplicated root',aliasImports+"struct Pair<'a>{left:Domain,right:Domain}fn make()->exists<'a> Pair<'a>{let d=start(1);return Pair{left:d,right:d};}",122,"exists<'a>",typedModules],
 ['existential independent second root',aliasImports+"struct Pair<'a>{left:Domain,right:Domain}fn make()->exists<'a> Pair<'a>{return Pair{left:start(1),right:start(2)};}",122,"exists<'a>",typedModules],
 ['existential lexical shadow',aliasImports+ownerType+"fn make(start:u64)->exists<'a> Boxed<'a>{return Boxed{owner:start(1),size:1};}",122,"exists<'a>",typedModules],
 ['existential fake role','use fake::Memory;use fake::open;struct Arena<\'a>{raw:Memory}fn make()->exists<\'a> Arena<\'a>{return Arena{raw:open(1)};}',122,"exists<'a>",[['fake','pub resource Memory;#[host(typed_domain_open)] pub extern fn open(budget:u64)->Memory;']]],
 ['existential wrong linked resource',"use alloc::typed::open;use other::Memory;struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}",122,"exists<'a>",[...typedModules,['other','pub resource Memory;']]],
 ['existential spoof canonical path',ownerImports+"struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}",114,'alloc::typed',[['alloc::typed','pub resource Memory;#[host(typed_domain_open)] pub extern fn open(budget:u64)->Memory;']]],
 ['existential wrong returned nominal',aliasImports+ownerType+"struct Other<'a>{owner:Domain,size:u64}fn make()->exists<'a> Boxed<'a>{return Other{owner:start(1),size:1};}",122,"exists<'a>",typedModules],
 ['existential package not ordinary callable',aliasImports+ownerType+"fn make()->exists<'a> Boxed<'a>{return Boxed{owner:start(1),size:1};}fn caller<'a>(x:Boxed<'a>)->Boxed<'a>{return make();}",127,"make",typedModules],
 ['ordinary canonical typed remains private','use alloc::typed::open;',114,'alloc::typed',typedModules],
);
const producer=ownerImports+"pub struct Arena<'a>{raw:Memory}pub fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}";
const producerModules=[...typedModules,['maker',producer]];
cases.push(
 ['imported-only owner admission denied','use maker::make;',114,'alloc::typed',producerModules],
 ['imported owner with explicit root region context',"use maker::Arena;use maker::make;fn keep<'a>(x:Arena<'a>)->Arena<'a>{return x;}",119,'keep',producerModules],
);
const repackType="struct Arena<'a>{raw:Memory}";
const maker="fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}";
const forward="fn forward(budget:u64)->exists<'b> Arena<'b>{let arena=make(budget);let moved=arena;return moved;}";
cases.push(['existential repack owner moves',ownerImports+repackType+maker+forward,119,'Arena',typedModules]);
for(const body of ["return make(budget);","make(budget)","let a=make(budget);return a;","let a=make(budget);let b=a;let c=b;c","let a=make(budget);let b=a;return b;"]){
 const w="fn forward(budget:u64)->exists<'r> Arena<'r>{"+body+"}";
 cases.push(['repack '+body,ownerImports+repackType+maker+w,119,'Arena',typedModules]);
 cases.push(['forward declaration repack '+body,ownerImports+repackType+w+maker,119,'Arena',typedModules]);
}
for(const body of [
 "let a=make(budget);let b=a;return a;","let a=make(budget);let b=make(budget);return b;","let a=make(budget);return make(budget);","let a=make(budget);return 0;",
 "let a=make(budget);let a=a;return a;","let budget=make(budget);return budget;","let mut a=make(budget);return a;",
 "let a=make(budget);if true{return a;}return a;","let a=make(budget);while true{return a;}return a;",
 "return make(true);","return make();","return make(budget,budget);","let make=make(budget);return make(budget);","return forward(budget);"
]){
 cases.push(['repack reject '+body,ownerImports+repackType+maker+"fn forward(budget:u64)->exists<'r> Arena<'r>{"+body+"}",122,"exists<'r>",typedModules]);
}
cases.push(
 ['repack mutual cycle',ownerImports+repackType+"fn first()->exists<'r> Arena<'r>{return second();}fn second()->exists<'r> Arena<'r>{return first();}",122,"exists<'r>",typedModules],
 ['repack wrong nominal',ownerImports+repackType+maker+"struct Other<'a>{raw:Memory}fn wrong()->exists<'r> Other<'r>{return make(1);}",122,"exists<'r>",typedModules],
 ['repack fake producer',ownerImports+repackType+"fn fake(budget:u64)->exists<'r> Arena<'r>{return Arena{raw:budget};}fn forward()->exists<'r> Arena<'r>{return fake(1);}",122,"exists<'r>",typedModules],
 ['repack scalar shadow',ownerImports+repackType+maker+"fn forward(make:u64)->exists<'r> Arena<'r>{return make(1);}",122,"exists<'r>",typedModules],
);
const linkedMaker=ownerImports+"pub struct Arena<'a>{raw:Memory}pub fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}";
const linkedEntries=[...typedModules,['left',linkedMaker],['right',linkedMaker]];
const linkedImports="use left::Arena as A;use left::make as create;use right::make as other;";
cases.push(
 ['linked owner repack',linkedImports+"fn forward()->exists<'r> A<'r>{let a=create(1);let b=a;return b;}",119,'forward',linkedEntries],
 ['linked owner wrong nominal repack',linkedImports+"fn forward()->exists<'r> A<'r>{return other(1);}",122,"exists<'r>",linkedEntries],
);
const baseMaker="fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}";
for(const depth of [32,33]){
 let src=ownerImports+repackType;
 for(let i=0;i<depth;i++)src+="fn f"+i+"()->exists<'r> Arena<'r>{return "+(i+1==depth?'make':'f'+(i+1))+"();}";
 src+=baseMaker;
 cases.push(['repack bounded depth '+depth,src,depth==32?119:122,depth==32?'Arena':"exists<'r>",typedModules]);
}
for(const count of [63,64]){
 let body="let a0=make();";for(let i=1;i<count;i++)body+="let a"+i+"=a"+(i-1)+";";body+="return a"+(count-1)+";";
 cases.push(['repack bounded statement '+count,ownerImports+repackType+baseMaker+"fn forward()->exists<'r> Arena<'r>{"+body+"}",count==63?119:122,count==63?'Arena':"exists<'r>",typedModules]);
}
const ordinaryMaker="use alloc::typed::Memory;use alloc::typed::open;pub struct Arena<'a>{pub raw:Memory}pub fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}";
const ordinaryClose="use alloc::typed::Memory;use alloc::typed::close;use alloc::typed::Closing;fn finish(m:Memory)->u64{match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}}";
const ordinaryMain="fn main()->u64{let arena=make(4);match close(arena.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}}";
const ordinaryPrefix=ordinaryClose+ordinaryMaker.replace("use alloc::typed::Memory;","");
const ordinaryImported=[...typedModules,['maker',ordinaryMaker]];
const ordinaryCases=[
 ['ordinary imported disposition','use maker::make;'+ordinaryClose+ordinaryMain,119,'Arena',ordinaryImported],
 ['ordinary direct disposition',ordinaryPrefix+ordinaryMain,119,'Arena',typedModules],
 ['ordinary moved disposition',ordinaryPrefix+ordinaryMain.replace("match close(arena.raw)","let moved=arena;match close(moved.raw)"),119,'Arena',typedModules],
 ['ordinary dropped owner',ordinaryPrefix+"fn main()->u64{let arena=make(4);return 42;}",122,'main',typedModules],
 ['ordinary imported alias disposition',"use maker::make as acquire;use alloc::typed::Memory as Domain;use alloc::typed::close as dispose;use alloc::typed::Closing as End;fn settle(m:Domain)->u64{match dispose(m){End::Closed=>{return 0;},End::Busy(m)=>{return settle(m);},}}fn main()->u64{let a=acquire(4);let b=a;match dispose(b.raw){End::Closed=>{return 42;},End::Busy(m)=>{return settle(m);},}}",119,'Arena',ordinaryImported],
];
for(const [name,src,extra=''] of [
 ['moved',ordinaryMain.replace("match close(arena.raw)","let moved=arena;match close(arena.raw)")],
 ['duplicate',ordinaryMain.replace("match close(arena.raw)","let moved=arena;let twice=arena;match close(moved.raw)")],
 ['second root',ordinaryMain.replace("match close(arena.raw)","let second=make(4);match close(arena.raw)")],
 ['wrong field',ordinaryMain.replace("arena.raw","arena.missing")],
 ['wrong role',ordinaryMain.replace("close(arena.raw)","fake(arena.raw)"),"fn fake(m:Memory)->Closing{return Closing::Busy(m);}"],
 ['close twice',ordinaryMain.replace("match close(arena.raw)","let first=close(arena.raw);match close(arena.raw)")],
 ['busy discard',ordinaryMain.replace("return finish(m);","return 0;")],
 ['busy wrong arg',ordinaryMain.replace("finish(m)","finish(arena.raw)")],
 ['wrong enum',ordinaryMain.replace("Closing::","Other::"),"enum Other{Closed,Busy(Memory)}"],
 ['closed scalar',ordinaryMain.replace("return 42;","return true;")],
 ['branch',ordinaryMain.replace("match close(arena.raw)","if true{return 42;}match close(arena.raw)")],
 ['unproved slot',ordinaryMain.replace("match close(arena.raw)","let pending=reserve(arena.raw);match close(arena.raw)"),"use alloc::typed::reserve;"],
 ['nested dropped',"fn main()->u64{if true{let arena=make(4);}return 42;}"],
 ['nested argument',"fn main()->u64{return finish(make(4));}"],
]){
 ordinaryCases.push(['ordinary reject '+name,ordinaryPrefix+extra+src,122,'main',typedModules]);
}
ordinaryCases.push(
 ['ordinary spoof Close role','use spoof::close as fake_close;'+ordinaryPrefix+ordinaryMain.replace("close(arena.raw)","fake_close(arena.raw)"),122,'main',[...typedModules,['spoof','use alloc::typed::Memory;use alloc::typed::Closing;#[host(typed_domain_close)] pub extern fn close(m:Memory)->Closing;']]],
 ['ordinary unproved Busy helper',ordinaryPrefix.replace("return finish(m);","return 0;")+ordinaryMain,122,'main',typedModules],
 ['ordinary imported private field','use maker::make;'+ordinaryClose+ordinaryMain,122,'main',[...typedModules,['maker',ordinaryMaker.replace('pub raw','raw')]]],
 ['ordinary nested package expression','use maker::make;fn main()->u64{let x=(make(1),42);return 42;}',122,'main',ordinaryImported],
);
for(const body of [
 "return 42;","let make=42;return make;","if true{let make=42;return make;}return 42;",
 "let make=42;let v=(make,1);return make;",
 "let value=Choice::Some(42);let x=match value{Choice::Some(make)=>make,Choice::None=>0};return x;",
]){
 ordinaryCases.push(['ordinary unused/shadowed import '+body,'use maker::make;enum Choice{None,Some(u64)}fn main()->u64{'+body+'}',114,'alloc::typed',ordinaryImported]);
}
const transfer="pub fn pass<'a>(a:Arena<'a>)->Arena<'a>{let b=a;return b;}";
const transferMain=ordinaryMain.replace("match close(arena.raw)","let next=pass(arena);match close(next.raw)");
ordinaryCases.push(
 ['linear owner transfer',ordinaryPrefix+transfer+transferMain,119,'Arena',typedModules],
 ['linear imported owner transfer','use maker::make;use maker::pass;'+ordinaryClose+transferMain,119,'Arena',[...typedModules,['maker',ordinaryMaker+transfer]]],
 ['linear moved owner',ordinaryPrefix+transfer+transferMain.replace('close(next.raw)','close(arena.raw)'),122,'main',typedModules],
 ['linear duplicate owner',ordinaryPrefix+transfer+transferMain.replace('match close(next.raw)','let again=pass(arena);match close(next.raw)'),122,'main',typedModules],
 ['linear dropped owner',ordinaryPrefix+transfer+"fn main()->u64{let arena=make(4);let next=pass(arena);return 42;}",122,'main',typedModules],
 ['linear transfer wrong imported nominal','use maker::make;use other::pass;'+ordinaryClose+transferMain,122,'main',[...typedModules,['maker',ordinaryMaker+transfer],['other',ordinaryMaker+transfer]]],
 ['linear transfer branch',ordinaryPrefix+transfer.replace('let b=a;return b;','if true{return a;}return a;')+transferMain,122,'main',typedModules],
 ['linear transfer trailing formal comma',ordinaryPrefix+transfer.replace("a:Arena<'a>)","a:Arena<'a>,)")+transferMain,119,'Arena',typedModules],
 ['linear transfer tail',ordinaryPrefix+transfer.replace('let b=a;return b;','let b=a;b')+transferMain,119,'Arena',typedModules],
 ['linear transfer duplicate return',ordinaryPrefix+transfer.replace('return b;','return a;')+transferMain,122,'main',typedModules],
);
const dispose="pub fn dispose<'a>(a:Arena<'a>)->u64{match close(a.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}}";
const disposeMain="fn main()->u64{let a=make(4);return dispose(a);}";
const disposeModule=ordinaryPrefix+dispose;
ordinaryCases.push(
 ['conditional disposal',disposeModule+disposeMain,119,'Arena',typedModules],
 ['conditional imported tail','use maker::make;use maker::dispose;fn main()->u64{let a=make(4);dispose(a)}',119,'Arena',[...typedModules,['maker',disposeModule]]],
 ['conditional same module private field','use maker::make;use maker::dispose;'+disposeMain,119,'Arena',[...typedModules,['maker',disposeModule.replace('pub raw','raw')]]],
 ['conditional foreign private field','use maker::make;use other::dispose;'+disposeMain,122,'main',[...typedModules,['maker',ordinaryMaker.replace('pub raw','raw')],['other','use maker::Arena;'+ordinaryClose+dispose]]],
 ['conditional wrong nominal','use maker::make;use other::dispose;fn main()->u64{let a=make(4);return dispose(a);}',122,'main',[...typedModules,['maker',disposeModule],['other',disposeModule]]],
 ['conditional after transfer',disposeModule+transfer+"fn main()->u64{let a=make(4);let b=pass(a);return dispose(b);}",119,'Arena',typedModules],
 ['conditional uninstantiated',disposeModule+mainForConditional(),122,'dispose',typedModules],
 ['conditional ordinary alias',disposeModule+disposeMain+"fn alias<'a>(a:Arena<'a>)->u64{return dispose(a);}",127,'dispose',typedModules],
);
function mainForConditional(){return 'fn main()->u64{return 42;}';}
for(const body of ["let a=make(4);let b=a;return dispose(a);","let a=make(4);let b=make(4);return dispose(a);","let a=make(4);return 42;","return dispose(42);","let a=make(4);let n=dispose(a);return n;"]){
 ordinaryCases.push(['conditional reject '+body,disposeModule+"fn main()->u64{"+body+"}",122,'main',typedModules]);
}
for(const bad of [dispose.replace("a.raw","a.missing"),dispose.replace("return finish(m);","return 0;"),dispose.replace("close(a.raw)","fake(a.raw)")]){
 ordinaryCases.push(['conditional invalid body '+bad,ordinaryPrefix+"fn fake(m:Memory)->Closing{return Closing::Busy(m);}"+bad+disposeMain,122,'main',typedModules]);
}
const main='fn main()->u64{return 42;}';
function run(marker,src,modules=[],addMain=true){
 const bundle=Buffer.concat([frame(marker,addMain?src+main:src),...modules.map(([n,s])=>frame(n,s))]);
 const host=createBacking(Uint8Array.from(bundle));
 const instance=new WebAssembly.Instance(compiler,host.imports);
 const packed=BigInt.asUintN(64,instance.exports._start()),result=host.finish();
 const start=Number((packed>>10n)&134217727n),end=Number(packed>>37n);
 return {code:Number(packed&1023n),span:bundle.subarray(start,end).toString(),wasm:result.wasm};
}
for(const marker of ['@core-debug','@core-release']){
 for(const [name,src,code,span,modules] of cases){
  const result=run(marker,src,modules);
  assert.equal(result.code,code,name+marker);
  assert.equal(result.span,span,name+marker+' source range');
  assert(!result.wasm,name+' cannot publish');
  console.log(name,marker,'status='+code,'span='+JSON.stringify(result.span),'published=0');
 }
 for(const [name,src,code,span,modules] of ordinaryCases){
  const result=run(marker,src,modules,false);
  assert.equal(result.code,code,name+marker);
  assert.equal(result.span,span,name+marker+' source range');
  assert(!result.wasm,name+' cannot publish');
  console.log(name,marker,'status='+code,'span='+JSON.stringify(result.span),'published=0');
 }
 // Resolver symbol rows and callable signature rows have different widths.
 // Exact ordinary method forms, ordinary nominal and imported module must
 // not be misread as a private typed contract by the pre-layout guard.
 for(const [label,source,modules] of [
   ['method-dot',await fs.readFile(new URL('../book/examples/method-dot.nk',import.meta.url),'utf8'),[]],
   ['method-explicit',await fs.readFile(new URL('../book/examples/method-explicit.nk',import.meta.url),'utf8'),[]],
   ['ordinary nominal','struct Counter{value:u64}fn add(x:Counter,n:u64)->Counter{return Counter{value:x.value+n};}fn main()->u64{return add(Counter{value:40},2).value;}',[]],
   ['ordinary module','use model::answer;fn main()->u64{return answer();}',[['model','pub fn answer()->u64{return 42;}']]],
 ]){
  const actual=run(marker,source,modules,false);
  assert.equal(actual.code,0,label+marker);
  assert(actual.wasm&&WebAssembly.validate(actual.wasm),label+' physical ordinary output');
  const guest=createBacking(new Uint8Array());
  assert.equal(new WebAssembly.Instance(new WebAssembly.Module(actual.wasm),guest.imports).exports._start(),42n);
  guest.finish();console.log('ordinary-symbol-row '+label+' '+marker+'=42');
 }
 const ordinary=run(marker,'');
 assert.equal(ordinary.code,0);
 assert(ordinary.wasm&&WebAssembly.validate(ordinary.wasm));
 const h=createBacking(new Uint8Array());
 const instance=new WebAssembly.Instance(new WebAssembly.Module(ordinary.wasm),h.imports);
 assert.equal(instance.exports._start(),42n);h.finish();
}
console.log('NATIVE_REGION_SIGNATURE_SOURCE_PROOF_GREEN cases='+(cases.length+ordinaryCases.length)*2+' ordinary=42/42');
