/* Twig Web Cockpit - Module 6/6: Composer, Attachments, IDE Selection Bridge, SSE Router & Boot */
/* Live Reactive Voice Dictation Bar (#104 Voice Input: interim results + waveform + timer) */
let voiceBarEl=null,voiceTimerId=0,voiceWaveRaf=0,voiceStartMs=0,voiceBaseVal='',voiceCommitOnEnd=true;
let voiceAudioCtx=null,voiceStream=null,voiceAnalyser=null,voiceFreqBuf=null;
function stopVoiceMedia(){
  if(voiceTimerId){clearInterval(voiceTimerId);voiceTimerId=0;}
  if(voiceWaveRaf){cancelAnimationFrame(voiceWaveRaf);voiceWaveRaf=0;}
  if(voiceStream){try{voiceStream.getTracks().forEach(t=>t.stop());}catch(_){}voiceStream=null;}
  if(voiceAudioCtx){try{voiceAudioCtx.close();}catch(_){}voiceAudioCtx=null;}
  voiceAnalyser=null;voiceFreqBuf=null;
  if(voiceBarEl){voiceBarEl.remove();voiceBarEl=null;}
}
function mountVoiceBar(){
  stopVoiceMedia();
  const card=document.getElementById('comp-card');
  if(!card)return;
  const bar=document.createElement('div');
  bar.className='voice-bar';
  bar.id='voice-bar';
  bar.innerHTML=`<span class="voice-dot"></span><span class="voice-waves" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span><span class="voice-time" id="voice-time">0:00</span><span class="voice-interim" id="voice-interim">Listening…</span><div class="voice-acts"><button type="button" class="btn-xs" onclick="cancelDictation()">Cancel</button><button type="button" class="btn-xs pri" onclick="finishDictation()">Done</button></div>`;
  const ta=document.getElementById('inp');
  if(ta)card.insertBefore(bar,ta);else card.prepend(bar);
  voiceBarEl=bar;
  voiceStartMs=Date.now();
  voiceTimerId=setInterval(()=>{
    const sec=Math.floor((Date.now()-voiceStartMs)/1000);
    const el=document.getElementById('voice-time');
    if(el)el.textContent=`${Math.floor(sec/60)}:${String(sec%60).padStart(2,'0')}`;
  },250);
  const bars=bar.querySelectorAll('.voice-waves i');
  const tickWave=now=>{
    if(!voiceBarEl)return;
    if(voiceAnalyser&&voiceFreqBuf){
      voiceAnalyser.getByteFrequencyData(voiceFreqBuf);
      bars.forEach((b,idx)=>{
        const v=voiceFreqBuf[Math.min(voiceFreqBuf.length-1,2+idx*4)]/255;
        b.style.transform=`scaleY(${(0.24+v*0.95).toFixed(2)})`;
      });
    }else{
      const t=now/180;
      bars.forEach((b,idx)=>{
        const v=0.32+0.55*Math.abs(Math.sin(t+idx*0.95));
        b.style.transform=`scaleY(${v.toFixed(2)})`;
      });
    }
    voiceWaveRaf=requestAnimationFrame(tickWave);
  };
  voiceWaveRaf=requestAnimationFrame(tickWave);
  if(navigator.mediaDevices&&navigator.mediaDevices.getUserMedia){
    navigator.mediaDevices.getUserMedia({audio:true}).then(stream=>{
      if(!recog){stream.getTracks().forEach(t=>t.stop());return;}
      voiceStream=stream;
      const AC=window.AudioContext||window.webkitAudioContext;
      if(AC){
        voiceAudioCtx=new AC();
        const src=voiceAudioCtx.createMediaStreamSource(stream);
        voiceAnalyser=voiceAudioCtx.createAnalyser();
        voiceAnalyser.fftSize=64;
        voiceFreqBuf=new Uint8Array(voiceAnalyser.frequencyBinCount);
        src.connect(voiceAnalyser);
      }
    }).catch(()=>{});
  }
}
function finishDictation(){
  voiceCommitOnEnd=true;
  if(recog){try{recog.stop();}catch(_){}}
}
function cancelDictation(){
  voiceCommitOnEnd=false;
  const inp=document.getElementById('inp');
  if(inp){inp.value=voiceBaseVal;autoGrow(inp);}
  if(recog){try{recog.abort();}catch(_){}}
  recog=null;
  document.getElementById('mic-btn')?.classList.remove('rec');
  stopVoiceMedia();
}
function toggleDictation(){
  const SR=window.SpeechRecognition||window.webkitSpeechRecognition;
  if(!SR)return toast('Speech recognition is not supported in this browser');
  const btn=document.getElementById('mic-btn');
  if(recog){finishDictation();return;}
  const inp=document.getElementById('inp');
  voiceBaseVal=inp?inp.value:'';
  voiceCommitOnEnd=true;
  recog=new SR();recog.continuous=true;recog.interimResults=true;
  btn.classList.add('rec');
  mountVoiceBar();
  recog.onresult=e=>{
    let finalTxt='',interimTxt='';
    for(let i=0;i<e.results.length;i++){
      const piece=e.results[i][0]?.transcript||'';
      if(e.results[i].isFinal)finalTxt+=piece+' ';
      else interimTxt+=piece;
    }
    const interEl=document.getElementById('voice-interim');
    if(interEl)interEl.textContent=(interimTxt||finalTxt).trim()||'Listening…';
    if(inp){
      const spoken=(finalTxt+interimTxt).trim();
      inp.value=spoken?(voiceBaseVal?voiceBaseVal.trimEnd()+' '+spoken:spoken):voiceBaseVal;
      autoGrow(inp);
    }
  };
  recog.onend=()=>{
    btn.classList.remove('rec');
    recog=null;
    if(!voiceCommitOnEnd&&inp){inp.value=voiceBaseVal;autoGrow(inp);}
    stopVoiceMedia();
    if(inp)inp.focus();
  };
  recog.onerror=()=>{
    btn.classList.remove('rec');
    recog=null;
    stopVoiceMedia();
    toast('Voice capture ended');
  };
  recog.start();
}

/* Attachments, RPC Actions, Quick Shell & Side Chat */
function xmlEscAttr(s){return String(s??'').replace(/&/g,'&amp;').replace(/"/g,'&quot;').replace(/</g,'&lt;').replace(/>/g,'&gt;');}
function serializeReviewChips(notes){
  const blocks=notes.map(n=>{
    const kind=xmlEscAttr(n.kind||'review-comment');
    const path=xmlEscAttr(n.file||n.loc||'');
    const line=n.line?` line="${xmlEscAttr(n.line)}"`:'';
    const hunk=n.hunk?`\n<hunk>\n${String(n.hunk).replace(/<\/hunk>/gi,'<\\/hunk>')}\n</hunk>`:'';
    const cmt=String(n.note||'').replace(/<\/comment>/gi,'<\\/comment>');
    return `<context kind="${kind}" path="${path}"${line}>${hunk}\n<comment>${cmt}</comment>\n</context>`;
  }).join('\n');
  return `<twig_context>\n${blocks}\n</twig_context>`;
}
function stripOutsideFencesContextLinks(text,map){
  const parts=String(text||'').split(/(```[\s\S]*?```)/g);
  return parts.map((seg,i)=>i%2===1?seg:seg.replace(/\[([^\]]+)\]\(twig-context:\/\/v1\/([a-z-]+)\/([a-z0-9_-]+)\)/gi,(all,lbl,k,id)=>map.has(id)?`[${lbl}]`:all)).join('');
}
function consumeComposerPayload(rawText){
  armedAttKey='';
  let out=String(rawText||'').trim();
  if(pastedSnippets.length){
    const blocks=pastedSnippets.splice(0,pastedSnippets.length).map((p,i)=>`<pasted_text index="${i+1}" summary="${xmlEscAttr(p.label)}">\n${p.text}\n</pasted_text>`).join('\n\n');
    out=out?`${blocks}\n\n${out}`:blocks;
  }
  if(reviewNotes.length){
    const taken=reviewNotes.splice(0,reviewNotes.length);
    const byId=new Map(taken.filter(n=>n.id).map(n=>[n.id,n]));
    out=stripOutsideFencesContextLinks(out,byId);
    const ctxXml=serializeReviewChips(taken);
    out=out?`${out}\n\n${ctxXml}`:`Address the attached inline review comments:\n\n${ctxXml}`;
  }
  return out;
}
let armedAttKey='';
let manualScrollHoldUntil=0;
const PAIR_WRAP_MAP={'`':'`','(':')','[':']','{':'}','"':'"','*':'*','（':'）','“':'”'};
const AUTO_PAIR_MAP={'`':'`','(':')','[':']','{':'}','"':'"','（':'）','“':'”'};
function isWordOrCjkCh(ch){return !!ch&&/[\p{L}\p{N}_]/u.test(ch);}
function clearArmedAttachment(){
  if(!armedAttKey)return;
  armedAttKey='';
  renderAttachments();
}
function lastAttachmentTarget(){
  if(images.length)return{key:`img:${images.length-1}`,rm:()=>images.splice(images.length-1,1)};
  if(pastedSnippets.length)return{key:`pst:${pastedSnippets.length-1}`,rm:()=>pastedSnippets.splice(pastedSnippets.length-1,1)};
  if(reviewNotes.length)return{key:`rev:${reviewNotes.length-1}`,rm:()=>reviewNotes.splice(reviewNotes.length-1,1)};
  return null;
}
function renderAttachments(){
  const row=document.getElementById('att-row');
  row.classList.toggle('has',images.length>0||reviewNotes.length>0||pastedSnippets.length>0);
  const imgHtml=images.map((im,i)=>`<span class="att-chip${armedAttKey===`img:${i}`?' armed':''}"><img src="${im.url}" alt=""><span>${esc(im.label)}</span><button class="meta-lnk" onclick="armedAttKey='';images.splice(${i},1);renderAttachments()">×</button></span>`).join('');
  const revHtml=reviewNotes.map((rn,i)=>`<span class="att-chip rev${armedAttKey===`rev:${i}`?' armed':''}"><span>${esc(rn.loc)}: ${esc(rn.note.slice(0,36))}</span><button class="meta-lnk" onclick="armedAttKey='';reviewNotes.splice(${i},1);renderAttachments()">×</button></span>`).join('');
  const pstHtml=pastedSnippets.map((ps,i)=>`<span class="att-chip${armedAttKey===`pst:${i}`?' armed':''}"><span style="display:inline-flex;align-items:center;gap:4px">${svgIco('doc')}<span>${esc(ps.label)}</span></span><button class="meta-lnk" title="Expand back into composer" onclick="armedAttKey='';expandPastedSnippet(${i})">↗</button><button class="meta-lnk" onclick="armedAttKey='';pastedSnippets.splice(${i},1);renderAttachments()">×</button></span>`).join('');
  row.innerHTML=revHtml+pstHtml+imgHtml;
  if(typeof syncActionBtn==='function')syncActionBtn();
  if(typeof syncClientDraftFlag==='function')syncClientDraftFlag();
}
function expandPastedSnippet(idx){
  const ps=pastedSnippets[idx];if(!ps)return;
  pastedSnippets.splice(idx,1);renderAttachments();
  const inp=document.getElementById('inp');
  inp.value=(inp.value?inp.value+'\n\n':'')+ps.text;
  autoGrow(inp);saveCurDraft();inp.focus();
}
function addImageFile(f){
  if(!f||!f.type.startsWith('image/')||f.size>8*1024*1024)return;
  const rd=new FileReader();
  rd.onload=()=>{images.push({label:f.name||'image.png',url:rd.result});renderAttachments();};
  rd.readAsDataURL(f);
}
function autoGrow(el){el.style.height='auto';el.style.height=Math.min(180,Math.max(46,el.scrollHeight))+'px';}
function syncQueueBar(){
  const bar=document.getElementById('queue-bar');if(!bar)return;
  const q=curSid?(queuedFollowUps[curSid]||'').trim():'';
  bar.classList.toggle('has',!!q);
  if(!q){bar.innerHTML='';return;}
  bar.innerHTML=`<span style="font:600 10.5px/1 var(--font-mono);color:var(--accent);flex-shrink:0">QUEUED</span><span class="queue-txt">${esc(q.replace(/\s+/g,' '))}</span><span style="display:inline-flex;align-items:center;gap:6px;flex-shrink:0"><button class="meta-lnk" style="color:var(--fg)" onclick="promoteQueuedToSteer()" title="Send into the active turn immediately">Steer now</button><button class="meta-lnk" onclick="popQueuedToInput()" title="Move back to input to edit">Edit</button><button class="meta-lnk" onclick="clearQueuedFollowUp()" title="Cancel queued follow-up">×</button></span>`;
}
async function promoteQueuedToSteer(){
  if(!curSid||!queuedFollowUps[curSid])return;
  const text=queuedFollowUps[curSid].trim();delete queuedFollowUps[curSid];syncQueueBar();
  if(!text)return;
  const r=await api('/api/steer',{method:'POST',body:JSON.stringify({sid:curSid,input:text})});
  if(r.error)return toast(r.error);
  if(r.idle)return sendPrompt(text);
  liveSteer[curSid]=text;lastHtml='';render();
  toast('↳ Sent queued message as live steer');
}
function popQueuedToInput(){
  if(!curSid||!queuedFollowUps[curSid])return;
  const text=queuedFollowUps[curSid].trim();delete queuedFollowUps[curSid];syncQueueBar();
  const inp=document.getElementById('inp');
  inp.value=inp.value.trim()?`${inp.value.trim()}\n\n${text}`:text;
  saveCurDraft();autoGrow(inp);syncActionBtn();inp.focus();
}
function clearQueuedFollowUp(){
  if(!curSid)return;
  delete queuedFollowUps[curSid];syncQueueBar();toast('Removed queued follow-up');
}
function primaryAction(){
  if(detail&&detail.running){
    const txt=document.getElementById('inp').value.trim();
    const hasPayload=!!(txt||reviewNotes.length||pastedSnippets.length);
    if(hasPayload){
      if(followUpMode==='queue'&&curSid){
        const inp=document.getElementById('inp');
        const qTxt=consumeComposerPayload(txt);
        queuedFollowUps[curSid]=(queuedFollowUps[curSid]?queuedFollowUps[curSid]+'\n\n':'')+qTxt;
        inp.value='';saveCurDraft();renderAttachments();autoGrow(inp);closeAc();syncActionBtn();syncQueueBar();
        toast('Queued follow-up for when current turn finishes');
        return;
      }
      steerActiveTurn();
    }else if(images.length>0){
      toast('Wait for the current turn to finish before sending images');
    }else cancelRun();
  }else sendPrompt();
}

async function runWebDiffReview(autoFix=false,fromAutoLoop=false){
  const repo=(detail&&detail.worktree)||curWt||defaultWt||'';
  if(!fromAutoLoop)toast(autoFix?'Running independent diff review (--fix)…':'Running independent read-only diff review…');
  const r=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'review',repo})});
  if(r.error)return toast(r.error);
  const findings=Array.isArray(r.findings)?r.findings:[];
  const blockers=findings.filter(f=>f.blocker);
  const blkLabel=findings.length?`${findings.length} finding(s), ${blockers.length} blocker(s)`:(r.has_blockers?'Blockers detected':'0 blockers');
  if(autoFix&&r.has_blockers&&r.repair_prompt){
    toast(`Review found ${blockers.length||'actionable'} blocker(s) - dispatching bounded fix turn`);
    if(curSid&&!fromAutoLoop)autoReviewFixesLeft[curSid]=2;
    return sendPrompt(r.repair_prompt,{isInternalRepair:true});
  }
  if(fromAutoLoop){
    if(curSid)delete autoReviewFixesLeft[curSid];
    toast('✓ Post-turn review converged (0 blockers)');
    return;
  }
  const lines=findings.length?findings.map((f,i)=>`${i+1}. [${f.blocker?'BLOCKER':String(f.severity||'note').toUpperCase()}] ${f.file||'repo'}${f.line?':'+f.line:''} - ${f.title}\n   ${f.fix||''}`.trimEnd()).join('\n\n'):(r.markdown||r.summary||'Working tree diff passed independent review with zero findings.');
  const sub=`Verdict: ${r.verdict||(r.has_blockers?'blockers':'clean')} | ${blkLabel}`;
  if(r.repair_prompt){
    const ok=await openInputModal({title:'Independent Diff Review',sub,pre:lines,wide:true,confirmOnly:true,okText:'Fix Findings Now'});
    if(ok)await sendPrompt(r.repair_prompt,{isInternalRepair:true});
  }else{
    await openInputModal({title:'Independent Diff Review',sub,pre:lines,wide:true,confirmOnly:true,okText:'Done'});
  }
}
async function handleLocalSlashOrPrefix(text,inp){
  const clearInp=()=>{inp.value='';saveCurDraft();autoGrow(inp);closeAc();syncActionBtn();};
  if(text.startsWith('!')&&text.length>1){
    const cmd=text.slice(1).trim();
    clearInp();
    if(!termOpen)toggleTerminal();
    return runQuickCmd(cmd);
  }
  if(text.startsWith('#')&&text.length>1&&!text.startsWith('##')){
    const note=text.slice(1).trim();
    clearInp();
    if(typeof isBotSessionActive==='function'&&isBotSessionActive()){
      const name=activeBotName();
      const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'memory_add',name,fact:note})});
      if(r.error)return toast(r.error);
      toast(`Saved to @${name} MEMORY.md`);
      return refreshActiveBotDetail(name);
    }
    const r=await api('/api/memory',{method:'POST',body:JSON.stringify({action:'save',scope:'project',kind:'explicit',content:note,sid:curSid||undefined,repo:curWt||defaultWt})});
    return toast(r.error||'Saved explicit fact to project memory');
  }
  if(!text.startsWith('/'))return false;
  const sp=text.indexOf(' ');
  const cmd=(sp<0?text:text.slice(0,sp)).toLowerCase();
  const arg=sp<0?'':text.slice(sp+1).trim();

  if(cmd==='/walkthrough'){clearInp();await runWalkthroughQuiz(arg||undefined);return true;}
  if(cmd==='/steward'){clearInp();await runStewardPr(arg);return true;}
  if(cmd==='/review'){
    clearInp();
    const fix=/(?:^|\s)--fix(?:\s|$)/.test(arg);
    await runWebDiffReview(fix,false);
    return true;
  }
  if(cmd==='/plan'&&!arg){
    clearInp();
    await pickExecMode(execMode==='plan'?'auto':'plan');
    return true;
  }
  if(cmd==='/minimal'||cmd==='/freehand'){
    clearInp();
    const a=arg.toLowerCase();
    if(a==='auto'||a==='adaptive')await pickExecMode('adaptive');
    else if(a==='off')await pickExecMode('auto');
    else if(a==='on')await pickExecMode('minimal');
    else await pickExecMode(execMode==='minimal'?'auto':'minimal');
    return true;
  }
  if(cmd==='/context'){
    clearInp();
    await editLiveTranscript();
    return true;
  }
  if(cmd==='/go'||cmd==='/execute'){
    clearInp();
    if(execMode==='plan')await pickExecMode('auto',true);
    await sendPrompt(arg||'Execute the approved plan step by step and verify with tests.');
    return true;
  }
  if(cmd==='/bot'||cmd==='/bots'){
    clearInp();
    if(!arg){await setSbMode('bots');return true;}
    if(arg==='new'||arg==='create'){openNewBotStage();return true;}
    if(arg==='takeover'||arg.startsWith('takeover ')){
      if(sbMode!=='bots')await setSbMode('bots');
      const repoArg=arg.slice(8).trim();
      if(repoArg&&activeBotName()){
        const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'takeover',name:activeBotName(),repo:repoArg})});
        toast(r.error||`Attached ${baseName(repoArg)} to @${activeBotName()}`);
        await loadBots(true);await refreshActiveBotDetail(activeBotName());
      }else await promptBotTakeover();
      return true;
    }
    await openBotHome(arg.replace(/^@/,''),'',true);
    return true;
  }
  if(cmd==='/compact'){clearInp();await compactCurrent();return true;}
  if(cmd==='/fork'){clearInp();await forkCurrent();return true;}
  if(cmd==='/new'||cmd==='/clear'){clearInp();newThread(false);return true;}
  if(cmd==='/archive'){clearInp();if(curSid)await archiveSid(curSid);return true;}
  if(cmd==='/rename'){
    clearInp();
    if(!curSid)return(toast('Open a thread first'),true);
    if(arg){
      const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rename',params:{title:arg}})});
      toast(r.error||'Renamed thread');openSid(curSid,false,true,sbMode==='bots');loadList();
    }else renameCurrent();
    return true;
  }
  if(cmd==='/rewind'){
    clearInp();
    if(!curSid||!userTurnTexts.length)return(toast('Nothing to rewind'),true);
    const n=Math.max(1,parseInt(arg||'1',10)||1);
    await rewindTurn(Math.max(0,userTurnTexts.length-n),false);
    return true;
  }
  if(cmd==='/undo'){
    clearInp();
    if(!curSid)return(toast('Open a thread first'),true);
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'edit.undo',params:{}})});
    toast(r.error||r.summary||'Undid last file edit');
    openSid(curSid,false,true,sbMode==='bots');loadList();
    return true;
  }
  if(cmd==='/diff'){clearInp();toggleDiffPanel(true);return true;}
  if(cmd==='/pty'){clearInp();if(!termOpen)toggleTerminal(true);await openWebPtyTab(arg||undefined);return true;}
  if(cmd==='/commit'){
    clearInp();
    if(!curSid)return(toast('Open a thread with changes first'),true);
    if(arg){
      const r=await api('/api/commit',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,hint:arg})});
      toast(r.summary||r.error||'Committed changes');openSid(curSid,false,true,sbMode==='bots');loadList();
    }else await smartCommit(false);
    return true;
  }
  if(cmd==='/pr'){clearInp();await shipPr();return true;}
  if(cmd==='/worktree'){
    clearInp();
    if(curSid){
      if(arg){
        const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'git.worktree',params:{arg}})});
        if(r.error)toast(r.error);else{if(r.worktree)curWt=r.worktree;toast(r.branch?`Switched to ${r.branch}`:'Moved to isolated worktree');openSid(curSid);loadList();}
      }else await moveToWorktree();
    }else{
      if(arg){const sl=document.getElementById('wt-slug');if(sl)sl.value=arg;}
      newThread(true);
    }
    return true;
  }
  if(cmd==='/btw'){
    clearInp();
    toggleSideChat(arg||'');
    if(arg&&curSid)await askSideChat();
    return true;
  }
  if(cmd==='/verify'){
    clearInp();
    if(!curSid)return(toast('Open a thread first to run verification'),true);
    toast('Running acceptance check…');
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,method:'session.verify',params:{}})});
    if(r.error)return(toast(r.error),true);
    toast(r.passed?`✓ Verification passed (${r.command||'check'})`:`✕ Verification failed (${r.command||'check'})`);
    openSid(curSid,false,true,sbMode==='bots');
    return true;
  }
  if(cmd==='/study'&&(!arg||arg==='on'||arg==='off')){
    clearInp();
    if(!curSid)return(toast('Open a thread first or pass /study <topic>'),true);
    const curOn=!!(detail&&detail.study);
    const enabled=arg==='on'?true:arg==='off'?false:!curOn;
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,method:'mode.study',params:{enabled}})});
    toast(r.error||`Study Socratic mode: ${enabled?'ON':'OFF'}`);
    openSid(curSid,false,true,sbMode==='bots');
    return true;
  }
  if(cmd==='/operator'){
    clearInp();
    if(!curSid)return(toast('Open a thread first'),true);
    const enabled=arg==='off'?false:true;
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,method:'mode.operator',params:{enabled}})});
    toast(r.error||`Operator mode: ${r.operator?'ON':'OFF'}`);
    openSid(curSid,false,true,sbMode==='bots');
    return true;
  }
  if(cmd==='/export'){clearInp();exportThreadMd();return true;}
  if(cmd==='/model'){
    clearInp();
    if(arg){pickModel(arg==='default'?'':arg);toast(`Model: ${arg}`);}
    else openPop('model-pop',document.getElementById('model-trig'));
    return true;
  }
  if(cmd==='/effort'){
    clearInp();
    pickEffort(arg==='auto'||arg==='off'?'':arg);
    toast(`Reasoning effort: ${selEffort||'Auto'}`);
    return true;
  }
  if(cmd==='/skills'){clearInp();openSettings('skills');return true;}
  if(cmd==='/mcp'||cmd==='/memory'){clearInp();openSettings('mcp');return true;}
  if(cmd==='/settings'){clearInp();openSettings('general');return true;}
  return false;
}

async function sendPrompt(overridePrompt,opts={}){
  const inp=document.getElementById('inp');
  const rawInput=typeof overridePrompt==='string'?overridePrompt:inp.value;
  const isOverride=typeof overridePrompt==='string';
  const literalSlash=!isOverride&&/^[ \t]+\//.test(rawInput);
  let text=rawInput.trim();
  if(!isOverride&&!text&&!images.length&&!reviewNotes.length&&!pastedSnippets.length)return;
  if(!isOverride&&!literalSlash&&!images.length&&!reviewNotes.length&&!pastedSnippets.length){
    const handled=await handleLocalSlashOrPrefix(text,inp);
    if(handled!==false)return;
  }
  let armGoalReview=false;
  if(text.startsWith('/goal ')){
    if(execMode==='plan')await pickExecMode('auto',true);
    armGoalReview=true;
  }else if(text.startsWith('/plan ')){
    if(execMode!=='plan')await pickExecMode('plan',true);
  }else if(text==='/evolve'||text.startsWith('/evolve ')){
    if(execMode==='plan')await pickExecMode('auto',true);
  }
  if(!isOverride&&text.startsWith('/grill ')){
    const idea=text.slice(7).trim();
    const w=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'grill_prompt',idea,repo:curWt||defaultWt})});
    if(w.prompt)text=w.prompt;
  }else if(!isOverride&&text.startsWith('/prototype ')){
    const goal=text.slice(11).trim();
    const w=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'prototype_prompt',goal,repo:curWt||defaultWt})});
    if(w.prompt)text=w.prompt;
  }
  lastOrbStatus='idle';orbPreviewMode='';
  const origDraft=inp.value,savedPaste=[...pastedSnippets],savedRev=[...reviewNotes],savedImgs=[...images];
  if(!isOverride)text=consumeComposerPayload(text);
  if(!isOverride){inp.value='';saveCurDraft();syncClientDraftFlag();}
  histIdx=-1;histDraft='';autoGrow(inp);closeAc();forceTail=true;stickToBottom=true;syncActionBtn();
  const inBot=typeof isBotSessionActive==='function'&&isBotSessionActive();
  const slug=(!inBot&&!curSid&&newWt)?(document.getElementById('wt-slug').value.trim()||text.toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'').slice(0,24)||'task'):'';
  const imgs=isOverride?[]:images.splice(0,images.length);renderAttachments();
  const effOut=adaptEffortForModel(selEffort,getModelMeta(selModel||activeModel));
  const r=await api('/api/send',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,new_worktree_slug:slug,branch_prefix:slug?branchPrefix:undefined,role:selRole,gate_edits:execMode==='review',minimal:execMode==='minimal',adaptive:execMode==='adaptive',model:selModel,effort:effOut,prompt:text,images:imgs})});
  if(r.error){
    if(!isOverride){inp.value=origDraft;pastedSnippets.push(...savedPaste);reviewNotes.push(...savedRev);images.push(...savedImgs);saveCurDraft();autoGrow(inp);renderAttachments();syncActionBtn();syncClientDraftFlag();}
    return toast(r.error);
  }
  if(r.sid){
    draftNew=false;newWt=false;curSid=r.sid;
    if(armGoalReview)autoReviewFixesLeft[curSid]=2;
    else if(!opts.isInternalRepair)delete autoReviewFixesLeft[curSid];
    liveText[curSid]='';liveReasoning[curSid]='';liveTool[curSid]=null;liveToolRaw[curSid]='';liveOrbPhase[curSid]='waiting-model';cancelingSid='';liveSteer[curSid]='';
    if(r.worktree)curWt=r.worktree;
    syncWtUi();ensureOrbLoop();
    setTimeout(()=>openSid(curSid,true,false,sbMode==='bots'),160);
  }
}
function startInlineEdit(uIdx){
  if(detail&&detail.running)return;
  editingUIdx=uIdx;lastHtml='';render();
  setTimeout(()=>{const ta=document.getElementById('u-edit-ta-'+uIdx);if(ta){ta.focus();ta.selectionStart=ta.selectionEnd=ta.value.length;}},20);
}
async function submitInlineEdit(uIdx){
  if(!curSid||!detail||detail.running)return;
  const ta=document.getElementById('u-edit-ta-'+uIdx);
  const nextTxt=(ta?ta.value:'').trim();
  if(!nextTxt)return toast('Message cannot be empty');
  const restoreCode=!!document.getElementById('u-edit-snap-'+uIdx)?.checked;
  const turns=userTurnTexts.length-uIdx;
  editingUIdx=-1;
  if(turns>0){
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rewind',params:{turns,restore_code:restoreCode}})});
    if(r.error)return toast(r.error);
    await openSid(curSid,true);
  }
  await sendPrompt(nextTxt);
}
async function steerActiveTurn(){
  if(!curSid)return;
  const inp=document.getElementById('inp'),rawTxt=inp.value.trim();
  if(!rawTxt&&!reviewNotes.length&&!pastedSnippets.length)return;
  const origDraft=inp.value,savedPaste=[...pastedSnippets],savedRev=[...reviewNotes];
  const text=consumeComposerPayload(rawTxt);
  inp.value='';saveCurDraft();renderAttachments();autoGrow(inp);closeAc();syncActionBtn();syncClientDraftFlag();
  const r=await api('/api/steer',{method:'POST',body:JSON.stringify({sid:curSid,input:text})});
  if(r.error){
    inp.value=origDraft;pastedSnippets.push(...savedPaste);reviewNotes.push(...savedRev);saveCurDraft();renderAttachments();autoGrow(inp);syncActionBtn();syncClientDraftFlag();
    return toast(r.error);
  }
  if(r.idle)return sendPrompt(text);
  liveSteer[curSid]=text;lastHtml='';render();
  toast('↳ Queued live steer for next boundary');
}
async function withdrawLiveSteer(){
  if(!curSid||!liveSteer[curSid])return;
  const txt=liveSteer[curSid];
  const r=await api('/api/unsteer',{method:'POST',body:JSON.stringify({sid:curSid})});
  if(r.error)return toast(r.error);
  liveSteer[curSid]='';lastHtml='';render();
  const inp=document.getElementById('inp');
  if(inp&&!inp.value.trim()){inp.value=txt;saveCurDraft();autoGrow(inp);syncActionBtn();inp.focus();}
  toast('Withdrew queued steer');
}
async function editLiveTranscript(){
  if(!curSid||!detail)return toast('Open a thread first');
  if(detail.running)return toast('Wait for active turn to finish before editing transcript.json');
  const got=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,method:'context.transcript',params:{action:'get'}})});
  if(got.error)return toast(got.error);
  const sub=`${got.items||0} items (~${got.approx_tokens||0} tokens) — ${got.path||'transcript.json'}`;
  const nextJson=await openInputModal({title:'Live Context (transcript.json)',sub,multiline:true,wide:true,value:got.json||'',okText:'Save Context'});
  if(nextJson===null||nextJson.trim()===(got.json||'').trim())return;
  const saved=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,method:'context.transcript',params:{action:'set',json:nextJson}})});
  if(saved.error)return toast(saved.error,{durationMs:4200});
  toast(`Saved transcript.json (~${saved.before_tokens||0} -> ~${saved.approx_tokens||0} tok)`);
  await openSid(curSid,false);
}
async function retryTurn(uIdx){
  if(!curSid||!detail||detail.running)return;
  const prompt=(userTurnTexts[uIdx]||'').trim();
  if(!prompt)return toast('Nothing to retry');
  const prevReply=(replyTexts[uIdx]||'').trim();
  if(prevReply){
    if(!replyVersions[curSid])replyVersions[curSid]={};
    const arr=replyVersions[curSid][uIdx]||(replyVersions[curSid][uIdx]=[]);
    if(!arr.length||arr[arr.length-1].txt!==prevReply){
      arr.push({txt:prevReply,model:detail.model||selModel||activeModel||''});
    }
    delete replyVerChoice[`${curSid}:${uIdx}`];
  }
  const turns=userTurnTexts.length-uIdx;
  if(turns>0){
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rewind',params:{turns,restore_code:false}})});
    if(r.error)return toast(r.error);
    await openSid(curSid,true);
  }
  await sendPrompt(prompt);
}
async function rewindTurn(uIdx,restoreCode){
  if(!curSid||!detail)return;
  const totalU=userTurnTexts.length;
  const turns=totalU-uIdx;
  if(turns<=0)return;
  let forceRestore=false;
  if(restoreCode){
    const prev=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rewind',params:{turns,restore_code:true,preview:true}})});
    if(prev.error)return toast(prev.error);
    const snap=prev.snapshot||{};
    const mods=Array.isArray(snap.modified_files)?snap.modified_files:[];
    const rm=Array.isArray(snap.untracked_to_remove)?snap.untracked_to_remove:[];
    const conc=Array.isArray(snap.concurrent_sessions)?snap.concurrent_sessions:[];
    const hdrLines=[];
    if(conc.length)hdrLines.push(`WARNING: Active sibling session(s) in this worktree: ${conc.join(', ')}`);
    if(mods.length)hdrLines.push(`Modified files to revert (${mods.length}):\n`+mods.slice(0,24).map(x=>'  '+x).join('\n'));
    if(rm.length)hdrLines.push(`Untracked files to remove (${rm.length}):\n`+rm.slice(0,16).map(x=>'  - '+x).join('\n'));
    if(!mods.length&&!rm.length)hdrLines.push('Worktree already matches target snapshot (0 file changes).');
    if(snap.diff)hdrLines.push('\n--- Diff Preview ---\n'+snap.diff.slice(0,6000));
    const sub=`Rewinding ${prev.rewound_turns||turns} turn(s)${snap.tree_oid?` to tree ${snap.tree_oid}`:''}`;
    const ok=await openInputModal({title:'Restore Worktree & Rewind?',sub,pre:hdrLines.join('\n\n'),wide:true,confirmOnly:true,okText:conc.length?'Force Restore & Rewind':'Restore Files & Rewind'});
    if(!ok)return;
    forceRestore=conc.length>0;
  }
  const origTxt=userTurnTexts[uIdx]||'';
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rewind',params:{turns,restore_code:!!restoreCode,force:forceRestore}})});
  if(r.error)return toast(r.error);
  toast(restoreCode?'↺ Restored worktree & rewound chat':`↶ Rewound ${r.rewound_turns||turns} turn(s)`);
  const inp=document.getElementById('inp');
  lastHtml='';await openSid(curSid,true);loadList();
  if(typeof refreshGitFlowSummary==='function')refreshGitFlowSummary();
  if(origTxt&&!inp.value.trim()){inp.value=origTxt;saveCurDraft();autoGrow(inp);inp.focus();}
}
async function cancelRun(){if(!curSid)return;cancelingSid=curSid;ensureOrbLoop();updateLiveTaskClock();const r=await api('/api/cancel',{method:'POST',body:JSON.stringify({sid:curSid})});if(!r.stopped)cancelingSid='';toast(r.stopped?'Interrupted active turn':'No active process');setTimeout(()=>{if(cancelingSid===curSid)cancelingSid='';openSid(curSid);},260);}
async function unarchiveSid(sid){
  const r=await api('/api/archive',{method:'POST',body:JSON.stringify({sid,restore:true})});
  if(r.error)return toast(r.error);
  lastListSig='';await loadList();
  toast('Restored thread');
}
async function archiveSid(sid){
  const slEl=document.getElementById('slist');
  const rowEl=slEl?slEl.querySelector(`.t-card[data-sid="${CSS.escape(sid)}"]`):null;
  if(rowEl&&!(window.matchMedia&&window.matchMedia('(prefers-reduced-motion:reduce)').matches)){
    rowEl.classList.add('exiting');
    await new Promise(res=>setTimeout(res,155));
  }
  const savedDraft=drafts[sid];
  const r=await api('/api/archive',{method:'POST',body:JSON.stringify({sid})});
  if(r.error){if(rowEl)rowEl.classList.remove('exiting');return toast(r.error);}
  delete drafts[sid];
  if(curSid===sid)newThread(false);
  lastListSig='';await loadList();
  toast('Archived thread',{
    actionLabel:'Undo',
    durationMs:5000,
    onAction:()=>{if(savedDraft){drafts[sid]=savedDraft;saveCurDraft();}unarchiveSid(sid);}
  });
}
async function approve(id,allow,remember=false){
  const noteEl=document.getElementById('ap-note-'+id);
  const note=noteEl?noteEl.value.trim():'';
  const wasSingle=(detail&&detail.pending&&detail.pending.length===1);
  const r=await api('/api/approve',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,id,allow,remember,note:note||undefined})});
  if(r.error)return toast(r.error);
  toast(allow?(remember?'Allowed & remembered pattern':'Allowed'):(note?'Declined with guidance':'Declined'));
  if(r.resumed_live){
    if(detail)detail.pending=(detail.pending||[]).filter(p=>p.id!==id);
    if(curSid)liveOrbPhase[curSid]='waiting-model';
    lastHtml='';render();ensureOrbLoop();
    return;
  }
  await openSid(curSid);
  if(wasSingle&&(allow||note))sendPrompt('Continue from the resolved tool approval.');
}
function exportThreadMd(){
  if(!detail||!(detail.messages&&detail.messages.length))return toast('Open a thread with messages to export');
  const title=detail.title||(sessions.find(s=>s.sid===curSid)?.label)||'twig session export';
  const wt=detail.worktree||curWt||defaultWt||'';
  const br=detail.branch||defaultBranch||'main';
  const mdl=detail.model||activeModel||'default';
  const grouped=groupTimeline(detail.messages||[],detail.snapshots||[]);
  let md=`# ${title}\n\n- **Session:** \`${curSid||'draft'}\`\n- **Workspace:** \`${wt}\` (\`${br}\`)\n- **Model:** \`${mdl}\`\n\n---\n\n`;
  for(const it of grouped){
    if(it.kind==='user')md+=`## User\n\n${(it.txt||'').trim()}\n\n`;
    else if(it.kind==='work'){
      md+=`<details>\n<summary>Worked (${it.calls.length} tool(s))</summary>\n\n`;
      for(const c of it.calls)md+=`- **${c.verb}** \`${String(c.arg||'').replace(/`/g,"'")}\`\n`;
      md+=`\n</details>\n\n`;
    }else if(it.kind==='assistant')md+=`## Assistant\n\n${(it.txt||'').trim()}\n\n`;
  }
  const slug=title.toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'').slice(0,32)||'session';
  const blob=new Blob([md],{type:'text/markdown;charset=utf-8'});
  const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download=`${slug}-${(curSid||'export').slice(0,8)}.md`;a.click();
  toast('Exported Markdown transcript');
}
async function smartCommit(withHint){
  if(!curSid)return toast('Open a thread with changes first');
  if(busyRpc)return;
  let hint=undefined;
  if(withHint){
    const h=await openInputModal({title:'Smart commit hint',sub:'Leave blank to auto-generate a repo-style commit message from the diff',placeholder:'e.g. feat(web): refine streaming scroll lock',okText:'Commit'});
    if(h===null)return;
    hint=h.trim()||undefined;
  }else if(commitStyle==='conventional'){
    hint='Use strict Conventional Commits format (type(scope): imperative subject).';
  }else if(commitStyle==='concise'){
    hint='Use a single crisp, ultra-concise imperative commit subject line under 60 chars.';
  }
  busyRpc=true;toast('Generating smart commit…');
  try{
    const r=await api('/api/commit',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,hint})});
    const exNote=(r.excluded&&r.excluded.length)?` (guarded ${r.excluded.length} rule/secret file${r.excluded.length>1?'s':''})`:'';
    toast((r.summary||r.error||'Committed changes')+exNote);openSid(curSid);loadList();
  }finally{busyRpc=false;}
}
async function shipPr(){
  if(!curSid)return toast('Open an active thread first');
  if(busyRpc)return;
  busyRpc=true;toast('Pushing branch & creating Pull Request…');
  try{
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'git.pr',params:{}})});
    if(r.error)return toast(r.error);
    toast(r.url?`Shipped PR #${r.number||''}`:(r.summary||'Pull Request created'));
    openSid(curSid);loadList();
  }finally{busyRpc=false;}
}
async function runStewardPr(rawArg){
  if(!curSid)return toast('Open an active thread first');
  if(busyRpc)return;
  let arg=rawArg;
  if(arg===undefined){
    const v=await openInputModal({title:'PR Steward (bounded 3-push cap)',sub:'Leave blank to inspect current branch PR, or pass PR number / --reset',placeholder:'e.g. 42 or --max-pushes 3',okText:'Inspect PR'});
    if(v===null)return;
    arg=v.trim()||undefined;
  }
  busyRpc=true;toast('Inspecting PR checks, review comments & push budget…');
  try{
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'git.steward',params:{arg}})});
    if(r.error)return toast(r.error);
    if(r.action_prompt){
      const inp=document.getElementById('inp');
      if(inp){inp.value=r.action_prompt;saveCurDraft();autoGrow(inp);inp.focus();syncActionBtn();}
      toast(`${r.summary||'PR actionable'} - prefilled bounded remediation prompt`);
    }else if(r.needs_human&&Array.isArray(r.escalation_reasons)&&r.escalation_reasons.length){
      toast(`Escalated to human: ${r.escalation_reasons.join(' | ')}`);
    }else{
      toast(r.summary||'PR looks clean');
    }
    openSid(curSid);
  }finally{busyRpc=false;}
}
async function moveToWorktree(){
  if(!curSid)return toast('Open an active thread first');
  if(busyRpc)return;
  const def=(document.getElementById('stitle').textContent||'feature').toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'').slice(0,24)||'feature';
  const slug=await openInputModal({title:'Move thread to isolated Worktree',sub:'Creates a new Git branch worktree and carries over all uncommitted changes',placeholder:'branch-slug',value:def,okText:'Move Thread'});
  if(slug===null)return;
  busyRpc=true;toast('Provisioning worktree & carrying uncommitted state…');
  try{
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'git.worktree',params:{arg:slug.trim()||def}})});
    if(r.error)return toast(r.error);
    if(r.worktree)curWt=r.worktree;
    toast(r.branch?`Switched to ${r.branch}`:'Moved to isolated worktree');
    openSid(curSid);loadList();
  }finally{busyRpc=false;}
}
async function previewSubagentPatch(childSid){
  if(!childSid)return;
  const r=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'subagent_patch',repo:curWt||defaultWt,sid:childSid,apply:false})});
  if(r.error&&!r.has_patch)return toast(r.error);
  if(!r.has_patch)return toast('This subagent produced no workspace patch');
  const statusLine=r.clean?'Clean 3-way merge check passed':'Conflict detected against current workspace';
  const subTxt=[statusLine,r.error||''].filter(Boolean).join(' - ');
  const preTxt=[r.diff_stat||'',r.patch||''].filter(Boolean).join('\n\n').slice(0,8000);
  const ok=await openInputModal({title:`Subagent Patch (${childSid})`,sub:subTxt,pre:preTxt,wide:true,okText:r.clean?'Apply 3-Way Patch':'Close',confirmOnly:true});
  if(ok&&r.clean)await applySubagentPatch(childSid);
}
async function applySubagentPatch(childSid){
  if(!childSid)return;
  const w=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'subagent_patch',repo:curWt||defaultWt,sid:childSid,apply:true})});
  if(w&&w.applied){
    toast(w.diff_stat?`Applied 3-way patch: ${w.diff_stat.split('\n').pop()}`:'Applied subagent patch');
    if(curSid)openSid(curSid);loadList();return;
  }
  if(w&&w.error)return toast(w.error);
  if(!curSid)return toast('No workspace patch found for this subagent');
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.apply',params:{sid:childSid}})});
  if(r.error)return toast(r.error);
  toast(r.summary||'Applied subagent patch');openSid(curSid);loadList();
}
function renameCurrent(){
  if(!curSid||sbMode==='auto')return;
  const st=document.getElementById('stitle');
  if(st.querySelector('input'))return;
  const cur=st.textContent.trim();
  const inp=document.createElement('input');
  inp.className='inline-ttl-in';inp.value=cur;
  st.textContent='';st.appendChild(inp);
  inp.focus();inp.select();
  let done=false;
  const finish=async save=>{
    if(done)return;done=true;
    const next=inp.value.trim();
    st.textContent=save&&next?next:cur;
    if(save&&next&&next!==cur){
      const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rename',params:{title:next}})});
      if(r.error){st.textContent=cur;return toast(r.error);}
      toast('Renamed thread');openSid(curSid);loadList();
    }
  };
  inp.addEventListener('keydown',e=>{
    if(e.isComposing||e.keyCode===229)return;
    if(e.key==='Enter'){e.preventDefault();finish(true);}
    else if(e.key==='Escape'){e.preventDefault();finish(false);}
  });
  inp.addEventListener('blur',()=>finish(true));
}
async function forkFromTurn(uIdx){
  if(!curSid)return toast('Open a thread first to fork');
  const params=typeof uIdx==='number'&&uIdx>=0?{upto_user_turn:uIdx}:{};
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.fork',params})});
  if(r.error)return toast(r.error);
  toast(typeof uIdx==='number'?`⑂ Forked branch through turn #${uIdx+1}`:'⑂ Forked branch thread');
  await loadList();if(r.sid)openSid(r.sid,true);
}
async function forkCurrent(){return forkFromTurn();}
async function renameSidModal(sid){
  const s=sessions.find(x=>x.sid===sid);
  const cur=(s&&s.label)||(sid===curSid?document.getElementById('stitle')?.textContent.trim():'')||'';
  const next=await openInputModal({title:'Rename thread',value:cur,placeholder:'Thread title',okText:'Save'});
  if(!next||!next.trim()||next.trim()===cur)return;
  const wt=(s&&s.worktree)||curWt||defaultWt;
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid,worktree:wt,method:'session.rename',params:{title:next.trim()}})});
  if(r.error)return toast(r.error);
  toast('Renamed thread');
  if(sid===curSid)openSid(curSid);
  loadList();
}
async function forkSid(sid){
  const s=sessions.find(x=>x.sid===sid);
  const wt=(s&&s.worktree)||curWt||defaultWt;
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid,worktree:wt,method:'session.fork',params:{}})});
  if(r.error)return toast(r.error);
  toast('⑂ Forked branch thread');
  await loadList();if(r.sid)openSid(r.sid,true);
}
function openThrCtxMenu(ev,sid){
  ev.preventDefault();ev.stopPropagation();
  onThrCardLeave();
  const s=sessions.find(x=>x.sid===sid);if(!s)return false;
  const menu=document.getElementById('file-ctx-menu');if(!menu)return false;
  const isPin=pinned.has(sid),jsSid=esc(JSON.stringify(sid));
  menu.innerHTML=`
    <div class="pop-lbl" style="max-width:210px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(s.label||sid)}</div>
    <button class="pop-opt" onclick="closeAllPops();renameSidModal(${jsSid})"><span>Rename thread</span><span></span></button>
    <button class="pop-opt" onclick="closeAllPops();forkSid(${jsSid})"><span>Fork conversation</span><span>⑂</span></button>
    ${s.parent_sid?'':`<button class="pop-opt" onclick="closeAllPops();togglePin(${jsSid})"><span>${isPin?'Unstar thread':'Star thread'}</span><span>★</span></button>`}
    <button class="pop-opt" onclick="closeAllPops();copyText(${jsSid},'Copied session ID')"><span>Copy session ID</span><span></span></button>
    <div class="pop-sep"></div>
    <button class="pop-opt" style="color:var(--err)" onclick="closeAllPops();archiveSid(${jsSid})"><span>Archive thread</span><span></span></button>`;
  closeAllPops();
  menu.style.left=Math.min(innerWidth-216,ev.clientX)+'px';
  menu.style.top=Math.min(innerHeight-236,ev.clientY)+'px';
  menu.classList.add('open');
  return false;
}

function openFileRef(path,line,ev){
  if(ev&&(ev.metaKey||ev.ctrlKey||ev.shiftKey||ev.button===1))return true;
  if(ev)ev.preventDefault();
  (async()=>{
    const wt=curWt||defaultWt||'';
    const q=`wt=${encodeURIComponent(wt)}&path=${encodeURIComponent(path||'')}`+(line?`&line=${encodeURIComponent(line)}`:'');
    const r=await api('/api/file?'+q);
    if(r.error){
      const base=wt.replace(/\/$/,'');const abs=(path||'').startsWith('/')?path:`${base}/${path}`;
      location.href=ideUri(abs,line||'');
      return;
    }
    const key=`codefile::${r.abs_path||r.path}:${r.line||1}`;
    let id=artMap.get(key);
    if(id==null){id=artStore.length;artStore.push({lang:'codefile',raw:r.snippet||'',meta:r});artMap.set(key,id);syncArtPill();}
    else{artStore[id]={lang:'codefile',raw:r.snippet||'',meta:r};}
    openArtByIdx(id);
  })();
  return false;
}

function openFileCtxMenu(ev,path,line){
  ev.preventDefault();ev.stopPropagation();
  const wt=(curWt||defaultWt||'').replace(/\/$/,'');
  const abs=(path||'').startsWith('/')?path:`${wt}/${path}`;
  const menu=document.getElementById('file-ctx-menu');if(!menu)return false;
  menu.innerHTML=`
    <div class="pop-lbl">Open ${esc(baseName(path))}${line?':'+esc(line):''}</div>
    <button class="pop-opt" onclick="closeAllPops();openFileRef(${esc(JSON.stringify(path))},${esc(JSON.stringify(line||''))})"><span>▶ Preview in Dock</span><span></span></button>
    <div class="pop-sep"></div>
    ${Object.entries(ED_NAMES).map(([scheme,lbl])=>`<a class="pop-opt" style="text-decoration:none" href="${esc(line?`${scheme}://file${abs.startsWith('/')?abs:'/'+abs}:${line}:1`:`${scheme}://file${abs.startsWith('/')?abs:'/'+abs}`)}" onclick="closeAllPops()"><span>Open in ${esc(lbl)}</span><span>↗</span></a>`).join('')}
    <div class="pop-sep"></div>
    <button class="pop-opt" onclick="closeAllPops();copyText(${esc(JSON.stringify(path))},'Copied relative path')"><span>Copy relative path</span><span></span></button>`;
  closeAllPops();
  menu.style.left=Math.min(innerWidth-210,ev.clientX)+'px';
  menu.style.top=Math.min(innerHeight-220,ev.clientY)+'px';
  menu.classList.add('open');
  return false;
}


/* Real-Time SSE Stream (/api/events) with Graceful Fallback */
let rafPend=false;
function scheduleLiveRender(){
  if(rafPend)return;rafPend=true;
  requestAnimationFrame(()=>{rafPend=false;if(sbMode!=='auto'&&curSid)render();});
}
let hadSseDrop=false;
const twigClientId=(()=>{
  try{
    let id=sessionStorage.getItem('twig_client_id');
    if(!id){
      const pfx=window.innerWidth<=820?'mob':'web';
      id=`${pfx}-${Math.random().toString(16).slice(2,10)}`;
      sessionStorage.setItem('twig_client_id',id);
    }
    return id;
  }catch(_){return 'web-local';}
})();
let twigRemoteControl=(()=>{try{return localStorage.getItem('twig_remote_control')!=='0';}catch(_){return true;}})();
const TWIG_CLIENT_ACTIONS=['focus_session','open_diff','open_preview','open_terminal','open_drawer','toggle_activity','zoom_font','toast','set_theme','copy_clipboard','reload'];
function toggleRemoteControl(force){
  twigRemoteControl=typeof force==='boolean'?force:!twigRemoteControl;
  try{localStorage.setItem('twig_remote_control',twigRemoteControl?'1':'0');}catch(_){}
  registerTwigClient();
  toast(twigRemoteControl?'Remote Control enabled for this client':'Remote Control disabled for this client');
}
let lastClientDraftFlag=false;
function computeClientHasDraft(){
  return !!(document.getElementById('inp')?.value.trim()||reviewNotes.length||pastedSnippets.length||images.length);
}
function syncClientDraftFlag(){
  const now=computeClientHasDraft();
  if(now!==lastClientDraftFlag){lastClientDraftFlag=now;registerTwigClient();}
}
function registerTwigClient(){
  const kind=window.innerWidth<=820?'mobile':'web';
  const label=document.title||(kind==='mobile'?'Mobile Cockpit':'Web Cockpit');
  lastClientDraftFlag=computeClientHasDraft();
  api('/api/clients/register',{method:'POST',body:JSON.stringify({
    id:twigClientId,
    label,
    kind,
    active_sid:curSid||'',
    focused:document.visibilityState==='visible'&&document.hasFocus(),
    has_draft:lastClientDraftFlag,
    remote_control:twigRemoteControl,
    actions:TWIG_CLIENT_ACTIONS
  })}).catch(()=>{});
}
function openLocalPreview(port,path='/'){
  const p=parseInt(port,10);
  if(!Number.isFinite(p)||p<1024||p>65535){toast('Preview port must be 1024-65535');return;}
  const normPath=String(path||'/').startsWith('/')?String(path||'/'):'/'+String(path||'');
  const url=`/api/preview/${p}${normPath}`;
  let ov=document.getElementById('twig-preview-overlay');
  if(!ov){
    ov=document.createElement('div');
    ov.id='twig-preview-overlay';
    ov.style.cssText='position:fixed;inset:24px;z-index:9990;background:var(--bg,#111);border:1px solid var(--border-hi,#333);border-radius:12px;box-shadow:0 24px 64px rgba(0,0,0,.45);display:flex;flex-direction:column;overflow:hidden;';
    ov.innerHTML='<div style="display:flex;align-items:center;gap:8px;padding:8px 12px;border-bottom:1px solid var(--border,#333);background:var(--card,#18181b);font-size:12px;"><strong style="font-size:12px">Local Preview</strong><input id="twig-preview-url" style="flex:1;padding:4px 8px;border-radius:6px;border:1px solid var(--border-hi,#333);background:var(--bg,#111);color:var(--fg,#eee);font-family:var(--font-mono,monospace);font-size:12px" /><button id="twig-preview-go" class="btn-xs">Go</button><a id="twig-preview-ext" target="_blank" rel="noopener noreferrer" class="btn-xs" style="text-decoration:none">Tab</a><button id="twig-preview-close" class="btn-xs">Close</button></div><iframe id="twig-preview-frame" style="flex:1;width:100%;border:0;background:#fff" sandbox="allow-scripts allow-forms allow-popups"></iframe>';
    document.body.appendChild(ov);
    ov.querySelector('#twig-preview-close').onclick=()=>ov.remove();
    ov.querySelector('#twig-preview-go').onclick=()=>{
      const v=ov.querySelector('#twig-preview-url').value.trim();
      const m=v.match(/^(\d{4,5})(\/.*)?$/);
      if(m)openLocalPreview(m[1],m[2]||'/');
      else toast('Use format 3000/path');
    };
  }
  ov.querySelector('#twig-preview-url').value=`${p}${normPath}`;
  ov.querySelector('#twig-preview-ext').href=url;
  ov.querySelector('#twig-preview-frame').src=url;
}
async function executeClientAction(d){
  if(!twigRemoteControl)return;
  if(!Array.isArray(d.targets)||!d.targets.includes(twigClientId))return;
  const act=d.action||'',args=d.args||{};
  let ok=true,result=null,error=null;
  try{
    if(act==='focus_session'&&args.sid){await openSid(args.sid,true);result={sid:args.sid};}
    else if(act==='open_diff'){
      if(typeof toggleDiffPanel==='function')toggleDiffPanel(true);
      result={opened:true,path:args.path||null};
    }
    else if(act==='open_preview'){openLocalPreview(args.port||3000,args.path||'/');result={port:args.port||3000};}
    else if(act==='open_terminal'){if(typeof toggleTerminal==='function')toggleTerminal(true);result={opened:true};}
    else if(act==='toggle_activity'){if(typeof toggleActivityFocus==='function')toggleActivityFocus(typeof args.enabled==='boolean'?args.enabled:undefined);result={activityFocus:!!activityFocus};}
    else if(act==='zoom_font'){if(typeof adjustUiFontScale==='function')adjustUiFontScale(typeof args.delta==='number'?args.delta:0);result={scale:uiFontScale};}
    else if(act==='open_drawer'){
      const el=document.getElementById('insp');
      const needOpen=el?(innerWidth<=1080?!el.classList.contains('mob-open'):el.classList.contains('shut')):false;
      if(needOpen&&typeof toggleInspector==='function')toggleInspector();
      result={opened:true};
    }
    else if(act==='toast'){toast(args.body?`${args.title||'Twig'}: ${args.body}`:(args.title||args.message||'Notice'));result={shown:true};}
    else if(act==='set_theme'){
      if(args.palette&&typeof setPalette==='function')setPalette(args.palette);
      if(args.mode&&typeof setColorMode==='function')setColorMode(args.mode);
      result={palette:args.palette||null,mode:args.mode||null};
    }
    else if(act==='copy_clipboard'){copyText(args.text||'',args.label||'Copied by agent');result={copied:true};}
    else if(act==='reload'){setTimeout(()=>location.reload(),80);result={reloading:true};}
    else{ok=false;error=`unsupported action: ${act}`;}
  }catch(err){ok=false;error=String(err&&err.message||err);}
  if(d.action_id){
    api('/api/clients/ack',{method:'POST',body:JSON.stringify({action_id:d.action_id,client_id:twigClientId,ok,result,error})}).catch(()=>{});
  }
}
window.addEventListener('focus',registerTwigClient);
window.addEventListener('blur',registerTwigClient);
document.addEventListener('visibilitychange',registerTwigClient);
setInterval(registerTwigClient,30000);
/* Moshi-Style Custom Quick Snippets, SSE Sync Pill & Mobile Touch Gestures */
const DEFAULT_SNIPPETS=[
  {label:'Continue',text:'Continue from where you left off and verify the result.'},
  {label:'Run tests & fix',text:'Run the test suite, inspect any failures, and fix them.'},
  {label:'Review diff',text:'/review'},
  {label:'Summarize',text:'Summarize what changed, why, and what checks passed.'}
];
let customSnippets=(()=>{
  try{
    const raw=localStorage.getItem('twig_snippets_v1');
    const parsed=raw?JSON.parse(raw):null;
    return Array.isArray(parsed)&&parsed.length?parsed:DEFAULT_SNIPPETS.slice();
  }catch(_){return DEFAULT_SNIPPETS.slice();}
})();
let snippetsOpen=(()=>{try{return localStorage.getItem('twig_snips_open')==='1';}catch(_){return false;}})();
function saveSnippets(){try{localStorage.setItem('twig_snippets_v1',JSON.stringify(customSnippets));}catch(_){}}
function toggleSnippetsBar(force){
  snippetsOpen=typeof force==='boolean'?force:!snippetsOpen;
  try{localStorage.setItem('twig_snips_open',snippetsOpen?'1':'0');}catch(_){}
  const el=document.getElementById('snip-strip');
  if(el)el.style.display=snippetsOpen?'flex':'none';
  document.getElementById('snip-btn')?.classList.toggle('active',snippetsOpen);
  if(snippetsOpen)renderSnippetsStrip();
}
function renderSnippetsStrip(){
  const el=document.getElementById('snip-strip');
  if(!el)return;
  el.style.display=snippetsOpen?'flex':'none';
  document.getElementById('snip-btn')?.classList.toggle('active',snippetsOpen);
  if(!snippetsOpen)return;
  el.innerHTML=customSnippets.map((s,i)=>`<span class="snip-chip" onclick="useSnippet(${i},event)" title="Click to insert (Shift+Click to send immediately)"><span>${esc(s.label)}</span><button class="snip-del" onclick="deleteCustomSnippet(${i},event)" title="Remove snippet">&times;</button></span>`).join('')+`<button class="snip-chip add" onclick="addCustomSnippet()" title="Save a new quick snippet">+ Save</button>`;
}
function useSnippet(idx,e){
  const s=customSnippets[idx];if(!s)return;
  try{if(window.innerWidth<=820)navigator.vibrate?.(8);}catch(_){}
  const inp=document.getElementById('inp');
  if(!inp)return;
  inp.value=s.text;
  autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();
  if(e&&e.shiftKey)primaryAction();
}
async function addCustomSnippet(){
  const curDraft=(document.getElementById('inp')?.value||'').trim();
  const label=await openInputModal({title:'Save Quick Snippet',sub:'Short chip name (e.g. "Build & Test")',placeholder:'Snippet label…',okText:'Next'});
  if(!label||!label.trim())return;
  const text=await openInputModal({title:'Snippet Prompt Text',sub:`Prompt text for "${label.trim()}"`,multiline:true,value:curDraft,placeholder:'Enter prompt or /command…',okText:'Save Snippet'});
  if(!text||!text.trim())return;
  customSnippets.push({label:label.trim().slice(0,28),text:text.trim()});
  saveSnippets();renderSnippetsStrip();toast('Saved quick snippet');
}
function deleteCustomSnippet(idx,e){
  if(e)e.stopPropagation();
  customSnippets.splice(idx,1);
  if(!customSnippets.length)customSnippets=DEFAULT_SNIPPETS.slice();
  saveSnippets();renderSnippetsStrip();
}
let ssePillTm=null;
function setSsePill(mode,text){
  const el=document.getElementById('sse-pill');
  if(!el)return;
  clearTimeout(ssePillTm);
  el.classList.remove('reconnecting','synced');
  if(!mode){el.textContent='';return;}
  el.textContent=text;
  el.classList.add(mode);
  if(mode==='synced'){ssePillTm=setTimeout(()=>{el.classList.remove('synced');el.textContent='';},1800);}
}
function initMobileGestures(){
  let sx=0,sy=0,st=0;
  document.addEventListener('touchstart',e=>{
    if(window.innerWidth>1080||e.touches.length!==1)return;
    const t=e.touches[0];sx=t.clientX;sy=t.clientY;st=Date.now();
  },{passive:true});
  document.addEventListener('touchend',e=>{
    if(window.innerWidth>1080||!st||Date.now()-st>420)return;
    const t=e.changedTouches[0];if(!t)return;
    const dx=t.clientX-sx,dy=t.clientY-sy;st=0;
    if(Math.abs(dx)>64&&Math.abs(dy)<48){
      if(sx<36&&dx>0){
        const sb=document.getElementById('sidebar');
        if(sb&&sb.classList.contains('mob-shut')){try{navigator.vibrate?.(8);}catch(_){}toggleSidebar();}
      }else if(sx>window.innerWidth-36&&dx<0){
        const insp=document.getElementById('insp');
        if(insp&&!insp.classList.contains('mob-open')){try{navigator.vibrate?.(8);}catch(_){}toggleInspector();}
      }
    }else if(dy>90&&Math.abs(dx)<50&&document.activeElement?.id==='inp'){
      const pane=document.getElementById('pane');
      if(pane&&(pane.scrollHeight-pane.scrollTop-pane.clientHeight)<24)document.activeElement.blur();
    }
  },{passive:true});
}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',()=>{renderSnippetsStrip();initMobileGestures();});
else{renderSnippetsStrip();initMobileGestures();}
function connectSse(){
  try{
    const es=new EventSource('/api/events');
    es.onopen=()=>{
      const reconn=hadSseDrop;hadSseDrop=false;sseOk=true;
      document.getElementById('sse-dot')?.classList.add('live');
      if(reconn)setSsePill('synced','Synced');
      else setSsePill('','');
      registerTwigClient();
      if(reconn){
        loadList();
        if(typeof loadBots==='function')loadBots(true);
        if(typeof rehydratePtyTabs==='function')rehydratePtyTabs();
        if(curSid){
          openSid(curSid,false,true,sbMode==='bots').then(()=>{
            if(detail&&!detail.running){liveText[curSid]='';liveReasoning[curSid]='';liveTool[curSid]=null;liveToolRaw[curSid]='';liveOrbPhase[curSid]='';scheduleLiveRender();}
          });
        }
      }
    };
    es.onerror=()=>{hadSseDrop=true;sseOk=false;document.getElementById('sse-dot')?.classList.remove('live');setSsePill('reconnecting','Reconnecting…');};
    es.onmessage=e=>{
      let d;try{d=JSON.parse(e.data);}catch(_){return;}
      const sid=d.sid||'';
      if(d.ev==='events_lost'){
        loadList();
        if(curSid)openSid(curSid,false,true,sbMode==='bots');
        return;
      }
      if(d.ev==='pty.output'){
        if(typeof ingestLivePtyOutput==='function')ingestLivePtyOutput(d.pty_id,d.data);
        return;
      }
      if(d.ev==='pty.exited'){
        if(typeof ingestLivePtyExit==='function')ingestLivePtyExit(d.pty_id,d.exit_code);
        return;
      }
      if(d.ev==='client.action'){
        executeClientAction(d);
        return;
      }
      if(d.ev==='bot.updated'){
        if(typeof loadBots==='function')loadBots(true);
        if(typeof refreshActiveBotDetail==='function'&&curBotName&&(!d.bot||d.bot===curBotName))refreshActiveBotDetail(curBotName);
        return;
      }
      if(d.ev==='automation.updated'){if(sbMode==='auto')loadAutomations();if(d.error)toast('Automation: '+d.error);return;}
      if(d.ev==='schedule.updated'){if(sbMode==='auto')loadAutomations();loadList();return;}
      if(d.ev==='artifact.updated'){
        const aid=d.artifact&&d.artifact.id;
        if(curSid&&(!sid||sid===curSid))openSid(curSid,false,true,sbMode==='bots');
        if(artOpen){
          if(artTab==='library')loadArtifactLibrary();
          else if(aid&&(!curArt||curArt.pArt?.id===aid))openPersistentArtifact(aid);
        }
        return;
      }
      if(d.ev==='cache.keepalive'&&sid){
        lastKeepaliveMs[sid]=d.ts||Date.now();
        if(sid===curSid)renderInspector();
        return;
      }
      if(d.ev==='steering.withdrawn'&&sid){
        liveSteer[sid]='';
        if(sid===curSid){lastHtml='';render();}
        return;
      }
      if(d.ev==='context.edited'){
        if(!sid||sid===curSid){
          if(d.summary)toast(d.summary);
          if(curSid)openSid(curSid,false,true,sbMode==='bots');
        }
        return;
      }
      if(d.ev==='model.mismatch'){
        toast(`Relay model mismatch: requested ${d.requested||'model'}, got ${d.returned||'unknown'}`);
        return;
      }
      if(d.ev==='session.started'||d.ev==='turn.started'){
        TwigLive.beginTurn(sid,d.ev==='session.started');
        if(d.ev==='session.started')loadList();
        return;
      }
      if(d.ev==='model.reasoning'&&sid){
        TwigLive.reasoning(sid,d.text);
        return;
      }
      if(d.ev==='model.delta'&&sid){
        TwigLive.delta(sid,d.text);
        return;
      }
      if(d.ev==='tool.started'&&sid){
        TwigLive.toolStart(sid,d.tool,d.args);
        if(typeof ingestLiveToolStart==='function')ingestLiveToolStart(sid,d.id,d.tool,d.args);
        return;
      }
      if(d.ev==='tool.output'&&sid){
        if(typeof ingestLiveToolOutput==='function')ingestLiveToolOutput(sid,d.id,d.text||d.chunk||'');
        return;
      }
      if(d.ev==='steering.queued'&&sid){
        liveSteer[sid]=d.text||'';
        if(sid===curSid)scheduleLiveRender();
        return;
      }
      if(d.ev==='model.retry'&&sid){
        TwigLive.retrying(sid,d.reason||`Retrying on ${d.to||''}`);
        return;
      }
      if(d.ev==='subagent.started'&&sid){
        TwigLive.subagentStart(sid);
        if(sid===curSid)openSid(curSid,false,true,sbMode==='bots');
        loadList();
        return;
      }
      if(d.ev==='subagent.completed'&&sid){
        TwigLive.subagentEnd(sid);
        if(sid===curSid)openSid(curSid,false,true,sbMode==='bots');
        loadList();
        return;
      }
      if(d.ev==='task.started'&&sid){
        TwigLive.taskStart(sid);
        return;
      }
      if(d.ev==='task.completed'&&sid){
        TwigLive.taskEnd(sid);
        return;
      }
      if(d.ev==='todo.updated'&&sid&&sid===curSid){
        if(detail&&Array.isArray(d.items)){detail.todos=d.items;renderTaskProgress();}
        return;
      }
      if(d.ev==='approval.resolved'&&sid){
        TwigLive.approvalResolved(sid,d.id);
        return;
      }
      if(d.ev==='tool.completed'||d.ev==='approval.requested'||d.ev==='turn.completed'||d.ev==='session.idle'||d.ev==='session.settled'){
        if(d.ev==='tool.completed'&&typeof ingestLiveToolDone==='function')ingestLiveToolDone(sid,d.id,d.exit_code);
        if((d.ev==='session.idle'||d.ev==='session.settled')&&typeof ingestLiveSessionSettled==='function')ingestLiveSessionSettled(sid);
        delete thrHoverCache[sid];
        if(d.ev==='tool.completed'&&sid){
          const completedTool=d.tool||liveToolRaw[sid]||'';
          TwigLive.toolEnd(sid);
          if(completedTool==='bot'){
            if(typeof loadBots==='function')loadBots(true);
            if(typeof isBotSessionActive==='function'&&isBotSessionActive()&&typeof refreshActiveBotDetail==='function')refreshActiveBotDetail(activeBotName());
          }
        }else if(d.ev==='approval.requested'&&sid){
          TwigLive.approvalRequested(sid);
        }else if(d.ev==='session.idle'&&sid===curSid&&d.error){
          lastOrbStatus='error';lastRetryReason=classifyRetryReason(d.error);
          TwigLive._syncUi(sid,{renderNow:false});
        }
        if(d.ev==='turn.completed'&&d.reason==='awaiting_parent'){
          TwigLive.approvalRequested(sid);
        }else if(d.ev==='turn.completed'||d.ev==='session.settled'){
          TwigLive.settle(sid,{ev:d.ev,reason:d.reason||'',error:d.error||''});
          if(d.ev==='session.settled'){
            liveSteer[sid]='';
            maybeAutoTitleSession(sid);
            if(typeof ensureUsageForQuota==='function')ensureUsageForQuota(true);
            if(typeof loadBots==='function')loadBots(true);
            if(typeof isBotSessionActive==='function'&&isBotSessionActive()&&typeof refreshActiveBotDetail==='function')refreshActiveBotDetail(activeBotName());
            if(sid===curSid&&queuedFollowUps[sid]){
              delete autoReviewFixesLeft[sid];
              const nextQ=queuedFollowUps[sid];delete queuedFollowUps[sid];syncQueueBar();
              setTimeout(()=>{if(sid===curSid)sendPrompt(nextQ);},220);
            }else if(sid===curSid&&autoReviewFixesLeft[sid]>0&&!d.error&&d.reason!=='cancelled'){
              autoReviewFixesLeft[sid]=Math.max(0,autoReviewFixesLeft[sid]-1);
              setTimeout(()=>{if(sid===curSid&&!(detail&&detail.running))runWebDiffReview(true,true);},260);
            }
            if(sid===curSid&&proactiveDiff&&!diffOpen){
              setTimeout(()=>{if(detail&&(detail.diff||'').trim())toggleDiffPanel(true);},320);
            }
          }
        }
        loadList();
        if(sid===curSid&&sbMode!=='auto')openSid(curSid,false,true,sbMode==='bots');
      }
    };
  }catch(_){}
}
async function maybeAutoTitleSession(sid){
  if(!sid||autoTitledSids.has(sid))return;
  const d=sid===curSid?detail:await api('/api/session/'+sid);
  if(!d||d.error||d.title)return;
  const uMsgs=(d.messages||[]).filter(m=>m.role==='user'&&!m.synthetic);
  const aMsgs=(d.messages||[]).filter(m=>m.role==='assistant');
  if(uMsgs.length!==1||!aMsgs.length)return;
  const raw=(typeof uMsgs[0].content==='string'?uMsgs[0].content:'').replace(/<pasted_text[\s\S]*?<\/pasted_text>/g,'').replace(/<terminal_context[\s\S]*?<\/terminal_context>/g,'').replace(/<twig_context[\s\S]*?<\/twig_context>/g,'').replace(/<context[\s\S]*?<\/context>/g,'').trim();
  const clean=raw.split('\n').map(l=>l.trim()).find(Boolean)||'';
  const words=clean.replace(/^[/@$]\S+\s*/,'').slice(0,48).trim();
  if(words.length<4)return;
  autoTitledSids.add(sid);
  await api('/api/rpc',{method:'POST',body:JSON.stringify({sid,worktree:d.worktree||curWt||defaultWt,method:'session.rename',params:{title:words}})});
  loadList();if(sid===curSid)openSid(curSid,false,true);
}

let selQuoteTxt='',selQuoteTm=0;
function hideSelQuotePill(){selQuoteTxt='';document.getElementById('sel-quote-btn')?.classList.remove('open');}
function syncSelQuotePill(){
  const btn=document.getElementById('sel-quote-btn');if(!btn||typeof window.getSelection!=='function')return;
  const sel=window.getSelection();
  if(!sel||sel.isCollapsed||!sel.rangeCount)return hideSelQuotePill();
  const txt=sel.toString().trim();
  if(txt.length<2||txt.length>2400)return hideSelQuotePill();
  const node=sel.anchorNode;
  const el=node&&(node.nodeType===1?node:node.parentElement);
  if(!el||!el.closest||!el.closest('.a-row,.think-body,.wl-out')||el.closest('input,textarea'))return hideSelQuotePill();
  const r=sel.getRangeAt(0).getBoundingClientRect();
  if(!r||(r.width===0&&r.height===0))return hideSelQuotePill();
  selQuoteTxt=txt;
  btn.style.left=Math.max(12,Math.min(innerWidth-216,Math.round(r.left+r.width/2-96)))+'px';
  btn.style.top=Math.max(10,Math.round(r.top-36))+'px';
  btn.classList.add('open');
}
function quoteSelectionToComposer(){
  const txt=selQuoteTxt;hideSelQuotePill();
  if(!txt)return;
  try{window.getSelection()?.removeAllRanges();}catch(_){}
  const quoted=txt.split('\n').map(l=>`> ${l}`).join('\n');
  const inp=document.getElementById('inp');
  const cur=inp.value.trim();
  inp.value=cur?`${cur}\n\n${quoted}\n\n`:`${quoted}\n\n`;
  saveCurDraft();autoGrow(inp);syncActionBtn();inp.focus();
  inp.selectionStart=inp.selectionEnd=inp.value.length;
}
function askSelectionSideChat(){
  const txt=selQuoteTxt;hideSelQuotePill();
  if(!txt)return;
  try{window.getSelection()?.removeAllRanges();}catch(_){}
  toggleSideChat(`Regarding "${txt.slice(0,220)}": `);
}
function explainSelectionInline(){
  const txt=selQuoteTxt;hideSelQuotePill();
  if(!txt)return;
  try{window.getSelection()?.removeAllRanges();}catch(_){}
  if(detail&&detail.running){
    toggleSideChat(`Explain this concisely:\n${txt.slice(0,600)}`);
    if(typeof askSideChat==='function')askSideChat();
    return;
  }
  const quoted=txt.split('\n').map(l=>`> ${l}`).join('\n');
  const inp=document.getElementById('inp');
  inp.value=`${quoted}\n\nExplain this concisely and point out any subtle edge cases.`;
  saveCurDraft();autoGrow(inp);syncActionBtn();inp.focus();
}
document.addEventListener('mouseup',()=>{clearTimeout(selQuoteTm);selQuoteTm=setTimeout(syncSelQuotePill,150);});
document.addEventListener('keyup',()=>{clearTimeout(selQuoteTm);selQuoteTm=setTimeout(syncSelQuotePill,150);});
document.addEventListener('selectionchange',()=>{clearTimeout(selQuoteTm);selQuoteTm=setTimeout(syncSelQuotePill,150);});

/* Double-Esc (400ms) Stage Collapse: dismiss open right docks or return to main thread stage */
let lastStageEscMs=0;
document.addEventListener('keydown',e=>{
  if(e.key!=='Escape'||e.isComposing||e.keyCode===229)return;
  if(e.defaultPrevented){lastStageEscMs=0;return;}
  const anyModal=document.querySelector('.cmdk-backdrop.open,.stg-backdrop.open,.ask-backdrop.open,.pop.open,.ac-menu.open');
  if(anyModal){lastStageEscMs=0;return;}
  const ae=document.activeElement;
  if(ae&&(ae.id==='td-out'||ae.id==='tdk-search-in'||ae.closest?.('.wdoc-blk-in')))return;
  const now=performance.now();
  if(now-lastStageEscMs<=400){
    lastStageEscMs=0;
    if(diffOpen||scOpen||artOpen||termOpen){
      closeSideDocks('');
      const insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
      if((inspPinned||inspOpenPref)&&innerWidth>1080&&insp?.classList.contains('shut')){insp.classList.remove('shut');ib?.classList.add('on');}
      syncMobMask();syncArtPill();
      toast('Collapsed workspace docks');
    }else if(sbMode!=='threads'){
      setSbMode('threads');
      toast('Returned to Threads stage');
    }
  }else{
    lastStageEscMs=now;
  }
});

const inpEl=document.getElementById('inp'),compCard=document.querySelector('.composer-card'),paneEl=document.getElementById('pane');
document.addEventListener('visibilitychange',()=>{
  if(!document.hidden){
    if(curSid&&unreadSids.delete(curSid)){renderList();updateDocTitle();}
    ensureOrbLoop();syncComposerBeam();
  }
  syncWakeLock();
});
window.addEventListener('focus',()=>{if(curSid&&unreadSids.delete(curSid)){renderList();updateDocTitle();}ensureOrbLoop();syncComposerBeam();});
window.addEventListener('blur',()=>{syncComposerBeam();});
let pendingFoldAnchor=null;
paneEl.addEventListener('wheel',()=>{manualScrollHoldUntil=performance.now()+650;},{passive:true});
paneEl.addEventListener('touchmove',()=>{manualScrollHoldUntil=performance.now()+650;},{passive:true});
paneEl.addEventListener('pointerdown',e=>{
  const trig=e.target&&e.target.closest&&e.target.closest('summary,.code-exp-bar,.wl-hdr');
  if(!trig)return;
  const blk=trig.closest('details,.code-box,.wl-card');
  if(!blk)return;
  const pr=paneEl.getBoundingClientRect(),br=blk.getBoundingClientRect();
  if(br.top<pr.top+pr.height*0.55&&blk.nextElementSibling){
    pendingFoldAnchor={el:blk.nextElementSibling,top:blk.nextElementSibling.getBoundingClientRect().top};
  }else pendingFoldAnchor=null;
},{passive:true});
paneEl.addEventListener('click',()=>{
  if(!pendingFoldAnchor)return;
  const snap=pendingFoldAnchor;pendingFoldAnchor=null;
  requestAnimationFrame(()=>{
    if(!snap.el||!snap.el.isConnected)return;
    const delta=snap.el.getBoundingClientRect().top-snap.top;
    if(Math.abs(delta)>2){progScroll=true;paneEl.scrollTop+=delta;progScroll=false;}
  });
},{passive:true});
paneEl.addEventListener('scroll',()=>{
  hideSelQuotePill();
  if(progScroll)return;
  stickToBottom=(paneEl.scrollHeight-paneEl.scrollTop-paneEl.clientHeight)<52;
  syncJumpPill();
  syncActiveTurnOutline();
},{passive:true});
inpEl.addEventListener('click',clearArmedAttachment);
inpEl.addEventListener('input',()=>{clearArmedAttachment();autoGrow(inpEl);updateAc();syncActionBtn();syncTabGhost();saveCurDraft();syncClientDraftFlag();});
inpEl.addEventListener('keydown',e=>{
  if(handleAcKey(e)){clearArmedAttachment();return;}
  if(e.isComposing||e.keyCode===229)return;
  const st=inpEl.selectionStart||0,en=inpEl.selectionEnd??st;
  if(e.key==='Backspace'&&!e.metaKey&&!e.ctrlKey&&!e.altKey&&st===0&&en===0){
    const tgt=lastAttachmentTarget();
    if(tgt){
      e.preventDefault();
      if(armedAttKey===tgt.key){armedAttKey='';tgt.rm();renderAttachments();toast('Removed attachment');}
      else{armedAttKey=tgt.key;renderAttachments();}
      return;
    }
  }
  clearArmedAttachment();
  if(!e.ctrlKey&&!e.metaKey&&!e.altKey){
    if(st<en&&PAIR_WRAP_MAP[e.key]){
      e.preventDefault();
      const open=e.key,close=PAIR_WRAP_MAP[e.key],v=inpEl.value;
      inpEl.value=v.slice(0,st)+open+v.slice(st,en)+close+v.slice(en);
      inpEl.selectionStart=st+open.length;
      inpEl.selectionEnd=en+open.length;
      autoGrow(inpEl);saveCurDraft();syncActionBtn();syncClientDraftFlag();
      return;
    }
    if(st===en){
      const v=inpEl.value,ahead=v[st]||'',prev=st>0?v[st-1]:'';
      if(e.key==='Backspace'&&st>0&&AUTO_PAIR_MAP[prev]===ahead){
        e.preventDefault();
        inpEl.value=v.slice(0,st-1)+v.slice(st+1);
        inpEl.selectionStart=inpEl.selectionEnd=st-1;
        autoGrow(inpEl);updateAc();saveCurDraft();syncActionBtn();syncClientDraftFlag();
        return;
      }
      if(( [')',']','}','`','"','）','”'].includes(e.key) )&&(ahead===e.key||(e.key===')'&&ahead==='）'))){
        e.preventDefault();
        inpEl.selectionStart=inpEl.selectionEnd=st+ahead.length;
        return;
      }
      if(AUTO_PAIR_MAP[e.key]){
        const sym=e.key==='`'||e.key==='"';
        if(!isWordOrCjkCh(ahead)&&!(sym&&isWordOrCjkCh(prev))){
          e.preventDefault();
          const close=AUTO_PAIR_MAP[e.key];
          inpEl.value=v.slice(0,st)+e.key+close+v.slice(st);
          inpEl.selectionStart=inpEl.selectionEnd=st+e.key.length;
          autoGrow(inpEl);saveCurDraft();syncActionBtn();syncClientDraftFlag();
          return;
        }
      }
    }
  }
  if(e.key==='Tab'&&!inpEl.value.trim()){
    const g=computeTabGhost();
    if(g){e.preventDefault();inpEl.value=g;autoGrow(inpEl);syncActionBtn();syncTabGhost();return;}
  }
  if(e.key==='ArrowUp'&&detail&&detail.running&&curSid&&liveSteer[curSid]&&!inpEl.value.trim()){
    e.preventDefault();withdrawLiveSteer();return;
  }
  if(e.key==='ArrowUp'&&userTurnTexts.length&&!inpEl.value.slice(0,inpEl.selectionStart||0).includes('\n')&&(!inpEl.value.trim()||histIdx>=0)){
    e.preventDefault();
    if(histIdx<0){histDraft=inpEl.value;histIdx=userTurnTexts.length-1;}
    else if(histIdx>0)histIdx--;
    inpEl.value=userTurnTexts[histIdx]||'';autoGrow(inpEl);syncActionBtn();return;
  }
  if(e.key==='ArrowDown'&&histIdx>=0&&!inpEl.value.slice(inpEl.selectionEnd||0).includes('\n')){
    e.preventDefault();
    if(histIdx<userTurnTexts.length-1){histIdx++;inpEl.value=userTurnTexts[histIdx]||'';}
    else{histIdx=-1;inpEl.value=histDraft;}
    autoGrow(inpEl);syncActionBtn();return;
  }
  const wantSend=sendKeyMode==='mod_enter'?(e.key==='Enter'&&(e.metaKey||e.ctrlKey)):(e.key==='Enter'&&!e.shiftKey);
  if(wantSend){e.preventDefault();primaryAction();}
});
function parseIdeSelectionRef(raw){
  const s=String(raw||'').trim();
  if(!s||s.includes('\n')||s.length>420)return null;
  let cleaned=s.replace(/^(?:vscode|cursor|windsurf|zed):\/\/file\//i,'').replace(/^file:\/\//i,'');
  let filePath='',start=0,end=0;
  let m=cleaned.match(/^(.+?)#L(\d+)(?:-L?(\d+))?$/i);
  if(m){filePath=m[1];start=+m[2];end=m[3]?+m[3]:start;}
  else if((m=cleaned.match(/^(.+?):(\d+)(?:-(\d+))?(?::\d+)?$/))){
    filePath=m[1];start=+m[2];end=m[3]?+m[3]:start;
  }else return null;
  if(!filePath||!/\.[a-z0-9]{1,8}$/i.test(filePath)||start<1)return null;
  if(end<start)end=start;
  const wt=(curWt||defaultWt||'').replace(/\/+$/,'');
  let rel=filePath.replace(/\\/g,'/');
  if(wt&&rel.startsWith(wt+'/'))rel=rel.slice(wt.length+1);
  if(rel.startsWith('/')||rel.includes('..'))return null;
  return{path:rel,start,end};
}
async function attachIdeSelectionFromRef(raw,quiet=false){
  const ref=parseIdeSelectionRef(raw);
  if(!ref)return false;
  const wt=curWt||defaultWt||'';
  const r=await api(`/api/file?wt=${encodeURIComponent(wt)}&path=${encodeURIComponent(ref.path)}`);
  if(!r||r.error||typeof r.content!=='string'){
    if(!quiet&&r&&r.error)toast(r.error);
    return false;
  }
  const all=r.content.split('\n');
  const s1=Math.max(1,Math.min(all.length||1,ref.start));
  const e1=Math.max(s1,Math.min(all.length||1,ref.end,s1+399));
  const snippet=all.slice(s1-1,e1).map((l,i)=>`${String(s1+i).padStart(4,' ')} | ${l}`).join('\n').slice(0,16384);
  const loc=`${ref.path}:L${s1}${e1>s1?'-L'+e1:''}`;
  const ext=(ref.path.split('.').pop()||'').toLowerCase();
  pastedSnippets.push({label:`IDE ${loc}`,text:`[IDE Selection: ${loc}]\n\`\`\`${ext}\n${snippet}\n\`\`\``});
  renderAttachments();syncActionBtn();
  if(!quiet)toast(`Attached IDE selection ${loc}`);
  return true;
}
function isInsideUnclosedFence(text,pos){
  const before=String(text||'').slice(0,Math.max(0,pos||0));
  const lines=before.split('\n');
  let openCh='',openLen=0;
  for(const ln of lines){
    const m=ln.trim().match(/^(`{3,}|~{3,})/);
    if(!m)continue;
    const ch=m[1][0],len=m[1].length;
    if(!openCh){openCh=ch;openLen=len;}
    else if(ch===openCh&&len>=openLen&&ln.trim().length===len){openCh='';openLen=0;}
  }
  return !!openCh;
}
function convertTsvToMdTable(txt){
  const raw=String(txt||'').replace(/\r\n/g,'\n').replace(/\n+$/,'');
  const lines=raw.split('\n');
  if(lines.length<2||lines.length>80)return null;
  if(lines.some(l=>l.startsWith('\t')))return null;
  const rows=lines.map(l=>l.split('\t'));
  const cols=rows[0].length;
  if(cols<2||cols>16)return null;
  if(!rows.every(r=>r.length===cols))return null;
  if(rows.every(r=>!r[0].trim()))return null;
  const clean=rows.map(r=>r.map(c=>c.trim().replace(/\|/g,'\\|')));
  const widths=Array.from({length:cols},(_,c)=>Math.max(3,...clean.map(r=>r[c].length)));
  const fmtRow=r=>'| '+r.map((c,i)=>c.padEnd(widths[i],' ')).join(' | ')+' |';
  const sep='| '+widths.map(w=>'-'.repeat(w)).join(' | ')+' |';
  return {md:[fmtRow(clean[0]),sep,...clean.slice(1).map(fmtRow)].join('\n'),rows:rows.length,cols};
}
inpEl.addEventListener('paste',e=>{
  const items=[...(e.clipboardData?.items||[])];
  if(items.some(it=>it.type.startsWith('image/')))return;
  const txt=e.clipboardData?.getData('text/plain')||'';
  const ideRef=parseIdeSelectionRef(txt);
  if(ideRef){
    e.preventDefault();
    attachIdeSelectionFromRef(txt).then(ok=>{
      if(!ok){
        const st=inpEl.selectionStart||0,en=inpEl.selectionEnd||st;
        inpEl.value=inpEl.value.slice(0,st)+txt+inpEl.value.slice(en);
        autoGrow(inpEl);saveCurDraft();syncActionBtn();
      }
    });
    return;
  }
  if(txt.length>16*1024*1024){
    e.preventDefault();
    toast('Clipboard text exceeds 16 MiB limit - save as file and reference with @');
    return;
  }
  const st=inpEl.selectionStart||0,en=inpEl.selectionEnd||st;
  const inFence=isInsideUnclosedFence(inpEl.value,st);
  if(!inFence){
    const tbl=convertTsvToMdTable(txt);
    if(tbl){
      e.preventDefault();
      inpEl.value=inpEl.value.slice(0,st)+tbl.md+inpEl.value.slice(en);
      inpEl.selectionStart=inpEl.selectionEnd=st+tbl.md.length;
      autoGrow(inpEl);saveCurDraft();syncActionBtn();
      toast(`Converted TSV (${tbl.rows}x${tbl.cols}) to Markdown table`);
      return;
    }
  }
  const forceHuge=txt.length>=100000;
  if(inFence&&!forceHuge)return;
  if(!pasteCollapseOn&&!forceHuge)return;
  const lines=txt?txt.split('\n').length:0;
  if(forceHuge||txt.length>=2400||lines>=45){
    e.preventDefault();
    const szLbl=txt.length>=1048576?`${(txt.length/1048576).toFixed(2)}MB`:`${(txt.length/1024).toFixed(1)}KB`;
    pastedSnippets.push({label:`Pasted ${lines} lines (${szLbl})`,text:txt});
    renderAttachments();syncActionBtn();
    toast('Collapsed long paste into attachment chip');
  }
});
document.addEventListener('paste',e=>{
  const items=[...(e.clipboardData?.items||[])].filter(it=>it.type.startsWith('image/'));
  if(!items.length)return;
  e.preventDefault();
  for(const it of items)addImageFile(it.getAsFile());
  toast('Attached clipboard image');
});
document.getElementById('sidebar')?.addEventListener('dragover',e=>{e.preventDefault();});
document.getElementById('sidebar')?.addEventListener('drop',async e=>{
  e.preventDefault();e.stopPropagation();
  const uri=(e.dataTransfer?.getData('text/uri-list')||e.dataTransfer?.getData('text/plain')||'').trim();
  const clean=uri.replace(/^file:\/\//,'').split('\n')[0].trim();
  if(clean&&clean.startsWith('/')){
    const r=await api('/api/projects',{method:'POST',body:JSON.stringify({action:'add',path:clean})});
    if(!r.error&&r.path){await loadProjects();await switchProject(r.path);return;}
  }
  addLocalProject();
});
document.body.addEventListener('dragover',e=>{e.preventDefault();compCard?.classList.add('drop-active');});
document.body.addEventListener('dragleave',e=>{if(!e.relatedTarget)compCard?.classList.remove('drop-active');});
document.body.addEventListener('drop',e=>{
  e.preventDefault();compCard?.classList.remove('drop-active');
  const files=[...(e.dataTransfer?.files||[])];
  for(const f of files){
    if(f.type&&f.type.startsWith('image/')){addImageFile(f);continue;}
    const nm=f.name||'';if(!nm)continue;
    const hit=repoFiles.find(p=>p===nm||p.endsWith('/'+nm))||nm;
    inpEl.value=(inpEl.value&&!inpEl.value.endsWith(' ')?inpEl.value+' ':inpEl.value)+`@${hit} `;
    autoGrow(inpEl);saveCurDraft();syncActionBtn();inpEl.focus();
    toast(`Referenced @${hit}`);
  }
});

appReady=true;syncComposerBeam();
syncProjBar();renderProjPop();renderModelPop();syncComposerPills();
loadProjects();
if(typeof loadBots==='function')loadBots(true);
loadMeta(undefined,true).then(()=>{
  renderInspector();
  if(initialIdeSelection)attachIdeSelectionFromRef(initialIdeSelection);
  loadMeta(undefined,false);
});
loadList();connectSse();
let lastPollMs=Date.now();
document.addEventListener('visibilitychange',()=>{
  if(!document.hidden){
    if(typeof ensureOrbLoop==='function')ensureOrbLoop();
    if(typeof syncComposerBeam==='function')syncComposerBeam();
  }
  if(!document.hidden&&sbMode!=='auto'){
    lastPollMs=Date.now();
    loadList();
    if(typeof loadBots==='function')loadBots(true);
    if(curSid&&!sseOk)openSid(curSid,false,true,sbMode==='bots');
  }
});
setInterval(()=>{
  if(document.hidden||sbMode==='auto')return;
  if(Date.now()-lastPollMs<(sseOk?25000:3500))return;
  lastPollMs=Date.now();
  loadList();
  if(sbMode==='bots'&&typeof loadBots==='function')loadBots(true);
  if(curSid&&!sseOk)openSid(curSid,false,true,sbMode==='bots');
},3500);

