/* Twig Web Cockpit - Dual-Syntax TeX + Typst to Native MathML Core Engine */
(function(global){
'use strict';

const escXml=s=>String(s??'').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');

const GREEK={
  alpha:'\u03b1',beta:'\u03b2',gamma:'\u03b3',delta:'\u03b4',epsilon:'\u03f5',varepsilon:'\u03b5',
  zeta:'\u03b6',eta:'\u03b7',theta:'\u03b8',vartheta:'\u03d1',iota:'\u03b9',kappa:'\u03ba',
  lambda:'\u03bb',mu:'\u03bc',nu:'\u03bd',xi:'\u03be',omicron:'\u03bf',pi:'\u03c0',varpi:'\u03d6',
  rho:'\u03c1',varrho:'\u03f1',sigma:'\u03c3',varsigma:'\u03c2',tau:'\u03c4',upsilon:'\u03c5',
  phi:'\u03d5',varphi:'\u03c6',chi:'\u03c7',psi:'\u03c8',omega:'\u03c9',
  Gamma:'\u0393',Delta:'\u0394',Theta:'\u0398',Lambda:'\u039b',Xi:'\u039e',Pi:'\u03a0',
  Sigma:'\u03a3',Upsilon:'\u03a5',Phi:'\u03a6',Psi:'\u03a8',Omega:'\u03a9',
  ell:'\u2113',hbar:'\u210f',imath:'\u0131',jmath:'\u0237',wp:'\u2118',Re:'\u211c',Im:'\u2111',
  aleph:'\u2135',infty:'\u221e',infinity:'\u221e',oo:'\u221e',emptyset:'\u2205',varnothing:'\u2205',
  partial:'\u2202',diff:'\u2202',nabla:'\u2207'
};

const OPS={
  pm:'\u00b1',mp:'\u2213',times:'\u00d7',div:'\u00f7',cdot:'\u22c5',ast:'\u2217',star:'\u22c6',
  circ:'\u2218',bullet:'\u2022',oplus:'\u2295',ominus:'\u2296',otimes:'\u2297',odot:'\u2299',
  leq:'\u2264',le:'\u2264',geq:'\u2265',ge:'\u2265',neq:'\u2260',ne:'\u2260',equiv:'\u2261',
  approx:'\u2248',sim:'\u223c',simeq:'\u2243',cong:'\u2245',propto:'\u221d',ll:'\u226a',gg:'\u226b',
  subset:'\u2282',supset:'\u2283',subseteq:'\u2286',supseteq:'\u2287',subset_eq:'\u2286',supset_eq:'\u2287',
  in:'\u2208',notin:'\u2209',ni:'\u220b',cup:'\u222a',cap:'\u2229',union:'\u222a',sect:'\u2229',
  setminus:'\u2216',land:'\u2227',lor:'\u2228',wedge:'\u2227',vee:'\u2228',neg:'\u00ac',lnot:'\u00ac',
  forall:'\u2200',exists:'\u2203',nexists:'\u2204',top:'\u22a4',bot:'\u22a5',vdash:'\u22a2',models:'\u22a8',
  to:'\u2192',rightarrow:'\u2192',leftarrow:'\u2190',leftrightarrow:'\u2194',mapsto:'\u21a6',
  Rightarrow:'\u21d2',Leftarrow:'\u21d0',Leftrightarrow:'\u21d4',iff:'\u21d4',implies:'\u21d2',
  uparrow:'\u2191',downarrow:'\u2193',nearrow:'\u2197',searrow:'\u2198',
  cdots:'\u22ef',ldots:'\u2026',dots:'\u2026',vdots:'\u22ee',ddots:'\u22f1',
  angle:'\u2220',perp:'\u22a5',parallel:'\u2225',mid:'\u2223',colon:':',
  langle:'\u27e8',rangle:'\u27e9',lfloor:'\u230a',rfloor:'\u230b',lceil:'\u2308',rceil:'\u2309',
  vert:'|',Vert:'\u2016',backslash:'\\',degree:'\u00b0',prime:'\u2032',dagger:'\u2020'
};

const BIG_OPS={
  sum:'\u2211',prod:'\u220f',coprod:'\u2210',int:'\u222b',integral:'\u222b',
  iint:'\u222c',iiint:'\u222d',oint:'\u222e',bigcup:'\u22c3',bigcap:'\u22c2',
  bigoplus:'\u2a01',bigotimes:'\u2a02',bigvee:'\u22c1',bigwedge:'\u22c0'
};

const LIMIT_FNS=new Set(['lim','limsup','liminf','sup','inf','max','min','arg','argmax','argmin','det','gcd','lcm','Pr','hom','ker','dim','deg','exp','log','ln','lg','sin','cos','tan','cot','sec','csc','arcsin','arccos','arctan','sinh','cosh','tanh','coth','sgn','tr','rank','Var','Cov']);

const ACCENTS={
  hat:'\u02c6',widehat:'\u02c6',tilde:'\u02dc',widetilde:'\u02dc',bar:'\u00af',macron:'\u00af',
  overline:'\u00af',vec:'\u2192',arrow:'\u2192',dot:'\u02d9',ddot:'\u00a8',acute:'\u00b4',grave:'\u0060',breve:'\u02d8',check:'\u02c7'
};

const BB_MAP={A:'\ud835\udd38',B:'\ud835\udd39',C:'\u2102',D:'\ud835\udd3b',E:'\ud835\udd3c',F:'\ud835\udd3d',G:'\ud835\udd3e',H:'\u210d',I:'\ud835\udd40',J:'\ud835\udd41',K:'\ud835\udd42',L:'\ud835\udd43',M:'\ud835\udd44',N:'\u2115',O:'\ud835\udd46',P:'\u2119',Q:'\u211a',R:'\u211d',S:'\ud835\udd4a',T:'\ud835\udd4b',U:'\ud835\udd4c',V:'\ud835\udd4d',W:'\ud835\udd4e',X:'\ud835\udd4f',Y:'\ud835\udd50',Z:'\u2124',1:'\ud835\udfd9',0:'\ud835\udfd8'};
const CAL_MAP={A:'\ud835\udc9c',B:'\u212c',C:'\ud835\udc9e',D:'\ud835\udc9f',E:'\u2130',F:'\u2131',G:'\ud835\udca2',H:'\u210b',I:'\u2110',J:'\ud835\udca5',K:'\ud835\udca6',L:'\u2112',M:'\u2133',N:'\ud835\udca9',O:'\ud835\udcaa',P:'\ud835\udcab',Q:'\ud835\udcac',R:'\u211b',S:'\ud835\udcae',T:'\ud835\udcaf',U:'\ud835\udcb0',V:'\ud835\udcb1',W:'\ud835\udcb2',X:'\ud835\udcb3',Y:'\ud835\udcb4',Z:'\ud835\udcb5'};

const ENV_DELIMS={
  pmatrix:['(',')'],bmatrix:['[',']'],Bmatrix:['{','}'],vmatrix:['|','|'],Vmatrix:['\u2016','\u2016'],
  matrix:['',''],smallmatrix:['',''],cases:['{',''],aligned:['',''],align:['',''],'align*':['',''],gather:['',''],'gather*':['',''],split:['','']
};

const TYPST_DOT_SYMS={
  'plus.minus':'\u00b1','minus.plus':'\u2213','in.not':'\u2209','eq.not':'\u2260','eq.def':'\u225d',
  'lt.eq':'\u2264','gt.eq':'\u2265','subset.eq':'\u2286','supset.eq':'\u2287','dots.c':'\u22ef',
  'dots.h':'\u2026','dots.v':'\u22ee','dots.down':'\u22f1','arrow.r':'\u2192','arrow.l':'\u2190',
  'arrow.l.r':'\u2194','arrow.r.double':'\u21d2','arrow.l.r.double':'\u21d4','bar.v':'|','bar.v.double':'\u2016',
  'angle.l':'\u27e8','angle.r':'\u27e9','bracket.l.double':'\u27e6','bracket.r.double':'\u27e7',
  'tack.r':'\u22a2','tack.r.double':'\u22a8','sect.big':'\u22c2','union.big':'\u22c3','times.circle':'\u2297','plus.circle':'\u2295'
};

function detectMathDialect(raw,hint){
  if(hint==='typst')return 'typst';
  if(hint==='tex'||hint==='latex')return 'tex';
  const s=String(raw||'');
  if(/\\[a-zA-Z]+/.test(s))return 'tex';
  if(/\b(?:mat|vec|cases|frac|root|binom|bb|cal|upright|bold|italic|mono|abs|norm|floor|ceil|dif)\s*\(/.test(s))return 'typst';
  if(/(?:sum|prod|integral|lim)_\(|->|=>|<=|>=|!=|\b(?:alpha|beta|gamma|delta|theta|lambda|sigma|omega|infinity|forall|exists|approx|equiv|nabla|subset|union|sect)\b|(?:\w|\))\s*\/\s*(?:\w|\()|"[^"\n]+"/.test(s))return 'typst';
  return 'tex';
}

/* Convert Typst math subset cleanly into canonical TeX before single-pass MathML AST compilation */
function typstToTex(src){
  let s=String(src||'');
  let i=0;
  function skipWs(){while(i<s.length&&/\s/.test(s[i]))i++;}
  function readBalanced(open,close){
    if(s[i]!==open)return '';
    i++;let d=1,out='';
    while(i<s.length&&d>0){
      const ch=s[i];
      if(ch==='"'){out+=ch;i++;while(i<s.length&&s[i]!=='"'){if(s[i]==='\\'&&i+1<s.length){out+=s[i]+s[i+1];i+=2;}else{out+=s[i++];}}if(i<s.length)out+=s[i++];continue;}
      if(ch===open)d++;
      else if(ch===close){d--;if(d===0){i++;break;}}
      out+=ch;i++;
    }
    return out;
  }
  function splitTop(str,sep){
    const parts=[];let cur='',dP=0,dB=0,dC=0,inQ=false;
    for(let k=0;k<str.length;k++){
      const c=str[k];
      if(c==='"'){inQ=!inQ;cur+=c;continue;}
      if(!inQ){
        if(c==='(')dP++;else if(c===')'&&dP>0)dP--;
        else if(c==='[')dB++;else if(c===']'&&dB>0)dB--;
        else if(c==='{')dC++;else if(c==='}'&&dC>0)dC--;
        else if(c===sep&&dP===0&&dB===0&&dC===0){parts.push(cur);cur='';continue;}
      }
      cur+=c;
    }
    parts.push(cur);
    return parts;
  }
  function convertExpr(expr){
    const tokens=[];
    let j=0;
    const oldS=s,oldI=i;
    s=expr;i=0;
    while(i<s.length){
      if(/\s/.test(s[i])){tokens.push({t:'ws',v:' '});while(i<s.length&&/\s/.test(s[i]))i++;continue;}
      if(s[i]==='"'){
        i++;let txt='';
        while(i<s.length&&s[i]!=='"'){if(s[i]==='\\'&&i+1<s.length){txt+=s[i+1];i+=2;}else txt+=s[i++];}
        if(i<s.length)i++;
        tokens.push({t:'atom',v:`\\text{${txt}}`});continue;
      }
      const two=s.slice(i,i+3);
      if(two==='<=>'){tokens.push({t:'op',v:'\\Leftrightarrow '});i+=3;continue;}
      if(two==='|->'){tokens.push({t:'op',v:'\\mapsto '});i+=3;continue;}
      if(two==='...'){tokens.push({t:'op',v:'\\dots '});i+=3;continue;}
      const pair=s.slice(i,i+2);
      if(pair==='->'){tokens.push({t:'op',v:'\\to '});i+=2;continue;}
      if(pair==='<-'){tokens.push({t:'op',v:'\\leftarrow '});i+=2;continue;}
      if(pair==='=>'){tokens.push({t:'op',v:'\\Rightarrow '});i+=2;continue;}
      if(pair==='<='){tokens.push({t:'op',v:'\\leq '});i+=2;continue;}
      if(pair==='>='){tokens.push({t:'op',v:'\\geq '});i+=2;continue;}
      if(pair==='!='){tokens.push({t:'op',v:'\\neq '});i+=2;continue;}
      if(pair==='=='){tokens.push({t:'op',v:'\\equiv '});i+=2;continue;}
      if(pair==='~~'){tokens.push({t:'op',v:'\\approx '});i+=2;continue;}
      if(pair==='<<'){tokens.push({t:'op',v:'\\ll '});i+=2;continue;}
      if(pair==='>>'){tokens.push({t:'op',v:'\\gg '});i+=2;continue;}
      if(pair==='+-'){tokens.push({t:'op',v:'\\pm '});i+=2;continue;}
      if(pair==='-+'){tokens.push({t:'op',v:'\\mp '});i+=2;continue;}
      if(s[i]==='/'){tokens.push({t:'slash',v:'/'});i++;continue;}
      if(s[i]==='('){
        const inner=readBalanced('(',')');
        tokens.push({t:'paren',raw:inner,v:`(${convertExpr(inner)})`});continue;
      }
      if(s[i]==='_'||s[i]==='^'){
        const kind=s[i++];skipWs();
        if(s[i]==='('){
          const inner=readBalanced('(',')');
          tokens.push({t:'script',v:`${kind}{${convertExpr(inner)}}`});
        }else if(s[i]==='{'){
          const inner=readBalanced('{','}');
          tokens.push({t:'script',v:`${kind}{${convertExpr(inner)}}`});
        }else{
          const m=s.slice(i).match(/^(?:[A-Za-z]+(?:\.[A-Za-z]+)*|\d+(?:\.\d+)?|.)/);
          const tok=m?m[0]:'';i+=tok.length;
          tokens.push({t:'script',v:`${kind}{${convertExpr(tok)}}`});
        }
        continue;
      }
      if(/[A-Za-z]/.test(s[i])){
        const m=s.slice(i).match(/^[A-Za-z]+(?:\.[A-Za-z]+)*/);
        const word=m[0];i+=word.length;
        const nextIsParen=s[i]==='(';
        if(nextIsParen){
          const argStr=readBalanced('(',')');
          const args=splitTop(argStr,',');
          if(word==='frac'&&args.length>=2){tokens.push({t:'atom',v:`\\frac{${convertExpr(args[0])}}{${convertExpr(args[1])}}`});continue;}
          if(word==='sqrt'){tokens.push({t:'atom',v:`\\sqrt{${convertExpr(argStr)}}`});continue;}
          if(word==='root'&&args.length>=2){tokens.push({t:'atom',v:`\\sqrt[${convertExpr(args[0])}]{${convertExpr(args[1])}}`});continue;}
          if(word==='binom'&&args.length>=2){tokens.push({t:'atom',v:`\\binom{${convertExpr(args[0])}}{${convertExpr(args[1])}}`});continue;}
          if(word==='mat'){
            const rows=splitTop(argStr,';').map(r=>splitTop(r,',').map(c=>convertExpr(c)).join(' & ')).join(' \\\\ ');
            tokens.push({t:'atom',v:`\\begin{pmatrix}${rows}\\end{pmatrix}`});continue;
          }
          if(word==='vec'){
            const rows=args.map(c=>convertExpr(c)).join(' \\\\ ');
            tokens.push({t:'atom',v:`\\begin{pmatrix}${rows}\\end{pmatrix}`});continue;
          }
          if(word==='cases'){
            const rows=args.map(c=>convertExpr(c)).join(' \\\\ ');
            tokens.push({t:'atom',v:`\\begin{cases}${rows}\\end{cases}`});continue;
          }
          if(word==='bb'){tokens.push({t:'atom',v:`\\mathbb{${convertExpr(argStr)}}`});continue;}
          if(word==='cal'){tokens.push({t:'atom',v:`\\mathcal{${convertExpr(argStr)}}`});continue;}
          if(word==='bold'){tokens.push({t:'atom',v:`\\mathbf{${convertExpr(argStr)}}`});continue;}
          if(word==='upright'){tokens.push({t:'atom',v:`\\mathrm{${convertExpr(argStr)}}`});continue;}
          if(word==='italic'){tokens.push({t:'atom',v:`\\mathit{${convertExpr(argStr)}}`});continue;}
          if(word==='mono'){tokens.push({t:'atom',v:`\\mathtt{${convertExpr(argStr)}}`});continue;}
          if(word==='abs'){tokens.push({t:'atom',v:`\\left|${convertExpr(argStr)}\\right|`});continue;}
          if(word==='norm'){tokens.push({t:'atom',v:`\\left\\Vert ${convertExpr(argStr)}\\right\\Vert`});continue;}
          if(word==='floor'){tokens.push({t:'atom',v:`\\left\\lfloor ${convertExpr(argStr)}\\right\\rfloor`});continue;}
          if(word==='ceil'){tokens.push({t:'atom',v:`\\left\\lceil ${convertExpr(argStr)}\\right\\rceil`});continue;}
          if(ACCENTS[word]){tokens.push({t:'atom',v:`\\${word}{${convertExpr(argStr)}}`});continue;}
          if(word==='underline'){tokens.push({t:'atom',v:`\\underline{${convertExpr(argStr)}}`});continue;}
          if(word==='overline'){tokens.push({t:'atom',v:`\\overline{${convertExpr(argStr)}}`});continue;}
          if(LIMIT_FNS.has(word)){tokens.push({t:'atom',v:`\\${word}(${convertExpr(argStr)})`});continue;}
          tokens.push({t:'atom',v:`${word}(${convertExpr(argStr)})`});continue;
        }
        if(TYPST_DOT_SYMS[word]){tokens.push({t:'op',v:`\\text{${TYPST_DOT_SYMS[word]}}`});continue;}
        if(word==='dif'){tokens.push({t:'atom',v:'\\mathrm{d}'});continue;}
        if(BIG_OPS[word]){tokens.push({t:'atom',v:`\\${word} `});continue;}
        if(GREEK[word]){tokens.push({t:'atom',v:`\\${word} `});continue;}
        if(OPS[word]){tokens.push({t:'op',v:`\\${word} `});continue;}
        if(LIMIT_FNS.has(word)){tokens.push({t:'atom',v:`\\${word} `});continue;}
        tokens.push({t:'atom',v:word});continue;
      }
      if(/\d/.test(s[i])){
        const m=s.slice(i).match(/^\d+(?:\.\d+)?/);
        tokens.push({t:'atom',v:m[0]});i+=m[0].length;continue;
      }
      const ch=s[i++];
      tokens.push({t:ch==='+'||ch==='-'||ch==='='||ch==='<'||ch==='>'||ch===','||ch===';'||ch==='&'?'op':'atom',v:ch});
    }
    s=oldS;i=oldI;

    /* Fold infix `num / den` into `\frac{num}{den}` */
    const out=[];
    let k=0;
    while(k<tokens.length){
      if(tokens[k].t==='slash'){
        while(out.length&&out[out.length-1].t==='ws')out.pop();
        const numParts=[];
        while(out.length&&(out[out.length-1].t==='atom'||out[out.length-1].t==='paren'||out[out.length-1].t==='script')){
          numParts.unshift(out.pop());
          if(numParts[0].t==='paren')break;
        }
        let m=k+1;
        while(m<tokens.length&&tokens[m].t==='ws')m++;
        const denParts=[];
        while(m<tokens.length&&(tokens[m].t==='atom'||tokens[m].t==='paren'||tokens[m].t==='script')){
          denParts.push(tokens[m++]);
          if(denParts.length===1&&denParts[0].t==='paren'){
            while(m<tokens.length&&tokens[m].t==='script')denParts.push(tokens[m++]);
            break;
          }
        }
        if(numParts.length&&denParts.length){
          const num=numParts.length===1&&numParts[0].t==='paren'?convertExpr(numParts[0].raw):numParts.map(x=>x.v).join('');
          const den=denParts.length===1&&denParts[0].t==='paren'?convertExpr(denParts[0].raw):denParts.map(x=>x.v).join('');
          out.push({t:'atom',v:`\\frac{${num}}{${den}}`});
          k=m;continue;
        }
        out.push({t:'op',v:'/'});k++;continue;
      }
      out.push(tokens[k++]);
    }
    return out.map(x=>x.v).join('');
  }
  return convertExpr(s);
}

/* Recursive-Descent TeX -> Semantic Native MathML Core Compiler */
function texToMathML(src,displayMode){
  const s=String(src||'').trim();
  let i=0;
  function skipWs(){while(i<s.length&&/\s/.test(s[i]))i++;}
  function peek(){skipWs();return s[i]||'';}
  function readCmd(){
    if(s[i]!=='\\')return '';
    i++;
    if(i>=s.length)return '';
    if(!/[A-Za-z]/.test(s[i]))return s[i++];
    let name='';
    while(i<s.length&&/[A-Za-z]/.test(s[i]))name+=s[i++];
    if(name==='operatorname'&&s[i]==='*'){name+='*';i++;}
    return name;
  }
  function readRawGroup(){
    skipWs();
    if(s[i]!=='{'){
      if(s[i]==='\\'){const p=i;readCmd();return s.slice(p,i);}
      return s[i++]||'';
    }
    i++;let d=1,out='';
    while(i<s.length&&d>0){
      if(s[i]==='\\'&&i+1<s.length){out+=s[i]+s[i+1];i+=2;continue;}
      if(s[i]==='{')d++;
      else if(s[i]==='}'){d--;if(d===0){i++;break;}}
      out+=s[i++];
    }
    return out;
  }
  function readBracketOpt(){
    skipWs();
    if(s[i]!=='[')return null;
    i++;let d=1,out='';
    while(i<s.length&&d>0){
      if(s[i]==='[')d++;
      else if(s[i]===']'){d--;if(d===0){i++;break;}}
      out+=s[i++];
    }
    return out;
  }
  function parseArg(){
    skipWs();
    if(s[i]==='{'){
      i++;
      const inner=parseSeq('}');
      if(s[i]==='}')i++;
      return `<mrow>${inner}</mrow>`;
    }
    return parseAtom();
  }
  function splitEnvAtDepth0(str,mode){
    const parts=[];
    let cur='',depth=0,p=0;
    while(p<str.length){
      if(str.startsWith('\\begin{',p)){
        const close=str.indexOf('}',p+7);
        if(close>=0){depth++;cur+=str.slice(p,close+1);p=close+1;continue;}
      }
      if(str.startsWith('\\end{',p)){
        const close=str.indexOf('}',p+5);
        if(close>=0){depth=Math.max(0,depth-1);cur+=str.slice(p,close+1);p=close+1;continue;}
      }
      if(depth===0&&mode==='row'&&str.startsWith('\\\\',p)){
        parts.push(cur);cur='';p+=2;
        if(str[p]==='['){const ce=str.indexOf(']',p+1);if(ce>=0)p=ce+1;}
        continue;
      }
      if(depth===0&&mode==='col'&&str[p]==='&'&&(p===0||str[p-1]!=='\\')){
        parts.push(cur);cur='';p++;continue;
      }
      cur+=str[p++];
    }
    parts.push(cur);
    return parts;
  }
  function parseEnv(envName){
    const beginTag=`\\begin{${envName}}`,endTag=`\\end{${envName}}`;
    let scan=i,depth=1,endIdx=-1;
    while(scan<s.length&&depth>0){
      const nb=s.indexOf(beginTag,scan),ne=s.indexOf(endTag,scan);
      if(ne<0)break;
      if(nb>=0&&nb<ne){depth++;scan=nb+beginTag.length;}
      else{depth--;if(depth===0){endIdx=ne;break;}scan=ne+endTag.length;}
    }
    const body=endIdx>=0?s.slice(i,endIdx):s.slice(i);
    i=endIdx>=0?endIdx+endTag.length:s.length;
    const rawRows=splitEnvAtDepth0(body,'row');
    const mtrs=rawRows.filter(r=>r.trim().length>0||rawRows.length===1).map(row=>{
      const cols=splitEnvAtDepth0(row,'col').map(cell=>`<mtd>${texToMathMLInner(cell,false)}</mtd>`).join('');
      return `<mtr>${cols}</mtr>`;
    }).join('');
    const tbl=`<mtable class="ml-env-${escXml(envName.replace(/\*/g,''))}">${mtrs}</mtable>`;
    const del=ENV_DELIMS[envName]||['',''];
    if(!del[0]&&!del[1])return tbl;
    return `<mrow>${del[0]?`<mo stretchy="true">${escXml(del[0])}</mo>`:''}${tbl}${del[1]?`<mo stretchy="true">${escXml(del[1])}</mo>`:''}</mrow>`;
  }
  function styleMap(txt,map){
    return Array.from(txt).map(ch=>map[ch]||ch).join('');
  }
  function parseAtom(){
    skipWs();
    if(i>=s.length)return '';
    const ch=s[i];
    if(ch==='{'){
      i++;const inner=parseSeq('}');if(s[i]==='}')i++;
      return `<mrow>${inner}</mrow>`;
    }
    if(ch==='\\'){
      const cmd=readCmd();
      if(!cmd)return '';
      if(cmd===' '||cmd===','||cmd===';'||cmd===':')return `<mspace width="${cmd===','?'0.18em':cmd===':'?'0.24em':'0.3em'}"/>`;
      if(cmd==='quad')return '<mspace width="1em"/>';
      if(cmd==='qquad')return '<mspace width="2em"/>';
      if(cmd==='!')return '';
      if(cmd==='{'||cmd==='}'||cmd==='%'||cmd==='_'||cmd==='$'||cmd==='&'||cmd==='#')return `<mo>${escXml(cmd)}</mo>`;
      if(cmd==='|')return '<mo>\u2016</mo>';
      if(cmd==='\\')return '<mspace linebreak="newline"/>';
      if(cmd==='frac'||cmd==='dfrac'||cmd==='tfrac'){
        const a=parseArg(),b=parseArg();
        return `<mfrac>${a||'<mrow/>'}${b||'<mrow/>'}</mfrac>`;
      }
      if(cmd==='binom'||cmd==='dbinom'||cmd==='tbinom'){
        const a=parseArg(),b=parseArg();
        return `<mrow><mo stretchy="true">(</mo><mfrac linethickness="0">${a||'<mrow/>'}${b||'<mrow/>'}</mfrac><mo stretchy="true">)</mo></mrow>`;
      }
      if(cmd==='sqrt'){
        const opt=readBracketOpt();
        const body=parseArg();
        if(opt!==null)return `<mroot>${body||'<mrow/>'}<mrow>${texToMathMLInner(opt,false)}</mrow></mroot>`;
        return `<msqrt>${body||'<mrow/>'}</msqrt>`;
      }
      if(cmd==='text'||cmd==='textrm'||cmd==='mbox'||cmd==='operatorname'){
        const txt=readRawGroup();
        return cmd==='operatorname'?`<mi mathvariant="normal">${escXml(txt)}</mi>`:`<mtext>${escXml(txt)}</mtext>`;
      }
      if(cmd==='mathbf'||cmd==='boldsymbol'||cmd==='bm'){
        const raw=readRawGroup();
        return `<mrow mathvariant="bold" class="ml-bf">${texToMathMLInner(raw,false)}</mrow>`;
      }
      if(cmd==='mathrm'||cmd==='rm'){
        const raw=readRawGroup();
        return `<mrow mathvariant="normal" class="ml-rm">${texToMathMLInner(raw,false)}</mrow>`;
      }
      if(cmd==='mathit'){
        const raw=readRawGroup();
        return `<mrow mathvariant="italic">${texToMathMLInner(raw,false)}</mrow>`;
      }
      if(cmd==='mathtt'||cmd==='texttt'){
        const raw=readRawGroup();
        return `<mtext class="ml-tt">${escXml(raw)}</mtext>`;
      }
      if(cmd==='mathsf'){
        const raw=readRawGroup();
        return `<mrow mathvariant="sans-serif">${texToMathMLInner(raw,false)}</mrow>`;
      }
      if(cmd==='mathbb'){
        const raw=readRawGroup();
        return `<mi mathvariant="normal">${escXml(styleMap(raw,BB_MAP))}</mi>`;
      }
      if(cmd==='mathcal'||cmd==='mathscr'){
        const raw=readRawGroup();
        return `<mi mathvariant="normal">${escXml(styleMap(raw,CAL_MAP))}</mi>`;
      }
      if(cmd==='color'||cmd==='textcolor'){
        const col=readRawGroup().replace(/[^#a-zA-Z0-9(),.% -]/g,'');
        const body=cmd==='textcolor'?parseArg():'';
        return body?`<mrow style="color:${escXml(col)}">${body}</mrow>`:'';
      }
      if(ACCENTS[cmd]){
        const body=parseArg();
        return `<mover accent="true">${body||'<mrow/>'}<mo stretchy="true">${ACCENTS[cmd]}</mo></mover>`;
      }
      if(cmd==='underline'||cmd==='underbrace'){
        const body=parseArg();
        const bar=cmd==='underbrace'?'\u23df':'\u00af';
        return `<munder>${body||'<mrow/>'}<mo stretchy="true">${bar}</mo></munder>`;
      }
      if(cmd==='overbrace'){
        const body=parseArg();
        return `<mover>${body||'<mrow/>'}<mo stretchy="true">\u23de</mo></mover>`;
      }
      if(cmd==='left'){
        skipWs();
        let d='';
        if(s[i]==='\\'){const dc=readCmd();d=OPS[dc]||dc;}else d=s[i++]||'';
        const inner=parseSeq('__right__');
        let rd='';
        if(s.slice(i,i+6)==='\\right'&&!/[A-Za-z]/.test(s[i+6]||'')){
          i+=6;skipWs();
          if(s[i]==='\\'){const rc=readCmd();rd=OPS[rc]||rc;}else rd=s[i++]||'';
        }
        return `<mrow>${d&&d!=='.'?`<mo stretchy="true">${escXml(d)}</mo>`:''}${inner}${rd&&rd!=='.'?`<mo stretchy="true">${escXml(rd)}</mo>`:''}</mrow>`;
      }
      if(cmd==='right'){return '';}
      if(cmd==='big'||cmd==='Big'||cmd==='bigg'||cmd==='Bigg'||cmd==='bigl'||cmd==='bigr'||cmd==='Bigl'||cmd==='Bigr'){
        skipWs();
        let d='';
        if(s[i]==='\\'){const dc=readCmd();d=OPS[dc]||dc;}else d=s[i++]||'';
        return `<mo stretchy="true" symmetric="true">${escXml(d)}</mo>`;
      }
      if(cmd==='begin'){
        const env=readRawGroup().trim();
        return parseEnv(env);
      }
      if(cmd==='displaystyle'||cmd==='textstyle'||cmd==='limits'||cmd==='nolimits')return '';
      if(BIG_OPS[cmd])return `<mo largeop="true" movablelimits="true" data-bigop="1">${BIG_OPS[cmd]}</mo>`;
      if(GREEK[cmd])return `<mi>${GREEK[cmd]}</mi>`;
      if(OPS[cmd])return `<mo>${escXml(OPS[cmd])}</mo>`;
      if(LIMIT_FNS.has(cmd))return `<mi mathvariant="normal" data-limitfn="${cmd==='lim'||cmd==='sup'||cmd==='inf'||cmd==='max'||cmd==='min'||cmd==='argmax'||cmd==='argmin'||cmd==='limsup'||cmd==='liminf'?'1':'0'}">${escXml(cmd)}</mi>`;
      return `<mi mathvariant="normal">${escXml(cmd)}</mi>`;
    }
    if(/[0-9]/.test(ch)){
      let num='';
      while(i<s.length&&/[0-9.]/.test(s[i]))num+=s[i++];
      return `<mn>${escXml(num)}</mn>`;
    }
    if(/[A-Za-z]/.test(ch)){
      i++;return `<mi>${ch}</mi>`;
    }
    if(ch==="'"){
      let p='';while(i<s.length&&s[i]==="'"){p+='\u2032';i++;}
      return `<mo>${p}</mo>`;
    }
    i++;
    if(ch==='-')return '<mo>\u2212</mo>';
    return `<mo>${escXml(ch)}</mo>`;
  }
  function parseUnit(){
    let base=parseAtom();
    if(!base)return '';
    let sub=null,sup=null;
    while(true){
      skipWs();
      if(s[i]==='_'&&sub===null){i++;sub=parseArg();}
      else if(s[i]==='^'&&sup===null){i++;sup=parseArg();}
      else if(s[i]==="'"&&sup===null){
        let pr='';while(i<s.length&&s[i]==="'"){pr+='\u2032';i++;}
        sup=`<mo>${pr}</mo>`;
      }else break;
    }
    if(sub===null&&sup===null)return base;
    const isUnderOver=displayMode&&/^<(?:mo|mi)\b[^>]*data-(?:bigop|limitfn)="1"/.test(base);
    if(sub!==null&&sup!==null){
      return isUnderOver?`<munderover>${base}${sub}${sup}</munderover>`:`<msubsup>${base}${sub}${sup}</msubsup>`;
    }
    if(sub!==null){
      return isUnderOver?`<munder>${base}${sub}</munder>`:`<msub>${base}${sub}</msub>`;
    }
    return isUnderOver?`<mover>${base}${sup}</mover>`:`<msup>${base}${sup}</msup>`;
  }
  function parseSeq(stop){
    let out='';
    while(i<s.length){
      skipWs();
      if(i>=s.length)break;
      if(stop==='}'&&s[i]==='}')break;
      if(stop==='__right__'&&s.slice(i,i+6)==='\\right'&&!/[A-Za-z]/.test(s[i+6]||''))break;
      const before=i;
      out+=parseUnit();
      if(i===before)i++;
    }
    return out;
  }
  return parseSeq('');
}

function texToMathMLInner(src,displayMode){
  return texToMathML(src,displayMode);
}

function renderMathML(raw,opts={}){
  const displayMode=!!opts.display;
  const dialect=detectMathDialect(raw,opts.dialect||'auto');
  const tex=dialect==='typst'?typstToTex(raw):String(raw||'');
  const inner=texToMathML(tex,displayMode);
  const dispAttr=displayMode?' display="block"':' display="inline"';
  return {
    dialect,
    tex,
    html:`<math xmlns="http://www.w3.org/1998/Math/MathML"${dispAttr}>${inner}</math>`
  };
}

function copyFormulaSource(el,ev){
  if(ev)ev.stopPropagation();
  const raw=el?.closest?.('[data-math-src]')?.dataset?.mathSrc||'';
  if(!raw)return;
  if(typeof copyText==='function')copyText(raw,'Copied formula source',el);
}

global.TwigMath={
  detectMathDialect,
  typstToTex,
  renderMathML,
  copyFormulaSource
};
global.copyFormulaSource=copyFormulaSource;
})(window);
