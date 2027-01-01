// Exercise actual native compiler artifacts, not their source manifests.
// Usage: node tools/test_compiler_feature_artifacts.mjs FULL.wasm BROWSER.wasm [--p1 FILE] [--p2 FILE] [--p3 FILE]
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {createBacking} from '../playground/host.mjs';

const args = process.argv.slice(2);
if (args.length < 2) throw new Error(
    'usage: node tools/test_compiler_feature_artifacts.mjs FULL.wasm BROWSER.wasm [--p1 FILE] [--p2 FILE] [--p3 FILE]');
const paths = args.slice(0,2);
const configured = [['wasi-p1','wasi-p2','wasi-p3'], []];
const seen = new Set();
const remainder = args.slice(2);
if (remainder.length === 1 && !remainder[0].startsWith('--')) {
    paths.push(remainder[0]);
    configured.push(['wasi-p3']);
} else {
    for (let i=0;i<remainder.length;i+=2) {
        const flag = remainder[i], path = remainder[i+1];
        assert(['--p1','--p2','--p3'].includes(flag) && path && !path.startsWith('--') && !seen.has(flag),
               'unknown, missing, or duplicate target artifact argument');
        seen.add(flag);
        paths.push(path);
        configured.push(['wasi-'+flag.slice(2)]);
    }
}
const root = new URL('../', import.meta.url);
const files = await Promise.all(paths.map(path => fs.readFile(path)));
assert(files[1].length < files[0].length, 'browser artifact must actually shrink');
for (let i=2;i<files.length;i++) {
    assert(files[i].length > files[1].length, 'target override must add implementation');
    assert(files[i].length < files[0].length, 'single WASI target artifact must omit other targets');
}
const compilers = await Promise.all(files.map(bytes => WebAssembly.compile(bytes)));
const frame = (name, data) => Buffer.concat([
    Buffer.from(name + '\n' + data.length + '\n'), data, Buffer.from('\n@\n')
]);
const request = (marker, source, modules = []) => Buffer.concat([
    frame(marker, Buffer.from(source)), ...modules.map(([name, body]) => frame(name, body))
]);
const invoke = (compiler, bundle) => {
    const host = createBacking(new Uint8Array(bundle));
    const instance = new WebAssembly.Instance(compiler, host.imports);
    const status = instance.exports._start();
    const {wasm, diagnostics} = host.finish();
    return {status, wasm, diagnostics};
};
const coreSource = 'fn main()->u64{let mut n:u64=6;return n*7;}';
const read = path => fs.readFile(fileURLToPath(new URL(path, root)));
const ioModules = await Promise.all([
    ['core::result', 'library/core/result.nk'],
    ['std::io', 'library/std/io/mod.nk'],
    ['std::io::buffer', 'library/std/io/buffer.nk'],
    ['std::io::error', 'library/std/io/error.nk'],
    ['std::io::stdio', 'library/std/io/stdio.nk'],
    ['std::io::writer', 'library/std/io/writer.nk'],
].map(async ([name,path]) => [name, await read(path)]));
const ioSource = await read('examples/codes/hello-world.nk');
const coreIo = request('@core-release', ioSource, ioModules);
const valid = (r, label) => {
    assert.equal(r.status, 0n, label);
    assert(r.wasm?.length > 8, label + ' no artifact');
    return r.wasm;
};
const baseline = valid(invoke(compilers[0], request('', coreSource)), 'full core');
const baselineIo = valid(invoke(compilers[0], coreIo), 'full core IO');
assert(WebAssembly.validate(baseline) && WebAssembly.validate(baselineIo));
const fullOutputs = new Map();
for (let index = 0; index < compilers.length; index++) {
    const compiler = compilers[index], targets = configured[index];
    const pure = valid(invoke(compiler, request('', coreSource)), 'core ' + index);
    assert.deepEqual(pure, baseline);
    assert.equal(new WebAssembly.Instance(new WebAssembly.Module(pure)).exports._start(), 42n);
    assert.deepEqual(valid(invoke(compiler, coreIo), 'Core IO ' + index), baselineIo);
    const invalid = invoke(compiler, request('', 'fn main()->u64{return false;}'));
    assert.notEqual(invalid.status, 0n, 'type safety');
    assert.equal(invalid.wasm, null);
    const wrongRegion = invoke(compiler, request('',
        "struct Counter{value:u64}fn bad<'a,'b>(a:Counter @ id<'a>,b:Counter @ id<'b>)->Counter @ id<'a>{return b;}"));
    assert.equal(wrongRegion.status & 1023n,126n,'cross-region proof rejection');
    assert.equal(wrongRegion.wasm,null,'invalid region published');
    const hard = invoke(compiler, request('', '#[require(computation)]fn main()->u64{let mut x:u64=6;x*7}'));
    assert.notEqual(hard.status,0n,'required optimization proof failure');
    assert.equal(hard.wasm,null,'invalid required optimization published');
    for (const target of configured[0]) {
        for (const suffix of ['', '-debug']) {
            const label = target + suffix;
            const result = invoke(compiler, request('@' + label, ioSource, ioModules));
            if (!targets.includes(target)) {
                assert.equal(result.status & 1023n, 108n, 'unsupported ' + index + ' ' + label);
                assert.equal(result.wasm, null, 'omitted target published');
                continue;
            }
            const actual = valid(result, 'enabled ' + index + ' ' + label);
            // Wasmtime opens a path; Node's spawnSync stdin socket is not
            // reopenable via /dev/stdin on Linux. Use a tiny owned fixture
            // beside the artifact and remove it in every outcome.
            const scratch = await fs.mkdtemp(path.join(path.dirname(path.resolve(paths[1])),'.natk-artifact-check.'));
            const fixture = path.join(scratch,'hello.wasm');
            try {
                await fs.writeFile(fixture,actual,{flag:'wx'});
                const run = spawnSync('wasmtime', ['run',fixture], {
                    encoding: 'utf8', timeout: 10000
                });
                assert.equal(run.status,0,'enabled native WASI runtime '+label+': '+run.stderr);
                assert.equal(run.stdout,'Hello, world!\n','actual stdout '+label);
            } finally {
                await fs.unlink(fixture).catch(error=>{if(error.code!=='ENOENT')throw error;});
                await fs.rmdir(scratch);
            }
            if (index === 0) fullOutputs.set(label, actual);
            else assert.deepEqual(actual, fullOutputs.get(label), 'output parity ' + label);
        }
    }
}
console.log(JSON.stringify({
    compilerArtifacts: files.map((bytes,i) => ({
        path: paths[i], targets: ['core-memoryless', ...configured[i]],
        bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex')
    })),
    corePureAndIoParity: true, omittedTargetsRejectedWithoutPublication: true,
    enabledTargetOutputParity: true, enabledWasiExecuted: true, safetyNegativeFixtures: ["type", "cross-region", "required-optimization"]
}, null, 2));
