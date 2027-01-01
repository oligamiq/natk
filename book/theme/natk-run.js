/* Interactive verified examples, using the existing pure Playground workers.
 * Original source/module identity is checked; user edits run only on demand. */
(function () {
    "use strict";
    const script = document.currentScript;
    if (!script) return;
    const base = new URL("../natk-runner/", script.src);
    const deadline = 5000;
    const controls = [];
    let active = null, cachedMetadata = null, loaded = null;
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
    async function metadataFor(revision, job) {
        if (!/^[0-9a-f]{40}$/.test(revision)) throw Error("invalid runner revision");
        if (cachedMetadata?.metadata.revision === revision) return cachedMetadata;
        const root = new URL(revision + "/", base);
        const metadata = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(await budgetedFetch(root, "examples.json", 65536, job)));
        if (metadata.revision !== revision || (metadata.web_reporting !== undefined && metadata.web_reporting !== true) || !Number.isSafeInteger(metadata.compiler.size) || metadata.compiler.size < 8 || metadata.compiler.size > 2000000 || !/^[0-9a-f]{64}$/.test(metadata.compiler.sha256)) throw Error("invalid compiler metadata");
        if (job.signal.aborted) throw stopReason(job.signal.reason);
        cachedMetadata = { metadata, root }; return cachedMetadata;
    }
    async function engine(revision, job) {
        if (loaded?.metadata.revision === revision) return loaded;
        const { metadata, root } = await metadataFor(revision, job);
        const compiler = await budgetedFetch(root, "compiler.wasm", metadata.compiler.size, job);
        if (compiler.length !== metadata.compiler.size || await sha(compiler) !== metadata.compiler.sha256) throw Error("compiler identity mismatch");
        if (job.signal.aborted) throw stopReason(job.signal.reason);
        loaded = { metadata, compiler, root }; return loaded;
    }
    async function originalFor(c, metadata) {
        const info = metadata.examples[c.code.dataset.natkRun];
        const original = c.code.textContent;
        if (!info || (info.mode || "run") !== c.mode || Boolean(metadata.web_reporting) !== Boolean(c.initialReporting) || (info.reporting || null) !== c.initialReporting || original !== c.original || info.source_sha256 !== c.code.dataset.natkSha256 || await sha(bytes(original)) !== info.source_sha256) throw Error("source identity mismatch");
        const modules = [];
        for (const m of info.modules) {
            if (await sha(bytes(m.source)) !== m.sha256) throw Error("linked module identity mismatch");
            modules.push({ path: m.path, source: m.source });
        }
        return { modules };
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
            worker.onmessage = e => {
                if (e.data?.ok) { finish(null, e.data.result); return; }
                const error = Error(e.data?.error || "worker error");
                error.runtimeDiagnostic = e.data?.runtimeDiagnostic ?? null;
                finish(error);
            };
            worker.onerror = () => finish(Error("worker execution failed"));
            worker.onmessageerror = () => finish(Error("worker message error"));
            try { worker.postMessage(data, transfer); } catch (e) { finish(e); }
        });
    }
    function locate(loc) { return loc ? loc.path + ":" + (loc.header ? "header" : loc.line + ":" + loc.byteColumn) + " (byte " + loc.byteOffset + ")" : ""; }
    // The run worker has verified the diagnostic map and exact artifact.
    // Display only a valid location within the captured immutable job inputs.
    // Source edits or option changes cancel the job before any stale response.
    function runtimeRange(d, token) {
        if (!d || !token.source || !["overflow", "bounds"].includes(d.reason) ||
            d.mode !== token.reporting || !["callback", "stack"].includes(d.mode) ||
            !Number.isSafeInteger(d.siteId) || d.siteId <= 0) return null;
        const source = d.source === "<entry>" ? token.source : token.modules.find(m => m.path === d.source)?.source;
        if (typeof source !== "string") return null;
        const body = bytes(source);
        if (!Number.isSafeInteger(d.start) || !Number.isSafeInteger(d.end) ||
            d.start < 0 || d.end < d.start || d.end > body.length) return null;
        function at(offset) {
            let line = 1, lineStart = 0;
            for (let i = 0; i < offset; i++) if (body[i] === 10) { line++; lineStart = i + 1; }
            return locate({path: d.source, line, byteColumn: offset-lineStart+1, byteOffset: offset});
        }
        try {
            // A byte range from a valid UTF-8 source cannot split a code point.
            const decoder = new TextDecoder("utf-8", {fatal: true});
            decoder.decode(body.subarray(0, d.start));
            const excerpt = decoder.decode(body.subarray(d.start, d.end));
            decoder.decode(body.subarray(d.end));
            return at(d.start)+" → "+at(d.end)+(excerpt ? "\n"+excerpt.slice(0, 240) : "");
        } catch { return null; }
    }
    function state(c, key, text) { c.panel.dataset.state = key; c.status.textContent = text; }
    function clear(c) { c.result.textContent = ""; c.diagnostics.textContent = ""; }
    function syncButtons() {
        for (const c of controls) {
            c.run.disabled = Boolean(active);
            c.stop.disabled = active?.control !== c;
            c.reset.disabled = c.area.value === c.original && (!c.reporting || c.reporting.value === c.initialReporting) && active?.control !== c && c.panel.dataset.state === "ready";
        }
    }
    function begin(c) {
        if (active) return null;
        const token = { control: c, job: new AbortController() };
        active = token; syncButtons(); clear(c); return token;
    }
    function current(token) {
        if (active !== token) throw Error("stale");
        if (token.job.signal.aborted) throw stopReason(token.job.signal.reason);
    }
    function finish(token) { if (active === token) { active = null; syncButtons(); } }
    function cancelLocal(c) {
        if (active?.control === c) {
            const old = active; active = null; old.job.abort("cancelled"); syncButtons();
        }
    }
    function reportFailure(c, token, error, phase) {
        if (active !== token) return;
        const msg = String(error?.message ?? error);
        if (msg === "cancelled") state(c, "cancelled", "停止しました");
        else if (msg === "timeout") { state(c, "timeout", "時間制限で停止しました"); c.result.textContent = "timeout"; }
        else if (phase === "running") {
            state(c, "diagnostic", "実行時診断");
            const d = error.runtimeDiagnostic, range = runtimeRange(d, token);
            if (range !== null) {
                const label = d.reason === "overflow" ? "符号なし整数のオーバーフロー／アンダーフロー" : "バイト添字が範囲外です";
                c.result.textContent = d.reason+" / site "+d.siteId+" ("+d.mode+")\n"+label+"\n"+range;
            } else c.result.textContent = msg; // no guessed source or failure reason
        }
        else { state(c, "error", "実行・検証できませんでした"); c.result.textContent = msg; }
    }
    async function start(c) {
        const token = begin(c); if (!token) return;
        const { job } = token;
        let phase = "loading";
        try {
            state(c, phase, "実行環境を準備中…");
            const { metadata, compiler, root } = await engine(c.code.dataset.natkRevision, job);
            const { modules } = await originalFor(c, metadata);
            const source = c.area.value, reporting = c.reporting?.value ?? "ordinary";
            if (!["callback", "stack", "ordinary"].includes(reporting) || (!metadata.web_reporting && reporting !== "ordinary")) throw Error("invalid reporting configuration");
            token.source = source; token.modules = modules; token.reporting = reporting;
            if (bytes(source).byteLength > 65536) throw Error("source budget exceeded");
            current(token);
            phase = "compiling"; state(c, phase, "コンパイル中…");
            const copy = compiler.slice();
            const output = await isolated(root, "compile-worker.mjs", { compiler: copy, source, modules, reporting, embedDiagnosticMap:false, profile:"release" }, [copy.buffer], job);
            current(token);
            if (output.status !== 0n) {
                const e = output.error;
                c.result.textContent = "Native 診断 code=" + e.code + " / status=" + output.status + "\n" + locate(e.location) + " → " + locate(e.endLocation);
                const hint = { 119: "ソース関係の検証済み。実行できる物理表現は未対応。", 122: "存在束縛の所有・包装の証明が未確立。", 123: "出力領域の関係が曖昧。", 106: "最適化の要求が満たされていません。", 107: reporting === "ordinary" ? "現在の処理系では対応していません。" : "選択した実行時診断方式では、このコードの証明・変換に対応していません。方式を選び直す場合は明示的に実行してください。" }[e.code];
                if (hint) c.diagnostics.textContent = hint;
                state(c, "diagnostic", "コンパイラ診断"); return;
            }
            if (output.diagnostics.length) c.diagnostics.textContent = output.diagnostics.map(d => (d.baseline ? "[baseline] " : "") + d.name + ": " + (d.status === 106 ? "retained" : "unknown / unproven") + " " + locate(d.location)).join("\n");
            const wasm = output.wasm, runtimeMap = output.runtimeMap ?? null;
            if ((reporting === "ordinary" && runtimeMap) ||
                (reporting !== "ordinary" && (!runtimeMap || runtimeMap.mode !== reporting))) throw Error("runtime diagnostic map mode mismatch");
            phase = "running"; state(c, phase, "実行中…");
            const value = await isolated(root, "run-worker.mjs", { wasm, runtimeMap }, [wasm.buffer], job);
            current(token);
            c.result.textContent = String(value);
            state(c, "done", "main の返り値");
        } catch (e) { reportFailure(c, token, e, phase); }
        finally { finish(token); }
    }
    function reset(c) {
        cancelLocal(c); clear(c);
        c.area.value = c.original; c.refresh();
        if (c.reporting) c.reporting.value = c.initialReporting;
        state(c, "ready", "ブラウザ内で実行"); syncButtons();
    }
    // Keep native editing and IME/caret behavior on the textarea. The inert,
    // aria-hidden mirror uses exactly the static book grammar; no user text
    // is interpreted as markup. Its font metrics must match the real editor.
    function liveHighlight(area, wrapper, layer, mirror) {
        let composing = false;
        const scroll = () => { layer.scrollTop = area.scrollTop; layer.scrollLeft = area.scrollLeft; };
        const refresh = () => {
            if (composing || !window.hljs || area.value.length > 65536) {
                wrapper.classList.remove("natk-highlight-active"); return;
            }
            mirror.textContent = area.value;
            window.hljs.highlightBlock(mirror);
            wrapper.classList.add("natk-highlight-active"); scroll();
        };
        area.addEventListener("input", refresh);
        area.addEventListener("scroll", scroll);
        area.addEventListener("compositionstart", () => { composing = true; refresh(); });
        area.addEventListener("compositionend", () => { composing = false; refresh(); });
        refresh(); return refresh;
    }
    const node = (tag, cls, text = "") => { const e = document.createElement(tag); e.className = cls; e.textContent = text; return e; };
    function attach() {
        for (const code of document.querySelectorAll("pre code.language-nk")) {
            const pre = code.closest("pre");
            if (!code.dataset.natkRun || !code.dataset.natkRevision || !code.dataset.natkSha256) {
                pre.after(node("div", "natk-run-unavailable", "ブラウザ実行対象外：" + (code.dataset.natkUnavailable || "実行用にパッケージされた完全な例ではありません")));
                continue;
            }
            const mode = code.dataset.natkMode || "run";
            if (!["run", "check", "runtime-diagnostic"].includes(mode)) continue;
            const panel = node("div", "natk-run-panel"); panel.dataset.natkRunnerFor = code.dataset.natkRun;
            const area = node("textarea", "natk-edit-source"); area.spellcheck = false; area.maxLength = 65536;
            const original = code.textContent; area.value = original; area.rows = Math.max(3, Math.min(22, original.split("\n").length + 1)); area.wrap = "off";
            area.setAttribute("aria-label", "Natk のコードを編集"); area.setAttribute("autocapitalize", "off"); area.setAttribute("autocomplete", "off");
            const buttons = node("div", "natk-run-controls");
            const run = node("button", "natk-run-button", "▶ 実行"); run.type = "button";
            const stop = node("button", "natk-run-stop", "停止"); stop.type = "button"; stop.disabled = true;
            const copyButton = node("button", "natk-copy-button", "コピー"); copyButton.type = "button";
            const resetButton = node("button", "natk-reset-button", "リセット"); resetButton.type = "button"; resetButton.disabled = true;
            const initialReporting = code.dataset.natkReporting || null;
            if (initialReporting !== null && !["callback", "stack", "ordinary"].includes(initialReporting)) continue;
            let reporting = null, reportingLabel = null;
            if (initialReporting) {
                reportingLabel = node("label", "natk-run-reporting-label", "実行時診断");
                reporting = node("select", "natk-run-reporting");
                reporting.setAttribute("aria-label", "実行時診断方式");
                for (const [value, label] of [["callback", "確実 (callback)"], ["stack", "軽量 (stack)"], ["ordinary", "通常 Core"]]) {
                    const option = node("option", "", label); option.value = value; reporting.append(option);
                }
                reporting.value = initialReporting;
                reporting.title = initialReporting === "callback" ?
                    "組み込みの overflow/bounds を厳密な実行時報告で確認。stack はエンジン依存、通常 Core は位置報告なし。" :
                    "この教材では既存の最適化要求を保つ方式を初期選択。callback 方式では一部の要求を検証できず拒否されることがあります。";
                reportingLabel.append(reporting);
            }
            const status = node("span", "natk-run-status", "ブラウザ内で実行"); status.setAttribute("role", "status");
            const result = node("div", "natk-run-result"); result.setAttribute("aria-live", "polite");
            const diagnostics = node("div", "natk-run-diagnostics");
            const wrapper = node("div", "natk-edit-wrapper");
            const layer = node("pre", "natk-edit-layer"); layer.setAttribute("aria-hidden", "true");
            const mirror = node("code", "language-nk"); layer.append(mirror, document.createTextNode("\u200b"));
            wrapper.append(layer, area);
            buttons.append(run, stop, resetButton, copyButton); if (reportingLabel) buttons.append(reportingLabel); buttons.append(status); panel.append(wrapper, buttons, result, diagnostics); pre.after(panel);
            const refresh = liveHighlight(area, wrapper, layer, mirror);
            // Keep the original rendered block for immutable source verification.
            // The visible editor begins as that exact source, without a mode toggle.
            pre.hidden = true; pre.classList.add("natk-original-hidden");
            const c = { panel, pre, code, mode, area, run, stop, reset: resetButton, status, result, diagnostics, original, refresh, reporting, initialReporting }; controls.push(c);
            state(c, "ready", "ブラウザ内で実行");
            run.addEventListener("click", () => start(c));
            stop.addEventListener("click", () => { if (active?.control === c) active.job.abort("cancelled"); });
            copyButton.addEventListener("click", async () => {
                try { await navigator.clipboard.writeText(area.value); copyButton.textContent = "コピー済み"; }
                catch { copyButton.textContent = "コピーできませんでした"; }
                setTimeout(() => { copyButton.textContent = "コピー"; }, 1500);
            });
            resetButton.addEventListener("click", () => reset(c));
            reporting?.addEventListener("change", () => { cancelLocal(c); clear(c); state(c, "edited", "実行設定を変更しました（未実行）"); syncButtons(); });
            area.addEventListener("input", () => { cancelLocal(c); clear(c); state(c, "edited", "編集済み（未実行）"); syncButtons(); });
        }
    }
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", attach, { once: true }); else attach();
    window.addEventListener("pagehide", () => active?.job.abort("cancelled"));
})();
