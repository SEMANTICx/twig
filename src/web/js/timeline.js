/* Twig Web Cockpit - Module 3/6: Sidebar, Inspector, Timeline Renderer, Autocomplete & Command Palette */
/* Metadata, Project-Grouped Sidebar & Dynamic Tab Title */
async function loadMeta(explicitWt,fast=false){
  const qWt=explicitWt||curWt||defaultWt||'';
  const qs=qWt?`?wt=${encodeURIComponent(qWt)}${fast?'&fast=1':''}`:(fast?'?fast=1':'');
  const m=await api('/api/meta'+qs);
  if(m.version)document.getElementById('ver').textContent='v'+m.version;
  if(m.default_repo){defaultWt=m.default_repo;if(!curWt)curWt=defaultWt;}
  if(typeof m.branch==='string')defaultBranch=m.branch||'main';
  if(typeof m.diff==='string'){defaultDiff=m.diff;if(!curSid&&detail){detail.diff=defaultDiff;lastDiffSig='';}}
  if(m.active_model)activeModel=m.active_model;
  if(!effortInit){effortInit=true;if(!localStorage.getItem('twig_effort_set')&&m.effort)selEffort=m.effort;}
  if(Array.isArray(m.model_catalog)&&(!fast||!modelCatalog.length))modelCatalog=m.model_catalog;
  if(Array.isArray(m.models)&&(!fast||!models.length))models=m.models;
  if(m.cli_submodels&&typeof m.cli_submodels==='object'&&typeof CLI_SUBMODEL_PRESETS==='object'){
    for(const[k,arr]of Object.entries(m.cli_submodels)){
      if(Array.isArray(arr)&&arr.length){
        const merged=[''];
        for(const sub of arr){if(sub&&!merged.includes(sub))merged.push(sub);}
        CLI_SUBMODEL_PRESETS[k]=merged;
      }
    }
  }
  if(Array.isArray(m.skills))skills=m.skills;
  if(Array.isArray(m.user_commands))userCommands=m.user_commands;
  if(Array.isArray(m.ports)){localPorts=m.ports;if(!activePort&&localPorts.length)activePort=localPorts[0];}
  if(m.trust&&typeof m.trust==='object'){
    wsTrust=m.trust;
    if(wsTrust.is_bot_home&&wsTrust.bot_name&&typeof refreshActiveBotDetail==='function'&&(!curBotDetail||curBotName!==wsTrust.bot_name)){
      refreshActiveBotDetail(wsTrust.bot_name);
    }
  }
  syncProjBar();syncComposerPills();renderModelPop();renderInspector();renderDiffDock();syncContextStrip();
  ensureRepoFiles();
  refreshGitFlowSummary();
}
let gitFlowBusy=false;
async function refreshGitFlowSummary(){
  const btn=document.getElementById('git-quick-btn');
  if(!btn)return;
  if(typeof isBotSessionActive==='function'&&isBotSessionActive()){btn.style.display='none';return;}
  const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
  if(!wt){btn.style.display='none';return;}
  const r=await api('/api/gitflow',{method:'POST',body:JSON.stringify({worktree:wt,action:'summary'})});
  if(r.error||!r.in_git||!r.quick_action||r.quick_action.id==='clean'){
    gitFlowState=r.in_git?r:null;
    btn.style.display='none';
    return;
  }
  gitFlowState=r;
  const qa=r.quick_action;
  btn.className='top-pill git-quick-pill'+(qa.kind==='primary'?' primary':'');
  btn.textContent=qa.label||'Git';
  btn.title=`Branch ${r.branch||'HEAD'} — click to run ${qa.label||'action'}`;
  btn.style.display='inline-flex';
}
async function runGitQuickAction(){
  if(gitFlowBusy||!gitFlowState||!gitFlowState.quick_action)return;
  const qa=gitFlowState.quick_action;
  if(qa.id==='view_pr'&&qa.url){window.open(qa.url,'_blank','noopener,noreferrer');return;}
  const btn=document.getElementById('git-quick-btn');
  return withLoadingBtn(btn,async()=>{
    if(qa.id==='commit'){await smartCommit(false);refreshGitFlowSummary();return;}
    if(qa.id==='create_pr'){await shipPr();refreshGitFlowSummary();return;}
    const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
    gitFlowBusy=true;
    toast(`Running ${qa.label}…`);
    const r=await api('/api/gitflow',{method:'POST',body:JSON.stringify({worktree:wt,action:qa.id})});
    gitFlowBusy=false;
    if(r.error)toast(r.error,{durationMs:4200});
    else toast(r.summary||'Git action completed');
    loadMeta(wt,true);
  });
}
async function ensureRepoFiles(){
  const wt=curWt||defaultWt;
  if(!wt||wt===filesWt)return;
  filesWt=wt;
  const r=await api('/api/files?wt='+encodeURIComponent(wt));
  if(Array.isArray(r.files))repoFiles=r.files;
}
function setFilter(f){
  ensureThreadsMode(true);
  if(activityFocus){
    activityFocus=false;
    document.getElementById('f-att')?.classList.remove('active');
  }
  filter=f;
  lastListSig='';
  ['all','active','diff'].forEach(k=>document.getElementById('f-'+k.slice(0,3)).classList.toggle('active',f===k));
  const row=document.getElementById('sb-thr-filters');
  if(row&&window.TwigMotion)TwigMotion.syncSegThumb(row);
  renderList();
}
function toggleAllRepos(){
  ensureThreadsMode(true);
  allRepos=!allRepos;
  const b=document.getElementById('scope-btn');
  const lbl=document.getElementById('scope-lbl');
  const ico=document.getElementById('scope-ico');
  if(lbl)lbl.textContent=allRepos?'Global':'Repo';
  else if(b)b.textContent=allRepos?'Global':'Repo';
  if(ico)ico.innerHTML=allRepos
    ?'<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>'
    :'<svg viewBox="0 0 24 24"><path d="M3 7v11a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-6l-2-2H5a2 2 0 0 0-2 2Z"/></svg>';
  if(b){
    b.classList.toggle('active',allRepos);
    b.title=allRepos?'Scope: all repositories (click for current repository only)':'Scope: current repository (click to show all repositories)';
  }
  syncProjBar();renderProjPop();
  loadList();
}
let lastFavKey='';
function updateDocTitle(){
  let waitCnt=sessions.filter(s=>s.status==='approval'||s.status==='awaiting_parent').length;
  let runCnt=sessions.filter(s=>s.status==='running').length;
  if(curSid&&detail){
    const curS=sessions.find(s=>s.sid===curSid);
    if(Array.isArray(detail.pending)&&detail.pending.length&&(!curS||(curS.status!=='approval'&&curS.status!=='awaiting_parent')))waitCnt++;
    if(detail.running&&(!curS||curS.status!=='running'))runCnt++;
  }
  const cur=sessions.find(s=>s.sid===curSid);
  const rawName=((detail&&detail.title)||(cur&&cur.label)||'').trim();
  const base=rawName&&rawName.toLowerCase()!=='twig'?rawName:'';
  if(waitCnt)document.title=`[Needs input] ${base||'twig'}`;
  else if(runCnt)document.title=`Working - ${base||'twig'}`;
  else if(unreadSids.size)document.title=`(${unreadSids.size}) Done - ${base||'twig'}`;
  else document.title=base?`${base} - twig`:'twig';
  const favKey=waitCnt?'wait':runCnt?'run':unreadSids.size?'done':'idle';
  if(favKey!==lastFavKey){
    lastFavKey=favKey;
    const fav=document.getElementById('fav-ico');
    if(fav){
      const dot=favKey==='wait'?"%3Ccircle cx='15.5' cy='4.5' r='3.6' fill='%23f59e0b' stroke='%2318181b' stroke-width='1.2'/%3E":favKey==='run'?"%3Ccircle cx='15.5' cy='4.5' r='3.6' fill='%23d97757' stroke='%2318181b' stroke-width='1.2'/%3E":favKey==='done'?"%3Ccircle cx='15.5' cy='4.5' r='3.6' fill='%2334d399' stroke='%2318181b' stroke-width='1.2'/%3E":'';
      fav.href=`data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' fill='none'%3E%3Crect x='2' y='2' width='16' height='16' rx='4.5' fill='%2318181b' stroke='%23ece9e2' stroke-width='1.5'/%3E%3Cpath d='M7 13L13 7M13 7H8.2M13 7v4.8' stroke='%23ece9e2' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'/%3E${dot}%3C/svg%3E`;
    }
  }
  const hasAct=waitCnt>0||runCnt>0||unreadSids.size>0;
  for(const id of['sb-live-pip','rail-live-pip']){
    const pip=document.getElementById(id);
    if(pip){pip.classList.toggle('on',hasAct);pip.classList.toggle('wait',waitCnt>0);}
  }
  if(document.getElementById('thr-pop')?.classList.contains('open'))renderThrSwitchPop(false);
}
function startActMonResize(ev){
  ev.preventDefault();
  const startY=ev.clientY,startH=actMonH;
  const move=e=>{actMonH=Math.max(88,Math.min(440,startH+(e.clientY-startY)));const box=document.getElementById('act-mon-box');if(box)box.style.maxHeight=actMonH+'px';};
  const up=()=>{localStorage.setItem('twig_act_h',String(actMonH));window.removeEventListener('mousemove',move);window.removeEventListener('mouseup',up);};
  window.addEventListener('mousemove',move);window.addEventListener('mouseup',up);
}
function onThrCardEnter(ev,sid){
  clearTimeout(thrHoverTm);
  hoverTargetSid=sid;
  const el=ev.currentTarget;
  thrHoverTm=setTimeout(async()=>{
    if(hoverTargetSid!==sid||!el||!el.isConnected||innerWidth<=760)return;
    let d=thrHoverCache[sid];
    if(!d){d=await api('/api/session/'+sid);if(!d.error)thrHoverCache[sid]=d;}
    if(hoverTargetSid!==sid||!el.isConnected||(typeof el.matches==='function'&&!el.matches(':hover'))||!d||d.error)return;
    const msgs=d.messages||[];
    const lastU=[...msgs].reverse().find(m=>m.role==='user'&&!m.synthetic);
    const lastA=[...msgs].reverse().find(m=>m.role==='assistant'&&typeof m.content==='string'&&m.content.trim());
    const uTxt=lastU?(typeof lastU.content==='string'?lastU.content:'[multimodal prompt]'):'';
    const aTxt=lastA?lastA.content.trim().split('\n').slice(0,3).join('\n').slice(0,220):'';
    const subCnt=(d.children||[]).length;
    const pop=document.getElementById('thr-hover-pop');if(!pop)return;
    pop.innerHTML=`<div style="display:flex;flex-direction:column;gap:5px;font-size:11.5px">
      <div style="display:flex;justify-content:space-between;gap:6px"><strong style="color:var(--fg);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(d.title||sid.slice(0,12))}</strong><span style="font-family:var(--font-mono);color:var(--fg-muted)">${subCnt?`${subCnt} sub`:esc(shortModel(d.model))}</span></div>
      ${uTxt?`<div style="color:var(--fg-muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis">&gt; ${esc(uTxt.slice(0,96))}</div>`:''}
      ${aTxt?`<div style="color:var(--fg-dim);display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden;line-height:1.4">${esc(aTxt)}</div>`:'<div style="color:var(--fg-muted)">No assistant reply yet</div>'}
    </div>`;
    const r=el.getBoundingClientRect();
    pop.style.left=Math.min(innerWidth-308,r.right+8)+'px';
    pop.style.top=Math.max(8,Math.min(innerHeight-140,r.top))+'px';
    pop.style.bottom='auto';
    pop.classList.add('open');
  },300);
}
function onThrCardLeave(){hoverTargetSid='';clearTimeout(thrHoverTm);document.getElementById('thr-hover-pop')?.classList.remove('open');}
const SEARCH_FILTER_HINTS=['$status:running','$status:approval','$has:diff','$has:draft','$updated:today','-$status:ok'];
function parseStructuredQuery(raw){
  const toks=String(raw||'').trim().split(/\s+/).filter(Boolean);
  const filters=[],terms=[];
  for(const tok of toks){
    const neg=tok.startsWith('-$');
    const clean=neg?tok.slice(1):tok;
    const m=clean.match(/^\$(status|repo|branch|model|has|updated):(.*)$/i);
    if(m){filters.push({neg,key:m[1].toLowerCase(),val:m[2].toLowerCase()});}
    else if(clean==='$'){filters.push({neg:false,key:'__hint__',val:''});}
    else{terms.push(tok.toLowerCase());}
  }
  return {filters,terms,text:terms.join(' '),hasDollar:String(raw||'').includes('$')};
}
function matchSessionStructured(s,pq){
  for(const f of pq.filters){
    if(f.key==='__hint__')continue;
    let ok=true;
    if(f.key==='status'){
      const st=String(s.status||'').toLowerCase();
      if(f.val==='ok'||f.val==='settled')ok=st==='ok'||st==='settled'||st==='idle';
      else if(f.val==='approval'||f.val==='wait')ok=st==='approval'||st==='awaiting_parent';
      else ok=st.includes(f.val);
    }else if(f.key==='repo'){
      ok=`${s.project_name||''} ${s.worktree||''}`.toLowerCase().includes(f.val);
    }else if(f.key==='branch'){
      ok=String(s.branch||'').toLowerCase().includes(f.val);
    }else if(f.key==='model'){
      ok=String(s.model||'').toLowerCase().includes(f.val);
    }else if(f.key==='has'){
      if(f.val==='diff')ok=s.status==='dirty'||((s.diff_add||0)+(s.diff_del||0))>0;
      else if(f.val==='draft')ok=!!(drafts[s.sid]&&drafts[s.sid].trim());
      else if(f.val==='star'||f.val==='pin')ok=pinned.has(s.sid);
      else ok=true;
    }else if(f.key==='updated'){
      const age=String(s.age||'').toLowerCase();
      if(f.val==='today')ok=/(?:^|\s)(?:now|\d+[smh]\b)/.test(age)&&!/\d+[dwy]\b/.test(age);
      else if(f.val==='week')ok=!/\d+[wy]\b/.test(age)&&(!/(\d+)d\b/.test(age)||parseInt(age.match(/(\d+)d\b/)[1],10)<=7);
      else ok=age.includes(f.val);
    }
    if(f.neg?ok:!ok)return false;
  }
  if(pq.terms.length){
    const hay=`${s.label} ${s.branch||''} ${s.worktree||''} ${s.sid} ${s.model||''}`.toLowerCase();
    for(const t of pq.terms){if(!hay.includes(t))return false;}
  }
  return true;
}
function applySearchFilterChip(chip){
  const el=document.getElementById('q');if(!el)return;
  const cur=el.value.replace(/(?:^|\s)-?\$\S*$/,'').trim();
  el.value=(cur?cur+' ':'')+chip+' ';
  el.focus();renderList();
}
function syncSidebarFilterHints(raw){
  const host=document.getElementById('sb-thr-filters');
  if(!host)return;
  let bar=document.getElementById('sb-q-hints');
  const show=String(raw||'').includes('$');
  if(!show){if(bar)bar.remove();return;}
  if(!bar){
    bar=document.createElement('div');
    bar.id='sb-q-hints';bar.className='sb-q-hints';
    host.insertAdjacentElement('afterend',bar);
  }
  bar.innerHTML=SEARCH_FILTER_HINTS.map(c=>`<button type="button" class="sb-q-chip" onclick="applySearchFilterChip('${c}')">${esc(c)}</button>`).join('');
}
function renderList(){
  if(sbMode==='auto'){renderAutoSidebar();return;}
  if(sbMode==='bots'){if(typeof renderBotsSidebar==='function')renderBotsSidebar();return;}
  const rawQ=(document.getElementById('q').value||'').trim();
  const pq=parseStructuredQuery(rawQ);
  const q=pq.text;
  syncSidebarFilterHints(rawQ);
  if(q.length>=2&&q!==searchQ){
    searchQ=q;clearTimeout(searchTm);
    searchTm=setTimeout(async()=>{
      const rq=allRepos?'&all=1':(defaultWt?'&repo='+encodeURIComponent(defaultWt):'');
      const r=await api('/api/search?q='+encodeURIComponent(q)+rq);
      searchHits=r.hits||[];renderList();
    },220);
  }else if(q.length<2&&searchQ){searchQ='';searchHits=[];}
  const byParent={};
  for(const s of sessions){if(s.parent_sid)(byParent[s.parent_sid]=byParent[s.parent_sid]||[]).push(s);}
  const roots=sessions.filter(s=>!s.parent_sid||!sessions.some(p=>p.sid===s.parent_sid));
  const match=s=>{
    if(filter==='active'&&s.status!=='running'&&s.status!=='approval'&&s.status!=='awaiting_parent'&&!unreadSids.has(s.sid))return false;
    if(filter==='diff'&&s.status!=='dirty')return false;
    if(rawQ&&!matchSessionStructured(s,pq))return false;
    return true;
  };
  const card=(s,child=false)=>{
    const proj=s.project_name||baseName(s.worktree||defaultWt);
    const isPin=pinned.has(s.sid);
    const hasDraft=!!(drafts[s.sid]&&drafts[s.sid].trim());
    const isUnread=unreadSids.has(s.sid);
    const kList=child?[]:(byParent[s.sid]||[]);
    const kidWait=kList.some(k=>k.status==='approval'||k.status==='awaiting_parent');
    const kidRun=kList.some(k=>k.status==='running');
    const isRun=s.status==='running'||kidRun;
    const isWait=s.status==='approval'||s.status==='awaiting_parent'||kidWait;
    const dotCls=isRun?'run':isWait?'wait':isUnread?'unread':'';
    const dotHtml=dotCls?`<span class="t-dot ${dotCls}"></span>`:'';
    const draftHtml=hasDraft&&!dotCls?`<span class="draft-pill" style="flex-shrink:0">draft</span>`:'';
    const wtTag=(s.is_worktree&&s.branch)?`⑂ ${esc(s.branch)}`:'';
    const subLeft=child?`↳ ${esc(s.role||'subagent')}`:allRepos?(wtTag?`${esc(proj)} ${wtTag}`:esc(proj)):wtTag;
    return `<div class="t-card ${child?'child':''} ${isRun?'running':isWait?'waiting':''} ${s.status==='settled'?'settled':''} ${s.sid===curSid?'active':''}" data-sid="${esc(s.sid)}" onclick="onThrCardLeave();openSid(this.dataset.sid)" oncontextmenu="return openThrCtxMenu(event,this.dataset.sid)" onmouseenter="onThrCardEnter(event,this.dataset.sid)" onmouseleave="onThrCardLeave()">
      <div class="t-main-row">
        ${dotHtml}
        <div class="t-title">${esc(s.label)}</div>
        ${draftHtml}
        <span class="t-hover-acts">
          ${child?'':`<button class="t-act-ic ${isPin?'pinned':''}" data-sid="${esc(s.sid)}" title="${isPin?'Unstar thread':'Star thread'}" onclick="event.stopPropagation();togglePin(this.dataset.sid)">${svgIco('star')}</button>`}
          <button class="t-act-ic" data-sid="${esc(s.sid)}" title="Archive thread" onclick="event.stopPropagation();archiveSid(this.dataset.sid)">${svgIco('x')}</button>
        </span>
      </div>
      ${subLeft?`<div class="t-sub-row"><span class="t-branch">${subLeft}</span></div>`:''}
    </div>`;
  };

  const needsAttention=!rawQ?sessions.filter(s=>s.status==='approval'||s.status==='awaiting_parent'):[];
  const reviewQueue=!rawQ?sessions.filter(s=>unreadSids.has(s.sid)&&s.status!=='running'&&s.status!=='approval'&&s.status!=='awaiting_parent'):[];
  const liveRunning=!rawQ?sessions.filter(s=>s.status==='running'):[];
  const inboxSids=new Set([...needsAttention,...reviewQueue,...liveRunning].map(s=>s.sid));
  const draftKeys=Object.keys(drafts).filter(k=>drafts[k]&&drafts[k].trim()).sort().join(',');
  const sig=[sbMode,curSid,filter,allRepos,activityFocus,rawQ,actMonH,[...pinned].join(','),[...unreadSids].join(','),draftKeys,sessionTotal,sessionHasMore,includeTmpSessions,sessions.map(s=>`${s.sid}:${s.status}:${s.label}:${s.branch||''}`).join('|'),searchHits.map(h=>h.sid).join(',')].join('~');
  const slEl=document.getElementById('slist');
  if(sig===lastListSig&&slEl&&slEl.children.length)return;
  lastListSig=sig;
  const visibleRoots=activityFocus?[]:roots.filter(r=>match(r)||(byParent[r.sid]||[]).some(match));
  const pinRoots=visibleRoots.filter(r=>pinned.has(r.sid)&&!inboxSids.has(r.sid));
  const restRoots=visibleRoots.filter(r=>!pinned.has(r.sid)&&!inboxSids.has(r.sid));

  let html='';
  if(needsAttention.length){
    html+=`<div class="grp-hdr"><span style="color:var(--warn)">Needs Attention (${needsAttention.length})</span></div><div class="act-mon-box" style="max-height:${Math.round(actMonH*0.75)}px">${needsAttention.map(s=>card(s,!!s.parent_sid)).join('')}</div>`;
  }
  if(reviewQueue.length){
    html+=`<div class="grp-hdr"><span>Review Queue (${reviewQueue.length})</span><button class="meta-lnk" style="font-size:10.5px;padding:1px 4px" onclick="event.stopPropagation();unreadSids.clear();lastListSig='';renderList();updateDocTitle()">Clear</button></div><div class="act-mon-box" style="max-height:${Math.round(actMonH*0.65)}px">${reviewQueue.map(s=>card(s,!!s.parent_sid)).join('')}</div>`;
  }
  if(liveRunning.length){
    html+=`<div class="grp-hdr"><span>Live (${liveRunning.length})</span></div><div class="act-mon-box" id="act-mon-box" style="max-height:${actMonH}px">${liveRunning.map(s=>card(s,!!s.parent_sid)).join('')}</div><div class="act-mon-grip" onmousedown="startActMonResize(event)" title="Drag to resize Live monitor"></div>`;
  }
  if(pinRoots.length){
    html+=`<div class="grp-hdr"><span>Starred</span></div>`;
    for(const r of pinRoots){html+=card(r,false);for(const k of(byParent[r.sid]||[]))if(match(k)&&!inboxSids.has(k.sid))html+=card(k,true);}
  }
  const byProj={};
  for(const r of restRoots){const p=r.project_name||baseName(r.worktree||defaultWt);(byProj[p]=byProj[p]||[]).push(r);}
  const projKeys=Object.keys(byProj);
  if(projKeys.length<=1){
    if(restRoots.length){
      html+=`<div class="grp-hdr"><span>Recents</span></div>`;
      for(const r of restRoots){html+=card(r,false);for(const k of(byParent[r.sid]||[]))if(match(k)&&!inboxSids.has(k.sid))html+=card(k,true);}
    }
  }else{
    for(const p of projKeys){
      const shut=!!shutGroups[p];
      html+=`<div class="grp-hdr" data-p="${esc(p)}" onclick="shutGroups[this.dataset.p]=!shutGroups[this.dataset.p];lastListSig='';renderList()"><span>${esc(p)}</span></div>`;
      if(!shut){
        for(const r of byProj[p]){html+=card(r,false);for(const k of(byParent[r.sid]||[]))if(match(k)&&!inboxSids.has(k.sid))html+=card(k,true);}
      }
    }
  }
  if(q.length>=2&&searchHits.length){
    html+=`<div class="grp-hdr"><span>Matches</span></div>`;
    for(const h of searchHits){
      const snip=(h.matches&&h.matches[0])||'';
      html+=`<div class="t-card ${h.sid===curSid?'active':''}" data-sid="${esc(h.sid)}" onclick="jumpToSearchHit(this.dataset.sid)">
        <div class="t-main-row"><div class="t-title">${esc(snip||h.sid.slice(0,12))}</div></div>
      </div>`;
    }
  }
  if(!rawQ&&sessionHasMore){
    const rem=Math.max(0,sessionTotal-sessions.length);
    html+=`<div style="padding:8px 6px 4px"><button class="f-pill" style="width:100%;justify-content:center;height:28px" onclick="loadMoreSessions()">Load more (${rem} remaining)</button></div>`;
  }
  if(!rawQ&&hiddenEphemeral>0&&!includeTmpSessions){
    html+=`<div style="padding:4px 8px 8px;text-align:center"><button class="meta-lnk" style="font-size:11px" onclick="includeTmpSessions=true;sessionLimit=120;lastListSig='';loadList()">Show ${hiddenEphemeral} temp/eval sessions</button></div>`;
  }
  const flipFirst=(slEl&&window.TwigMotion)?TwigMotion.captureFlip(slEl,'.t-card[data-sid]','data-sid'):null;
  document.getElementById('slist').innerHTML=html||'<div style="padding:16px 10px;font-size:12.5px;color:var(--fg-muted)">No conversations yet</div>';
  if(flipFirst&&window.TwigMotion)TwigMotion.playFlip(slEl,'.t-card[data-sid]','data-sid',flipFirst);
  const totalLbl=sessionTotal>sessions.length?`${sessions.length} / ${sessionTotal}`:`${sessions.length}`;
  document.getElementById('sb-count').textContent=`${totalLbl} thread${sessions.length===1?'':'s'}`;
  updateDocTitle();
}

async function toggleNotif(){
  if(!('Notification'in window))return toast('Browser notifications unsupported');
  if(!notifOn){const p=await Notification.requestPermission();if(p!=='granted')return toast('Permission denied');notifOn=true;}
  else notifOn=false;
  localStorage.setItem('twig_notif',notifOn?'1':'0');
  document.getElementById('notif-btn').classList.toggle('on',notifOn);
  toast(notifOn?'Background alerts enabled':'Background alerts off');
}
function maybeNotify(list){
  const desktopFocused=!document.hidden&&(typeof document.hasFocus!=='function'||document.hasFocus());
  let topPerm=null,topDone=null;
  for(const s of list){
    const prev=prevStates[s.sid];
    const isWait=s.status==='approval'||s.status==='awaiting_parent';
    const wasWait=!!prevApprovalEdge[s.sid];
    prevApprovalEdge[s.sid]=isWait;
    if(prev==='running'&&s.status!=='running'&&(s.sid!==curSid||document.hidden)&&!s.parent_sid){
      unreadSids.add(s.sid);
    }
    // 0->1 approval edge trigger (8 pending approvals in 1 turn only alert once)
    if(isWait&&!wasWait&&prev){
      if(!(desktopFocused&&s.sid===curSid))topPerm=topPerm||s;
    }else if(prev==='running'&&s.status!=='running'&&!s.parent_sid){
      if(!(desktopFocused&&s.sid===curSid))topDone=topDone||s;
    }
    prevStates[s.sid]=s.status;
  }
  // 3-state priority: permission > finished (internal subagents stay silent)
  if(topPerm){
    playUiTone('attention');
    if(notifOn&&('Notification'in window)&&Notification.permission==='granted'&&document.hidden){
      new Notification('twig - Action needed',{body:topPerm.label});
    }
  }else if(topDone){
    playUiTone('done');
    if(notifOn&&('Notification'in window)&&Notification.permission==='granted'&&document.hidden){
      new Notification('twig - Turn complete',{body:topDone.label});
    }
  }
  syncWakeLock();
  updateDocTitle();
}
let sessionLimit=60,sessionTotal=0,sessionHasMore=false,hiddenEphemeral=0,includeTmpSessions=false,activityFocus=false;
function toggleActivityFocus(force){
  ensureThreadsMode(true);
  activityFocus=typeof force==='boolean'?force:!activityFocus;
  document.getElementById('f-att')?.classList.toggle('active',activityFocus);
  if(activityFocus){
    ['all','act','dif'].forEach(k=>document.getElementById('f-'+k)?.classList.remove('active'));
  }else{
    ['all','active','diff'].forEach(k=>document.getElementById('f-'+k.slice(0,3))?.classList.toggle('active',filter===k));
  }
  const row=document.getElementById('sb-thr-filters');
  if(row&&window.TwigMotion)TwigMotion.syncSegThumb(row);
  lastListSig='';
  renderList();
  toast(activityFocus?'Activity Focus on (showing Needs Attention, Review Queue & Live)':'Activity Focus off');
}
function loadMoreSessions(){
  sessionLimit=Math.min(600,sessionLimit+80);
  lastListSig='';
  loadList();
}
async function loadList(){
  const params=[];
  if(allRepos)params.push('all=1');
  else if(defaultWt)params.push('repo='+encodeURIComponent(defaultWt));
  params.push('limit='+sessionLimit);
  if(includeTmpSessions)params.push('include_tmp=1');
  const d=await api('/api/sessions?'+params.join('&'));
  if(!d.sessions)return;
  if(!defaultWt&&d.default_repo){defaultWt=d.default_repo;syncProjBar();}
  if(!curWt&&defaultWt)curWt=defaultWt;
  sessions=d.sessions;
  sessionTotal=typeof d.total==='number'?d.total:sessions.length;
  sessionHasMore=!!d.has_more;
  hiddenEphemeral=typeof d.hidden_ephemeral==='number'?d.hidden_ephemeral:0;
  maybeNotify(sessions);
  renderList();
  if(!curSid&&!draftNew&&sbMode==='threads'){
    if(sessions.length)openSid(sessions[0].sid);
    else newThread(false);
  }
}

/* Thread Navigation & Timeline */
let savedThreadSid='';
function syncSidebarModeDom(){
  const sb=document.getElementById('sidebar');
  if(sb){
    sb.setAttribute('data-sb-mode',sbMode);
    if(sbMode!=='threads'){
      sbSearchOpen=false;
      sb.classList.remove('search-open');
    }else{
      sb.classList.toggle('search-open',!!sbSearchOpen);
    }
  }
  document.getElementById('m-thr')?.classList.toggle('active',sbMode==='threads');
  document.getElementById('m-bot')?.classList.toggle('active',sbMode==='bots');
  document.getElementById('m-aut')?.classList.toggle('active',sbMode==='auto');
  document.getElementById('sb-search-btn')?.classList.toggle('active',sbMode==='threads'&&!!sbSearchOpen);
  const tf=document.getElementById('sb-thr-filters');
  if(tf)tf.style.display=sbMode==='threads'?'inline-flex':'none';
}
function ensureThreadsMode(restoreStage=false){
  if(sbMode!=='threads'){
    const prev=sbMode;
    const wasBot=prev==='bots'||!!curBotName||!!(detail&&detail.bot_name)||!!(wsTrust&&wsTrust.is_bot_home);
    sbMode='threads';
    lastListSig='';
    if(typeof botCreatorOpen!=='undefined')botCreatorOpen=false;
    syncSidebarModeDom();
    const inp=document.getElementById('inp');
    if(inp)inp.placeholder='Ask anything, @ files, / commands';
    document.querySelector('.composer-dock')?.style.removeProperty('display');
    if(wasBot){
      curBotName='';curBotDetail=null;wsTrust=null;
      curWt=defaultWt;
      if(detail&&detail.bot_name){
        curSid='';
        detail={messages:[],pending:[],todos:[],children:[],usage:{},diff:defaultDiff,branch:defaultBranch,worktree:defaultWt,running:false};
      }
      selModel=localStorage.getItem('twig_model')||'';
      syncComposerPills();renderModelPop();
      syncContextStrip();renderInspector();
      if(restoreStage){
        const targetSid=savedThreadSid;
        savedThreadSid='';
        lastHtml='';
        loadMeta(defaultWt,true);
        loadList().then(()=>{
          if(targetSid&&sessions.some(s=>s.sid===targetSid))openSid(targetSid,false);
          else if(sessions.length)openSid(sessions[0].sid,false);
          else newThread(false);
        });
      }
    }else if(prev==='auto'&&restoreStage){
      syncContextStrip();renderInspector();
      renderList();
      lastHtml='';
      if(curSid)render();
      else if(savedThreadSid&&sessions.some(s=>s.sid===savedThreadSid))openSid(savedThreadSid,false);
      else newThread(false);
    }else{
      renderList();
    }
  }else{
    syncSidebarModeDom();
  }
}
async function jumpToSearchHit(sid){
  const q=searchQ;
  await openSid(sid,false);
  if(!q)return;
  setTimeout(()=>{
    const rows=[...document.querySelectorAll('#tl-inner .u-row,#tl-inner .a-row,#tl-inner .worklog')];
    const hit=rows.find(r=>(r.textContent||'').toLowerCase().includes(q));
    if(hit){stickToBottom=false;hit.scrollIntoView({behavior:'smooth',block:'center'});}
  },40);
}
async function openSid(sid,resetScroll=false,fromPoll=false,keepBotMode=false){
  const changed=sid!==curSid||draftNew;
  if(!fromPoll&&changed)saveCurDraft();
  if(!fromPoll&&!keepBotMode)ensureThreadsMode();
  draftNew=false;newWt=false;
  if(changed){
    forceTail=true;stickToBottom=true;resetArtStore();speedSamples=[];streamTokEvents=[];liveSpdEma=0;streamGenStartMs=0;firstTokMs=0;lastStreamDeltaMs=0;
    if(!fromPoll&&(images.length||reviewNotes.length||pastedSnippets.length)){images.length=0;reviewNotes.length=0;pastedSnippets.length=0;if(typeof renderAttachments==='function')renderAttachments();}
  }
  if(resetScroll){forceTail=true;stickToBottom=true;}
  curSid=sid;
  if(changed&&typeof registerTwigClient==='function')registerTwigClient();
  if(!fromPoll){unreadSids.delete(sid);editingUIdx=-1;}
  if(!fromPoll&&changed)restoreCurDraft();
  if(!fromPoll&&innerWidth<=760)closeMobilePanels();
  const fetched=await api('/api/session/'+sid);
  if(curSid!==sid)return;
  if(fetched&&fetched.error){toast(fetched.error);return;}
  detail=fetched;
  curWt=detail.worktree||curWt||defaultWt;
  if(detail&&detail.bot_name&&typeof refreshActiveBotDetail==='function'){
    if(curBotName!==detail.bot_name||!curBotDetail)refreshActiveBotDetail(detail.bot_name);
  }
  if(!fromPoll&&changed&&detail){
    const hasReply=!detail.running&&Array.isArray(detail.messages)&&detail.messages.some(m=>m.role==='assistant');
    lastOrbStatus=hasReply?'complete':'idle';
    orbPreviewMode='';
  }
  if(!fromPoll&&detail){
    const nextMode=detail.plan?'plan':detail.gate_edits?'review':'auto';
    if(nextMode!==execMode)pickExecMode(nextMode,true);
  }
  ensureRepoFiles();syncWtUi();syncQueueBar();render();renderList();updateDocTitle();
  if(changed&&scOpen&&typeof renderSideChat==='function')renderSideChat();
}
function openParent(){if(detail&&detail.parent_sid)openSid(detail.parent_sid,true);}
function newThread(withWorktree){
  saveCurDraft();
  ensureThreadsMode();
  const useWt=typeof withWorktree==='boolean'?withWorktree:(defWorkspace==='worktree');
  draftNew=true;curSid='';curWt=defaultWt;wsTrust=null;newWt=useWt;lastOrbStatus='idle';orbPreviewMode='';speedSamples=[];streamTokEvents=[];liveSpdEma=0;streamGenStartMs=0;firstTokMs=0;lastStreamDeltaMs=0;
  if(images.length||reviewNotes.length||pastedSnippets.length){images.length=0;reviewNotes.length=0;pastedSnippets.length=0;if(typeof renderAttachments==='function')renderAttachments();}
  execMode=defExecMode;selRole=execMode==='plan'?'plan':'code';syncComposerPills();
  forceTail=true;stickToBottom=true;lastHtml='';resetArtStore();
  detail={messages:[],pending:[],todos:[],children:[],usage:{},diff:defaultDiff,branch:defaultBranch,worktree:defaultWt,running:false};
  restoreCurDraft();
  if(typeof registerTwigClient==='function')registerTwigClient();
  if(innerWidth<=760)closeMobilePanels();
  syncWtUi();syncQueueBar();render();renderList();updateDocTitle();
  document.getElementById('inp').focus();
}
function toggleNewWt(){
  if(curSid){newThread(true);toast('Started isolated worktree thread');return;}
  newWt=!newWt;syncWtUi();
}
function syncWtUi(){
  const b=document.getElementById('wt-toggle'),lbl=document.getElementById('wt-lbl'),inp=document.getElementById('wt-slug');
  const inBot=typeof isBotSessionActive==='function'&&isBotSessionActive();
  b.style.display=inBot?'none':'inline-flex';
  b.classList.toggle('active',!inBot&&!curSid&&newWt);
  lbl.textContent=(!curSid&&newWt)?'New worktree':'Worktree';
  inp.classList.toggle('show',!inBot&&!curSid&&newWt);
}
function syncContextStrip(){
  const inBot=typeof isBotSessionActive==='function'&&isBotSessionActive();
  if(inBot){
    const bn=(typeof activeBotName==='function'&&activeBotName())||'bot';
    const wsCnt=(curBotDetail&&Array.isArray(curBotDetail.workspaces))?curBotDetail.workspaces.length:0;
    document.getElementById('ctx-repo').textContent='@'+bn;
    document.getElementById('ctx-branch').textContent=`${wsCnt} repo${wsCnt===1?'':'s'}`;
    document.getElementById('crumb-proj').textContent='Bots';
    document.getElementById('ctx-strip')?.classList.toggle('in-thread',!!(curSid&&detail&&detail.messages&&detail.messages.length));
    return;
  }
  const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
  const proj=baseName(wt);
  const br=(detail&&detail.branch)||defaultBranch||'main';
  document.getElementById('ctx-repo').textContent=proj;
  document.getElementById('ctx-branch').textContent=br;
  document.getElementById('crumb-proj').textContent=proj;
  document.getElementById('ctx-strip')?.classList.toggle('in-thread',!!(curSid&&detail&&detail.messages&&detail.messages.length));
}
function prefillCmd(p){
  const inp=document.getElementById('inp');
  if(p==='/review --fix')inp.value=p;
  else inp.value=p+inp.value.replace(/^\/goal\s+/,'');
  autoGrow(inp);inp.focus();
}

function summarizeToolCall(name,rawArgs){
  let a={};try{a=typeof rawArgs==='string'?JSON.parse(rawArgs||'{}'):(rawArgs||{});}catch(_){}
  if(name==='read')return['Read',a.path||'file'];
  if(name==='edit')return['Edit',a.path||'file'];
  if(name==='write')return['Write',a.path||'file'];
  if(name==='apply_patch')return['Patch','multi-file patch'];
  if(name==='bash')return['Bash',a.description||a.command||'command'];
  if(name==='grep')return['Search',`${a.pattern||''} ${a.path||''}`.trim()];
  if(name==='glob')return['Glob',a.pattern||'*'];
  if(name==='subagent')return[`Subagent (${a.role||'scout'})`,a.task||'task'];
  if(name==='skill')return['Skill',a.name||a.query||'catalog'];
  if(name==='artifact')return['Artifact',`${a.action||'save'} ${a.title||a.id||'artifact'}`];
  if(name==='dap')return['DAP Debug',`${a.action||'status'} ${a.program||a.expression||a.session_id||''}`.trim()];
  if(name==='web_fetch')return['Fetch',a.url||'url'];
  if(name==='web_search')return['Web Search',a.query||'query'];
  if(name==='memory')return['Memory',`${a.action||'search'} ${a.query||a.content||a.id||''}`.trim()];
  if(name==='bot')return['Bot Desk',`${a.action||'status'} ${a.title||a.fact||a.id||''}`.trim()];
  if(name==='ask_user')return['Ask User',(a.questions&&a.questions[0]&&a.questions[0].question)||a.question||'decision'];
  if(name==='todo')return['Plan',`${(a.items||[]).length} step(s)`];
  return[name,JSON.stringify(a).slice(0,80)];
}
function groupTimeline(msgs,snaps){
  const toolOut={};
  for(const m of msgs){if(m.role==='tool'&&m.tool_call_id)toolOut[m.tool_call_id]=typeof m.content==='string'?m.content:JSON.stringify(m.content);}
  const items=[];let curWork=null,uCounter=0;userTurnTexts=[];
  const flushWork=()=>{if(curWork&&curWork.calls.length)items.push(curWork);curWork=null;};
  for(let i=0;i<msgs.length;i++){
    const m=msgs[i];
    if(m.role==='system'||m.role==='tool')continue;
    if(m.role==='user'){
      let txt='',uImgs=[];
      if(typeof m.content==='string')txt=m.content;
      else if(Array.isArray(m.content)){
        txt=m.content.filter(x=>x.type==='text'||typeof x.text==='string').map(x=>x.text||'').join('\n');
        uImgs=m.content.filter(x=>x.type==='image_url'&&x.image_url?.url).map(x=>x.image_url.url);
      }else txt=JSON.stringify(m.content);
      const isSynth=!!m.synthetic||txt.startsWith('[Visual output from `')||txt.startsWith('<live-steering>')||txt.startsWith('Stop hook blocked completion')||txt.startsWith('Replay disagrees with the recorded oracle');
      if(isSynth){
        if(txt.startsWith('[harness] loaded your edited transcript.json')||txt.startsWith('[harness] edited transcript.json was rejected')){
          flushWork();
          items.push({kind:'ctx_edited',txt:txt.replace(/^\[harness\]\s*/,'')});
          continue;
        }
        if(uImgs.length){
          if(!curWork)curWork={kind:'work',id:`wl-${i}`,uIdx:Math.max(0,uCounter-1),calls:[]};
          curWork.calls.push({id:`img-${i}`,fn:'mcp',verb:'Screenshot',arg:`${uImgs.length} image(s)`,out:txt,imgs:uImgs});
        }
        continue;
      }
      flushWork();
      const uIdx=uCounter++;
      userTurnTexts.push(txt);
      items.push({kind:'user',uIdx,txt,imgs:uImgs,hasSnap:!!(snaps&&snaps[uIdx])});
      continue;
    }
    if(m.role==='assistant'){
      const calls=Array.isArray(m.tool_calls)?m.tool_calls:[];
      const txt=typeof m.content==='string'?m.content.trim():'';
      const curU=Math.max(0,uCounter-1);
      const turnArts=[];
      if(calls.length){
        if(!curWork)curWork={kind:'work',id:`wl-${i}`,uIdx:curU,calls:[]};
        for(const c of calls){
          const cid=c.id||`c-${i}`;
          const fn=(c.function&&c.function.name)||'tool';
          const[verb,arg]=summarizeToolCall(fn,c.function&&c.function.arguments);
          const out=toolOut[cid]||'';
          curWork.calls.push({id:cid,fn,verb,arg,out});
          if(fn==='artifact'&&out.startsWith('{')){
            try{const pa=JSON.parse(out);if(pa.id&&pa.version&&pa.title)turnArts.push(pa);}catch(_){}
          }
        }
      }
      if(turnArts.length){
        flushWork();
        for(const a of turnArts)items.push({kind:'artifact_card',uIdx:curU,art:a});
      }
      if(txt){flushWork();items.push({kind:'assistant',uIdx:curU,txt});}
    }
  }
  flushWork();
  return items;
}
function toggleWorklog(id){
  openLogs[id]=!openLogs[id];
  document.getElementById(id)?.classList.toggle('open',!!openLogs[id]);
  document.getElementById('btn-'+id)?.classList.toggle('open',!!openLogs[id]);
}
function toggleToolItem(id){openTools[id]=!openTools[id];document.getElementById(id)?.classList.toggle('open',!!openTools[id]);}

function renderHero(){
  if(typeof isBotSessionActive==='function'&&isBotSessionActive()&&typeof renderBotHero==='function')return renderBotHero();
  return `<div class="hero" onmousemove="onOrbPointerMove(event)" onmouseleave="onOrbPointerLeave()">
    <div class="hero-orb-wrap">
      <canvas class="hero-orb-cv" id="hero-orb-cv" width="104" height="104" onclick="cycleOrbPreviewMode(event)"></canvas>
    </div>
    <h1 class="hero-title">What are we building?</h1>
  </div>`;
}
function setQuickPrompt(t){const inp=document.getElementById('inp');inp.value=t;autoGrow(inp);inp.focus();}

const linStartMs={};
let fabricMapOpen=false;
function toggleFabricMap(){fabricMapOpen=!fabricMapOpen;renderInspector();}
function renderFabricMap(linItems,proj,br){
  const slot=document.getElementById('fabric-map-slot');
  if(!slot)return;
  if(!linItems.length){slot.innerHTML='';return;}
  const shown=linItems.slice(0,8);
  const miniStep=shown.length===1?0:18/(shown.length-1);
  const miniPaths=shown.map((it,i)=>{
    const ny=shown.length===1?14:(5+i*miniStep);
    const isWait=it.status==='approval'||it.status==='awaiting_parent';
    const col=it.status==='running'?'#38bdf8':isWait?'var(--warn)':'var(--ok)';
    return `<path d="M 10 14 C 24 14, 28 ${ny.toFixed(1)}, 44 ${ny.toFixed(1)}" fill="none" stroke="var(--fg-muted)" stroke-width="1" stroke-dasharray="2 1.8"/><circle cx="44" cy="${ny.toFixed(1)}" r="2.2" fill="${col}"/>`;
  }).join('');
  const h=Math.max(58,shown.length*26+14);
  const midY=Math.round(h/2);
  const fullNodes=shown.map((it,i)=>{
    const ny=shown.length===1?midY:Math.round(13+i*((h-26)/(shown.length-1)));
    const isWait=it.status==='approval'||it.status==='awaiting_parent';
    const col=it.status==='running'?'#38bdf8':isWait?'var(--warn)':it.kind==='parent'?'var(--fg-muted)':'var(--ok)';
    const routeCol=it.status==='running'?'#38bdf8':'var(--border-hi)';
    const tag=String(it.role||it.kind||'node').slice(0,6).toUpperCase();
    const rawLbl=String(it.title||it.sid||'').replace(/\s+/g,' ').trim();
    const lbl=rawLbl.length>15?rawLbl.slice(0,14)+'…':rawLbl;
    return `<path d="M 32 ${midY} C 76 ${midY}, 80 ${ny}, 122 ${ny}" fill="none" stroke="${routeCol}" stroke-width="1.25" stroke-dasharray="3.2 2.4"/>
      <g class="fmap-node" data-sid="${esc(it.sid)}" onclick="event.stopPropagation();openSid(this.dataset.sid)">
        <title>${esc(`${it.role||'subagent'} (${it.status}) - ${rawLbl}`)}</title>
        <circle cx="126" cy="${ny}" r="3.6" fill="${col}"/>
        <text x="135" y="${ny+3.5}" font-family="var(--font-mono)" font-size="9.5" fill="var(--fg-dim)">[${esc(tag)}] ${esc(lbl)}</text>
      </g>`;
  }).join('');
  const rootLbl=String(br||proj||'root').slice(0,8);
  slot.innerHTML=`<div class="fabric-map-card">
    <div class="fabric-pocket-hdr" onclick="toggleFabricMap()" title="Click to ${fabricMapOpen?'fold':'unfold'} swarm &amp; lineage route map">
      <div class="fabric-pocket-meta">
        <div class="fabric-pocket-ttl">${esc(proj||'Workspace')} topology</div>
        <div class="fabric-pocket-sub">Swarm map - 1 : ${linItems.length+1} - ${fabricMapOpen?'click to fold':'click map to unfold'}</div>
      </div>
      <svg class="fabric-mini-svg" viewBox="0 0 54 28" aria-hidden="true">
        <circle cx="10" cy="14" r="3" fill="none" stroke="var(--fg)" stroke-width="1.3"/>
        ${miniPaths}
      </svg>
    </div>
    <div class="fabric-unfold-wrap ${fabricMapOpen?'open':''}">
      <div class="fabric-unfold-inner">
        <div class="fabric-canvas-box">
          <svg class="fabric-canvas-svg" viewBox="0 0 244 ${h}">
            <circle cx="26" cy="${midY}" r="5.2" fill="var(--card)" stroke="var(--fg)" stroke-width="1.4"/>
            <circle cx="26" cy="${midY}" r="1.8" fill="var(--fg)"/>
            <text x="6" y="${Math.min(h-3,midY+15)}" font-family="var(--font-mono)" font-size="9" fill="var(--fg-muted)">${esc(rootLbl)}</text>
            ${fullNodes}
          </svg>
          <div class="fabric-legend">
            <span><i class="fmap-dot root"></i>root</span>
            <span><i class="fmap-dot run"></i>active</span>
            <span><i class="fmap-dot ok"></i>settled</span>
            <span style="margin-left:auto">--- route</span>
          </div>
        </div>
      </div>
    </div>
  </div>`;
}
function lineageGlyphSvg(model,role,kind){
  const m=String(model||'').toLowerCase(),r=String(role||'').toLowerCase();
  if(kind==='parent')return`<svg viewBox="0 0 24 24" stroke="var(--fg-dim)" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 14 4 9 9 4"/><path d="M20 20v-7a4 4 0 0 0-4-4H4"/></svg>`;
  if(/claude|sonnet|opus|haiku|anthropic/.test(m))return`<svg viewBox="0 0 24 24" stroke="#d97757" stroke-width="2" stroke-linecap="round"><line x1="12" y1="3" x2="12" y2="21"/><line x1="3" y1="12" x2="21" y2="12"/><line x1="5.6" y1="5.6" x2="18.4" y2="18.4"/><line x1="18.4" y1="5.6" x2="5.6" y2="18.4"/><circle cx="12" cy="12" r="2.2" fill="#d97757" stroke="none"/></svg>`;
  if(/gpt|o1|o3|o4|codex|openai/.test(m))return`<svg viewBox="0 0 24 24" stroke="var(--fg-dim)" stroke-width="1.65" fill="none"><polygon points="12 2.5 20.2 7.2 20.2 16.8 12 21.5 3.8 16.8 3.8 7.2"/><circle cx="12" cy="12" r="3.4"/></svg>`;
  if(/gemini|google/.test(m))return`<svg viewBox="0 0 24 24" fill="none"><path d="M12 2.5C12.7 8.2 15.8 11.3 21.5 12C15.8 12.7 12.7 15.8 12 21.5C11.3 15.8 8.2 12.7 2.5 12C8.2 11.3 11.3 8.2 12 2.5Z" stroke="#60a5fa" stroke-width="1.75" stroke-linejoin="round"/></svg>`;
  if(/llama|meta/.test(m))return`<svg viewBox="0 0 24 24" stroke="#38bdf8" stroke-width="1.85" fill="none" stroke-linecap="round"><path d="M18.2 8.2c-2 0-3.7 1.8-6.2 5.6-2.5-3.8-4.2-5.6-6.2-5.6C3.6 8.2 2 10 2 12.3s1.6 4 3.8 4c2 0 3.8-1.8 6.2-5.5 2.4 3.7 4.2 5.5 6.2 5.5 2.2 0 3.8-1.7 3.8-4s-1.6-4.1-3.8-4.1Z"/></svg>`;
  if(r==='reviewer')return`<svg viewBox="0 0 24 24" stroke="#a78bfa" stroke-width="1.75" fill="none"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`;
  if(kind==='fork')return`<svg viewBox="0 0 24 24" stroke="var(--fg-dim)" stroke-width="1.75" fill="none"><circle cx="12" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9v1a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V9M12 12v3"/></svg>`;
  return`<svg viewBox="0 0 24 24" stroke="#34d399" stroke-width="1.75" fill="none"><circle cx="12" cy="12" r="8.5"/><polygon points="15.5 8.5 13.4 13.4 8.5 15.5 10.6 10.6 15.5 8.5"/></svg>`;
}
async function stopSubagent(sid){
  if(!sid)return;
  const r=await api('/api/cancel',{method:'POST',body:JSON.stringify({sid})});
  toast(r.stopped?'Stopped subagent':'Subagent already settled');
  loadList();if(curSid)openSid(curSid,false,true);
}
function renderInspector(){
  const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
  const proj=baseName(wt);
  const br=(detail&&detail.branch)||defaultBranch||'main';
  const inBot=typeof isBotSessionActive==='function'&&isBotSessionActive();
  const botGrp=document.getElementById('bot-desk-grp'),repoGrp=document.getElementById('insp-repo-grp'),gitGrp=document.getElementById('insp-git-grp');
  if(botGrp)botGrp.style.display=inBot?'flex':'none';
  if(repoGrp)repoGrp.style.display=inBot?'none':'flex';
  if(gitGrp)gitGrp.style.display=inBot?'none':'flex';
  if(inBot&&typeof renderBotDeskInspector==='function')renderBotDeskInspector();
  document.getElementById('env-proj').textContent=proj;
  document.getElementById('env-wt').textContent=wt||'—';
  const isoInfo=wsTrust&&wsTrust.isolation;
  const isoSlot=document.getElementById('env-iso-slot');
  if(isoSlot)isoSlot.innerHTML=isoInfo?`<span class="iso-pill ${isoInfo.os_sandboxed?'sandbox':isoInfo.tier==='worktree_only'?'worktree':'host'}" title="${esc(isoInfo.detail||isoInfo.label)}">${esc(isoInfo.os_sandboxed?'SANDBOX':isoInfo.tier==='worktree_only'?'WORKTREE':'HOST')}</span>`:'';
  const npWarn=document.getElementById('env-nonproj-warn');
  if(npWarn){
    const showWarn=!!(wsTrust&&wsTrust.is_project===false);
    npWarn.style.display=showWarn?'flex':'none';
    if(showWarn){
      const reason=wsTrust.warning_reason==='home_directory'?'Home dir':'Non-repo';
      npWarn.title=`Not a project folder (${wsTrust.warning_reason||'no project root'}) - Repo Map is paused until you select a project`;
      npWarn.innerHTML=`<span>${esc(reason)}</span><span style="color:var(--fg-muted);font-size:11px">Pick project ↗</span>`;
    }
  }
  const pRow=document.getElementById('env-proj-row');if(pRow)pRow.title=(wt||'')+(isoInfo?` [${isoInfo.label}]`:'');
  document.getElementById('env-branch').textContent=br;
  document.getElementById('open-ed').href=ideUri(wt,'');
  const wtLbl=document.getElementById('insp-wt-lbl');
  if(wtLbl){
    const inIsoWt=!!(wt&&defaultWt&&wt!==defaultWt);
    wtLbl.textContent=inIsoWt?`Worktree (${baseName(wt)})`:'Setup Worktree';
  }

  const pr=detail&&detail.pr;
  const prSlot=document.getElementById('env-pr-slot');
  if(pr&&pr.url&&/^https?:\/\//i.test(String(pr.url))){
    const num=pr.number||String(pr.url).split('/').pop()||'PR';
    prSlot.innerHTML=`<a class="pr-badge" href="${esc(pr.url)}" onclick="event.stopPropagation()" target="_blank" rel="noopener noreferrer">PR #${esc(num)} ↗</a>`;
  }else prSlot.innerHTML='';

  const files=parseDiffFiles((detail&&detail.diff)||'');
  const totA=files.reduce((s,f)=>s+f.ins,0),totD=files.reduce((s,f)=>s+f.del,0);
  const rk=(files.length&&detail&&detail.diff_risk)||null;
  const rkHtml=rk?`<span class="risk-pip ${esc(rk.tier)}" title="${esc(`Risk: ${String(rk.tier||'').toUpperCase()} (${rk.required_approvals||0} approval${rk.required_approvals===1?'':'s'})${rk.reasons&&rk.reasons.length?' - '+rk.reasons.join(', '):''}`)}">${rk.tier==='high'?'HIGH':rk.tier==='low'?'LOW':'MED'}</span> `:'';
  document.getElementById('env-diff-stat').innerHTML=files.length?`${rkHtml}<span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span>`:`<span class="c-zero">+0  -0</span>`;
  document.getElementById('top-diff-stat').innerHTML=files.length?`<span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span>`:'';
  document.getElementById('diff-toggle-btn')?.classList.toggle('has-diff',files.length>0);
  document.getElementById('env-commit-btn')?.classList.toggle('muted',files.length===0);
  document.querySelector('.ctx-right')?.classList.toggle('has-diff',files.length>0);

  renderTaskProgress();

  const kids=(detail&&detail.children)||[];
  const linMap=new Map();
  if(detail&&detail.parent_sid){
    const ps=sessions.find(x=>x.sid===detail.parent_sid);
    linMap.set(detail.parent_sid,{sid:detail.parent_sid,title:(ps&&ps.label)||'Parent thread',kind:'parent',role:'parent',model:(ps&&ps.model)||'',status:(ps&&ps.status)||'settled',tools:0,age:(ps&&ps.age)||''});
  }
  for(const k of kids){
    if(!k||!k.sid)continue;
    const s=sessions.find(x=>x.sid===k.sid);
    const st=(s&&s.status)||(k.running?'running':'settled');
    if(st==='running'&&!linStartMs[k.sid])linStartMs[k.sid]=Date.now();
    linMap.set(k.sid,{sid:k.sid,title:k.task||(s&&s.label)||k.sid,kind:'subagent',role:k.role||(s&&s.role)||'subagent',model:k.model||(s&&s.model)||(detail&&detail.model)||activeModel,status:st,tools:k.tool_count||0,age:(s&&s.age)||''});
  }
  for(const s of sessions){
    if(curSid&&s.parent_sid===curSid&&!linMap.has(s.sid)){
      if(s.status==='running'&&!linStartMs[s.sid])linStartMs[s.sid]=Date.now();
      linMap.set(s.sid,{sid:s.sid,title:s.label||s.sid,kind:s.role?'subagent':'fork',role:s.role||'fork',model:s.model||activeModel,status:s.status||'settled',tools:0,age:s.age||''});
    }
  }
  const linItems=[...linMap.values()];
  const runN=linItems.filter(x=>x.status==='running').length;
  const waitN=linItems.filter(x=>x.status==='approval'||x.status==='awaiting_parent').length;
  const runLbl=document.getElementById('lineage-run-lbl');
  if(runLbl)runLbl.textContent=waitN?` - ${waitN} waiting`:runN?` - ${runN} running`:linItems.length?` (${linItems.length})`:'';
  const subCard=document.getElementById('sub-card'),subList=document.getElementById('sub-list');
  if(subCard)subCard.style.display=linItems.length?'flex':'none';
  renderFabricMap(linItems,proj,br);
  if(subList){
    subList.innerHTML=linItems.map((it,idx)=>{
      const isWait=it.status==='approval'||it.status==='awaiting_parent';
      const pipCls=it.status==='running'?'run':isWait?'wait':'done';
      const isLast=idx===linItems.length-1;
      const dotCol=it.status==='running'?'#38bdf8':isWait?'var(--warn)':it.kind==='parent'?'var(--fg-muted)':'var(--ok)';
      const railSvg=it.kind==='parent'
        ?`<svg viewBox="0 0 20 33" aria-hidden="true"><line x1="6" y1="16" x2="6" y2="33" stroke="var(--border-hi)" stroke-width="1.3" stroke-dasharray="2.2 2"/><circle cx="6" cy="14" r="3.4" fill="var(--card)" stroke="${dotCol}" stroke-width="1.5"/></svg>`
        :`<svg viewBox="0 0 20 33" aria-hidden="true"><line x1="6" y1="0" x2="6" y2="${isLast?14:33}" stroke="var(--border-hi)" stroke-width="1.3"/><path d="M 6 9 Q 6 17 13 17 L 16 17" fill="none" stroke="var(--border-hi)" stroke-width="1.3"/><circle cx="16" cy="17" r="3.2" fill="${dotCol}"/></svg>`;
      const sec=it.status==='running'?`${Math.max(1,Math.floor((Date.now()-(linStartMs[it.sid]||Date.now()))/1000))}s`:isWait?'input':it.tools?`${it.tools}t`:shortAge(it.age);
      const actBtn=it.status==='running'?`<button class="lin-act-btn" data-sid="${esc(it.sid)}" onclick="event.stopPropagation();stopSubagent(this.dataset.sid)">Stop</button>`:it.kind==='subagent'?`<button class="lin-act-btn" data-sid="${esc(it.sid)}" onclick="event.stopPropagation();previewSubagentPatch(this.dataset.sid)" title="Check 3-way merge &amp; preview subagent patch">Diff</button><button class="lin-act-btn" data-sid="${esc(it.sid)}" onclick="event.stopPropagation();applySubagentPatch(this.dataset.sid)" title="Atomically 3-way apply subagent patch">Apply</button>`:'';
      const handoffTip=`${it.role}${it.slice?' @ '+it.slice:''} (${it.model||'default'} | ${it.status}) - ${it.title}`;
      return `<div class="lin-row metro" data-sid="${esc(it.sid)}" onclick="openSid(this.dataset.sid)" title="${esc(handoffTip)}">
        <span class="lin-rail">${railSvg}</span>
        <span class="lin-glyph">${lineageGlyphSvg(it.model,it.role,it.kind)}<span class="lin-pip ${pipCls}"></span></span>
        <span class="lin-ttl">${esc(it.title)}</span>
        <span class="lin-meta">${actBtn}<span class="${it.status==='running'?'lin-live-sec':''}" ${it.status==='running'?`data-start="${linStartMs[it.sid]||Date.now()}"`:''}>${esc(sec)}</span></span>
      </div>`;
    }).join('');
  }
  renderPinStrip();

  const u=(detail&&detail.usage)||{};
  const inp=u.input_tokens||0,out=u.output_tokens||0,cached=u.cached_input_tokens||0;
  const pct=inp>0?Math.min(100,Math.round((cached*100)/inp)):0;
  const fmtK=n=>n>=1000?(n/1000).toFixed(1)+'k':String(n);
  const swapWarn=u.model_mismatches>0?` <span class="risk-pip high" title="${esc('Upstream proxy returned unexpected model: '+(u.last_response_model||'unknown'))}">SWAP</span>`:'';
  const vrTag=u.last_relay_receipt?` <span class="risk-pip low" title="${esc('VeriRelay receipt: '+u.last_relay_receipt)}">VR</span>`:'';
  document.getElementById('usage-kv').innerHTML=`${esc(`${fmtK(inp)} in / ${fmtK(out)} out / cache ${pct}%`)}${swapWarn}${vrTag}`;
  document.getElementById('cache-bar').style.width=pct+'%';

  const ctxM=computeCtxMetrics();
  const ctxPct=ctxM.overCapacity?100:Math.min(100,Math.round(ctxM.usedPct));
  const ctxBar=document.getElementById('ctx-bar');
  const pctLbl=typeof fmtPctCell==='function'?fmtPctCell(ctxM.usedTok,ctxM.usedPct):`${ctxM.usedPct.toFixed(1)}%`;
  document.getElementById('ctx-kv').textContent=`${fmtTok1(ctxM.usedTok)} / ${fmtTok1(ctxM.winTok)} (${pctLbl})`;
  ctxBar.style.width=ctxPct+'%';
  ctxBar.style.background=(ctxM.overCapacity||ctxM.usedPct>=90)?'var(--err)':ctxM.usedPct>75?'var(--warn)':'var(--ok)';
  syncCtxRing(ctxM.usedPct);
}

function renderPinStrip(){
  const el=document.getElementById('pin-strip');if(!el)return;
  const pins=(detail&&Array.isArray(detail.pinned_files))?detail.pinned_files:[];
  el.classList.toggle('show',pins.length>0);
  if(!pins.length){el.innerHTML='';return;}
  el.innerHTML=`<span style="font:500 10.5px/1 var(--font-mono);color:var(--fg-muted);padding-right:2px">PINNED</span>`+
    pins.map(p=>{
      const base=String(p).split('/').pop()||p;
      return `<span class="pin-pill" title="${esc(p)}"><button type="button" class="pin-pill-btn" data-p="${esc(p)}" onclick="previewPinnedFile(this.dataset.p)">${esc(base)}</button><button type="button" class="pin-x" data-p="${esc(p)}" onclick="unpinFocusFile(this.dataset.p)" title="Unpin ${esc(p)}">×</button></span>`;
    }).join('')+
    `<button type="button" class="pin-add" onclick="prefillCmd('/pin ')" title="Pin another focus file (+1..6)">+ Pin</button>`;
}
async function previewPinnedFile(relPath){
  const wt=curWt||defaultWt||'';
  const r=await api(`/api/file?wt=${encodeURIComponent(wt)}&path=${encodeURIComponent(relPath)}`);
  if(r.error)return toast(r.error);
  await openInputModal({title:`Pinned: ${relPath}`,sub:`${r.lines||0} lines in focus perimeter`,pre:(r.content||'').slice(0,24000),wide:true,confirmOnly:true,okText:'Close'});
}
async function unpinFocusFile(relPath){
  if(!curSid)return;
  const r=await api('/api/send',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,prompt:`/unpin ${relPath}`,role:selRole})});
  if(r.error)return toast(r.error);
  toast(`Unpinned ${relPath}`);
  setTimeout(()=>openSid(curSid,false,true,sbMode==='bots'),180);
}

function fmtDurShort(ms){
  const s=Math.max(0,ms||0)/1000;
  if(s<60)return s.toFixed(1)+'s';
  const m=Math.floor(s/60),rem=Math.round(s%60);
  return `${m}m ${rem}s`;
}
function fmtClock(ms){
  const tot=Math.max(0,Math.round((ms||0)/1000));
  return `${Math.floor(tot/60)}:${String(tot%60).padStart(2,'0')}`;
}

function syncJumpPill(){
  const pill=document.getElementById('jump-latest');if(!pill)return;
  const show=sbMode!=='auto'&&!stickToBottom&&!!(detail&&((detail.messages&&detail.messages.length)||detail.running));
  pill.classList.toggle('show',show);
  const live=!!(detail&&detail.running);
  pill.classList.toggle('live',live);
  pill.textContent=live?'↓ Live output / Jump to latest':'↓ Jump to bottom';
}
function jumpToBottom(){
  const pane=document.getElementById('pane');
  if(typeof manualScrollHoldUntil!=='undefined')manualScrollHoldUntil=0;
  stickToBottom=true;progScroll=true;
  pane.scrollTo({top:pane.scrollHeight,behavior:'smooth'});
  setTimeout(()=>{progScroll=false;syncJumpPill();},260);
}

function syncActionBtn(){
  const actBtn=document.getElementById('act-btn'),actIco=document.getElementById('act-ico'),stopPill=document.getElementById('stop-pill-btn');
  const running=!!(detail&&detail.running);
  const rawInp=!!(document.getElementById('inp')?.value.trim());
  document.getElementById('comp-card')?.classList.toggle('has-draft',rawInp);
  const hasTxt=rawInp||images.length>0||pastedSnippets.length>0||reviewNotes.length>0;
  actBtn.classList.remove('stop','steer','idle-dim');
  stopPill.classList.toggle('show',running&&hasTxt);
  if(running&&hasTxt){
    actBtn.classList.add('steer');actBtn.title='Steer active turn live (Enter)';
    actIco.innerHTML='<svg viewBox="0 0 24 24"><path d="M9 10l-5 5 5 5"/><path d="M20 4v7a4 4 0 0 1-4 4H4"/></svg>';
  }else if(running){
    actBtn.classList.add('stop');actBtn.title='Stop active turn';
    actIco.innerHTML='<svg viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none"/></svg>';
  }else{
    if(!hasTxt)actBtn.classList.add('idle-dim');
    actBtn.title='Send (Enter)';
    actIco.innerHTML='<svg viewBox="0 0 24 24"><path d="M12 19V5M5 12l7-7 7 7"/></svg>';
  }
}

function toggleInspectorPin(){inspPinned=!inspPinned;applyLayoutPrefs();toast(inspPinned?'Pinned Overview panel open':'Unpinned Overview panel');}
let suggestFlightKey='',suggestTm=0,streamDeferredBySel=false;
function hasLiveSelection(el){
  if(!el||typeof window.getSelection!=='function')return false;
  const s=window.getSelection();
  if(!s||s.isCollapsed||!s.rangeCount)return false;
  return el.contains(s.anchorNode)||el.contains(s.focusNode);
}
document.addEventListener('selectionchange',()=>{
  if(streamDeferredBySel){
    const s=window.getSelection?.();
    if(!s||s.isCollapsed){streamDeferredBySel=false;render();}
  }
});
function scheduleNextPromptSuggestion(){
  if(!curSid||!detail||detail.running||(detail.pending&&detail.pending.length))return;
  const msgLen=(detail.messages||[]).length;
  if(msgLen<2)return;
  const cached=aiSuggestedGhost[curSid];
  if(cached&&cached.msgLen===msgLen)return;
  const key=`${curSid}:${msgLen}`;
  if(suggestFlightKey===key)return;
  clearTimeout(suggestTm);
  suggestTm=setTimeout(async()=>{
    if(!curSid||!detail||detail.running||`${curSid}:${(detail.messages||[]).length}`!==key)return;
    suggestFlightKey=key;
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt||defaultWt,method:'session.suggest',params:{}})});
    if(r&&typeof r.suggestion==='string'){
      aiSuggestedGhost[curSid]={msgLen,text:r.suggestion.trim()};
      syncTabGhost();
    }
  },420);
}
function computeTabGhost(){
  if(!detail||detail.running||(detail.pending&&detail.pending.length))return '';
  const inp=document.getElementById('inp');if(inp&&inp.value.trim())return '';
  const msgLen=(detail.messages||[]).length;
  const aiG=curSid&&aiSuggestedGhost[curSid]&&aiSuggestedGhost[curSid].msgLen===msgLen?aiSuggestedGhost[curSid].text:'';
  if(aiG)return aiG;
  const diffFiles=parseDiffFiles(detail.diff||'');
  const arts=detail.artifacts||[];
  const lastPlan=arts.slice().reverse().find(a=>a.kind==='plan');
  if(lastPlan&&!lastPlan.approved_version)return 'Execute the plan step by step and verify with tests.';
  if(diffFiles.length>=2)return '/walkthrough';
  if(diffFiles.length===1)return '/review --fix';
  return '';
}
function syncTabGhost(){
  const row=document.getElementById('tab-ghost-row'),txt=document.getElementById('tab-ghost-txt');
  if(!row||!txt)return;
  const g=computeTabGhost();
  row.style.display=g?'flex':'none';
  if(g){
    txt.textContent=`Suggested next: ${g}`;
    row.onclick=()=>{const inp=document.getElementById('inp');if(inp){inp.value=g;autoGrow(inp);syncActionBtn();syncTabGhost();inp.focus();}};
  }
  if(!g)scheduleNextPromptSuggestion();
}
function stepReplyVersion(uIdx,delta){
  if(!curSid)return;
  const prevs=(replyVersions[curSid]&&replyVersions[curSid][uIdx])||[];
  const total=prevs.length+1;
  if(total<=1)return;
  const k=`${curSid}:${uIdx}`;
  const cur=typeof replyVerChoice[k]==='number'?replyVerChoice[k]:(total-1);
  replyVerChoice[k]=Math.max(0,Math.min(total-1,cur+delta));
  lastHtml='';lastSettledHtml='';render();
}
function toggleThinkBox(k){openThinks[k]=!openThinks[k];lastHtml='';render();}
async function translateThink(k){
  const raw=thinkTexts[k]||'';
  if(!curSid||!raw)return;
  toast('Translating reasoning block…');
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.btw',params:{question:`Translate the following model reasoning concisely into natural Chinese (or English if already Chinese), preserving technical identifiers:\n\n${raw.slice(0,4000)}`}})});
  if(r.error)return toast(r.error);
  translatedThinks[k]=r.answer||'';openThinks[k]=true;lastHtml='';render();
}
function renderThinkCard(key,raw,rtok,live=false){
  if(!raw||!raw.trim())return '';
  thinkTexts[key]=raw;
  const isOpen=live||!!openThinks[key];
  const shown=translatedThinks[key]?`${raw.trim()}\n\n--- Translation ---\n${translatedThinks[key]}`:raw.trim();
  const badge=rtok?`${rtok} tok`:'';
  return `<div class="think-box ${isOpen?'open':''}">
    <button class="think-hdr" data-tk="${esc(key)}" onclick="toggleThinkBox(this.dataset.tk)">
      <span>${live?'Thinking…':'Thought process'}${badge?` <span style="opacity:.65">(${esc(badge)})</span>`:''}</span>
      ${!live?`<span class="meta-lnk" data-tk="${esc(key)}" onclick="event.stopPropagation();translateThink(this.dataset.tk)">Translate</span>`:''}
      <span class="wl-chev" style="${isOpen?'transform:rotate(90deg)':''}">${svgIco('chev')}</span>
    </button>
    <div class="think-collapse"><div class="think-collapse-in"><div class="think-body">${esc(shown)}</div></div></div>
  </div>`;
}
function toggleAskOpt(aid,qi,oi,multi){
  const k=`${aid}:${qi}`;
  const cur=new Set(askSelections[k]||[]);
  if(multi){if(cur.has(oi))cur.delete(oi);else cur.add(oi);}
  else{cur.clear();cur.add(oi);}
  askSelections[k]=[...cur];
  lastHtml='';render();
}
async function submitAskUser(aid){
  const pend=(detail&&detail.pending||[]).find(p=>p.id===aid);if(!pend)return;
  const qs=(pend.args&&Array.isArray(pend.args.questions))?pend.args.questions:[];
  const custom=(document.getElementById('ap-note-'+aid)?.value||'').trim();
  const lines=[];
  qs.forEach((q,qi)=>{
    const picked=(askSelections[`${aid}:${qi}`]||[]).map(oi=>q.options[oi]).filter(Boolean);
    if(picked.length)lines.push(`${q.question} -> ${picked.join(', ')}`);
  });
  if(custom)lines.push(`Additional note: ${custom}`);
  if(!lines.length)return toast('Select an option or type an answer first');
  const note=lines.join('\n');
  const wasSingle=(detail&&detail.pending&&detail.pending.length===1);
  const r=await api('/api/approve',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,id:aid,allow:true,remember:false,note})});
  if(r.error)return toast(r.error);
  toast('Submitted answer');
  if(r.resumed_live){
    if(detail)detail.pending=(detail.pending||[]).filter(p=>p.id!==aid);
    if(curSid)liveOrbPhase[curSid]='waiting-model';
    lastHtml='';render();ensureOrbLoop();return;
  }
  await openSid(curSid);
  if(wasSingle)sendPrompt('Continue using my answer above.');
}
async function handoffPlanToCleanThread(artId,title,ver){
  await newThread(false);
  const inp=document.getElementById('inp');
  inp.value=`Read the approved plan via \`artifact(action="read", id="${artId}")\` (${title} v${ver}) and execute it step by step in this clean context window, verifying with tests.`;
  autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();
  toast('⑂ Opened clean thread pre-loaded with plan handoff');
}

function renderUserBubbleHtml(rawTxt,imgRow){
  let rest=String(rawTxt||'');
  const chips=[];
  rest=rest.replace(/<pasted_text(?:\s+[^>]*)?\s+summary="([^"]*)"[^>]*>([\s\S]*?)<\/pasted_text>/g,(_,sum,body)=>{
    chips.push({lbl:sum||'Pasted snippet',body:body.trim()});
    return '';
  });
  rest=rest.replace(/<terminal_context(?:\s+cwd="([^"]*)")?[^>]*>([\s\S]*?)<\/terminal_context>/g,(_,cwd,body)=>{
    chips.push({lbl:cwd?`@terminal (${baseName(cwd)})`:'@terminal output',body:body.trim()});
    return '';
  });
  rest=rest.replace(/<twig_context>([\s\S]*?)<\/twig_context>/g,(_,inner)=>{
    let n=0;
    inner.replace(/<context\s+([^>]*)>([\s\S]*?)<\/context>/g,(__,attrs,cBody)=>{
      n++;
      const pm=attrs.match(/path="([^"]*)"/),lm=attrs.match(/line="([^"]*)"/);
      const loc=(pm?pm[1]:'review')+(lm&&lm[1]?':'+lm[1]:'');
      chips.push({lbl:`Review: ${loc}`,body:cBody.trim()});
    });
    if(!n&&inner.trim())chips.push({lbl:'Attached context',body:inner.trim()});
    return '';
  });
  rest=rest.replace(/<context\s+source="([^"]*)"[^>]*>([\s\S]*?)<\/context>/g,(_,src,body)=>{
    chips.push({lbl:`@${src}`,body:body.trim()});
    return '';
  });
  const clean=rest.replace(/\n{3,}/g,'\n\n').trim();
  const chipHtml=chips.length?`<div class="u-ctx-chips">${chips.map(c=>`<details class="u-ctx-det"><summary>${esc(c.lbl)}</summary><pre>${esc(c.body.slice(0,4000))}</pre></details>`).join('')}</div>`:'';
  return `${imgRow}${chipHtml}${clean?esc(clean):(!chips.length?esc(rawTxt):'')}`;
}
function render(){
  if(sbMode==='auto'){renderAutoStage();return;}
  if(sbMode==='bots'&&(typeof botCreatorOpen!=='undefined'&&botCreatorOpen||!curSid)&&typeof renderBotsZeroStage==='function'){renderBotsZeroStage();return;}
  if(!detail)return;
  if(!lastHtml){lastSettledHtml='\0';lastTailHtml='\0';lastLiveSteer='\0';lastLiveReason='\0';lastLiveTxt='\0';}
  document.querySelector('.composer-dock').style.display='';
  document.getElementById('parent-btn').style.display=detail.parent_sid?'inline-flex':'none';
  const sMeta=sessions.find(s=>s.sid===curSid);
  const stEl=document.getElementById('stitle');
  const inBot=typeof isBotSessionActive==='function'&&isBotSessionActive();
  const botLbl=inBot?('@'+((typeof activeBotName==='function'&&activeBotName())||'bot')):'';
  if(!stEl.querySelector('input'))stEl.textContent=(inBot&&(detail.title?`@${activeBotName()} - ${detail.title}`:botLbl))||detail.title||(sMeta&&sMeta.label)||(curSid?curSid:'New thread');
  syncContextStrip();renderInspector();renderDiffDock();updateDocTitle();syncActionBtn();syncComposerBeam();syncTabGhost();

  const pane=document.getElementById('pane'),inner=document.getElementById('tl-inner');
  if(forceTail)stickToBottom=true;
  const grouped=groupTimeline(detail.messages||[],detail.snapshots||[]);
  const pending=detail.pending||[];
  const diffFiles=parseDiffFiles(detail.diff||'');
  const kids=detail.children||[];
  const streamTxt=(detail.running&&curSid&&liveText[curSid])||'';
  const streamReason=(detail.running&&curSid&&liveReasoning[curSid])||'';
  const activeTl=(detail.running&&curSid&&liveTool[curSid])||null;
  const steered=(detail.running&&curSid&&liveSteer[curSid])||'';

  const tel=(detail&&detail.telemetry)||{};
  const turnStats=tel.turn_stats||[],toolTimings=tel.tool_timings||{};

  const rail=document.getElementById('turn-rail'),outEl=document.getElementById('pt-outline');
  if(rail){
    rail.classList.toggle('show',userTurnTexts.length>=2);
    if(userTurnTexts.length>=2){
      rail.innerHTML=userTurnTexts.map((t,i)=>`<button class="tr-pip" title="${esc(`#${i+1}: ${t.slice(0,80)}`)}" onclick="document.getElementById('u-turn-${i}')?.scrollIntoView({behavior:'smooth',block:'center'})">${i+1}</button>`).join('');
    }
  }
  if(outEl){
    outEl.classList.toggle('show',userTurnTexts.length>=2);
    if(userTurnTexts.length>=2){
      outEl.innerHTML=userTurnTexts.map((t,i)=>`<button class="pt-out-dot" title="${esc(`Turn ${i+1}: ${t.slice(0,72)}`)}" onclick="document.getElementById('u-turn-${i}')?.scrollIntoView({behavior:'smooth',block:'center'})"></button>`).join('');
    }
  }

  const isEmpty=!grouped.length&&!pending.length&&!detail.running;
  document.getElementById('conv-col')?.classList.toggle('is-empty',isEmpty);
  const hcEl=document.getElementById('hero-chips');
  if(hcEl)hcEl.style.display=(isEmpty&&inBot)?'none':'';
  const prevTop=pane.scrollTop;
  let anyChanged=false;

  if(isEmpty){
    const heroHtml=renderHero();
    if(lastHtml!=='HERO:'+heroHtml){
      inner.innerHTML=heroHtml;
      lastHtml='HERO:'+heroHtml;
      lastSettledHtml='\0';
      wakeOrbIdle(3200);
      anyChanged=true;
    }
  }else{
    let settledEl=document.getElementById('tl-settled'),liveEl=document.getElementById('tl-live'),tailEl=document.getElementById('tl-tail');
    if(!settledEl||!liveEl||!tailEl||lastHtml!=='STREAM'){
      inner.innerHTML='<div id="tl-settled" style="display:contents"></div><div id="tl-live" style="display:contents"><div id="live-steer-slot" style="display:contents"></div><div id="live-think-slot" style="display:contents"></div><div id="live-txt-slot" style="display:contents"></div><div id="live-orb-slot" style="display:contents"></div></div><div id="tl-tail" style="display:contents"></div>';
      settledEl=document.getElementById('tl-settled');liveEl=document.getElementById('tl-live');tailEl=document.getElementById('tl-tail');
      lastSettledHtml='\0';lastTailHtml='\0';lastLiveSteer='\0';lastLiveReason='\0';lastLiveTxt='\0';
      lastHtml='STREAM';
    }

    inlineVisStore=[];
    const renderedThinkTurns=new Set();
    let settledHtml=grouped.map(it=>{
      if(it.kind==='user'){
        const imgRow=it.imgs&&it.imgs.length?`<div class="u-imgs">${it.imgs.map(u=>{const aid=registerArt('image',u);return `<img src="${esc(u)}" alt="attachment" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">`;}).join('')}</div>`:'';
        if(editingUIdx===it.uIdx&&!detail.running){
          return `<div class="u-row" id="u-turn-${it.uIdx}">
            <div class="u-edit-box">
              <textarea class="u-edit-ta" id="u-edit-ta-${it.uIdx}">${esc(it.txt)}</textarea>
              <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap">
                ${it.hasSnap?`<label style="font-size:11.5px;color:var(--fg-muted);display:inline-flex;align-items:center;gap:5px"><input type="checkbox" id="u-edit-snap-${it.uIdx}"> Restore worktree files to before this turn</label>`:'<span></span>'}
                <div style="display:flex;gap:6px">
                  <button class="btn-xs" onclick="editingUIdx=-1;lastHtml='';render()">Cancel</button>
                  <button class="btn-pri" style="height:26px;font-size:12px" onclick="submitInlineEdit(${it.uIdx})">Resend</button>
                </div>
              </div>
            </div>
          </div>`;
        }
        const editBtn=!detail.running?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="startInlineEdit(+this.dataset.u)" title="Edit message & resend">Edit</button>`:'';
        const orphanRetry=(!detail.running&&it.uIdx===userTurnTexts.length-1&&!grouped.some(g=>g.kind==='assistant'&&g.uIdx===it.uIdx))?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="retryTurn(+this.dataset.u)" title="Retry this turn with the selected model">Retry</button>`:'';
        const revCodeBtn=(!detail.running&&it.hasSnap)?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="rewindTurn(+this.dataset.u,true)" title="Restore worktree files & chat to before this turn">Restore</button>`:'';
        const revChatBtn=!detail.running?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="rewindTurn(+this.dataset.u,false)" title="Rewind conversation to this turn">Rewind</button>`:'';
        return `<div class="u-row" id="u-turn-${it.uIdx}">
          <div class="u-bubble">${renderUserBubbleHtml(it.txt,imgRow)}</div>
          <div class="msg-acts">
            ${editBtn}${orphanRetry}${revCodeBtn}${revChatBtn}
            <button class="meta-lnk" data-u="${it.uIdx}" onclick="copyText(userTurnTexts[+this.dataset.u]||'','Copied prompt',this)">Copy</button>
            <button class="meta-lnk" data-u="${it.uIdx}" onclick="forkFromTurn(+this.dataset.u)" title="Fork branch session through this turn">Fork</button>
          </div>
        </div>`;
      }
      if(it.kind==='work'){
        const counts={};for(const c of it.calls)counts[c.verb]=(counts[c.verb]||0)+1;
        const bd=Object.entries(counts).map(([k,v])=>`${v} ${k.toLowerCase()}`).join(', ');
        const isOpen=openLogs[it.id]!==undefined?!!openLogs[it.id]:(toolsVis==='expanded');
        const ts=turnStats[it.uIdx];
        const durLbl=(ts&&ts.elapsed_ms>0)?`Worked for ${fmtDurShort(ts.elapsed_ms)}`:`Ran ${it.calls.length} step${it.calls.length===1?'':'s'}`;
        const rows=it.calls.map(c=>{
          const tId=`ti-${c.id}`;
          const tDur=toolTimings[c.id]!=null?`<span style="margin-left:auto;font:11px/1 var(--font-mono);color:var(--fg-muted)">${fmtDurShort(toolTimings[c.id])}</span>`:'';
          return `<div class="wl-item ${openTools[tId]?'open':''}" id="${esc(tId)}">
            <button class="wl-hdr" data-tid="${esc(tId)}" onclick="toggleToolItem(this.dataset.tid)">
              <span style="font-weight:500;color:var(--fg-dim)">${esc(c.verb)}</span>
              <span class="wl-arg">${esc(c.arg)}</span>
              ${tDur}
            </button>
            <div class="wl-out">${esc((c.out||'(no output)').slice(0,2400))}</div>
          </div>`;
        }).join('');
        if(ts&&ts.reasoning&&ts.reasoning.trim()&&!renderedThinkTurns.has(it.uIdx)){
          renderedThinkTurns.add(it.uIdx);
          const thKey=`th-${it.uIdx}`,rawTh=ts.reasoning;
          thinkTexts[thKey]=rawTh;
          const thOpen=!!openThinks[thKey];
          const shownTh=translatedThinks[thKey]?`${rawTh.trim()}\n\n--- Translation ---\n${translatedThinks[thKey]}`:rawTh.trim();
          const rtok=ts.reasoning_tokens?` (${ts.reasoning_tokens} tok)`:'';
          return `<div class="turn-trace-group">
            <div class="turn-trace-pills">
              <button class="trace-pill ${thOpen?'open':''}" data-tk="${esc(thKey)}" onclick="toggleThinkBox(this.dataset.tk)"><span>Thought process${esc(rtok)}</span><span class="wl-chev">${svgIco('chev')}</span></button>
              <button class="trace-pill trace-wl-pill ${isOpen?'open':''}" id="btn-${esc(it.id)}" data-wid="${esc(it.id)}" onclick="toggleWorklog(this.dataset.wid)" title="${esc(bd)}"><span>${esc(durLbl)}</span><span class="wl-chev">${svgIco('chev')}</span></button>
              ${thOpen?`<button class="meta-lnk" data-tk="${esc(thKey)}" onclick="translateThink(this.dataset.tk)">Translate</button>`:''}
            </div>
            <div class="think-box ${thOpen?'open':''}" style="margin:0"><div class="think-collapse"><div class="think-collapse-in"><div class="think-body">${esc(shownTh)}</div></div></div></div>
            <div class="worklog trace-wl-pane ${isOpen?'open':''}" id="${esc(it.id)}" style="margin:0"><div class="wl-collapse"><div class="wl-collapse-in"><div class="wl-items">${rows}</div></div></div></div>
          </div>`;
        }
        return `<div class="worklog ${isOpen?'open':''}" id="${esc(it.id)}">
          <button class="wl-sum" id="btn-${esc(it.id)}" data-wid="${esc(it.id)}" onclick="toggleWorklog(this.dataset.wid)" title="${esc(bd)}">
            <span>${esc(durLbl)}</span>
            <span class="wl-chev">${svgIco('chev')}</span>
          </button>
          <div class="wl-collapse"><div class="wl-collapse-in"><div class="wl-items">${rows}</div></div></div>
        </div>`;
      }
      if(it.kind==='ctx_edited'){
        return `<div class="ctx-edit-badge" title="Model self-managed its own context file"><span>◇</span><span>${esc(it.txt)}</span></div>`;
      }
      if(it.kind==='artifact_card'){
        const baseA=it.art||{};
        const liveA=((detail&&detail.artifacts)||[]).find(x=>x.id===baseA.id)||baseA;
        const ico=liveA.kind==='plan'?svgIco('plan','var(--accent)'):liveA.kind==='html'?svgIco('bolt','var(--accent)'):(liveA.kind==='svg'||liveA.kind==='mermaid')?svgIco('cube','var(--accent)'):svgIco('doc');
        const needApprove=liveA.request_feedback||liveA.kind==='plan';
        const isApproved=liveA.approved_version&&liveA.approved_version>=baseA.version;
        const appBtn=needApprove?(isApproved?`<span class="f-pill" style="color:var(--ok);border-color:var(--ok)">✓ Approved v${liveA.approved_version}</span>`:`<button class="plan-approve-btn" style="min-height:28px;padding:4px 12px;font-size:11.5px" data-id="${esc(baseA.id)}" data-v="${baseA.version}" onclick="approvePlanArtifact(this.dataset.id,+this.dataset.v)">✓ Approve &amp; Proceed</button>`):'';
        const cleanBtn=liveA.kind==='plan'?`<button class="btn-xs" data-id="${esc(baseA.id)}" data-t="${esc(liveA.title||baseA.id)}" data-v="${baseA.version}" onclick="handoffPlanToCleanThread(this.dataset.id,this.dataset.t,+this.dataset.v)" title="Execute this plan in a fresh Smart-Zone thread">${svgIco('fork')}<span>Clean Thread</span></button>`:'';
        return `<div class="art-card ${liveA.kind==='plan'?'plan':''}">
          <div style="min-width:0;flex:1">
            <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap"><strong style="font-size:13.5px;color:var(--fg);display:inline-flex;align-items:center;gap:6px">${ico}<span>${esc(liveA.title||baseA.id)}</span></strong><span class="f-pill" style="height:19px;font-size:10.5px">v${baseA.version} / ${esc(liveA.kind||'doc')}</span></div>
            <div style="font-size:11.5px;color:var(--fg-muted);margin-top:2px">${esc(baseA.label||`/artifacts/${baseA.id}`)}</div>
          </div>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
            <button class="btn-xs" data-id="${esc(baseA.id)}" data-v="${baseA.version}" onclick="openPersistentArtifact(this.dataset.id,+this.dataset.v,this)">Preview</button>
            <a class="btn-xs" style="text-decoration:none" href="/artifacts/${encodeURIComponent(baseA.id)}?v=${baseA.version}" target="_blank" rel="noopener noreferrer">Open ↗</a>
            <button class="btn-xs" data-id="${esc(baseA.id)}" data-v="${baseA.version}" onclick="promptArtifactComment(this.dataset.id,+this.dataset.v,'')">${svgIco('chat')}<span>Comment</span></button>
            ${cleanBtn}${appBtn}
          </div>
        </div>`;
      }
      const ts=turnStats[it.uIdx];
      let thinkPre='';
      if(ts&&ts.reasoning&&!renderedThinkTurns.has(it.uIdx)){
        renderedThinkTurns.add(it.uIdx);
        thinkPre=renderThinkCard(`th-${it.uIdx}`,ts.reasoning,ts.reasoning_tokens||0,false);
      }
      let metaFoot='';
      if(turnMetaOn&&ts&&(ts.input_tokens||ts.output_tokens||ts.elapsed_ms)){
        const ch=ts.input_tokens?Math.round((ts.cached_input_tokens||0)*100/ts.input_tokens):0;
        const fmtK=n=>n>=1000?(n/1000).toFixed(1)+'k':String(n);
        const thBadge=ts.reasoning_tokens?` / ${fmtK(ts.reasoning_tokens)} think`:'';
        const dropBadge=ts.cache_drop?` <span class="anom-pill">CACHE DROP</span>`:'';
        metaFoot=`<div class="turn-meta-foot"><span>${fmtK(ts.input_tokens||0)} in (${ch}% cached) / ${fmtK(ts.output_tokens||0)} out${thBadge}${dropBadge}</span><span>${ts.elapsed_ms?fmtDurShort(ts.elapsed_ms):''}</span></div>`;
      }
      const prevVers=(curSid&&replyVersions[curSid]&&replyVersions[curSid][it.uIdx])||[];
      const allVers=prevVers.length?[...prevVers,{txt:it.txt}]:null;
      const verKey=`${curSid}:${it.uIdx}`;
      const verIdx=allVers?(typeof replyVerChoice[verKey]==='number'?Math.min(allVers.length-1,replyVerChoice[verKey]):(allVers.length-1)):0;
      const shownReplyTxt=allVers?(allVers[verIdx]?.txt||it.txt):it.txt;
      replyTexts[it.uIdx]=shownReplyTxt;
      const verSwitchHtml=allVers?`<span class="ver-switcher" title="Switch regenerated response versions"><button type="button" class="ver-step-btn" ${verIdx<=0?'disabled':''} onclick="stepReplyVersion(${it.uIdx},-1)">‹</button><span>${verIdx+1}/${allVers.length}</span><button type="button" class="ver-step-btn" ${verIdx>=allVers.length-1?'disabled':''} onclick="stepReplyVersion(${it.uIdx},1)">›</button></span>`:'';
      const retryBtn=(!detail.running&&typeof it.uIdx==='number'&&it.uIdx===userTurnTexts.length-1)?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="retryTurn(+this.dataset.u)" title="Regenerate this turn with the selected model">Retry</button>`:'';
      const vList=(detail&&Array.isArray(detail.verifications))?detail.verifications:[];
      const vMatch=[...vList].reverse().find(v=>v.u_idx===it.uIdx)||(it.uIdx===userTurnTexts.length-1&&vList.length?vList[vList.length-1]:null);
      const vId=`ver-${it.uIdx}`;
      let verBadge='',verTray='';
      if(vMatch){
        const ok=!!vMatch.passed;
        const cmdShort=String(vMatch.command||'verify').slice(0,38);
        const exitLbl=vMatch.exit_code!=null?`exit ${vMatch.exit_code}`:(ok?'passed':'failed');
        verBadge=`<button class="ver-strip ${ok?'ok':'err'}" data-vid="${esc(vId)}" onclick="document.getElementById(this.dataset.vid)?.classList.toggle('open')" title="Toggle verification receipt"><span>${ok?'✓':'✕'} ${esc(cmdShort)}</span><span>|</span><span>${esc(exitLbl)}</span></button>`;
        verTray=`<div class="ver-tray" id="${esc(vId)}"><div class="ver-tray-meta"><span>cmd: ${esc(vMatch.command||'verify')}</span><span>exit: ${esc(vMatch.exit_code??(ok?0:1))}</span><span>wt: ${esc(vMatch.worktree||'')}</span></div>${esc(vMatch.output||(ok?'Verification passed with no extra output.':'Verification failed.'))}</div>`;
      }
      return `${thinkPre}<div class="a-row">${fmtMd(shownReplyTxt)}${metaFoot}<div class="msg-acts" style="justify-content:flex-start;margin-top:4px;flex-wrap:wrap">
        ${verSwitchHtml}${verBadge}${retryBtn}<button class="meta-lnk" data-u="${it.uIdx}" onclick="copyText(replyTexts[+this.dataset.u]||'','Copied reply',this)">Copy</button>
        <button class="meta-lnk" data-u="${it.uIdx}" onclick="forkFromTurn(+this.dataset.u)" title="Fork conversation through this turn">Fork</button>
        <button class="meta-lnk" onclick="toggleSideChat('Explain this part in more detail: ')">Ask side chat</button>
      </div>${verTray}</div>`;
    }).join('');

    if(kids.length){
      settledHtml+=`<div class="sub-swarm">${kids.map(k=>`<div class="sub-tile">
        <div style="min-width:0;flex:1;display:flex;align-items:center;gap:8px">
          <span class="f-pill" style="height:20px;font-family:var(--font-mono)">${esc(k.role||'scout')}</span>
          <span style="font-size:12.5px;color:var(--fg-dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(k.task||k.sid)}</span>
        </div>
        <div style="display:inline-flex;align-items:center;gap:8px;flex-shrink:0">
          <span style="font:11px/1 var(--font-mono);color:var(--fg-muted)">${k.tool_count||0} tools</span>
          <button class="meta-lnk" data-sid="${esc(k.sid)}" onclick="openSid(this.dataset.sid)">Inspect</button>
          <button class="meta-lnk" style="color:var(--fg)" data-sid="${esc(k.sid)}" onclick="applySubagentPatch(this.dataset.sid)">Apply</button>
        </div>
      </div>`).join('')}</div>`;
    }

    if(settledHtml!==lastSettledHtml){
      settledEl.innerHTML=settledHtml;
      lastSettledHtml=settledHtml;
      hydrateInlineVisuals();
      anyChanged=true;
    }

    if(steered!==lastLiveSteer){
      const el=document.getElementById('live-steer-slot');
      if(el)el.innerHTML=steered?`<div class="wl-sum" style="display:flex;align-items:center;justify-content:space-between;gap:8px"><span>↳ Steered: ${esc(steered)}</span><button type="button" class="meta-lnk" onclick="withdrawLiveSteer()" title="Withdraw queued steer back to input (or press ↑)">Withdraw</button></div>`:'';
      lastLiveSteer=steered;anyChanged=true;
    }
    if(streamReason!==lastLiveReason){
      const el=document.getElementById('live-think-slot');
      if(detail.running&&hasLiveSelection(el)){streamDeferredBySel=true;}
      else{
        if(el)el.innerHTML=streamReason?renderThinkCard('th-live',streamReason,0,true):'';
        lastLiveReason=streamReason;anyChanged=true;
      }
    }
    if(streamTxt!==lastLiveTxt){
      const el=document.getElementById('live-txt-slot');
      if(detail.running&&hasLiveSelection(el)){streamDeferredBySel=true;}
      else{
        if(el)el.innerHTML=streamTxt?`<div class="a-row">${fmtMd(streamTxt)}<span class="live-cursor"></span></div>`:'';
        lastLiveTxt=streamTxt;anyChanged=true;
      }
    }
    const orbSlot=document.getElementById('live-orb-slot');
    const wantOrb=!!(detail.running||pending.length);
    if(orbSlot){
      const hasCv=!!(orbSlot.querySelector&&orbSlot.querySelector('#inline-orb-cv'))||orbSlot.innerHTML.includes('inline-orb-cv');
      if(wantOrb&&!hasCv){
        orbSlot.innerHTML=renderInlineOrbPod(activeTl,pending);
        ensureOrbLoop();anyChanged=true;
      }else if(wantOrb&&hasCv){
        const m=computeOrbMeta(activeTl,pending);
        const tEl=document.getElementById('inline-orb-txt'),cEl=document.getElementById('inline-orb-clock'),sEl=document.getElementById('inline-orb-sub'),pEl=document.getElementById('inline-orb-steps');
        if(tEl&&tEl.textContent!==m.head)tEl.textContent=m.head;
        if(cEl){cEl.style.display=detail&&detail.running?'inline':'none';cEl.textContent=`${m.sec}s`;}
        if(sEl&&sEl.textContent!==m.sub)sEl.textContent=m.sub;
        if(pEl){pEl.style.display=m.stepTxt?'inline-flex':'none';if(pEl.textContent!==m.stepTxt)pEl.textContent=m.stepTxt;}
        ensureOrbLoop();
      }else if(!wantOrb&&(hasCv||orbSlot.innerHTML)){
        orbSlot.innerHTML='';anyChanged=true;
      }
    }

    let tailHtml=pending.map(a=>{
      if(a.name==='ask_user'){
        const qs=(a.args&&Array.isArray(a.args.questions))?a.args.questions:[];
        return `<div class="ask-user-card" data-ask-id="${esc(a.id)}">
          <div class="ap-eyebrow" style="color:var(--accent);display:flex;align-items:center;justify-content:space-between;gap:8px"><span style="display:inline-flex;align-items:center;gap:6px">${svgIco('chat','var(--accent)')}<span>Decision requested by agent</span></span><span style="font:500 10.5px/1 var(--font-mono);color:var(--fg-muted)">Press 1-9 to pick</span></div>
          ${qs.map((q,qi)=>{
            const sel=new Set(askSelections[`${a.id}:${qi}`]||[]);
            return `<div class="ask-q-blk">
              <strong style="font-size:13px;color:var(--fg)">${esc(q.question)}${q.multi_select?' <span style="font-weight:400;font-size:11px;color:var(--fg-muted)">(Select all that apply)</span>':''}</strong>
              <div class="ask-opt-grid">${(q.options||[]).map((opt,oi)=>`<button class="ask-opt-btn ${sel.has(oi)?'sel':''}" onclick="toggleAskOpt(${esc(JSON.stringify(a.id))},${qi},${oi},${!!q.multi_select})"><kbd class="ask-kbd">${oi+1}</kbd><span style="flex:1">${esc(opt)}</span><span style="flex:0 0 auto;color:${sel.has(oi)?'var(--accent)':'var(--fg-muted)'}">${sel.has(oi)?svgIco('check','var(--accent)'):''}</span></button>`).join('')}</div>
            </div>`;
          }).join('')}
          <input class="ap-note-in" id="ap-note-${esc(a.id)}" placeholder="Optional custom answer or nuance…">
          <div class="ap-btns">
            <button class="ap-allow" data-id="${esc(a.id)}" onclick="submitAskUser(this.dataset.id)">Submit answer</button>
            <button class="ap-deny" data-id="${esc(a.id)}" onclick="approve(this.dataset.id,false,false)">Skip</button>
          </div>
        </div>`;
      }
      const apIso=(wsTrust&&wsTrust.isolation)?`<span class="risk-pip ${wsTrust.isolation.os_sandboxed?'low':'medium'}" title="${esc(wsTrust.isolation.detail||wsTrust.isolation.label)}">${esc(wsTrust.isolation.label)}</span>`:'';
      const apWt=curWt||defaultWt||'';
      return `<div class="ap-card">
        <div class="ap-eyebrow" style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap"><span style="display:inline-flex;align-items:center;gap:6px">${svgIco('shield','var(--warn)')}<span>Approval needed - ${esc(a.name)}</span></span>${apIso}</div>
        ${apWt?`<div style="font:500 11px/1.3 var(--font-mono);color:var(--fg-muted);margin-bottom:6px;word-break:break-all">Workspace: ${esc(apWt)}</div>`:''}
        <div class="ap-cmd">${esc(a.args&&a.args.command?a.args.command:JSON.stringify(a.args))}</div>
        <input class="ap-note-in" id="ap-note-${esc(a.id)}" placeholder="Optional feedback or alternative instruction if declining…">
        <div class="ap-btns">
          <button class="ap-allow" data-id="${esc(a.id)}" onclick="approve(this.dataset.id,true,false)">Allow &amp; continue</button>
          <button class="ap-rem" data-id="${esc(a.id)}" onclick="approve(this.dataset.id,true,true)" title="Remember command pattern in .twig/permissions.json">Allow &amp; remember</button>
          <button class="ap-deny" data-id="${esc(a.id)}" onclick="approve(this.dataset.id,false,false)">Decline</button>
        </div>
      </div>`;
    }).join('');

    if(diffFiles.length){
      const totA=diffFiles.reduce((s,f)=>s+f.ins,0),totD=diffFiles.reduce((s,f)=>s+f.del,0);
      tailHtml+=`<div class="changes-card">
        <div class="cc-hdr">
          <div class="cc-left">
            <span>${diffFiles.length} changed file${diffFiles.length===1?'':'s'}</span>
            <span style="font-family:ui-monospace,monospace;font-size:12px"><span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span></span>
          </div>
          <div class="cc-right">
            <button class="icon-btn" onclick="ccShut=!ccShut;lastHtml='';render()" title="Toggle file list"><span class="ico sm"><svg viewBox="0 0 24 24"><path d="m7 15 5 5 5-5M7 9l5-5 5 5"/></svg></span></button>
            <button class="btn-xs" onclick="toggleDiffPanel(true)">Open diff</button>
          </div>
        </div>
        <div class="cc-files ${ccShut?'shut':''}">
          ${diffFiles.map(f=>`<div class="cc-file" onclick="toggleDiffPanel(true);setTimeout(()=>document.getElementById('dfb-${f.idx}')?.scrollIntoView({behavior:'smooth'}),60)">
            <span>${esc(f.name)}</span>
            <span><span class="c-add">+${f.ins}</span> <span class="c-del">-${f.del}</span></span>
          </div>`).join('')}
        </div>
      </div>`;
    }

    if(tailHtml!==lastTailHtml){
      tailEl.innerHTML=tailHtml;
      lastTailHtml=tailHtml;
      anyChanged=true;
    }
  }

  const manualHeld=!forceTail&&typeof manualScrollHoldUntil==='number'&&performance.now()<manualScrollHoldUntil;
  if(anyChanged){
    if(stickToBottom&&!manualHeld){progScroll=true;pane.scrollTop=pane.scrollHeight;progScroll=false;}
    else pane.scrollTop=prevTop;
  }else if(forceTail){
    if(typeof manualScrollHoldUntil!=='undefined')manualScrollHoldUntil=0;
    progScroll=true;pane.scrollTop=pane.scrollHeight;progScroll=false;
  }
  forceTail=false;
  syncJumpPill();
  syncActiveTurnOutline();
  updateDocTitle();
}
function syncActiveTurnOutline(){
  if(userTurnTexts.length<2)return;
  const pane=document.getElementById('pane');if(!pane)return;
  const mid=pane.getBoundingClientRect().top+pane.clientHeight*0.35;
  let active=0;
  for(let i=0;i<userTurnTexts.length;i++){
    const el=document.getElementById('u-turn-'+i);
    if(el&&el.getBoundingClientRect().top<=mid)active=i;
  }
  document.querySelectorAll('#pt-outline .pt-out-dot').forEach((d,i)=>d.classList.toggle('active',i===active));
  document.querySelectorAll('#turn-rail .tr-pip').forEach((d,i)=>d.classList.toggle('active',i===active));
}

/* Inline Composer Autocomplete (/, @, $) */
function triggerToken(ch){
  const inp=document.getElementById('inp');
  const v=inp.value;
  inp.value=(v&&!v.endsWith(' ')?v+' ':v)+ch;
  inp.focus();updateAc();
}
let acKbNav=false;
function closeAc(){acItems=[];const m=document.getElementById('ac-menu');if(m){m.classList.remove('open');m.innerHTML='';}}
function syncAcSel(scroll=true){
  const menu=document.getElementById('ac-menu');if(!menu)return;
  const rows=menu.querySelectorAll('.ac-row');
  rows.forEach((r,i)=>{
    const on=i===acIdx;
    r.classList.toggle('sel',on);
    r.setAttribute('aria-selected',on?'true':'false');
    if(on&&scroll)r.scrollIntoView({block:'nearest'});
  });
}
function onAcRowMove(i){
  if(acKbNav){acKbNav=false;return;}
  if(acIdx!==i){acIdx=i;syncAcSel(false);}
}
function handleAcKey(e){
  const menu=document.getElementById('ac-menu');
  if(!acItems.length||!menu||!menu.classList.contains('open'))return false;
  if(e.isComposing||e.key==='Process')return false;
  if(e.key==='ArrowDown'){
    e.preventDefault();e.stopPropagation();
    acKbNav=true;acIdx=(acIdx+1)%acItems.length;syncAcSel(true);return true;
  }
  if(e.key==='ArrowUp'){
    e.preventDefault();e.stopPropagation();
    acKbNav=true;acIdx=(acIdx-1+acItems.length)%acItems.length;syncAcSel(true);return true;
  }
  if(e.key==='Tab'||(e.key==='Enter'&&!e.shiftKey)){
    e.preventDefault();e.stopPropagation();applyAc(acIdx);return true;
  }
  if(e.key==='Escape'){
    e.preventDefault();e.stopPropagation();closeAc();document.getElementById('inp')?.focus();return true;
  }
  return false;
}
function updateAc(){
  const inp=document.getElementById('inp'),pos=inp.selectionStart||0,before=inp.value.slice(0,pos);
  if(/^\/bot\s+[A-Za-z0-9_-]*$/i.test(before.trim())){
    const bq=before.trim().replace(/^\/bot\s+/i,'').toLowerCase();
    const bList=[
      {ins:'/bot new',lbl:'/bot new',desc:'Create a new Specialist Bot',full:true},
      {ins:'/bot takeover',lbl:'/bot takeover',desc:'Attach a repository workshop to active Bot',full:true},
      ...(botsList||[]).map(b=>({ins:`/bot ${b.name}`,lbl:`/bot ${b.name}`,desc:b.purpose||'Open Bot Home Desk',full:true})),
    ].filter(x=>x.lbl.toLowerCase().includes(bq));
    if(!bList.length)return closeAc();
    acItems=bList;acIdx=0;renderAc();return;
  }
  const m=before.match(/(?:^|\s)([/@$][A-Za-z0-9_./#:-]*)$/);
  if(!m)return closeAc();
  const tok=m[1],sig=tok[0],q=tok.slice(1).toLowerCase();
  let list=[];
  if(sig==='/'&&before.trim()===tok){
    const customCmds=(userCommands||[]).map(c=>({k:c.k+' ',d:`[Custom] ${c.d||'Markdown command'}`}));
    list=[...SLASH_CMDS,...customCmds].filter(x=>x.k.toLowerCase().includes('/'+q)).map(x=>({ins:x.k,lbl:x.k.trim(),desc:x.d,full:true}));
  }else if(sig==='@'){
    const specials=[
      {ins:'@diff ',lbl:'@diff',desc:'Attach uncommitted git diff'},
      {ins:'@staged ',lbl:'@staged',desc:'Attach staged git diff'},
      {ins:'@terminal ',lbl:'@terminal',desc:'Attach recent stateful terminal output'},
      ...(botsList||[]).map(b=>({ins:`/bot ${b.name}`,lbl:`@${b.name}`,desc:`Switch to Specialist Bot (${b.purpose||'Home Desk'})`,full:true})),
    ];
    const baseQ=q.split('#')[0].split(':')[0];
    const fHits=repoFiles.filter(f=>f.toLowerCase().includes(baseQ)).slice(0,12).map(f=>({ins:`@${f} `,lbl:`@${f}`,desc:'Repo file (supports @file#L10-50)'}));
    list=[...specials.filter(x=>x.lbl.toLowerCase().includes(q)),...fHits];
  }else if(sig==='$'){
    list=skills.filter(s=>s.name.toLowerCase().includes(q)).slice(0,12).map(s=>({ins:`$${s.name} `,lbl:`$${s.name}`,desc:`[${s.scope}] ${s.desc}`}));
  }
  if(!list.length)return closeAc();
  acItems=list;acIdx=0;renderAc();
}
function renderAc(){
  const menu=document.getElementById('ac-menu');
  menu.classList.add('open');
  menu.setAttribute('role','listbox');
  menu.innerHTML=acItems.map((it,i)=>`<button type="button" role="option" aria-selected="${i===acIdx?'true':'false'}" class="ac-row ${i===acIdx?'sel':''}" onmousemove="onAcRowMove(${i})" onmousedown="event.preventDefault();applyAc(${i})"><span class="ac-key">${esc(it.lbl)}</span><span class="ac-desc">${esc(it.desc)}</span></button>`).join('');
  syncAcSel(true);
}
function applyAc(i){
  const it=acItems[i];if(!it)return;
  const inp=document.getElementById('inp'),pos=inp.selectionStart||0,before=inp.value.slice(0,pos),after=inp.value.slice(pos);
  if(it.full){inp.value=it.ins;}
  else{
    const next=before.replace(/([/@$][A-Za-z0-9_./#:-]*)$/,it.ins);
    inp.value=next+after;
    inp.selectionStart=inp.selectionEnd=next.length;
  }
  closeAc();autoGrow(inp);inp.focus();
}

/* Global Command Palette (Ctrl+K / Cmd+K) with Live Theme/Typography Preview */
let cmdkPrevSnap=null;
function restoreCmdkPreview(){
  if(!cmdkPrevSnap)return;
  if(cmdkPrevSnap.theme)document.documentElement.setAttribute('data-theme',cmdkPrevSnap.theme);
  if(cmdkPrevSnap.prose)document.documentElement.setAttribute('data-prose-font',cmdkPrevSnap.prose);
  else document.documentElement.removeAttribute('data-prose-font');
}
function previewCmdkItem(i){
  const it=cmdkItems[i];
  if(it&&typeof it.preview==='function')it.preview();
  else restoreCmdkPreview();
}
let cmdkArmedKey='',lastCmdkTrigger=null;
function openCmdk(triggerEl){
  closeAc();closeAllPops();
  lastCmdkTrigger=triggerEl||document.activeElement||document.getElementById('sb-search-btn');
  cmdkArmedKey='';
  cmdkPrevSnap={
    theme:document.documentElement.getAttribute('data-theme'),
    prose:document.documentElement.getAttribute('data-prose-font'),
  };
  const bd=document.getElementById('cmdk');
  bd.classList.add('open');
  if(window.TwigMotion)TwigMotion.animateModalFromTrigger(bd.querySelector('.cmdk-modal'),lastCmdkTrigger);
  const inp=document.getElementById('cmdk-in');inp.value='';cmdkIdx=0;
  if(inp)inp.placeholder='Search threads ($status:running, $has:diff) or type > for commands…';
  renderCmdk();setTimeout(()=>inp.focus(),20);
}
function closeCmdk(commit=false){
  if(!commit)restoreCmdkPreview();
  cmdkPrevSnap=null;cmdkArmedKey='';
  const bd=document.getElementById('cmdk');
  if(window.TwigMotion&&TwigMotion.closeModalAnimated)TwigMotion.closeModalAnimated(bd,bd?.querySelector('.cmdk-modal'),commit?null:lastCmdkTrigger);
  else bd?.classList.remove('open');
}
function renderCmdk(){
  const raw=(document.getElementById('cmdk-in').value||'').trim();
  const cmdOnly=raw.startsWith('>');
  const q=(cmdOnly?raw.slice(1):raw).trim().toLowerCase();
  const isStruct=!cmdOnly&&raw.includes('$');
  const pq=isStruct?parseStructuredQuery(raw):null;
  const actions=[
    {k:'pty',t:'Open Interactive Web PTY (/pty)',h:'PTY',fn:()=>{if(!termOpen)toggleTerminal(true);if(typeof openWebPtyTab==='function')openWebPtyTab();}},
    {k:'art-lib',t:'Browse Persistent Artifacts Library',h:'Artifacts',fn:()=>{artTab='library';toggleArtDock(true);loadArtifactLibrary();}},
    {k:'usage',t:'Usage, Cache Health & 53-Week Activity Heatmap',h:'Telemetry',fn:()=>openUsageModal()},
    {k:'stg-gen',t:'Open Settings / General & Chat',h:'Ctrl+,',fn:()=>openSettings('general')},
    {k:'stg-app',t:'Settings / Appearance, Fonts & Custom Theme',h:'Design',fn:()=>openSettings('appearance')},
    {k:'stg-key',t:'Settings / Keyboard Shortcuts',h:'Keys',fn:()=>openSettings('keybindings')},
    {k:'stg-sto',t:'Settings / Worktrees & Storage Cleanup',h:'Storage',fn:()=>openSettings('storage')},
    {k:'stg-cus',t:'Settings / Customize Style & Workflow Packs',h:'Customize',fn:()=>openSettings('customize')},
    {k:'stg-rol',t:'Settings / Per-Role Model Routing',h:'Roles',fn:()=>openSettings('roles')},
    {k:'stg-skl',t:'Settings / Skills & Cold Vault Manager',h:'Skills',fn:()=>openSettings('skills')},
    {k:'stg-mcp',t:'Settings / MCP Servers & Memory',h:'MCP',fn:()=>openSettings('mcp')},
    {k:'prose',t:'Toggle Editorial Serif Prose (Claude Style)',h:'Type',preview:()=>document.documentElement.setAttribute('data-prose-font',proseFont==='serif'?'sans':'serif'),fn:()=>{proseFont=proseFont==='serif'?'sans':'serif';applyLayoutPrefs();toast(`Prose typography: ${proseFont==='serif'?'Editorial Serif':'Humanist Sans'}`);}},
    {k:'width',t:'Cycle Chat Column Width (Readable / Wide / Full)',h:'Layout',fn:()=>{const o=['readable','wide','full'];chatWidth=o[(o.indexOf(chatWidth)+1)%3];applyLayoutPrefs();toast(`Chat width: ${chatWidth}`);}},
    {k:'tools',t:'Cycle Tool Calls Visibility (Summary / Expanded / Quiet)',h:'Zen',fn:()=>{const o=['collapsed','expanded','quiet'];toolsVis=o[(o.indexOf(toolsVis)+1)%3];applyLayoutPrefs();lastHtml='';render();toast(`Tool calls: ${toolsVis}`);}},
    {k:'add-proj',t:'Add Local Git Project Workspace…',h:'Project',fn:()=>addLocalProject()},
    {k:'new-thr',t:'New thread',h:'Action',fn:()=>newThread(false)},
    {k:'new-wt',t:'New isolated Git worktree thread',h:'Worktree',fn:()=>newThread(true)},
    {k:'bots',t:'Specialist Bots Desk (~/.config/twig/bots)',h:'Bots',fn:()=>setSbMode('bots')},
    {k:'new-bot',t:'Create New Specialist Bot…',h:'Bot',fn:()=>openNewBotStage()},
    {k:'rev',t:'Run Independent Diff Review (/review)',h:'Review',fn:()=>runWebDiffReview(false)},
    {k:'rev-fix',t:'Run Diff Review & Auto-Fix Blockers (/review --fix)',h:'Fix',fn:()=>runWebDiffReview(true)},
    {k:'auto',t:'Scheduled Routines & GitHub Automations',h:'Routines',fn:()=>setSbMode('auto')},
    {k:'commit',t:'Smart Commit active worktree',h:'Git',fn:()=>smartCommit(false)},
    {k:'pr',t:'Ship Pull Request (zero AI trailers)',h:'PR',fn:()=>shipPr()},
    {k:'steward',t:'PR Steward (inspect CI, comments & 3-push cap)',h:'Steward',fn:()=>runStewardPr()},
    {k:'mv-wt',t:'Move active thread into isolated Worktree',h:'Branch',fn:()=>moveToWorktree()},
    {k:'art-tog',t:'Toggle Artifacts & Diagram Preview Dock',h:'Preview',fn:()=>toggleArtDock()},
    {k:'diff-tog',t:'Toggle Diff Review Panel',h:'Ctrl+D',fn:()=>toggleDiffPanel()},
    {k:'sc-tog',t:'Toggle Contextual Side Chat (/btw)',h:'Ctrl+;',fn:()=>toggleSideChat()},
    {k:'term-tog',t:'Toggle Quick Worktree Terminal',h:'Ctrl+`',fn:()=>toggleTerminal()},
    {k:'focus-tog',t:'Toggle Sidebar Activity Focus (Attention & Live)',h:'Alt+Shift+A',fn:()=>toggleActivityFocus()},
    {k:'snip-tog',t:'Toggle Quick Snippets Bar',h:'Snippets',fn:()=>typeof toggleSnippetsBar==='function'&&toggleSnippetsBar()},
    {k:'term-find',t:'Search Inside Terminal Output',h:'Find',fn:()=>{if(!termOpen)toggleTerminal(true);if(typeof toggleTermSearch==='function')toggleTermSearch(true);}},
    {k:'fs-up',t:'Content Font Size: Increase (+)',h:'Alt+=',fn:()=>adjustUiFontScale(0.05)},
    {k:'fs-dn',t:'Content Font Size: Decrease (-)',h:'Alt+-',fn:()=>adjustUiFontScale(-0.05)},
    {k:'fs-rs',t:'Content Font Size: Reset (100%)',h:'Alt+0',fn:()=>adjustUiFontScale(0)},
    {k:'fork',t:'Fork active thread',h:'Branch',fn:()=>forkCurrent()},
    {k:'export',t:'Export active thread as Markdown (.md)',h:'Export',fn:()=>exportThreadMd()},
    {k:'compact',t:'Compact session context',h:'Memory',fn:()=>compactCurrent()},
    ...(curSid?[{k:'archive-cur',t:'Archive Active Thread',h:'Confirm',destructive:true,fn:()=>archiveSid(curSid)}]:[]),
    {k:'prune-wt',t:'Prune Merged & Clean Managed Worktrees',h:'Confirm',destructive:true,fn:async()=>{const r=await api('/api/worktrees',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,action:'prune',merged:true,unchanged:true})});const cnt=Array.isArray(r.removed)?r.removed.length:0;toast(r.error||`Cleaned ${cnt} worktree(s)`);loadMeta();}},
    {k:'pal-st',t:'Palette: Twig Studio (Midnight Sapphire & Indigo)',h:'Design',preview:()=>document.documentElement.setAttribute('data-theme',`studio-${resolvedAppearance()}`),fn:()=>setPalette('studio')},
    {k:'pal-ob',t:'Palette: Pure Obsidian (OLED Carbon & Platinum)',h:'Design',preview:()=>document.documentElement.setAttribute('data-theme',`obsidian-${resolvedAppearance()}`),fn:()=>setPalette('obsidian')},
    {k:'pal-cl',t:'Palette: Claude Organic (Roasted Umber & Parchment)',h:'Design',preview:()=>document.documentElement.setAttribute('data-theme',`claude-${resolvedAppearance()}`),fn:()=>setPalette('claude')},
    {k:'pal-cx',t:'Palette: Codex Mineral (Nordic Cypress & Jade)',h:'Design',preview:()=>document.documentElement.setAttribute('data-theme',`codex-${resolvedAppearance()}`),fn:()=>setPalette('codex')},
    {k:'cm-sys',t:'Appearance: Follow System Dark/Light',h:'Auto',preview:()=>document.documentElement.setAttribute('data-theme',`${palette}-${sysDarkMq.matches?'dark':'light'}`),fn:()=>setColorMode('system')},
    {k:'cm-drk',t:'Appearance: Force Dark Mode',h:'Dark',preview:()=>document.documentElement.setAttribute('data-theme',`${palette}-dark`),fn:()=>setColorMode('dark')},
    {k:'cm-lgt',t:'Appearance: Force Light Mode',h:'Light',preview:()=>document.documentElement.setAttribute('data-theme',`${palette}-light`),fn:()=>setColorMode('light')},
  ];
  const entities=[
    ...(botsList||[]).map(b=>({k:'bot:'+b.name,t:`Bot / @${b.name} — ${b.purpose||'Home Desk'}`,h:'Bot',fn:()=>openBotHome(b.name)})),
    ...projects.map(p=>({k:'proj:'+p.path,t:`Project / ${p.name} (${p.branch||'repo'})`,h:'Switch',fn:()=>switchProject(p.path)})),
    ...sessions.slice(0,30).map(s=>({k:'thr:'+s.sid,t:`Thread / ${s.label}`,h:shortAge(s.age),s,fn:()=>openSid(s.sid)})),
  ];
  if(cmdOnly){
    cmdkItems=actions.filter(x=>!q||x.t.toLowerCase().includes(q)||x.h.toLowerCase().includes(q));
  }else if(isStruct&&pq){
    const matchedThreads=sessions.filter(s=>matchSessionStructured(s,pq)).slice(0,30).map(s=>({k:'thr:'+s.sid,t:`Thread / ${s.label}`,h:`${s.status||'ok'} ${shortAge(s.age)}`,s,fn:()=>openSid(s.sid)}));
    cmdkItems=matchedThreads.length?matchedThreads:SEARCH_FILTER_HINTS.map(h=>({k:'hint:'+h,t:`Filter: ${h}`,h:'Query',fn:()=>{const el=document.getElementById('cmdk-in');if(el){el.value=h+' ';renderCmdk();}}}));
  }else{
    cmdkItems=[...actions,...entities].filter(x=>!q||x.t.toLowerCase().includes(q)||x.h.toLowerCase().includes(q));
  }
  cmdkIdx=Math.min(cmdkIdx,Math.max(0,cmdkItems.length-1));
  document.getElementById('cmdk-list').innerHTML=cmdkItems.map((x,i)=>{
    const armed=x.destructive&&cmdkArmedKey===x.k;
    const lbl=armed?`Press Enter again to confirm: ${x.t}`:x.t;
    const hint=armed?'CONFIRM':x.h;
    return `<button class="cmdk-it ${i===cmdkIdx?'sel':''}${armed?' armed':''}" onmouseenter="previewCmdkItem(${i})" onclick="runCmdk(${i})"><span>${esc(lbl)}</span><kbd>${esc(hint)}</kbd></button>`;
  }).join('');
  document.querySelector('#cmdk-list .cmdk-it.sel')?.scrollIntoView({block:'nearest'});
  previewCmdkItem(cmdkIdx);
}
function runCmdk(i){
  const it=cmdkItems[i];if(!it)return;
  if(it.destructive&&cmdkArmedKey!==it.k){
    cmdkArmedKey=it.k;cmdkIdx=i;renderCmdk();document.getElementById('cmdk-in')?.focus();return;
  }
  const keepOpen=it.k&&it.k.startsWith('hint:');
  cmdkArmedKey='';
  if(!keepOpen)closeCmdk(true);
  it.fn();
}
function onCmdkKey(e){
  if(e.isComposing||e.keyCode===229)return;
  if(e.key==='Escape'){
    e.preventDefault();e.stopPropagation();
    if(cmdkArmedKey){cmdkArmedKey='';renderCmdk();return;}
    closeCmdk();
  }else if(e.key==='ArrowDown'){e.preventDefault();cmdkArmedKey='';cmdkIdx=(cmdkIdx+1)%Math.max(1,cmdkItems.length);renderCmdk();}
  else if(e.key==='ArrowUp'){e.preventDefault();cmdkArmedKey='';cmdkIdx=(cmdkIdx-1+Math.max(1,cmdkItems.length))%Math.max(1,cmdkItems.length);renderCmdk();}
  else if(e.key==='Enter'){e.preventDefault();runCmdk(cmdkIdx);}
  else if(cmdkArmedKey&&!['Shift','Control','Alt','Meta'].includes(e.key)){cmdkArmedKey='';renderCmdk();}
}
function switchAdjacentThread(delta){
  if(!sessions.length)return;
  const idx=sessions.findIndex(s=>s.sid===curSid);
  const next=idx<0?0:(idx+delta+sessions.length)%sessions.length;
  openSid(sessions[next].sid,true);
}
document.addEventListener('keydown',e=>{
  const modalOpen=!!(document.getElementById('ask-modal')?.classList.contains('open')||document.getElementById('stg-modal')?.classList.contains('open')||document.getElementById('usage-modal')?.classList.contains('open')||document.getElementById('cmdk')?.classList.contains('open'));
  if(!modalOpen&&handleAcKey(e))return;
  if(e.isComposing||e.keyCode===229)return;
  if(recordingKeyId){
    e.preventDefault();e.stopPropagation();
    if(e.key==='Escape'){recordingKeyId='';renderStgBody();return;}
    const spec=evToKeySpec(e);
    if(!spec)return;
    customKeys[recordingKeyId]=spec;recordingKeyId='';
    applyLayoutPrefs();renderStgBody();toast('Updated shortcut to '+fmtKeySpec(spec));
    return;
  }
  if(e.key==='Escape'){
    const prevOv=document.getElementById('twig-preview-overlay');
    if(prevOv){e.preventDefault();prevOv.remove();return;}
    if(document.getElementById('ask-modal').classList.contains('open')){e.preventDefault();resolveAskModal(null);return;}
    if(document.getElementById('usage-modal')?.classList.contains('open')){e.preventDefault();closeUsageModal();return;}
    if(document.getElementById('stg-modal').classList.contains('open')){e.preventDefault();closeSettings();return;}
    if(document.getElementById('cmdk')?.classList.contains('open')){e.preventDefault();closeCmdk();return;}
    if(editingUIdx>=0){e.preventDefault();editingUIdx=-1;lastHtml='';render();return;}
    if(!acItems.length){
      const hadPop=!!document.querySelector('.pop.open,.sb.mob-open,.insp.mob-open');
      closeAllPops(true);closeMobilePanels();
      if(hadPop)e.preventDefault();
    }
  }
  else if(matchKeybinding(e,'sidebar')){e.preventDefault();toggleSidebar();}
  else if(matchKeybinding(e,'inspector')){e.preventDefault();toggleInspector();}
  else if(matchKeybinding(e,'modeCycle')){e.preventDefault();cycleExecMode();}
  else if(matchKeybinding(e,'prevThread')){e.preventDefault();switchAdjacentThread(-1);}
  else if(matchKeybinding(e,'nextThread')){e.preventDefault();switchAdjacentThread(1);}
  else if(matchKeybinding(e,'settings')){e.preventDefault();openSettings('general');}
  else if(matchKeybinding(e,'cmdk')){e.preventDefault();openCmdk();}
  else if(matchKeybinding(e,'sidechat')){e.preventDefault();toggleSideChat();}
  else if(matchKeybinding(e,'terminal')){e.preventDefault();toggleTerminal();}
  else if(matchKeybinding(e,'diff')&&document.activeElement?.tagName!=='INPUT'){e.preventDefault();toggleDiffPanel();}
  else if(matchKeybinding(e,'newThread')){e.preventDefault();newThread();}
  else if(e.altKey&&e.shiftKey&&(e.key==='A'||e.key==='a')){e.preventDefault();toggleActivityFocus();}
  else if(e.altKey&&(e.ctrlKey||e.metaKey)&&(e.key==='f'||e.key==='F')){e.preventDefault();toggleSbSearch(true);}
  else if(e.altKey&&!e.ctrlKey&&!e.metaKey&&(e.key==='='||e.key==='+')){e.preventDefault();adjustUiFontScale(0.05);}
  else if(e.altKey&&!e.ctrlKey&&!e.metaKey&&e.key==='-'){e.preventDefault();adjustUiFontScale(-0.05);}
  else if(e.altKey&&!e.ctrlKey&&!e.metaKey&&e.key==='0'){e.preventDefault();adjustUiFontScale(0);}
  else if(e.key==='/'&&!['INPUT','TEXTAREA','SELECT'].includes(document.activeElement?.tagName||'')){
    e.preventDefault();
    if(termOpen&&document.getElementById('term-dock')?.contains(document.activeElement)){if(typeof toggleTermSearch==='function')toggleTermSearch(true);}
    else document.getElementById('inp')?.focus();
  }
  else if(/^[1-9]$/.test(e.key)&&!e.ctrlKey&&!e.metaKey&&!e.altKey&&!['INPUT','TEXTAREA','SELECT'].includes(document.activeElement?.tagName||'')&&!document.getElementById('cmdk')?.classList.contains('open')&&!document.getElementById('stg-modal')?.classList.contains('open')&&!document.getElementById('usage-modal')?.classList.contains('open')&&!document.getElementById('ask-modal')?.classList.contains('open')){
    const pendingAsk=(detail&&detail.pending||[]).find(a=>a.name==='ask_user');
    if(pendingAsk&&pendingAsk.args&&Array.isArray(pendingAsk.args.questions)&&pendingAsk.args.questions.length){
      const oi=parseInt(e.key,10)-1;
      const q=pendingAsk.args.questions[0];
      if(q&&Array.isArray(q.options)&&oi<q.options.length){e.preventDefault();toggleAskOpt(pendingAsk.id,0,oi,!!q.multi_select);}
    }
  }
});

