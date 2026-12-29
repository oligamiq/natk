import {readFileSync} from 'node:fs';
import {runCases} from './runtime-cases.mjs';
const result=await runCases(readFileSync(process.argv[2]||'compiler.wasm'));
console.log('Node actual wasm',JSON.stringify(result));
