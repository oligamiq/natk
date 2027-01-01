/* Execute only build-marked, exact supported examples using the existing pure
 * Playground compiler and guest workers. No engine network before a click. */
(function () {
    "use strict";
    const script = document.currentScript;
    if (!script) return;
    const base = new URL("../natk-runner/", script.src);
    const deadline = 5000;
    const controls = [];
    let active = null, loaded = null;
    const sha = async bytes => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), n => n.toString(16).padStart(2, "0")).join("");
    const bytes = text => new TextEncoder().encode(text);
    const stopReason = reason => new Error(reason || "cancelled");

    function budgetedFetch(root, name, limit, job) {
        const request = new AbortController();
        const cancel = () => request.abort(job.signal.reason);
        const timer = setTimeout(() => request.abort("timeout"), deadline);
        if (job.signal.aborted) cancel();
        job.signal.addEventListener("abort", cancel, { once: true });
        return (async () => {
            try {
                const r = await fetch(new URL(name, root), { signal: request.signal, credentials: "omit", redirect: "error", mode: "same-origin" });
                if (!r.ok || !r.body) throw Error("HTTP " + r.status);
                const reader = r.body.getReader();
                let total = 0; const parts = [];
                while (true) {
                    const { done, value } = await reader.read();
                    if (done) break;
                    total += value.byteLength;
                    if (total > limit) { await reader.cancel(); throw Error("asset byte budget exceeded"); }
                    parts.push(value);
                }
                const data = new Uint8Array(total); let offset = 0;
                for (const part of parts) { data.set(part, offset); offset += part.byteLength; }
                return data;
            } catch (e) {
                if (request.signal.aborted) throw stopReason(request.signal.reason);
                throw e;
            } finally {
                clearTimeout(timer); job.signal.removeEventListener("abort", cancel);
            }
        })();
    }

    async function engine(revision, job) {
        if (!/^[0-9a-f]{40}$/.test(revision)) throw Error("invalid runner revision");
        if (loaded?.metadata.revision === revision) return loaded;
        const root = new URL(revision + "/", base);
        const metadata = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(await budgetedFetch(root, "examples.json", 65536, job)));
        if (metadata.revision !== revision || !Number.isSafeInteger(metadata.compiler.size) || metadata.compiler.size < 8 || metadata.compiler.size > 2000000 || !/^[0-9a-f]{64}$/.test(metadata.compiler.sha256)) throw Error("invalid compiler metadata");
        const compiler = await budgetedFetch(root, "compiler.wasm", metadata.compiler.size, job);
        if (compiler.length !== metadata.compiler.size || await sha(compiler) !== metadata.compiler.sha256) throw Error("compiler identity mismatch");
        if (job.signal.aborted) throw stopReason(job.signal.reason);
        loaded = { metadata, compiler, root }; return loaded;
    }

    function isolated(root, name, data, transfer, job) {
        return new Promise((resolve, reject) => {
            if (job.signal.aborted) { reject(stopReason(job.signal.reason)); return; }
            let worker;
            try { worker = new Worker(new URL(name, root), { type: "module" }); }
            catch (e) { reject(e); return; }
            let settled = false;
            const finish = (err, result) => {
                if (settled) return; settled = true;
                clearTimeout(timer); job.signal.removeEventListener("abort", abort);
                worker.terminate(); err ? reject(err) : resolve(result);
            };
            const abort = () => finish(stopReason(job.signal.reason));
            const timer = setTimeout(() => finish(Error("timeout")), deadline);
            job.signal.addEventListener("abort", abort, { once: true });
            worker.onmessage = e => e.data?.ok ? finish(null, e.data.result) : finish(Error(e.data?.error || "worker error"));
            worker.onerror = () => finish(Error("worker execution failed"));
            worker.onmessageerror = () => finish(Error("worker message error"));
            try { worker.postMessage(data, transfer); } catch (e) { finish(e); }
        });
    }
    function locate(loc) { return loc ? loc.path + ":" + (loc.header ? "header" : loc.line + ":" + loc.byteColumn) : ""; }
    function state(c, key, text) { c.panel.dataset.state = key; c.status.textContent = text; }
    function busy(c) { for (const item of controls) { item.run.disabled = Boolean(c); item.stop.disabled = item !== c; } }
    async function start(c) {
        if (active) return;
        const job = new AbortController(); active = job; busy(c);
        c.result.textContent = ""; c.diagnostics.textContent = "";
        try {
            state(c, "loading", "実行環境を準備中…");
            const { metadata, compiler, root } = await engine(c.code.dataset.natkRevision, job);
            const info = metadata.examples[c.code.dataset.natkRun];
            const source = c.code.textContent;
            if (!info || info.source_sha256 !== c.code.dataset.natkSha256 || await sha(bytes(source)) !== info.source_sha256) throw Error("source identity mismatch");
            const modules = [];
            for (const m of info.modules) {
                if (await sha(bytes(m.source)) !== m.sha256) throw Error("linked module identity mismatch");
                modules.push({ path: m.path, source: m.source });
            }
            if (active !== job) return;
            if (job.signal.aborted) throw stopReason(job.signal.reason);
            state(c, "compiling", "コンパイル中…");
            const copy = compiler.slice();
            const output = await isolated(root, "compile-worker.mjs", { compiler: copy, source, modules }, [copy.buffer], job);
            if (active !== job) return;
            if (job.signal.aborted) throw stopReason(job.signal.reason);
            if (output.status !== 0n) {
                const e = output.error;
                c.result.textContent = "コンパイラ診断 code=" + e.code + " " + locate(e.location);
                state(c, "error", "コンパイル失敗"); return;
            }
            if (output.diagnostics.length) c.diagnostics.textContent = output.diagnostics.map(d => d.name + ": " + (d.status === 106 ? "retained" : "unknown / unproven") + " " + locate(d.location)).join("\n");
            state(c, "running", "実行中…");
            const wasm = output.wasm;
            const value = await isolated(root, "run-worker.mjs", { wasm }, [wasm.buffer], job);
            if (active !== job) return;
            if (job.signal.aborted) throw stopReason(job.signal.reason);
            c.result.textContent = String(value);
            state(c, "done", "main の返り値");
        } catch (e) {
            if (active !== job) return;
            const msg = String(e?.message ?? e);
            if (msg === "cancelled") state(c, "cancelled", "停止しました");
            else if (msg === "timeout") { state(c, "timeout", "時間制限で停止しました"); c.result.textContent = "timeout"; }
            else { state(c, "error", "実行できませんでした"); c.result.textContent = msg; }
        } finally {
            if (active === job) { active = null; busy(null); }
        }
    }
    const node = (tag, cls, text = "") => { const e = document.createElement(tag); e.className = cls; e.textContent = text; return e; };
    function attach() {
        for (const code of document.querySelectorAll("pre code.language-nk")) {
            const pre = code.closest("pre");
            if (!code.dataset.natkRun || !code.dataset.natkRevision || !code.dataset.natkSha256) {
                pre.after(node("div", "natk-run-unavailable", "ブラウザ実行対象外：" + (code.dataset.natkUnavailable || "実行用にパッケージされた完全な例ではありません")));
                continue;
            }
            const panel = node("div", "natk-run-panel"); panel.dataset.natkRunnerFor = code.dataset.natkRun;
            const buttons = node("div", "natk-run-controls");
            const run = node("button", "natk-run-button", "▶ 実行"); run.type = "button";
            const stop = node("button", "natk-run-stop", "停止"); stop.type = "button"; stop.disabled = true;
            const status = node("span", "natk-run-status", "ブラウザ内で実行"); status.setAttribute("role", "status");
            const result = node("div", "natk-run-result"); result.setAttribute("aria-live", "polite");
            const diagnostics = node("div", "natk-run-diagnostics");
            buttons.append(run, stop, status); panel.append(buttons, result, diagnostics); pre.after(panel);
            const c = { panel, code, run, stop, status, result, diagnostics }; controls.push(c);
            run.addEventListener("click", () => start(c));
            stop.addEventListener("click", () => active?.abort("cancelled"));
        }
    }
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", attach, { once: true }); else attach();
    window.addEventListener("pagehide", () => active?.abort("cancelled"));
})();
