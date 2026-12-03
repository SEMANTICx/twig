/* Twig Web Cockpit - Ghost-Stop Block WYSIWYG Markdown/Plan/Bot Document Co-Editor */
(function(global){
'use strict';

let nextBlkId=1;
const mkId=()=>'wblk-'+(nextBlkId++);

/* Parse Markdown into a deterministic Block AST preserving exact syntax round-trip */
function parseMdBlocks(md){
  const lines=String(md??'').replace(/\r\n/g,'\n').split('\n');
  const blocks=[];
  let i=0;
  // Preserve leading YAML frontmatter verbatim (`---` ... `---`)
  if(lines.length>=3&&lines[0].trim()==='---'){
    let fmEnd=-1;
    for(let k=1;k<lines.length&&k<80;k++){
      if(lines[k].trim()==='---'||lines[k].trim()==='...'){fmEnd=k;break;}
    }
    if(fmEnd>0){
      blocks.push({id:mkId(),type:'frontmatter',text:lines.slice(1,fmEnd).join('\n')});
      i=fmEnd+1;
    }
  }
  while(i<lines.length){
    const ln=lines[i],tr=ln.trim();
    if(!tr){i++;continue;}
    const fm=tr.match(/^(`{3,}|~{3,})(.*)$/);
    if(fm){
      const ch=fm[1][0],flen=fm[1].length,lang=(fm[2]||'').trim().split(/\s+/)[0].toLowerCase();
      i++;const buf=[];
      const closeRe=new RegExp(`^${ch}{${flen},}\\s*$`);
      while(i<lines.length&&!closeRe.test(lines[i].trim())){buf.push(lines[i]);i++;}
      if(i<lines.length)i++;
      const isMath=lang==='math'||lang==='latex'||lang==='tex'||lang==='typst';
      blocks.push({id:mkId(),type:isMath?'math':'code',lang:lang||(isMath?'tex':''),fenceChar:ch,fenceLen:flen,text:buf.join('\n')});
      continue;
    }
    if(tr.startsWith('$$')){
      if(tr.length>2&&tr.endsWith('$$')){
        blocks.push({id:mkId(),type:'math',lang:'auto',text:tr.slice(2,-2).trim()});
        i++;continue;
      }
      const buf=[tr.slice(2)];i++;
      while(i<lines.length&&!lines[i].trim().endsWith('$$')){buf.push(lines[i]);i++;}
      if(i<lines.length){buf.push(lines[i].trim().slice(0,-2));i++;}
      blocks.push({id:mkId(),type:'math',lang:'auto',text:buf.join('\n').trim()});
      continue;
    }
    if(/^(?:---|\*\*\*|___)\s*$/.test(tr)){
      blocks.push({id:mkId(),type:'hr',text:''});i++;continue;
    }
    const hm=tr.match(/^(#{1,4})\s+(.*)$/);
    if(hm){
      blocks.push({id:mkId(),type:'heading',level:hm[1].length,text:hm[2]});i++;continue;
    }
    const tm=ln.match(/^(\s*)[-*]\s+\[([ xX])\]\s+(.*)$/);
    if(tm){
      blocks.push({id:mkId(),type:'task',indent:Math.min(4,Math.floor(tm[1].length/2)),checked:tm[2].toLowerCase()==='x',text:tm[3]});
      i++;continue;
    }
    const bm=ln.match(/^(\s*)[-*]\s+(.*)$/);
    if(bm){
      blocks.push({id:mkId(),type:'bullet',indent:Math.min(4,Math.floor(bm[1].length/2)),text:bm[2]});
      i++;continue;
    }
    const om=ln.match(/^(\s*)(\d+)[.)]\s+(.*)$/);
    if(om){
      blocks.push({id:mkId(),type:'ordered',indent:Math.min(4,Math.floor(om[1].length/2)),num:parseInt(om[2],10)||1,text:om[3]});
      i++;continue;
    }
    if(/^>\s?/.test(tr)){
      const qLines=[];
      while(i<lines.length&&/^>\s?/.test(lines[i].trim())){qLines.push(lines[i].trim().replace(/^>\s?/,''));i++;}
      blocks.push({id:mkId(),type:'quote',text:qLines.join('\n')});
      continue;
    }
    if(tr.includes('|')&&i+1<lines.length&&/^\|?[\s:-]+\|[\s|:-]*$/.test(lines[i+1].trim())){
      const tLines=[ln,lines[i+1]];i+=2;
      while(i<lines.length&&lines[i].trim().includes('|')){tLines.push(lines[i]);i++;}
      blocks.push({id:mkId(),type:'table',text:tLines.join('\n')});
      continue;
    }
    const pLines=[ln];i++;
    while(i<lines.length){
      const nxt=lines[i],nt=nxt.trim();
      if(!nt||/^(#{1,4}\s|`{3,}|~{3,}|\$\$|>\s?|[-*]\s+|\d+[.)]\s+|(?:---|\*\*\*|___)\s*$)/.test(nt))break;
      if(nt.includes('|')&&i+1<lines.length&&/^\|?[\s:-]+\|[\s|:-]*$/.test(lines[i+1].trim()))break;
      pLines.push(nxt);i++;
    }
    blocks.push({id:mkId(),type:'paragraph',text:pLines.join('\n')});
  }
  if(!blocks.length)blocks.push({id:mkId(),type:'paragraph',text:''});
  return blocks;
}

function serializeBlock(b){
  const ind='  '.repeat(b.indent||0);
  switch(b.type){
    case 'frontmatter': return `---\n${b.text}\n---`;
    case 'heading': return '#'.repeat(Math.max(1,Math.min(4,b.level||2)))+' '+b.text;
    case 'task': return `${ind}- [${b.checked?'x':' '}] ${b.text}`;
    case 'bullet': return `${ind}- ${b.text}`;
    case 'ordered': return `${ind}${b.num||1}. ${b.text}`;
    case 'quote': return String(b.text||'').split('\n').map(l=>`> ${l}`).join('\n');
    case 'math': return b.lang==='typst'?`\`\`\`typst\n${b.text}\n\`\`\``:`$$\n${b.text}\n$$`;
    case 'code': {
      const ch=b.fenceChar||'`',len=Math.max(3,b.fenceLen||3);
      const fence=ch.repeat(len);
      return `${fence}${b.lang||''}\n${b.text}\n${fence}`;
    }
    case 'hr': return '---';
    case 'table': return b.text;
    default: return b.text;
  }
}

function serializeMdBlocks(blocks){
  let out='';
  for(let i=0;i<blocks.length;i++){
    const b=blocks[i],prev=blocks[i-1];
    const compactList=prev&&(prev.type==='task'||prev.type==='bullet'||prev.type==='ordered')&&(b.type==='task'||b.type==='bullet'||b.type==='ordered');
    if(i>0)out+=compactList?'\n':'\n\n';
    out+=serializeBlock(b);
  }
  return out+'\n';
}

function ghostMarkerFor(b){
  switch(b.type){
    case 'frontmatter': return 'yml';
    case 'heading': return '#'.repeat(b.level||2);
    case 'task': return b.checked?'[x]':'[ ]';
    case 'bullet': return '-';
    case 'ordered': return `${b.num||1}.`;
    case 'quote': return '>';
    case 'math': return b.lang==='typst'?'typ':'$$';
    case 'code': return b.lang||'```';
    case 'table': return 'tbl';
    case 'hr': return '---';
    default: return '\u00b6';
  }
}

function isStructuredBlock(b){
  return b&&(b.type==='math'||b.type==='code'||b.type==='table'||b.type==='hr'||b.type==='frontmatter');
}

function computeSimpleDiffSummary(before,after){
  const a=String(before||'').replace(/\r\n/g,'\n').split('\n');
  const b=String(after||'').replace(/\r\n/g,'\n').split('\n');
  const changes=[];
  const maxL=Math.max(a.length,b.length);
  for(let i=0;i<maxL;i++){
    if(a[i]!==b[i]){
      if(a[i]!==undefined&&b[i]===undefined)changes.push(`- L${i+1}: ${a[i]}`);
      else if(a[i]===undefined&&b[i]!==undefined)changes.push(`+ L${i+1}: ${b[i]}`);
      else changes.push(`~ L${i+1}: ${a[i]} => ${b[i]}`);
      if(changes.length>=32){changes.push('... (truncated)');break;}
    }
  }
  return changes.join('\n');
}

const WRAP_PAIRS={'*':'*','`':'`','$':'$','(':')','[':']','{':'}','"':'"'};
let activeEditor=null;

function mountGhostDocEditor(container,opts){
  if(!container)return null;
  const initialMd=String(opts.markdown||'');
  const state={
    container,
    title:opts.title||'Document',
    subtitle:opts.subtitle||'',
    saveLabel:opts.saveLabel||'Save',
    syncAgentLabel:opts.syncAgentLabel||'',
    initialMd,
    blocks:parseMdBlocks(initialMd),
    activeId:null,
    armedId:null,
    goalCol:null,
    dirty:false,
    saving:false,
    showGhosts:true,
    undoStack:[],
    redoStack:[],
    lastUndoMs:0,
    lastUndoBlk:'',
    lastGoodMath:new Map(),
    onChange:opts.onChange||null,
    onSave:opts.onSave||null,
    onSyncAgent:opts.onSyncAgent||null,
    onComment:opts.onComment||null,
    onClose:opts.onClose||null
  };

  function cloneBlocks(){return state.blocks.map(b=>({...b}));}
  function notifyChange(){if(state.onChange)state.onChange(currentMd());}
  function pushUndo(blkId,coalesce){
    const now=Date.now();
    if(coalesce&&state.undoStack.length&&blkId===state.lastUndoBlk&&(now-state.lastUndoMs)<=750){
      state.lastUndoMs=now;
      return;
    }
    state.undoStack.push({blocks:cloneBlocks(),activeId:state.activeId});
    if(state.undoStack.length>120)state.undoStack.shift();
    state.redoStack.length=0;
    state.lastUndoMs=coalesce?now:0;
    state.lastUndoBlk=coalesce?(blkId||''):'';
  }
  function undo(){
    if(!state.undoStack.length)return;
    state.redoStack.push({blocks:cloneBlocks(),activeId:state.activeId});
    const prev=state.undoStack.pop();
    state.blocks=prev.blocks;
    state.activeId=prev.activeId;
    state.armedId=null;
    state.lastUndoMs=0;state.lastUndoBlk='';
    state.dirty=serializeMdBlocks(state.blocks).trim()!==state.initialMd.trim();
    notifyChange();
    renderAll(true);
  }
  function redo(){
    if(!state.redoStack.length)return;
    state.undoStack.push({blocks:cloneBlocks(),activeId:state.activeId});
    const nxt=state.redoStack.pop();
    state.blocks=nxt.blocks;
    state.activeId=nxt.activeId;
    state.armedId=null;
    state.lastUndoMs=0;state.lastUndoBlk='';
    state.dirty=serializeMdBlocks(state.blocks).trim()!==state.initialMd.trim();
    notifyChange();
    renderAll(true);
  }
  function currentMd(){return serializeMdBlocks(state.blocks);}

  function renderMathPreview(b){
    const raw=String(b.text||'');
    const expr=typeof balanceStreamingTex==='function'?balanceStreamingTex(raw):raw;
    let html='';
    if(expr&&window.TwigMath&&typeof window.TwigMath.renderMathML==='function'){
      html=window.TwigMath.renderMathML(expr,{display:true,dialect:b.lang==='typst'?'typst':'auto'}).html;
    }
    const balanced=raw.trim()===expr.trim()&&expr.length>0;
    if(balanced&&html)state.lastGoodMath.set(b.id,html);
    const shown=html||state.lastGoodMath.get(b.id)||'';
    return {html:shown||'<span style="color:var(--fg-muted);font-size:12px">Type TeX or Typst math…</span>',stale:!balanced&&!!state.lastGoodMath.get(b.id)};
  }

  function renderInactiveBlock(b){
    if(b.type==='hr')return '<hr class="wdoc-hr">';
    if(b.type==='heading'){
      const tag='h'+(Math.min(5,(b.level||2)+1));
      return `<${tag} class="wdoc-h">${typeof fmtIn==='function'?fmtIn(b.text||''):esc(b.text||'')}</${tag}>`;
    }
    if(b.type==='task'){
      return `<div class="wdoc-task${b.checked?' done':''}" style="padding-left:${(b.indent||0)*18}px">
        <button type="button" class="md-chk${b.checked?' on':''}" data-chk="${b.id}" title="Toggle task">${b.checked?'✓':''}</button>
        <span class="wdoc-task-txt">${typeof fmtIn==='function'?fmtIn(b.text||''):esc(b.text||'')}</span>
      </div>`;
    }
    if(b.type==='bullet'){
      return `<div class="wdoc-li" style="padding-left:${(b.indent||0)*18}px"><span class="wdoc-dot">•</span><span>${typeof fmtIn==='function'?fmtIn(b.text||''):esc(b.text||'')}</span></div>`;
    }
    if(b.type==='ordered'){
      return `<div class="wdoc-li" style="padding-left:${(b.indent||0)*18}px"><span class="wdoc-num">${b.num||1}.</span><span>${typeof fmtIn==='function'?fmtIn(b.text||''):esc(b.text||'')}</span></div>`;
    }
    if(b.type==='math'){
      const p=renderMathPreview(b);
      return `<div class="wdoc-math-view${p.stale?' stale-visual':''}">${p.html}</div>`;
    }
    if(b.type==='frontmatter'){
      return `<div class="code-box" style="margin:2px 0"><div class="code-bar"><span>frontmatter (yaml)</span></div><pre><code>${esc(b.text||'')}</code></pre></div>`;
    }
    if(b.type==='code'){
      return `<div class="code-box" style="margin:2px 0"><div class="code-bar"><span>${esc(b.lang||'code')}</span></div><pre><code>${typeof shCode==='function'?shCode(b.text||''):esc(b.text||'')}</code></pre></div>`;
    }
    if(b.type==='quote'||b.type==='table'){
      return typeof fmtMd==='function'?fmtMd(serializeBlock(b)):`<p>${esc(b.text||'')}</p>`;
    }
    return `<p class="wdoc-p">${typeof fmtIn==='function'?fmtIn(b.text||''):esc(b.text||'')}</p>`;
  }

  function autoResizeTa(ta){
    if(!ta)return;
    ta.style.height='auto';
    ta.style.height=Math.max(26,ta.scrollHeight)+'px';
  }

  function focusBlock(id,caretPos){
    state.activeId=id;
    state.armedId=null;
    renderAll(false);
    requestAnimationFrame(()=>{
      const ta=container.querySelector(`.wdoc-blk[data-bid="${id}"] .wdoc-blk-in`);
      if(!ta)return;
      ta.focus();
      autoResizeTa(ta);
      const len=ta.value.length;
      const pos=caretPos==='end'?len:caretPos==='start'?0:Math.max(0,Math.min(len,typeof caretPos==='number'?caretPos:len));
      ta.selectionStart=ta.selectionEnd=pos;
    });
  }

  function updateToolbarStatus(){
    const stEl=container.querySelector('.wdoc-dirty-tag');
    if(stEl){
      stEl.textContent=state.saving?'Saving…':state.dirty?'Unsaved changes':'Saved';
      stEl.classList.toggle('dirty',state.dirty);
    }
    const saveBtn=container.querySelector('[data-wact="save"]');
    if(saveBtn)saveBtn.disabled=state.saving||!state.dirty;
  }

  async function triggerSave(syncAgent){
    if(state.saving)return;
    const md=currentMd();
    const diff=computeSimpleDiffSummary(state.initialMd,md);
    if(syncAgent&&state.onSyncAgent){
      state.saving=true;updateToolbarStatus();
      try{
        if(state.onSave&&state.dirty){
          const ok=await state.onSave(md);
          if(ok===false)return;
          state.initialMd=md;state.dirty=false;
        }
        await state.onSyncAgent(md,diff);
      }finally{state.saving=false;updateToolbarStatus();}
      return;
    }
    if(!state.onSave)return;
    state.saving=true;updateToolbarStatus();
    try{
      const ok=await state.onSave(md);
      if(ok!==false){state.initialMd=md;state.dirty=false;}
    }finally{state.saving=false;updateToolbarStatus();}
  }

  function syncArmedDom(){
    container.querySelectorAll('.wdoc-blk').forEach(el=>{
      const armed=!!state.armedId&&el.dataset.bid===state.armedId;
      el.classList.toggle('armed',armed);
      const slot=el.querySelector('.wdoc-slot');
      if(!slot)return;
      const bar=slot.querySelector('.wdoc-armed-bar');
      if(armed&&!bar){
        const div=document.createElement('div');
        div.className='wdoc-armed-bar';
        div.textContent='Armed for deletion - press Backspace again to remove block (any other key cancels)';
        slot.appendChild(div);
      }else if(!armed&&bar){
        bar.remove();
      }
    });
  }

  function renderAll(refocusActive){
    const prevTa=refocusActive?container.querySelector('.wdoc-blk.active .wdoc-blk-in'):null;
    const savedSel=prevTa?[prevTa.selectionStart,prevTa.selectionEnd]:null;
    const blocksHtml=state.blocks.map((b,idx)=>{
      const isAct=b.id===state.activeId;
      const isArmed=b.id===state.armedId;
      const marker=ghostMarkerFor(b);
      const cls=`wdoc-blk t-${b.type}${isAct?' active':''}${isArmed?' armed':''}${state.showGhosts?' show-ghost':''}`;
      let bodyHtml='';
      if(isAct&&b.type!=='hr'){
        const mono=b.type==='code'||b.type==='math'||b.type==='table'||b.type==='frontmatter';
        const rows=Math.max(1,String(b.text||'').split('\n').length);
        const hCls=b.type==='heading'?` h${b.level||2}`:'';
        const liveMath=b.type==='math'?(()=>{const p=renderMathPreview(b);return `<div class="wdoc-math-live${p.stale?' stale-visual':''}">${p.html}</div>`;})():'';
        const langBar=(b.type==='code'||b.type==='math')?`<div class="wdoc-blk-meta"><span>${b.type==='math'?'Formula (TeX / Typst)':'Code block'}</span><input class="wdoc-lang-in" data-blang="${b.id}" value="${esc(b.lang||'')}" placeholder="${b.type==='math'?'tex | typst':'lang'}" title="Block language or math syntax"></div>`:'';
        bodyHtml=`${langBar}<textarea class="wdoc-blk-in${mono?' mono':''}${hCls}" data-bin="${b.id}" rows="${rows}" spellcheck="${mono?'false':'true'}">${esc(b.text||'')}</textarea>${liveMath}`;
      }else{
        bodyHtml=`<div class="wdoc-view">${renderInactiveBlock(b)}</div>`;
      }
      const armedBar=isArmed?`<div class="wdoc-armed-bar">Armed for deletion - press Backspace again to remove block (any other key cancels)</div>`:'';
      return `<div class="${cls}" data-bid="${b.id}" data-idx="${idx}">
        <div class="wdoc-ghost" data-bghost="${b.id}" title="Click to focus block">${esc(marker)}</div>
        <div class="wdoc-slot">${bodyHtml}${armedBar}</div>
      </div>`;
    }).join('');

    container.innerHTML=`<div class="wdoc-shell">
      <div class="wdoc-toolbar">
        <div class="wdoc-tb-l">
          <strong class="wdoc-tb-title">${esc(state.title)}</strong>
          <span class="wdoc-dirty-tag${state.dirty?' dirty':''}">${state.saving?'Saving…':state.dirty?'Unsaved changes':'Saved'}</span>
        </div>
        <div class="wdoc-tb-r">
          <button type="button" class="btn-xs" data-wact="ghosts" title="Toggle fixed-width ghost syntax markers">${state.showGhosts?'Ghosts: On':'Ghosts: Off'}</button>
          <button type="button" class="btn-xs" data-wact="add-math" title="Insert TeX/Typst math block">+ Math</button>
          ${state.onComment?`<button type="button" class="btn-xs" data-wact="comment" title="Send comment on current block/selection (Alt+C)">Comment</button>`:''}
          ${state.onSyncAgent?`<button type="button" class="btn-xs" style="color:var(--accent)" data-wact="sync" title="Save edits and notify agent">${esc(state.syncAgentLabel||'Save & Sync Agent')}</button>`:''}
          <button type="button" class="btn-pri" style="height:25px;padding:0 10px;font-size:11.5px" data-wact="save" ${state.saving||!state.dirty?'disabled':''}>${esc(state.saveLabel)}</button>
          ${state.onClose?`<button type="button" class="btn-xs" data-wact="close">Done</button>`:''}
        </div>
      </div>
      ${state.subtitle?`<div class="wdoc-subbar">${esc(state.subtitle)}</div>`:''}
      <div class="wdoc-canvas" tabindex="-1">${blocksHtml}</div>
    </div>`;

    container.querySelectorAll('.wdoc-blk-in').forEach(autoResizeTa);
    if(refocusActive&&state.activeId){
      const ta=container.querySelector(`.wdoc-blk[data-bid="${state.activeId}"] .wdoc-blk-in`);
      if(ta){
        ta.focus();autoResizeTa(ta);
        if(savedSel){
          const mx=ta.value.length;
          ta.selectionStart=Math.min(mx,savedSel[0]);
          ta.selectionEnd=Math.min(mx,savedSel[1]);
        }
      }
    }
  }

  function handleBlockInput(ta){
    const id=ta.dataset.bin;
    const idx=state.blocks.findIndex(b=>b.id===id);
    if(idx<0)return;
    const b=state.blocks[idx];
    pushUndo(id,true);
    b.text=ta.value;
    state.dirty=true;
    state.armedId=null;
    /* Live markdown prefix promotion in paragraph blocks */
    if(b.type==='paragraph'){
      const hm=b.text.match(/^(#{1,4})\s+(.*)$/);
      const tm=b.text.match(/^[-*]\s+\[([ xX])\]\s+(.*)$/);
      const bm=b.text.match(/^[-*]\s+(.*)$/);
      const om=b.text.match(/^(\d+)[.)]\s+(.*)$/);
      const qm=b.text.match(/^>\s+(.*)$/);
      if(hm&&!b.text.includes('\n')){b.type='heading';b.level=hm[1].length;b.text=hm[2];return focusBlock(b.id,'end');}
      if(tm&&!b.text.includes('\n')){b.type='task';b.checked=tm[1].toLowerCase()==='x';b.text=tm[2];return focusBlock(b.id,'end');}
      if(bm&&!b.text.includes('\n')){b.type='bullet';b.text=bm[1];return focusBlock(b.id,'end');}
      if(om&&!b.text.includes('\n')){b.type='ordered';b.num=parseInt(om[1],10)||1;b.text=om[2];return focusBlock(b.id,'end');}
      if(qm&&!b.text.includes('\n')){b.type='quote';b.text=qm[1];return focusBlock(b.id,'end');}
      if(b.text.trim()==='$$'){b.type='math';b.lang='auto';b.text='';notifyChange();return focusBlock(b.id,0);}
    }else if(b.type==='bullet'){
      const btm=b.text.match(/^\[([ xX])\]\s+(.*)$/);
      if(btm&&!b.text.includes('\n')){b.type='task';b.checked=btm[1].toLowerCase()==='x';b.text=btm[2];notifyChange();return focusBlock(b.id,'end');}
    }
    autoResizeTa(ta);
    if(b.type==='math'){
      const live=ta.parentElement?.querySelector('.wdoc-math-live');
      if(live){
        const p=renderMathPreview(b);
        live.classList.toggle('stale-visual',p.stale);
        live.innerHTML=p.html;
      }
    }
    notifyChange();
    updateToolbarStatus();
  }

  function handleBlockKeydown(e,ta){
    if(e.isComposing||e.keyCode===229)return;
    const id=ta.dataset.bin;
    const idx=state.blocks.findIndex(b=>b.id===id);
    if(idx<0)return;
    const b=state.blocks[idx];
    const mod=e.metaKey||e.ctrlKey;

    if(mod&&e.key.toLowerCase()==='s'){e.preventDefault();triggerSave(false);return;}
    if(mod&&e.key.toLowerCase()==='z'&&!e.shiftKey){e.preventDefault();undo();return;}
    if((mod&&e.key.toLowerCase()==='y')||(mod&&e.shiftKey&&e.key.toLowerCase()==='z')){e.preventDefault();redo();return;}
    if(e.altKey&&e.key.toLowerCase()==='c'&&state.onComment){
      e.preventDefault();
      const sel=ta.value.slice(ta.selectionStart,ta.selectionEnd).trim()||b.text.slice(0,120);
      state.onComment(sel,b);return;
    }

    if(e.key!=='Backspace'&&state.armedId){state.armedId=null;syncArmedDom();}

    /* Selection delimiter wrapping */
    if(!mod&&!e.altKey&&WRAP_PAIRS[e.key]&&ta.selectionStart<ta.selectionEnd){
      e.preventDefault();
      pushUndo(id,false);
      const st=ta.selectionStart,en=ta.selectionEnd,op=e.key,cl=WRAP_PAIRS[e.key];
      b.text=ta.value.slice(0,st)+op+ta.value.slice(st,en)+cl+ta.value.slice(en);
      ta.value=b.text;
      ta.selectionStart=st+1;ta.selectionEnd=en+1;
      state.dirty=true;notifyChange();updateToolbarStatus();return;
    }

    /* Sticky GoalCol across block boundaries */
    if(e.key==='ArrowUp'&&!e.shiftKey){
      const before=ta.value.slice(0,ta.selectionStart);
      if(!before.includes('\n')&&idx>0){
        let pIdx=idx-1;
        while(pIdx>=0&&state.blocks[pIdx].type==='hr')pIdx--;
        if(pIdx<0)return;
        e.preventDefault();
        if(state.goalCol===null)state.goalCol=before.length;
        const prev=state.blocks[pIdx];
        const lastLn=String(prev.text||'').split('\n').pop()||'';
        const lineStart=Math.max(0,(prev.text||'').length-lastLn.length);
        focusBlock(prev.id,lineStart+Math.min(state.goalCol,lastLn.length));
        return;
      }
      state.goalCol=null;
    }
    if(e.key==='ArrowDown'&&!e.shiftKey){
      const after=ta.value.slice(ta.selectionStart);
      if(!after.includes('\n')&&idx+1<state.blocks.length){
        let nIdx=idx+1;
        while(nIdx<state.blocks.length&&state.blocks[nIdx].type==='hr')nIdx++;
        if(nIdx>=state.blocks.length)return;
        e.preventDefault();
        const before=ta.value.slice(0,ta.selectionStart);
        const curCol=before.length-(before.lastIndexOf('\n')+1);
        if(state.goalCol===null)state.goalCol=curCol;
        const nxt=state.blocks[nIdx];
        const firstLn=String(nxt.text||'').split('\n')[0]||'';
        focusBlock(nxt.id,Math.min(state.goalCol,firstLn.length));
        return;
      }
      state.goalCol=null;
    }
    if(e.key!=='ArrowUp'&&e.key!=='ArrowDown')state.goalCol=null;

    /* Tab indent/outdent on list/task blocks */
    if(e.key==='Tab'&&(b.type==='task'||b.type==='bullet'||b.type==='ordered')){
      e.preventDefault();
      pushUndo(id,false);
      b.indent=Math.max(0,Math.min(4,(b.indent||0)+(e.shiftKey?-1:1)));
      state.dirty=true;focusBlock(b.id,ta.selectionStart);return;
    }

    /* Enter continuation for single-line blocks (Shift+Enter inserts soft newline) */
    if(e.key==='Enter'&&!e.shiftKey&&b.type!=='code'&&b.type!=='math'&&b.type!=='table'){
      e.preventDefault();
      pushUndo(id,false);
      if((b.type==='task'||b.type==='bullet'||b.type==='ordered')&&!b.text.trim()){
        b.type='paragraph';b.indent=0;state.dirty=true;focusBlock(b.id,0);return;
      }
      const st=ta.selectionStart,en=ta.selectionEnd;
      const head=ta.value.slice(0,st),tail=ta.value.slice(en);
      b.text=head;
      const nextType=(b.type==='task'||b.type==='bullet'||b.type==='ordered')?b.type:'paragraph';
      const nb={id:mkId(),type:nextType,text:tail};
      if(nextType==='task'){nb.checked=false;nb.indent=b.indent||0;}
      else if(nextType==='bullet'){nb.indent=b.indent||0;}
      else if(nextType==='ordered'){nb.indent=b.indent||0;nb.num=(b.num||1)+1;}
      state.blocks.splice(idx+1,0,nb);
      state.dirty=true;
      focusBlock(nb.id,0);return;
    }

    /* Backspace at start of block: demote syntax, two-stage Armed delete structured prev block, or merge */
    if(e.key==='Backspace'&&ta.selectionStart===0&&ta.selectionEnd===0){
      if(b.type==='heading'||b.type==='task'||b.type==='bullet'||b.type==='ordered'||b.type==='quote'){
        e.preventDefault();pushUndo(id,false);
        if(b.type==='heading'&&b.level>1)b.level--;
        else{b.type='paragraph';b.indent=0;}
        state.dirty=true;focusBlock(b.id,0);return;
      }
      if(isStructuredBlock(b)&&!b.text.trim()&&state.blocks.length>1){
        e.preventDefault();
        if(state.armedId===b.id){
          pushUndo(id,false);
          state.blocks.splice(idx,1);
          state.armedId=null;state.dirty=true;notifyChange();
          focusBlock(state.blocks[Math.max(0,idx-1)].id,'end');
        }else{
          state.armedId=b.id;syncArmedDom();
        }
        return;
      }
      if(idx>0){
        e.preventDefault();
        const prev=state.blocks[idx-1];
        if(isStructuredBlock(prev)){
          if(state.armedId===prev.id){
            pushUndo(id,false);
            state.blocks.splice(idx-1,1);
            state.armedId=null;state.dirty=true;notifyChange();focusBlock(b.id,0);
          }else{
            state.armedId=prev.id;syncArmedDom();
          }
          return;
        }
        pushUndo(id,false);
        const joinPos=prev.text.length;
        prev.text+=b.text;
        state.blocks.splice(idx,1);
        state.dirty=true;notifyChange();
        focusBlock(prev.id,joinPos);
      }
    }
    if(e.key==='Escape'){
      e.preventDefault();e.stopPropagation();
      state.activeId=null;state.armedId=null;renderAll(false);
    }
  }

  container.addEventListener('click',e=>{
    const act=e.target?.closest?.('[data-wact]')?.dataset?.wact;
    if(act){
      if(act==='save')triggerSave(false);
      else if(act==='sync')triggerSave(true);
      else if(act==='ghosts'){state.showGhosts=!state.showGhosts;renderAll(true);}
      else if(act==='add-math'){
        pushUndo(state.activeId,false);
        const nb={id:mkId(),type:'math',lang:'auto',text:'\\sum_{i=1}^{n} x_i = \\frac{n(n+1)}{2}'};
        const at=state.activeId?state.blocks.findIndex(x=>x.id===state.activeId)+1:state.blocks.length;
        state.blocks.splice(at,0,nb);state.dirty=true;focusBlock(nb.id,'end');
      }else if(act==='comment'&&state.onComment){
        const blk=state.blocks.find(x=>x.id===state.activeId)||state.blocks[0];
        const ta=container.querySelector('.wdoc-blk.active .wdoc-blk-in');
        const sel=(ta&&ta.selectionStart<ta.selectionEnd)?ta.value.slice(ta.selectionStart,ta.selectionEnd):(blk?.text||'').slice(0,120);
        state.onComment(sel,blk);
      }else if(act==='close'&&state.onClose){
        state.onClose(currentMd(),state.dirty);
      }
      return;
    }
    const chkId=e.target?.closest?.('[data-chk]')?.dataset?.chk;
    if(chkId){
      e.stopPropagation();
      const b=state.blocks.find(x=>x.id===chkId);
      if(b){pushUndo(chkId,false);b.checked=!b.checked;state.dirty=true;renderAll(false);updateToolbarStatus();}
      return;
    }
    const blkEl=e.target?.closest?.('.wdoc-blk');
    if(blkEl){
      const bid=blkEl.dataset.bid;
      if(bid&&bid!==state.activeId&&!e.target.closest('.wdoc-lang-in')){
        const b=state.blocks.find(x=>x.id===bid);
        if(b&&b.type!=='hr')focusBlock(bid,'end');
      }
    }
  });
  container.addEventListener('input',e=>{
    if(e.target?.classList?.contains('wdoc-blk-in'))handleBlockInput(e.target);
    else if(e.target?.dataset?.blang){
      const b=state.blocks.find(x=>x.id===e.target.dataset.blang);
      if(b){
        pushUndo(b.id,true);
        b.lang=e.target.value.trim();state.dirty=true;notifyChange();updateToolbarStatus();
        const blkEl=e.target.closest('.wdoc-blk');
        const gEl=blkEl?.querySelector('.wdoc-ghost');
        if(gEl)gEl.textContent=ghostMarkerFor(b);
        if(b.type==='math'){
          const live=blkEl?.querySelector('.wdoc-math-live');
          if(live){const p=renderMathPreview(b);live.classList.toggle('stale-visual',p.stale);live.innerHTML=p.html;}
        }
      }
    }
  });
  container.addEventListener('keydown',e=>{
    if(e.target?.classList?.contains('wdoc-blk-in'))handleBlockKeydown(e,e.target);
  });

  renderAll(false);
  activeEditor={state,getMarkdown:currentMd,undo,redo,save:()=>triggerSave(false)};
  return activeEditor;
}

/* Open any standalone Markdown document (e.g. Bot SOUL.md / MEMORY.md / AGENTS.md) in the Artifact Dock WYSIWYG Editor */
function openGhostDocInDock(opts){
  curArt={
    lang:'ghostdoc',
    raw:opts.markdown||'',
    ghostOpts:opts
  };
  artTab='preview';
  if(!artOpen)toggleArtDock(true);
  else renderArtDock();
}

global.TwigDocEditor={
  parseMdBlocks,
  serializeMdBlocks,
  mountGhostDocEditor,
  openGhostDocInDock
};
global.openGhostDocInDock=openGhostDocInDock;
})(window);
