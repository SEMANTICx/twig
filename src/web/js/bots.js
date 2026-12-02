/* Twig Web Cockpit - Specialist Bots Desk (~/.config/twig/bots/<name>) */
let botCreatorOpen=false;

function isBotSessionActive(){
  return sbMode==='bots'||!!(detail&&detail.bot_name)||!!(wsTrust&&wsTrust.is_bot_home);
}
function activeBotName(){
  return (detail&&detail.bot_name)||(wsTrust&&wsTrust.bot_name)||curBotName||'';
}
function syncBotNavBadge(){
  const b=document.getElementById('bot-nav-badge');
  if(!b)return;
  const needs=(botsList||[]).reduce((s,x)=>s+(Number(x.needs_you)||0),0);
  const running=(botsList||[]).some(x=>x.running);
  if(needs>0){
    b.style.display='inline-block';
    b.style.color='var(--warn)';
    b.textContent=`! ${needs}`;
    b.title=`${needs} bot item(s) need your decision`;
  }else if(botsList.length>0){
    b.style.display='inline-block';
    b.style.color=running?'var(--ok)':'var(--fg-muted)';
    b.textContent=running?'live':String(botsList.length);
    b.title=`${botsList.length} specialist bot(s)`;
  }else if(orcaBots.length>0){
    b.style.display='inline-block';
    b.style.color='var(--accent)';
    b.textContent='import';
    b.title=`${orcaBots.length} Orca bot(s) available to import`;
  }else{
    b.style.display='none';
    b.textContent='';
  }
}
async function loadBots(silent=false){
  const d=await api('/api/bots');
  if(d.error){if(!silent)toast(d.error);return d;}
  botsList=Array.isArray(d.bots)?d.bots:[];
  orcaBots=Array.isArray(d.orca_bots)?d.orca_bots:[];
  syncBotNavBadge();
  if(sbMode==='bots')renderBotsSidebar();
  return d;
}
async function refreshActiveBotDetail(name){
  const target=(name||activeBotName()||'').trim();
  if(!target)return null;
  const d=await api('/api/bots?name='+encodeURIComponent(target));
  if(d.error)return null;
  curBotName=d.bot?.name||target;
  curBotDetail=d;
  if(sbMode==='bots')renderBotsSidebar();
  if(typeof renderInspector==='function')renderInspector();
  if(typeof syncContextStrip==='function')syncContextStrip();
  return d;
}
async function openBotHome(name,sidOverride='',resetScroll=true){
  const target=String(name||'').trim();
  if(!target)return;
  if(sbMode==='threads'&&curSid&&typeof savedThreadSid!=='undefined')savedThreadSid=curSid;
  botCreatorOpen=false;
  sbMode='bots';
  if(sbCollapsed){sbCollapsed=false;applyLayoutPrefs();}
  if(typeof syncSidebarModeDom==='function')syncSidebarModeDom();
  const d=await api('/api/bots?name='+encodeURIComponent(target));
  if(d.error)return toast(d.error);
  curBotName=d.bot?.name||target;
  curBotDetail=d;
  curWt=d.home||curWt;
  if(d.bot&&d.bot.model){selModel=d.bot.model;}
  else{selModel=localStorage.getItem('twig_model')||'';}
  syncComposerPills();renderModelPop();
  const inp=document.getElementById('inp');
  if(inp)inp.placeholder=`Message @${curBotName} (ask status, delegate workshop task, or update rules)…`;
  const sid=sidOverride||(d.bot&&d.bot.home_sid)||'';
  await loadMeta(d.home,true);
  if(sid)await openSid(sid,resetScroll,false,true);
  renderBotsSidebar();
  renderInspector();
}
function openNewBotStage(){
  if(sbMode==='threads'&&curSid&&typeof savedThreadSid!=='undefined')savedThreadSid=curSid;
  botCreatorOpen=true;
  sbMode='bots';
  curSid='';
  if(typeof syncSidebarModeDom==='function')syncSidebarModeDom();
  renderBotsSidebar();
  renderBotsZeroStage();
}
function renderBotsSidebar(){
  if(typeof lastListSig!=='undefined')lastListSig='';
  const q=sbSearchOpen?(document.getElementById('q')?.value||'').trim().toLowerCase():'';
  const list=(botsList||[]).filter(b=>!q||`${b.name} ${b.purpose||''}`.toLowerCase().includes(q));
  let html=`<div class="bot-sb-acts">
    <button class="f-pill active" onclick="openNewBotStage()">+ New Bot</button>
    ${orcaBots.length?`<button class="f-pill" style="color:var(--accent)" onclick="importAllOrcaBots()" title="Import ${orcaBots.length} bot(s) from ~/.orca/bots">Import Orca (${orcaBots.length})</button>`:''}
  </div>`;
  if(orcaBots.length){
    html+=`<div class="grp-hdr"><span> Orca Bots Ready to Import</span></div>`;
    html+=orcaBots.map(n=>`<div class="t-card" data-bn="${esc(n)}" onclick="importOrcaBot(this.dataset.bn)">
      <div class="t-main-row">
        ${svgIco('spark','var(--accent)')}
        <div class="t-title">@${esc(n)}</div>
        <span class="draft-pill" style="color:var(--accent)">Import</span>
      </div>
    </div>`).join('');
  }
  if(list.length){
    html+=`<div class="grp-hdr"><span>Specialist Bots (${list.length})</span></div>`;
    for(const b of list){
      const on=!botCreatorOpen&&b.name===curBotName;
      const dot=b.running?'<span class="t-dot run"></span>':(b.needs_you>0?'<span class="t-dot wait"></span>':'');
      const right=b.needs_you>0?`<span class="draft-pill" style="color:var(--warn)">! ${b.needs_you}</span>`:b.open_items>0?`<span class="draft-pill">${b.open_items} open</span>`:b.repos>0?`<span class="draft-pill">${b.repos} repo</span>`:'';
      html+=`<div class="t-card ${b.running?'running':b.needs_you>0?'waiting':''} ${on?'active':''}" data-bn="${esc(b.name)}" onclick="openBotHome(this.dataset.bn)">
        <div class="t-main-row">
          ${dot||svgIco('bot')}
          <div class="t-title">@${esc(b.name)}</div>
          ${right}
        </div>
        ${b.purpose?`<div class="t-sub-row"><span class="t-branch">${esc(b.purpose)}</span></div>`:''}
      </div>`;
      if(on&&curBotDetail&&Array.isArray(curBotDetail.threads)&&curBotDetail.threads.length>1){
        for(const th of curBotDetail.threads.slice(0,8)){
          const thOn=th.sid===curSid;
          html+=`<div class="t-card child ${thOn?'active':''}" data-bn="${esc(b.name)}" data-sid="${esc(th.sid)}" onclick="switchBotHomeChat(this.dataset.sid)">
            <div class="t-main-row">
              <div class="t-title">${esc(th.active?'Home Chat (active)':th.label)}</div>
              <span style="font:10px/1 var(--font-mono);color:var(--fg-muted)">${esc(shortAge(th.age))}</span>
            </div>
          </div>`;
        }
      }
    }
  }else if(!orcaBots.length){
    html+=`<div style="padding:14px 10px;font-size:12.5px;color:var(--fg-muted)">No Specialist Bots yet. Create one on the right to maintain long-lived SOUL.md rules, MEMORY.md, and owned repositories.</div>`;
  }
  const sl=document.getElementById('slist-bots');
  if(sl)sl.innerHTML=html;
  const cnt=document.getElementById('sb-count');
  if(cnt)cnt.textContent=`${botsList.length} bot${botsList.length===1?'':'s'}`;
}
function renderBotsZeroStage(){
  document.getElementById('conv-col')?.classList.remove('is-empty');
  document.querySelector('.composer-dock').style.display='none';
  document.getElementById('crumb-proj').textContent='Bots';
  document.getElementById('stitle').textContent=botsList.length?'New Specialist Bot':'Specialist Bots Desk';
  const curRepo=defaultWt||'';
  const orcaCard=orcaBots.length?`<div class="stg-card">
    <div class="stg-row">
      <div>
        <div class="stg-lbl">1-Click Import from Orca (\`~/.orca/bots\`)</div>
        <div class="stg-sub">Detected ${orcaBots.length} unimported Orca bot(s). Copies \`SOUL.md\` + \`MEMORY.md\` (secret-scrubbed) and preserves workspace bindings.</div>
      </div>
      <button class="btn-pri" onclick="importAllOrcaBots()">Import All (${orcaBots.length})</button>
    </div>
    <div style="display:flex;gap:6px;flex-wrap:wrap">
      ${orcaBots.map(n=>`<button class="btn-xs" data-bn="${esc(n)}" onclick="importOrcaBot(this.dataset.bn)">${svgIco('bot')}<span>Import @${esc(n)}</span></button>`).join('')}
    </div>
  </div>`:'';
  const html=`<div class="auto-wrap">
    <div class="stg-card">
      <div class="stg-lbl">Project Workshop vs Specialist Bot</div>
      <div class="stg-sub">
        <strong>Project / Worktree</strong> = repo workshop where code is edited and verified.<br>
        <strong>Specialist Bot</strong> = long-lived employee at <code>~/.config/twig/bots/&lt;name&gt;</code> with its own Home Chat, <code>SOUL.md</code> operating charter, <code>MEMORY.md</code> durable facts, <code>items.json</code> tracker, and owned repositories. When asked to change code, a Bot spawns an isolated worktree worker in the target repo without polluting your checkout.
      </div>
    </div>
    ${orcaCard}
    <div class="stg-card">
      <div class="stg-lbl">Create Specialist Bot</div>
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px">
        <div>
          <div class="stg-sub">Bot handle</div>
          <input class="stg-in" id="nb-name" placeholder="e.g. steward-bot or pr-guardian" style="width:100%;font-family:var(--font-mono)">
        </div>
        <div>
          <div class="stg-sub">Role template</div>
          <select class="stg-in" id="nb-tpl" style="width:100%">
            <option value="steward">steward — Multi-repo engineering steward</option>
            <option value="pr-review">pr-review — Blocker-focused PR &amp; CI reviewer</option>
            <option value="release">release — Changelog, doctor &amp; release verifier</option>
            <option value="research">research — Cross-repo investigator &amp; architecture analyst</option>
          </select>
        </div>
      </div>
      <div>
        <div class="stg-sub">Purpose (optional override)</div>
        <input class="stg-in" id="nb-purpose" placeholder="e.g. Owns twig Web UI quality, regression triage, and PR readiness" style="width:100%">
      </div>
      <div class="stg-row" style="padding-top:4px">
        ${curRepo?`<label style="display:inline-flex;align-items:center;gap:6px;font-size:12px;color:var(--fg-dim);cursor:pointer"><input type="checkbox" id="nb-attach" checked> Attach current project (<code>${esc(baseName(curRepo))}</code>) as owned workshop</label>`:'<span></span>'}
        <div style="display:flex;gap:6px">
          ${botsList.length?`<button class="btn-xs" onclick="botCreatorOpen=false;openBotHome(curBotName||botsList[0].name)">Cancel</button>`:''}
          <button class="btn-pri" onclick="submitNewBotForm()">Create Bot</button>
        </div>
      </div>
    </div>
  </div>`;
  const inner=document.getElementById('tl-inner');
  if(inner)inner.innerHTML=html;
  lastHtml='';
  setTimeout(()=>document.getElementById('nb-name')?.focus(),30);
}
async function submitNewBotForm(){
  const name=(document.getElementById('nb-name')?.value||'').trim();
  const template=document.getElementById('nb-tpl')?.value||'steward';
  const purpose=(document.getElementById('nb-purpose')?.value||'').trim();
  const attach=!!document.getElementById('nb-attach')?.checked;
  if(!name)return toast('Enter a bot name (e.g. steward-bot)');
  const repos=(attach&&defaultWt)?[defaultWt]:[];
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'create',name,template,purpose:purpose||undefined,repos})});
  if(r.error)return toast(r.error);
  toast(`Created @${r.bot.name}`);
  await loadBots(true);
  await openBotHome(r.bot.name,'',true);
}
async function importOrcaBot(srcName){
  if(!srcName)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'import_orca',source:srcName})});
  if(r.error)return toast(r.error);
  toast(`Imported @${r.bot.name} from Orca`);
  await loadBots(true);
  await openBotHome(r.bot.name,'',true);
}
async function importAllOrcaBots(){
  const queue=[...orcaBots];
  if(!queue.length)return toast('No unimported Orca bots found');
  let last='';
  for(const src of queue){
    const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'import_orca',source:src})});
    if(!r.error&&r.bot?.name)last=r.bot.name;
  }
  await loadBots(true);
  if(last){toast(`Imported ${queue.length} Orca bot(s)`);await openBotHome(last,'',true);}
}
function renderBotHero(){
  const b=(curBotDetail&&curBotDetail.bot)||{name:activeBotName()||'bot',purpose:'Long-lived Specialist Bot'};
  const ws=(curBotDetail&&curBotDetail.workspaces)||[];
  const items=(curBotDetail&&curBotDetail.items)||[];
  const openCnt=items.filter(i=>i.status!=='done').length;
  const curRepoName=defaultWt?baseName(defaultWt):'';
  const hasCurRepo=!!(defaultWt&&ws.some(w=>w.path===defaultWt));
  return `<div class="hero" onmousemove="onOrbPointerMove(event)" onmouseleave="onOrbPointerLeave()">
    <div class="hero-orb-wrap">
      <canvas class="hero-orb-cv" id="hero-orb-cv" width="104" height="104" onclick="cycleOrbPreviewMode(event)"></canvas>
    </div>
    <div style="display:inline-flex;align-items:center;gap:6px;font:600 11.5px/1 var(--font-mono);color:var(--accent)">${svgIco('bot','var(--accent)')}<span>@${esc(b.name)} Home Desk</span></div>
    <h1 class="hero-title" style="font-size:28px">${esc(b.purpose||'Specialist Bot')}</h1>
    <div style="max-width:540px;font-size:12.5px;color:var(--fg-muted);line-height:1.5">
      ${ws.length?`Owns <strong>${ws.length}</strong> workshop repo(s)`:'No workshop repo attached yet'} | <strong>${openCnt}</strong> active item(s) | Memory <code>${curBotDetail?.memory_lines||1}/${curBotDetail?.memory_cap||120}L</code>
    </div>
    <div style="display:flex;flex-wrap:wrap;justify-content:center;gap:7px;margin-top:8px">
      <button class="hero-chip" onclick="setQuickPrompt('Summarize your owned workshops, open items, and anything needing my decision.')">${svgIco('spark')}<span>Status &amp; items</span></button>
      ${(!hasCurRepo&&curRepoName)?`<button class="hero-chip" onclick="quickTakeoverCurrentRepo()">${svgIco('folder')}<span>Takeover ${esc(curRepoName)}</span></button>`:`<button class="hero-chip" onclick="promptBotTakeover()">${svgIco('folder')}<span>+ Takeover repo</span></button>`}
      <button class="hero-chip" onclick="editBotSoul()">${svgIco('doc')}<span>Edit SOUL.md</span></button>
      <button class="hero-chip" onclick="editBotMemory()">${svgIco('plan')}<span>Edit MEMORY.md</span></button>
    </div>
  </div>`;
}
function renderBotDeskInspector(){
  const box=document.getElementById('bot-desk-grp');
  if(!box)return;
  const name=activeBotName();
  const d=(curBotDetail&&curBotDetail.bot?.name===name)?curBotDetail:null;
  if(!d){
    box.innerHTML=`<div class="insp-sec-hdr"><span class="insp-sec-ttl">@${esc(name||'bot')} Desk</span></div><div class="stg-sub" style="padding:4px 6px">Loading bot desk…</div>`;
    if(name)refreshActiveBotDetail(name);
    return;
  }
  const b=d.bot||{};
  const ws=Array.isArray(d.workspaces)?d.workspaces:[];
  const items=(Array.isArray(d.items)?d.items:[]).filter(i=>i.status!=='done');
  const needs=items.filter(i=>i.status==='needs_you');
  const others=items.filter(i=>i.status!=='needs_you');
  const ordered=[...needs,...others];
  const canQuickAttach=!!(defaultWt&&!ws.some(w=>w.path===defaultWt));

  const wsRows=ws.length?ws.map(w=>`<div class="bot-ws-row">
    <div style="min-width:0;flex:1">
      <div style="display:flex;align-items:center;gap:5px"><strong style="font-size:12px;color:var(--fg);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(w.label)}</strong>${w.branch?`<span class="draft-pill">${esc(w.branch)}${w.dirty?'*':''}</span>`:''}</div>
      ${w.goal?`<div style="font-size:10.5px;color:var(--fg-muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(w.goal)}</div>`:''}
    </div>
    <div style="display:inline-flex;align-items:center;gap:3px;flex-shrink:0">
      <button class="meta-lnk" style="font-size:11px;color:var(--accent)" data-l="${esc(w.label)}" data-p="${esc(w.path)}" onclick="askBotAboutRepo(this.dataset.l,this.dataset.p)" title="Delegate task in this workshop">Ask</button>
      <button class="meta-lnk" style="font-size:11px" data-p="${esc(w.path)}" onclick="switchProject(this.dataset.p)" title="Switch to project workshop">Open</button>
      <button class="pin-x" data-p="${esc(w.path)}" onclick="releaseBotWorkspace(this.dataset.p)" title="Release workshop ownership">×</button>
    </div>
  </div>`).join(''):`<div style="font-size:11.5px;color:var(--fg-muted);padding:2px 4px">No owned workshops yet.${canQuickAttach?` <button class="meta-lnk" style="color:var(--accent);padding:1px 4px" onclick="quickTakeoverCurrentRepo()">+ Attach ${esc(baseName(defaultWt))}</button>`:''}</div>`;

  const itemRows=ordered.length?ordered.slice(0,10).map(it=>{
    const wSid=(Array.isArray(it.worker_sids)&&it.worker_sids.length)?it.worker_sids[it.worker_sids.length-1]:(it.sid||'');
    const lastNote=(Array.isArray(it.notes)&&it.notes.length)?it.notes[it.notes.length-1]:(it.note||it.done_means||'');
    return `<div class="bot-it-row ${it.status==='needs_you'?'needs':''}">
    <div style="min-width:0;flex:1">
      <div style="display:flex;align-items:center;gap:5px"><span style="font:600 10.5px/1 var(--font-mono);color:${it.status==='needs_you'?'var(--warn)':'var(--fg-muted)'}">#${it.id}</span><span style="font-weight:500;color:var(--fg);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(it.title)}</span></div>
      ${it.question?`<div style="font-size:11px;color:var(--warn);margin-top:2px">${esc(it.question)}</div>`:lastNote?`<div style="font-size:10.5px;color:var(--fg-muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(lastNote)}</div>`:''}
    </div>
    <div style="display:inline-flex;align-items:center;gap:3px;flex-shrink:0">
      ${it.status==='needs_you'?`<button class="meta-lnk" style="font-size:11px;color:var(--warn)" data-id="${it.id}" data-t="${esc(it.title)}" onclick="replyToBotItem(+this.dataset.id,this.dataset.t)">Reply</button>`:''}
      ${wSid?`<button class="meta-lnk" style="font-size:11px" data-sid="${esc(wSid)}" onclick="openSid(this.dataset.sid,true)" title="Inspect worker session">↗</button>`:''}
      <button class="meta-lnk" style="font-size:11px;color:var(--ok)" data-id="${it.id}" onclick="markBotItemDone(+this.dataset.id)" title="Mark item done">✓</button>
    </div>
  </div>`;}).join(''):`<div style="font-size:11.5px;color:var(--fg-muted);padding:2px 4px">Zero open items.</div>`;

  box.innerHTML=`
    <div class="insp-sec-hdr">
      <span class="insp-sec-ttl" style="color:var(--fg);font-weight:600">${svgIco('bot','var(--accent)')}<span>@${esc(b.name)}</span></span>
      <span style="display:inline-flex;align-items:center;gap:4px">
        <button class="meta-lnk" style="font-size:11px;color:var(--accent)" onclick="rotateBotHomeChat()" title="Start fresh Home Chat while keeping SOUL.md &amp; MEMORY.md">+ New Chat</button>
        <button class="meta-lnk" style="font-size:11px;color:var(--err)" onclick="archiveCurrentBot()" title="Archive this Bot">Archive</button>
      </span>
    </div>
    <div class="bot-desk-box">
      <div style="font-size:11.5px;color:var(--fg-dim);line-height:1.35">${esc(b.purpose||'Specialist Bot')}</div>
      <div style="display:flex;gap:4px;flex-wrap:wrap">
        <button class="f-pill" onclick="editBotSoul()" title="Edit SOUL.md identity &amp; rules">SOUL.md</button>
        <button class="f-pill" onclick="editBotMemory()" title="Edit MEMORY.md durable facts">MEMORY (${d.memory_lines||1}/${d.memory_cap||120}L)</button>
        <button class="f-pill" onclick="promptAddBotMemory()" title="Append 1 fact to MEMORY.md">+ Fact</button>
      </div>
    </div>
    <div class="insp-sec-hdr" style="margin-top:4px">
      <span class="insp-sec-ttl">Workshops (${ws.length})</span>
      <button class="meta-lnk" style="font-size:11px;color:var(--accent)" onclick="promptBotTakeover()">+ Takeover</button>
    </div>
    <div style="display:flex;flex-direction:column;gap:4px">${wsRows}</div>
    <div class="insp-sec-hdr" style="margin-top:4px">
      <span class="insp-sec-ttl">Tracked Items (${ordered.length})</span>
      <button class="meta-lnk" style="font-size:11px" onclick="promptAddBotItem()">+ Item</button>
    </div>
    <div style="display:flex;flex-direction:column;gap:4px">${itemRows}</div>`;
}
async function rotateBotHomeChat(){
  const name=activeBotName();if(!name)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'new_chat',name})});
  if(r.error)return toast(r.error);
  toast(`Started fresh Home Chat for @${name}`);
  await openBotHome(name,r.sid,true);
}
async function switchBotHomeChat(sid){
  const name=activeBotName();if(!name||!sid)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'new_chat',name,switch_sid:sid})});
  if(r.error)return toast(r.error);
  await openBotHome(name,sid,true);
}
async function editBotSoul(){
  const name=activeBotName();if(!name)return;
  const d=curBotDetail||await refreshActiveBotDetail(name);
  if(!d)return;
  if(typeof openGhostDocInDock==='function'){
    openGhostDocInDock({
      title:`@${name} - SOUL.md`,
      subtitle:'Specialist identity, operating charter & escalation rules (Ghost-Stop WYSIWYG, Ctrl+S to save)',
      markdown:d.soul||'# Soul\n',
      saveLabel:'Save SOUL.md',
      onSave:async next=>{
        if(!next.trim())return false;
        const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'soul_save',name,content:next})});
        if(r.error){toast(r.error);return false;}
        toast(`Saved @${name} SOUL.md`);
        await loadBots(true);
        await refreshActiveBotDetail(name);
        return true;
      },
      onClose:()=>toggleArtDock(false)
    });
    return;
  }
  const next=await openInputModal({title:`@${name} — SOUL.md`,sub:'Specialist identity, responsibilities & escalation rules (Ctrl/⌘+Enter to save)',multiline:true,value:d.soul||'',okText:'Save SOUL.md'});
  if(next===null||!next.trim())return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'soul_save',name,content:next})});
  if(r.error)return toast(r.error);
  toast(`Saved @${name} SOUL.md`);
  await loadBots(true);
  await refreshActiveBotDetail(name);
}
async function editBotMemory(){
  const name=activeBotName();if(!name)return;
  const d=curBotDetail||await refreshActiveBotDetail(name);
  if(!d)return;
  if(typeof openGhostDocInDock==='function'){
    openGhostDocInDock({
      title:`@${name} - MEMORY.md`,
      subtitle:`Durable cross-session facts (${d.memory_lines||1}/${d.memory_cap||120} lines); secrets scrubbed automatically`,
      markdown:d.memory||'# Memory\n',
      saveLabel:'Save MEMORY.md',
      onSave:async next=>{
        const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'memory_save',name,content:next})});
        if(r.error){toast(r.error);return false;}
        toast(`Saved @${name} MEMORY.md`);
        await refreshActiveBotDetail(name);
        return true;
      },
      onClose:()=>toggleArtDock(false)
    });
    return;
  }
  const next=await openInputModal({title:`@${name} — MEMORY.md (${d.memory_lines||1}/${d.memory_cap||120} lines)`,sub:'Durable cross-session facts & decisions; secrets are scrubbed automatically (Ctrl/⌘+Enter to save)',multiline:true,value:d.memory||'# Memory\n',okText:'Save MEMORY.md'});
  if(next===null)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'memory_save',name,content:next})});
  if(r.error)return toast(r.error);
  toast(`Saved @${name} MEMORY.md`);
  await refreshActiveBotDetail(name);
}
async function promptAddBotMemory(){
  const name=activeBotName();if(!name)return;
  const fact=await openInputModal({title:`Remember Fact (@${name})`,sub:'Appends a secret-scrubbed bullet to MEMORY.md',placeholder:'e.g. Prefer isolated worktrees before running integration migrations',okText:'Add Memory'});
  if(!fact||!fact.trim())return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'memory_add',name,fact:fact.trim()})});
  if(r.error)return toast(r.error);
  toast('Added to Bot MEMORY.md');
  await refreshActiveBotDetail(name);
}
async function quickTakeoverCurrentRepo(){
  const name=activeBotName();
  if(!name||!defaultWt)return promptBotTakeover();
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'takeover',name,repo:defaultWt})});
  if(r.error)return toast(r.error);
  toast(`@${name} now owns ${baseName(defaultWt)}`);
  await loadBots(true);
  await refreshActiveBotDetail(name);
  if(curSid&&detail&&!(detail.messages&&detail.messages.length)){lastHtml='';render();}
}
async function promptBotTakeover(){
  const name=activeBotName();if(!name)return;
  const raw=await openInputModal({title:`Takeover Workshop Repo (@${name})`,sub:'Enter repo path (optionally append " | goal" or " --worktree branch-slug")',value:defaultWt||'',placeholder:'~/Dev/my-repo | Keep CI green',okText:'Takeover'});
  if(!raw||!raw.trim())return;
  let mainPart=raw.trim(),goal='';
  const pipeIdx=mainPart.indexOf('|');
  if(pipeIdx>=0){goal=mainPart.slice(pipeIdx+1).trim();mainPart=mainPart.slice(0,pipeIdx).trim();}
  let repo=mainPart,slug='';
  const wtMatch=mainPart.match(/^(.+?)\s+--worktree\s+([A-Za-z0-9_.-]+)$/);
  if(wtMatch){repo=wtMatch[1].trim();slug=wtMatch[2].trim();}
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'takeover',name,repo,goal:goal||undefined,new_worktree_slug:slug||undefined,branch_prefix:slug?branchPrefix:undefined})});
  if(r.error)return toast(r.error);
  toast(`Attached ${r.workspace?.label||baseName(repo)} to @${name}`);
  await loadBots(true);
  await refreshActiveBotDetail(name);
  if(curSid&&detail&&!(detail.messages&&detail.messages.length)){lastHtml='';render();}
}
async function releaseBotWorkspace(repoPath){
  const name=activeBotName();if(!name||!repoPath)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'release',name,repo:repoPath})});
  if(r.error)return toast(r.error);
  toast(`Released ${baseName(repoPath)} from @${name}`);
  await loadBots(true);
  await refreshActiveBotDetail(name);
}
function askBotAboutRepo(label,repoPath){
  const inp=document.getElementById('inp');if(!inp)return;
  inp.value=`In workshop \`${label}\` (${repoPath}), spawn an isolated worktree worker if edits are needed: `;
  autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();
  inp.selectionStart=inp.selectionEnd=inp.value.length;
}
async function promptAddBotItem(){
  const name=activeBotName();if(!name)return;
  const title=await openInputModal({title:`Track Item (@${name})`,sub:'Adds an open task to items.json on the Bot Home desk',placeholder:'e.g. Audit flaky WebSocket reconnect test in twig',okText:'Add Item'});
  if(!title||!title.trim())return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'item_add',name,title:title.trim()})});
  if(r.error)return toast(r.error);
  toast('Added tracked item');
  await loadBots(true);
  await refreshActiveBotDetail(name);
}
async function markBotItemDone(id){
  const name=activeBotName();if(!name||!id)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'item_done',name,id})});
  if(r.error)return toast(r.error);
  toast(`Completed item #${id}`);
  await loadBots(true);
  await refreshActiveBotDetail(name);
}
function replyToBotItem(id,title){
  const inp=document.getElementById('inp');if(!inp)return;
  inp.value=`Regarding item #${id} (${title}): `;
  autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();
  inp.selectionStart=inp.selectionEnd=inp.value.length;
}
async function archiveCurrentBot(){
  const name=activeBotName();if(!name)return;
  const ok=await openInputModal({title:`Archive @${name}?`,sub:'Moves ~/.config/twig/bots/'+name+' safely into ~/.config/twig/bots/.archive/ without deleting any repositories.',confirmOnly:true,okText:'Archive Bot'});
  if(!ok)return;
  const r=await api('/api/bots',{method:'POST',body:JSON.stringify({action:'archive',name})});
  if(r.error)return toast(r.error);
  toast(`Archived @${name}`);
  curBotName='';curBotDetail=null;
  await loadBots(true);
  if(botsList.length)await openBotHome(botsList[0].name,'',true);
  else setSbMode('threads');
}
