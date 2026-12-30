// Tolerant presentation-only lexical highlighting, kept in step with
// natk-core/src/lexer.rs. This is not the parser or a diagnostic checker.
const keywords=new Set('extern resource use as pub enum struct match async await fn let mut while if else return break continue frozen'.split(' '));
const types=new Set('bool u64 str16'.split(' '));
const tokenPattern=/(?<comment>\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$))|(?<string>"(?:\\[\s\S]|[^"\\\r\n])*(?:"|\\(?=$))?)|(?<number>0[xX][\da-fA-F](?:_?[\da-fA-F])*(?:\.[\da-fA-F](?:_?[\da-fA-F])*)?(?:[pP][+-]?\d(?:_?\d)*)?|0[bB][01](?:_?[01])*|0[oO][0-7](?:_?[0-7])*|\d(?:_?\d)*(?:\.\d(?:_?\d)*)?(?:[eE][+-]?\d(?:_?\d)*)?)|(?<identifier>[\p{XID_Start}_][\p{XID_Continue}]*)|(?<operator>\.\.=|::|=>|->|<<|>>|==|!=|<=|>=|&&|\|\||[=+\-*/%<>!~&|^?])|(?<punctuation>[(){}\[\];,:.#'])/gu;

// Keep the UI responsive on an invalid, unbounded paste. Compilation has its
// independent framed-byte budget; this limit affects presentation only.
const MAX_HIGHLIGHT_CHARS=65536;

export function tokenize(source){
  const parts=[];
  let end=0;
  for(const m of source.matchAll(tokenPattern)){
    if(m.index>end)parts.push({kind:null,text:source.slice(end,m.index)});
    const raw=m[0],g=m.groups;
    let kind=Object.keys(g).find(k=>g[k]!==undefined);
    if(kind==='identifier'){
      kind=keywords.has(raw)?'keyword':raw==='true'||raw==='false'?'boolean':types.has(raw)?'type':null;
    }
    parts.push({kind,text:raw});
    end=m.index+raw.length;
  }
  if(end<source.length)parts.push({kind:null,text:source.slice(end)});
  return parts;
}

// A decorative mirror of the native textarea, not a replacement editor.
// Construct only text nodes/spans; user source is never interpreted as HTML.
export function attachSyntaxHighlight(area){
  const wrap=document.createElement('div');wrap.className='syntax-editor';
  const layer=document.createElement('pre');layer.className='syntax-layer';layer.setAttribute('aria-hidden','true');
  const code=document.createElement('code');code.className='syntax-code';
  layer.append(code,document.createTextNode('\u200b')); // keep the final empty line measurable
  area.before(wrap);wrap.append(layer,area);
  area.wrap='off';
  let composing=false;
  function syncScroll(){layer.scrollTop=area.scrollTop;layer.scrollLeft=area.scrollLeft;}
  function refresh(){
    if(composing||area.value.length>MAX_HIGHLIGHT_CHARS){
      wrap.classList.remove('syntax-active');code.replaceChildren();return;
    }
    const fragment=document.createDocumentFragment();
    for(const {kind,text} of tokenize(area.value)){
      if(kind){
        const span=document.createElement('span');span.className='token-'+kind;span.textContent=text;fragment.append(span);
      }else fragment.append(document.createTextNode(text));
    }
    code.replaceChildren(fragment);wrap.classList.add('syntax-active');syncScroll();
  }
  area.addEventListener('input',refresh);
  area.addEventListener('scroll',syncScroll);
  // During IME composition ordinary native text preserves marked text and
  // the platform candidate UI. Refresh once the composition is committed.
  area.addEventListener('compositionstart',()=>{composing=true;refresh();});
  area.addEventListener('compositionend',()=>{composing=false;refresh();});
  refresh();
  return refresh;
}
