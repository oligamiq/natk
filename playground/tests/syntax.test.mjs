import test from 'node:test';
import assert from 'node:assert/strict';
import {tokenize} from '../syntax.mjs';

const styled=source=>tokenize(source).filter(p=>p.kind).map(p=>[p.kind,p.text]);

test('uses actual builtin types and lexical keyword boundaries',()=>{
  assert.deepEqual(styled('pub fn f(fn名: str16, mut_変数: u64) -> bool { return true; }'),[
    ['keyword','pub'],['keyword','fn'],['punctuation','('],['punctuation',':'],['type','str16'],
    ['punctuation',','],['punctuation',':'],['type','u64'],['punctuation',')'],['operator','->'],
    ['type','bool'],['punctuation','{'],['keyword','return'],['boolean','true'],['punctuation',';'],['punctuation','}'],
  ]);
  assert.deepEqual(styled('returnValue fn_日本 u128 boolish'),[]);
});

test('keeps comments and editing-incomplete literals opaque to token matching',()=>{
  const source='/* let\nreturn */ "a\\"b" // fn <img> \n"unterminated\n/* pending fn';
  assert.deepEqual(styled(source),[
    ['comment','/* let\nreturn */'],['string','"a\\"b"'],['comment','// fn <img> '],
    ['string','"unterminated'],['comment','/* pending fn'],
  ]);
  assert.equal(tokenize(source).map(p=>p.text).join(''),source);
});

test('radix, numeric separators, longest operators, and unknown text preserve bytes',()=>{
  const source='0xAB_cd.fp-2 0b10_01 0o7_2 123_456.5e+2 x..=3 a::b=>c && q>>1 🙂\t\n';
  assert.deepEqual(styled(source),[
    ['number','0xAB_cd.fp-2'],['number','0b10_01'],['number','0o7_2'],['number','123_456.5e+2'],
    ['operator','..='],['number','3'],['operator','::'],['operator','=>'],['operator','&&'],['operator','>>'],['number','1'],
  ]);
  assert.equal(tokenize(source).map(p=>p.text).join(''),source);
});
