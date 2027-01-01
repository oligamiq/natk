/* Natk's lexical grammar, for mdBook's bundled Highlight.js.
 * Keep keywords, literals, and operators aligned with natk-core/src/lexer.rs.
 * This is a presentation-only grammar, not a compiler or validator.
 */
(function () {
    "use strict";

    const highlighter = window.hljs;
    if (!highlighter) return;

    highlighter.registerLanguage("nk", function (hljs) {
        return {
            name: "Natk",
            aliases: ["natk"],
            keywords: {
                $pattern: /[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*/,
                keyword: "extern resource use as pub enum struct trait impl for match async await fn let mut while if else return break continue frozen",
                literal: "true false",
                type: "u64 bool str16 Self"
            },
            contains: [
                hljs.C_LINE_COMMENT_MODE,
                hljs.C_BLOCK_COMMENT_MODE,
                hljs.QUOTE_STRING_MODE,
                { className: "meta", begin: /#\[/, end: /\]/, relevance: 0 },
                { className: "meta", begin: /@[ \t]*[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*/, relevance: 0 },
                // `where` is a contextual constraint marker, not a reserved
                // identifier. Highlight the marker when a bound follows it.
                {
                    className: "keyword",
                    begin: /(?<![A-Za-z0-9_\u0080-\uFFFF])where(?=\s+[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*\s*:\s*[A-Za-z_\u0080-\uFFFF])/,
                    relevance: 0
                },
                // `type` is contextual in associated member declarations and
                // definitions, not an identifier reserved for ordinary code.
                {
                    className: "keyword",
                    begin: /(?<![A-Za-z0-9_\u0080-\uFFFF])type(?=\s+[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*\s*(?:;|=))/,
                    relevance: 0
                },
                // `exists` is contextual: only an explicit result binder, not
                // a reserved keyword or an ordinary nominal type name.
                {
                    className: "keyword",
                    begin: /(?<=->\s*)exists(?=\s*<\s*'[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*(?:\s*,\s*'[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*)*\s*>\s*[A-Za-z_(\u0080-\uFFFF])/,
                    relevance: 0
                },
                { className: "symbol", begin: /'[A-Za-z_\u0080-\uFFFF][A-Za-z0-9_\u0080-\uFFFF]*/, relevance: 0 },
                {
                    className: "number",
                    begin: /(?<![A-Za-z0-9_\u0080-\uFFFF])(?:0[xX][\da-fA-F](?:_?[\da-fA-F])*(?:\.[\da-fA-F](?:_?[\da-fA-F])*)?(?:[pP][+-]?\d(?:_?\d)*)?|0[bB][01](?:_?[01])*|0[oO][0-7](?:_?[0-7])*|\d(?:_?\d)*(?:\.\d(?:_?\d)*)?(?:[eE][+-]?\d(?:_?\d)*)?)/,
                    relevance: 0
                },
                {
                    className: "operator",
                    begin: /\.\.=|::|=>|->|<<|>>|==|!=|<=|>=|&&|\|\||[=+\-*\/%<>!~&|^?]/,
                    relevance: 0
                }
            ]
        };
    });

    // mdBook 0.5 loads additional JS after its first highlighting pass.
    // Apply the new grammar only to Natk blocks; never re-highlight other languages.
    function highlightNatk() {
        for (const block of document.querySelectorAll("pre code.language-nk, pre code.language-natk")) {
            if (!block.querySelector("span[class^='hljs-']")) {
                highlighter.highlightBlock(block);
            }
        }
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", highlightNatk, { once: true });
    } else {
        highlightNatk();
    }
})();
