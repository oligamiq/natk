// Editor-only tolerant lexical/group grammar. Chumsky is the compiler grammar;
// this grammar deliberately cannot accept/reject programs semantically.
module.exports = grammar({
  name: 'natk',
  word: $ => $.identifier,
  extras: $ => [/\s/, $.comment],
  rules: {
    source_file: $ => repeat($._element),
    _element: $ => choice(
      $.identifier, $.keyword, $.boolean, $.number, $.string,
      $.operator, $.punctuation, $.block, $.parenthesized, $.bracketed
    ),
    block: $ => seq('{', repeat($._element), '}'),
    parenthesized: $ => seq('(', repeat($._element), ')'),
    bracketed: $ => seq('[', repeat($._element), ']'),
    keyword: $ => choice(
      'extern','resource','use','as','pub','enum','struct','match','async','await','fn','let',
      'mut','while','if','else','return','break','continue','frozen'
    ),
    boolean: $ => choice('true','false'),
    identifier: $ => /[\p{XID_Start}_][\p{XID_Continue}]*/,
    number: $ => token(choice(
      /0[xX][0-9a-fA-F]([_0-9a-fA-F]*)(\.[0-9a-fA-F][_0-9a-fA-F]*)?([pP][+-]?[0-9][_0-9]*)?/,
      /0[bB][01][_01]*/, /0[oO][0-7][_0-7]*/,
      /[0-9][_0-9]*(\.[0-9][_0-9]*)?([eE][+-]?[0-9][_0-9]*)?/
    )),
    string: $ => token(seq('"',repeat(choice(/[^"\\\n\r]/,/\\[^\n\r]/)),'"')),
    comment: $ => token(choice(seq('//',/[^\n]*/),seq('/*',/[^*]*\*+([^/*][^*]*\*+)*/,'/'))),
    operator: $ => token(choice('::','=>','->','<<','>>','==','!=','<=','>=','&&','||',
      '=','+','-','*','/','%','<','>','!','~','&','|','^','?')),
    punctuation: $ => choice(';',',',':','.','#'),
  }
});
