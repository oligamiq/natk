# Natk Playground Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax.

**Goal:** Source editing and actual self-hosted compile/run entirely in the browser.
**Architecture:** Pinned immutable compiler bytes, bounded ABI host in a fresh worker; run artifact validated and executed in another fresh worker with empty imports.
**Tech Stack:** Browser ES modules, WebAssembly, Web Workers, CSS, Node built-in test/CDP, Python static server/packager.
**Spec:** docs/superpowers/specs/2026-12-29-natk-playground.md

## Global Constraints
No main mutation/push or new compiler build. Every compile uses actual R51a artifact; no fake execution, no guest host I/O or network. User code remains browser-local. Explicit budgets and fresh workers; local deployment only.

## Review Focus
- UTF-8 text/spans and module sorting; test frame byte lengths and mapped spans.
- Malformed/unknown status and warning rows; test raw status and records.
- Host token reuse, negative indices, capacity overflow, publication, pending owners; test direct ABI and real artifact.
- Pure gate denies all imports and forbidden sections before instantiate; test generated hostile/non-pure fixtures.
- Timeout/cancel/stale-result handling in real headless Chrome, responsive narrow viewport and fresh run after stop.

## Tasks
- [x] Add Node tests for framing, host ABI, known golden compiler artifacts, status, pure gate; observe RED missing implementation.
- [x] Implement playground/bundle.mjs, host.mjs, wasm.mjs, compile.mjs, test green, no compiler changes.
- [x] Add browser CDP acceptance script before UI, observe RED.
- [x] Implement app.mjs, isolated workers, index.html, style.css, reproducible package.py and local serve.py; browser compile/run/invalid/timeout/cancel/deny imports/size tests.
- [x] Explore installed WABT browser-compatible bundle only after baseline, document stdio limit.
- [x] Fresh Node suite, browser suite, package twice compare and clean diff; commit these scoped paths. Portable ZIP outside repo.


## Verified evidence
Node built-in suite 8/8; real local Chrome 157 suite: editable source pure42, byte download execution, WAT exact native wasm2wat equality, actual invalid/lex error and warnings, compile-only, denied imported capability, input budget, infinite-loop timeout, explicit stop/fresh run, editable module golden cf6593d4970bc769ee35dbc9bd1794ec82aa39f4d7a90d50072f417ceb38d5b2, 390px layout and zero external page requests/runtime exceptions. Exact hello-world source+stdlib rejects 139, no artifact; not supported by pinned native compiler. Two independently produced ZIPs compare equal, SHA256 92d31886f8996b49c63c758f6e105d7f2e934c83476e18d3ea2415ce359dcb77. No deployment.
