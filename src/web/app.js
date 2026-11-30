try{localStorage.removeItem('twig_tok');}catch(_){}
if(location.search)history.replaceState(null,'',location.pathname);
const csrfTok=document.querySelector('meta[name="twig-csrf"]')?.content||'';

let curSid='',curWt='',defaultWt='',defaultBranch='main',defaultDiff='',activeModel='default',selModel='',selEffort='',selRole='code',execMode='auto';
let filter='all',sbMode='threads',allRepos=false,diffOpen=false,scOpen=false,artOpen=false,artWide=false,termOpen=false,diffMode='unified',artTab='preview',artVp='desktop',ccShut=false;
let sessions=[],projects=[],schedules=[],models=[],skills=[],repoFiles=[],filesWt='',detail=null,autoData=null,lastHtml='',lastDiffSig='',forceTail=true,stickToBottom=true,progScroll=false,draftNew=false,draftReady=false,newWt=false;
let notifOn=localStorage.getItem('twig_notif')==='1',editor=localStorage.getItem('twig_ed')||'cursor',sendKeyMode=localStorage.getItem('twig_send_key')||'enter';
const LEGACY_TH={paper:'claude',obsidian:'obsidian',midnight:'studio',daylight:'studio'};
let palette=localStorage.getItem('twig_palette')||LEGACY_TH[localStorage.getItem('twig_theme_v2')]||'claude';
let colorMode=localStorage.getItem('twig_cmode')||'system';
const sysDarkMq=window.matchMedia('(prefers-color-scheme: dark)');
let pinned=new Set(JSON.parse(localStorage.getItem('twig_pins')||'[]'));
let drafts={};try{drafts=JSON.parse(localStorage.getItem('twig_drafts_v1')||'{}')||{};}catch(_){drafts={};}
let shutGroups={},images=[],reviewNotes=[],pastedSnippets=[],prevStates={},openLogs={},openTools={};
let acItems=[],acIdx=0,cmdkItems=[],cmdkIdx=0,recog=null,askResolve=null,askConfirmOnly=false,busyRpc=false;
let artStore=[],artMap=new Map(),curArt=null,curArtIdx=-1,artLib=[],activeArtFrame=null,presetScope='project';
let sseOk=false,liveText={},liveReasoning={},liveTool={},liveSteer={},userTurnTexts=[],histIdx=-1,histDraft='';
let searchHits=[],searchQ='',searchTm=null;
let compactMode=localStorage.getItem('twig_compact')!=='0',bubbleTint=localStorage.getItem('twig_btint')||'none',beamOn=localStorage.getItem('twig_beam')!=='0',pasteCollapseOn=localStorage.getItem('twig_paste_chip')!=='0',turnMetaOn=localStorage.getItem('twig_tmeta')!=='0';
let beamPalette=localStorage.getItem('twig_beam_pal')||'gemini',beamSpeed=parseFloat(localStorage.getItem('twig_beam_spd')||'1')||1,beamPreview=localStorage.getItem('twig_beam_prev')==='1';
let sbBeamMode=localStorage.getItem('twig_sb_beam')||'sweep',indMuted=localStorage.getItem('twig_ind_muted')==='1',indCompact=localStorage.getItem('twig_ind_compact')==='1',noLigatures=localStorage.getItem('twig_nolig')==='1';
let customFont=localStorage.getItem('twig_cfont')||'',customFw=localStorage.getItem('twig_cfw')||'400';
let bubbleHex=localStorage.getItem('twig_bhex')||'#d97757',bubbleStr=parseInt(localStorage.getItem('twig_bstr')||'24',10)||24;
let inspPinned=localStorage.getItem('twig_insp_pin')==='1',tpCollapsed=false;
let usgTab='overview',usgHmMode='tokens',usgCurrency=localStorage.getItem('twig_usg_cur')||'USD',usgUnit=localStorage.getItem('twig_usg_unit')||'en',usgProjFilter='';
let unreadSids=new Set(),editingUIdx=-1,tpShowTools=false,lastKeepaliveMs={},usageData=null;
let openThinks={},translatedThinks={},askSelections={},memEntries=[],memHealth=null,memLoaded=false;
let speedSamples=[],streamStartMs=0,firstTokMs=0,streamChars=0,lastOrbStatus='idle',lastRetryReason='';
let beamGlSt=null,appReady=false,effortInit=false,modelCatalog=[],spdMoreOpen=false,selSubSid='',lastTelTrig=null,thinkTexts={},replyTexts={};
let actMonH=Math.max(96,Math.min(420,parseInt(localStorage.getItem('twig_act_h')||'220',10)||220)),thrHoverCache={},thrHoverTm=null;
let diffScope='uncommitted',diffIgnoreWs=false,diffHideTests=false,scopedDiffText=null,scopedDiffKey='',scopedDiffTurns=0,viewedDiffFiles={};
let localPorts=[],activePort=0,termCwd='',termHist=[],lastFailedCmd=null,autoTitledSids=new Set(),inlineVisStore=[];

function inForeground(){
  if(document.hidden)return false;
  if(window.matchMedia&&window.matchMedia('(prefers-reduced-motion: reduce)').matches)return false;
  return typeof document.hasFocus==='function'?document.hasFocus():true;
}
function classifyRetryReason(raw){
  const s=String(raw||'');if(!s)return '';
  if(/429|rate.?limit|quota/i.test(s))return 'Rate limited (429) - retrying';
  if(/503|overload|capacity/i.test(s))return 'Model overloaded (503) - failing over';
  if(/401|403|auth|forbidden/i.test(s))return 'Auth error (403)';
  if(/timed?\s*out|deadline/i.test(s))return 'Request timed out - retrying';
  if(/eof|closed|reset|broken pipe/i.test(s))return 'Stream EOF - reconnecting';
  if(/unreachable|network|connect/i.test(s))return 'Gateway network error - retrying';
  return s.slice(0,56);
}

const BEAM_PALETTES={
  gemini:['#4285F4','#A855F7','#EC4899','#22D3EE'],
  aurora:['#34D399','#2DD4BF','#38BDF8','#818CF8'],
  colorful:['#F97316','#EC4899','#8B5CF6','#06B6D4'],
  neon:['#22D3EE','#A3E635','#F472B6','#60A5FA'],
  accent:['#D97757','#F59E0B','#EC4899','#FB923C'],
  quota:['#10B981','#34D399','#22D3EE','#6EE7B7'],
};
function hexLum(hex){
  const m=String(hex||'').replace('#','');if(m.length!==6)return 0.5;
  const r=parseInt(m.slice(0,2),16)/255,g=parseInt(m.slice(2,4),16)/255,b=parseInt(m.slice(4,6),16)/255;
  return 0.2126*r+0.7152*g+0.0722*b;
}
function resolvedBeamStops(){
  if(beamPalette==='accent'){
    const ac=getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()||'#d97757';
    return[ac,'#A855F7','#22D3EE',ac];
  }
  if(beamPalette==='quota'){
    const pct=appReady?computeCtxMetrics().usedPct:(((detail&&detail.context_bytes)||0)*100)/184320;
    if(pct>82)return['#EF4444','#F97316','#F59E0B','#FCA5A5'];
    if(pct>60)return['#F59E0B','#FBBF24','#FB923C','#FDE68A'];
    return BEAM_PALETTES.quota;
  }
  return BEAM_PALETTES[beamPalette]||BEAM_PALETTES.gemini;
}
function applyLayoutPrefs(){
  const root=document.documentElement;
  root.setAttribute('data-compact',compactMode?'1':'0');
  root.setAttribute('data-btint',bubbleTint);
  root.setAttribute('data-sb-beam',sbBeamMode);
  root.setAttribute('data-ind-muted',indMuted?'1':'0');
  root.setAttribute('data-ind-compact',indCompact?'1':'0');
  root.setAttribute('data-nolig',noLigatures?'1':'0');
  const stops=resolvedBeamStops();
  stops.forEach((c,i)=>root.style.setProperty(`--sb-c${i+1}`,c));
  root.style.setProperty('--sb-beam-dur',`${(2.4/Math.max(0.25,beamSpeed)).toFixed(2)}s`);
  root.style.setProperty('--bubble-hex',bubbleHex);
  root.style.setProperty('--bubble-str',`${bubbleStr}%`);
  if(bubbleStr>=60)root.style.setProperty('--bubble-fg',hexLum(bubbleHex)>0.56?'#111318':'#ffffff');
  else root.style.removeProperty('--bubble-fg');
  if(customFont.trim())root.style.setProperty('--custom-font',customFont.trim());else root.style.removeProperty('--custom-font');
  root.style.setProperty('--custom-fw',customFw||'400');
  document.getElementById('insp')?.classList.toggle('pinned-open',inspPinned);
  document.getElementById('insp-pin-btn')?.classList.toggle('on',inspPinned);
  localStorage.setItem('twig_compact',compactMode?'1':'0');
  localStorage.setItem('twig_btint',bubbleTint);
  localStorage.setItem('twig_beam',beamOn?'1':'0');
  localStorage.setItem('twig_beam_pal',beamPalette);
  localStorage.setItem('twig_beam_spd',String(beamSpeed));
  localStorage.setItem('twig_beam_prev',beamPreview?'1':'0');
  localStorage.setItem('twig_sb_beam',sbBeamMode);
  localStorage.setItem('twig_ind_muted',indMuted?'1':'0');
  localStorage.setItem('twig_ind_compact',indCompact?'1':'0');
  localStorage.setItem('twig_nolig',noLigatures?'1':'0');
  localStorage.setItem('twig_cfont',customFont);
  localStorage.setItem('twig_cfw',customFw);
  localStorage.setItem('twig_bhex',bubbleHex);
  localStorage.setItem('twig_bstr',String(bubbleStr));
  localStorage.setItem('twig_insp_pin',inspPinned?'1':'0');
  localStorage.setItem('twig_paste_chip',pasteCollapseOn?'1':'0');
  localStorage.setItem('twig_tmeta',turnMetaOn?'1':'0');
  if(appReady)syncComposerBeam();
}
applyLayoutPrefs();

const ED_NAMES={cursor:'Cursor',vscode:'VS Code',windsurf:'Windsurf',zed:'Zed'};
const FAV_PAL=[['#122b26','#34d399'],['#17213a','#818cf8'],['#2a1b38','#c084fc'],['#332214','#fb923c'],['#311824','#f472b6']];
const SLASH_CMDS=[
  {k:'/goal ',d:'Autonomous multi-wave execution + blocker-gated /review --fix'},
  {k:'/grill ',d:'Interactive design interview (ask_user) -> executable Plan Artifact'},
  {k:'/prototype ',d:'Spawn 2 parallel isolated-worktree subagent prototypes & compare'},
  {k:'/review --fix',d:'Independent read-only diff review & auto-fix blockers'},
  {k:'/plan ',d:'Explore repository in read-only Plan mode'},
  {k:'/walkthrough',d:'Interactive Walkthrough + Hidden Decisions + 3-Question Quiz Artifact'},
];

function resolvedAppearance(){return colorMode==='system'?(sysDarkMq.matches?'dark':'light'):colorMode;}
function applyAppearance(rerenderDiagrams=false){
  if(!['claude','codex','studio','obsidian'].includes(palette))palette='claude';
  if(!['system','dark','light'].includes(colorMode))colorMode='system';
  const eff=resolvedAppearance();
  document.documentElement.setAttribute('data-theme',`${palette}-${eff}`);
  localStorage.setItem('twig_palette',palette);
  localStorage.setItem('twig_cmode',colorMode);
  document.querySelectorAll('.th-dot').forEach(d=>d.classList.toggle('active',d.dataset.p===palette));
  const cb=document.getElementById('cmode-btn');
  if(cb){
    cb.textContent=colorMode==='system'?'◐':colorMode==='dark'?'☾':'☀';
    cb.title=`Appearance: ${colorMode==='system'?`System (auto / ${eff})`:colorMode} — click to cycle`;
  }
  if(rerenderDiagrams){lastHtml='';if(detail)render();if(artOpen)renderArtDock();if(document.getElementById('stg-modal')?.classList.contains('open'))renderStgBody();}
}
function setPalette(p){palette=p;applyAppearance(true);}
function setColorMode(m){colorMode=m;applyAppearance(true);}
function cycleColorMode(){
  const order=['system','dark','light'];
  setColorMode(order[(order.indexOf(colorMode)+1)%order.length]);
  toast(`Appearance: ${colorMode==='system'?`System (${resolvedAppearance()})`:colorMode}`);
}
sysDarkMq.addEventListener('change',()=>{if(colorMode==='system')applyAppearance(true);});
applyAppearance(false);
if(notifOn)document.getElementById('notif-btn').classList.add('on');

const hdrs=()=>({'Content-Type':'application/json','X-Twig-Csrf':csrfTok});
async function api(p,o={}){
  const r=await fetch(p,{...o,headers:hdrs(),credentials:'same-origin'});
  if(r.status===401){location.reload();return{error:'unauthorized'};}
  return r.json();
}
function esc(s){return String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));}
function toast(m){const t=document.getElementById('toast');t.textContent=m;t.classList.add('show');clearTimeout(t._tm);t._tm=setTimeout(()=>t.classList.remove('show'),2400);}
function copyText(txt,msg='Copied',btnEl){
  navigator.clipboard?.writeText(txt||'');toast(msg);
  if(btnEl&&btnEl.tagName==='BUTTON'){
    const orig=btnEl.dataset.orig||btnEl.textContent;btnEl.dataset.orig=orig;
    btnEl.textContent='✓ Copied';btnEl.style.color='var(--ok)';
    clearTimeout(btnEl._ctm);btnEl._ctm=setTimeout(()=>{btnEl.textContent=orig;btnEl.style.color='';},1200);
  }
}
function openInputModal({title='Input',sub='',placeholder='',value='',okText='Confirm',confirmOnly=false}){
  return new Promise(res=>{
    askResolve=res;askConfirmOnly=!!confirmOnly;
    document.getElementById('ask-ttl').textContent=title;
    const subEl=document.getElementById('ask-sub');subEl.textContent=sub;subEl.style.display=sub?'block':'none';
    const inp=document.getElementById('ask-in');
    inp.style.display=confirmOnly?'none':'block';
    inp.placeholder=placeholder;inp.value=value||'';
    document.getElementById('ask-ok').textContent=okText;
    document.getElementById('ask-modal').classList.add('open');
    setTimeout(()=>{if(confirmOnly)document.getElementById('ask-ok').focus();else{inp.focus();inp.select();}},20);
  });
}
function resolveAskModal(val){
  document.getElementById('ask-modal').classList.remove('open');
  const fn=askResolve;askResolve=null;if(fn)fn(val);
}
function submitAskModal(){resolveAskModal(askConfirmOnly?true:document.getElementById('ask-in').value);}
function onAskModalKey(e){
  if(e.isComposing||e.keyCode===229)return;
  if(e.key==='Escape'){e.preventDefault();resolveAskModal(null);}
  else if(e.key==='Enter'){e.preventDefault();submitAskModal();}
}
function draftKey(sid){return sid||'__new__';}
function saveCurDraft(){
  if(!draftReady)return;
  const inp=document.getElementById('inp');if(!inp)return;
  const k=draftKey(curSid),v=inp.value;
  if(v&&v.trim())drafts[k]=v;else delete drafts[k];
  try{localStorage.setItem('twig_drafts_v1',JSON.stringify(drafts));}catch(_){}
}
function restoreCurDraft(){
  const inp=document.getElementById('inp');if(!inp)return;
  inp.value=drafts[draftKey(curSid)]||'';
  draftReady=true;
  histIdx=-1;histDraft='';autoGrow(inp);syncActionBtn();
}
function baseName(p){const s=String(p||'').replace(/\/+$/,'');return s.split('/').pop()||'workspace';}
function projFav(name){
  const clean=String(name||'tw');let h=0;for(let i=0;i<clean.length;i++)h=(h*31+clean.charCodeAt(i))>>>0;
  const[bg,fg]=FAV_PAL[h%FAV_PAL.length];
  const ab=clean.replace(/[^a-zA-Z0-9]/g,'').slice(0,2).toUpperCase()||'TW';
  return `<span class="proj-fav" style="background:${bg};color:${fg}">${esc(ab)}</span>`;
}
function shortAge(a){return String(a||'').replace(' ago','');}
function shortModel(m){const s=String(m||'default');return s.includes('/')?s.split('/').pop():s;}
function ideUri(absPath,line){const clean=String(absPath||'').replace(/^file:\/\//,'');if(!clean)return '#';const p=clean.startsWith('/')?clean:'/'+clean;return line?`${editor}://file${p}:${line}:1`:`${editor}://file${p}`;}

function togglePin(sid){
  if(pinned.has(sid))pinned.delete(sid);else pinned.add(sid);
  localStorage.setItem('twig_pins',JSON.stringify([...pinned]));
  renderList();
}

/* Panels & Responsive Shell */
function toggleSidebar(){
  const sb=document.getElementById('sidebar'),mask=document.getElementById('mob-mask');
  if(innerWidth<=760){const shut=sb.classList.toggle('mob-shut');mask.classList.toggle('show',!shut);}
  else sb.classList.toggle('collapsed');
}
function closeMobilePanels(){
  document.getElementById('sidebar').classList.add('mob-shut');
  document.getElementById('insp').classList.remove('mob-open');
  if(innerWidth<=1080){
    diffOpen=false;scOpen=false;artOpen=false;
    document.getElementById('diff-dock').classList.remove('open');
    document.getElementById('sidechat').classList.remove('open');
    document.getElementById('art-dock').classList.remove('open');
    document.getElementById('diff-toggle-btn').classList.remove('on');
    document.getElementById('sc-btn').classList.remove('on');
    document.getElementById('art-btn').classList.remove('on');
  }
  document.getElementById('mob-mask').classList.remove('show');
}
function closeSideDocks(except){
  if(except!=='diff'){diffOpen=false;document.getElementById('diff-dock').classList.remove('open');document.getElementById('diff-toggle-btn').classList.remove('on');}
  if(except!=='sc'){scOpen=false;document.getElementById('sidechat').classList.remove('open');document.getElementById('sc-btn').classList.remove('on');}
  if(except!=='art'){artOpen=false;document.getElementById('art-dock').classList.remove('open');document.getElementById('art-btn').classList.remove('on');}
}
function toggleInspector(){
  const el=document.getElementById('insp'),b=document.getElementById('insp-btn');
  if(innerWidth<=1080){
    const open=el.classList.toggle('mob-open');
    b.classList.toggle('on',open);
    document.getElementById('mob-mask').classList.toggle('show',open);
    return;
  }
  if((diffOpen||scOpen||artOpen)&&innerWidth<1640){
    closeSideDocks('');
    el.classList.remove('shut');b.classList.add('on');
    return;
  }
  const shut=el.classList.toggle('shut');
  b.classList.toggle('on',!shut);
}
function toggleDiffPanel(forceOpen){
  const dock=document.getElementById('diff-dock'),b=document.getElementById('diff-toggle-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  diffOpen=typeof forceOpen==='boolean'?forceOpen:!diffOpen;
  if(diffOpen)closeSideDocks('diff');
  dock.classList.toggle('open',diffOpen);
  b.classList.toggle('on',diffOpen);
  if(diffOpen){
    if(innerWidth<1640&&innerWidth>1080){insp.classList.add('shut');ib.classList.remove('on');}
    if(innerWidth<=1080){insp.classList.remove('mob-open');if(innerWidth<=760)document.getElementById('mob-mask').classList.add('show');}
    lastDiffSig='';renderDiffDock();
  }else if(innerWidth>1080&&insp.classList.contains('shut')){
    insp.classList.remove('shut');ib.classList.add('on');
  }
  syncArtPill();
}
function toggleSideChat(prefill){
  const sc=document.getElementById('sidechat'),b=document.getElementById('sc-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  scOpen=prefill?true:!scOpen;
  if(scOpen)closeSideDocks('sc');
  sc.classList.toggle('open',scOpen);
  b.classList.toggle('on',scOpen);
  if(scOpen){
    if(innerWidth<1640&&innerWidth>1080){insp.classList.add('shut');ib.classList.remove('on');}
    const inp=document.getElementById('sc-in');
    if(typeof prefill==='string'&&prefill)inp.value=prefill;
    setTimeout(()=>inp.focus(),40);
  }else if(innerWidth>1080&&insp.classList.contains('shut')){
    insp.classList.remove('shut');ib.classList.add('on');
  }
  syncArtPill();
}
function toggleArtDock(forceOpen){
  const dock=document.getElementById('art-dock'),b=document.getElementById('art-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  artOpen=typeof forceOpen==='boolean'?forceOpen:!artOpen;
  if(artOpen)closeSideDocks('art');
  dock.classList.toggle('open',artOpen);
  b.classList.toggle('on',artOpen);
  if(artOpen){
    if(innerWidth<1640&&innerWidth>1080){insp.classList.add('shut');ib.classList.remove('on');}
    if(!curArt){artTab='library';loadArtifactLibrary();}
    renderArtDock();
  }else if(innerWidth>1080&&insp.classList.contains('shut')){
    insp.classList.remove('shut');ib.classList.add('on');
  }
  syncArtPill();
}
function toggleTerminal(){
  termOpen=!termOpen;
  document.getElementById('term-drawer').classList.toggle('open',termOpen);
  document.getElementById('term-btn').classList.toggle('on',termOpen);
  if(termOpen){loadTerminalState();setTimeout(()=>document.getElementById('td-in').focus(),40);}
}
function setDiffMode(m){
  diffMode=m;lastDiffSig='';
  document.getElementById('dm-uni').classList.toggle('active',m==='unified');
  document.getElementById('dm-spl').classList.toggle('active',m==='split');
  renderDiffDock();
}

/* Popovers & Pickers */
function closeAllPops(){document.querySelectorAll('.pop.open').forEach(p=>p.classList.remove('open'));document.querySelectorAll('.pill-trig.open,.proj-sel-btn.open,.ctx-ring-btn.open,.top-pill.open').forEach(b=>b.classList.remove('open'));}
function openPop(id,btn,keepOpen=false){
  const el=document.getElementById(id),was=!!(el&&el.classList.contains('open')&&btn&&btn.classList.contains('open'));
  closeAllPops();if(!el||(was&&!keepOpen))return;
  el.classList.add('open');if(btn)btn.classList.add('open');
  if(!btn)return;
  const r=btn.getBoundingClientRect(),pw=Math.max(228,el.offsetWidth||228);
  const left=Math.max(8,Math.min(innerWidth-pw-8,r.left<300?r.left:r.right-pw));
  if(r.top>innerHeight*0.45){
    el.style.bottom=Math.max(8,innerHeight-r.top+6)+'px';
    el.style.top='auto';
    el.style.maxHeight=Math.max(220,r.top-16)+'px';
  }else{
    el.style.top=Math.max(8,r.bottom+6)+'px';
    el.style.bottom='auto';
    el.style.maxHeight=Math.max(220,innerHeight-r.bottom-16)+'px';
  }
  el.style.left=left+'px';
}
document.addEventListener('click',e=>{
  if(!e.target.closest('.pop')&&!e.target.closest('.pill-trig')&&!e.target.closest('.proj-sel-btn')&&!e.target.closest('.ctx-item')&&!e.target.closest('.split-ed')&&!e.target.closest('.ctx-ring-btn')&&!e.target.closest('.top-pill'))closeAllPops();
  if(!e.target.closest('.ac-menu')&&e.target.id!=='inp')closeAc();
});

async function loadProjects(){
  const d=await api('/api/projects');
  if(Array.isArray(d.projects))projects=d.projects;
  syncProjBar();renderProjPop();
}
function syncProjBar(){
  const active=defaultWt||curWt||'';
  const found=projects.find(p=>p.path===active);
  const nm=found?found.name:baseName(active);
  const br=(found&&found.branch)||defaultBranch||'main';
  document.getElementById('sb-proj-ico').innerHTML=projFav(nm);
  document.getElementById('sb-proj-name').textContent=allRepos?'All Projects':nm;
  document.getElementById('sb-proj-br').textContent=allRepos?`${projects.length} repos`:br;
}
function renderProjPop(){
  const box=document.getElementById('proj-pop');if(!box)return;
  const active=defaultWt||curWt||'';
  box.innerHTML=`<div class="pop-lbl">Projects (Claude / Codex Workspaces)</div>`+
    projects.map(p=>{
      const on=!allRepos&&p.path===active;
      return `<button class="pop-opt ${on?'sel':''}" data-p="${esc(p.path)}" onclick="switchProject(this.dataset.p)">
        <span style="display:inline-flex;align-items:center;gap:7px;min-width:0">${projFav(p.name)}<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(p.name)}</span>${p.has_agents_md?'<span class="draft-pill">AGENTS</span>':''}</span>
        <span style="font:11px/1 ui-monospace,monospace;color:var(--fg-muted)">${on?'✓':esc(p.branch||'')}</span>
      </button>`;
    }).join('')+
    `<div class="pop-sep"></div>
     <button class="pop-opt ${allRepos?'sel':''}" onclick="closeAllPops();if(!allRepos)toggleAllRepos()"><span>🌐 Show threads across all projects</span><span>${allRepos?'✓':''}</span></button>
     <button class="pop-opt" style="color:var(--accent)" onclick="closeAllPops();addLocalProject()"><span>+ Add local Git project…</span><span></span></button>`;
}
function openProjPop(btn){loadProjects();openPop('proj-pop',btn);}
async function switchProject(path){
  closeAllPops();
  if(!path)return;
  saveCurDraft();
  allRepos=false;
  const sb=document.getElementById('scope-btn');
  if(sb){sb.textContent='Repo';sb.classList.remove('active');}
  defaultWt=path;curWt=path;curSid='';filesWt='';draftNew=false;
  await loadMeta(path);
  await loadProjects();
  await loadList();
  if(sbMode==='auto')loadAutomations();
  toast('Project: '+baseName(path));
}
async function addLocalProject(){
  const p=await openInputModal({title:'Add Local Project Workspace',sub:'Enter absolute path or ~/… path to any local repository or folder',placeholder:'~/Dev/my-repo',okText:'Add Project'});
  if(!p||!p.trim())return;
  const r=await api('/api/projects',{method:'POST',body:JSON.stringify({action:'add',path:p.trim()})});
  if(r.error)return toast(r.error);
  await loadProjects();
  if(r.path)await switchProject(r.path);
}

const EFF_ORDER=['low','medium','high','xhigh','max','ultra'];
const EFF_NAMES={low:'Low',medium:'Med',high:'High',xhigh:'XHigh',max:'Max',ultra:'Ultra'};
function fmtProviderName(p){
  const k=String(p||'').toLowerCase();
  const map={aihub:'AIHub',workbuddy:'WorkBuddy',cli:'Local CLI',anthropic:'Anthropic',openai:'OpenAI',google:'Google',deepseek:'DeepSeek',openrouter:'OpenRouter',xai:'xAI',gateway:'Gateway'};
  return map[k]||(p?p[0].toUpperCase()+p.slice(1):'Gateway');
}
function fmtCtxWin(n){
  const v=Number(n)||200000;
  return v>=1e6?(v%1e6===0?(v/1e6)+'M':(v/1e6).toFixed(1)+'M'):Math.round(v/1000)+'K';
}
function getModelMeta(id){
  const raw=String(id||activeModel||'default');
  const found=modelCatalog.find(m=>m&&m.id===raw);
  if(found)return found;
  const slash=raw.indexOf('/');
  const prov=raw.startsWith('cli:')?'cli':(slash>0?raw.slice(0,slash):'gateway');
  const disp=slash>0?raw.slice(slash+1):raw;
  return{id:raw,provider:prov,display_name:disp,context_window:200000,max_output_tokens:32000,reasoning_levels:EFF_ORDER};
}
function adaptEffortForModel(eff,meta){
  if(!eff)return '';
  const lvls=Array.isArray(meta?.reasoning_levels)?meta.reasoning_levels.filter(x=>EFF_ORDER.includes(x)):[];
  if(!lvls.length||lvls.includes(eff))return eff;
  const target=EFF_ORDER.indexOf(eff);
  if(target<0)return lvls[lvls.length-1]||'high';
  let best=lvls[0],bestD=99;
  for(const l of lvls){
    const idx=EFF_ORDER.indexOf(l),d=Math.abs(idx-target);
    if(d<bestD||(d===bestD&&idx>EFF_ORDER.indexOf(best))){best=l;bestD=d;}
  }
  return best;
}
function syncComposerPills(){
  const meta=getModelMeta(selModel||activeModel);
  const effUsed=adaptEffortForModel(selEffort,meta);
  const effLbl=EFF_NAMES[effUsed]||(effUsed?effUsed[0].toUpperCase()+effUsed.slice(1):'');
  document.getElementById('model-lbl').textContent=`${fmtProviderName(meta.provider)} / ${meta.display_name}${effLbl?' '+effLbl:''}`;
  const supEl=document.getElementById('eff-sup-lbl');
  if(supEl)supEl.textContent=`${fmtProviderName(meta.provider)} (${fmtCtxWin(meta.context_window)})`;
  const modeNames={auto:'⚡ Full Auto',review:'⛨ Review Edits',plan:'◈ Plan Only'};
  document.getElementById('role-lbl').textContent=modeNames[execMode]||'⚡ Full Auto';
  ['auto','review','plan'].forEach(k=>{
    const el=document.getElementById('ro-'+k);
    if(el){el.classList.toggle('sel',execMode===k);el.lastElementChild.textContent=execMode===k?'✓':'';}
  });
  const supLvls=Array.isArray(meta.reasoning_levels)?meta.reasoning_levels.filter(x=>EFF_ORDER.includes(x)):[];
  document.querySelectorAll('#eff-seg button').forEach(b=>{
    const be=b.dataset.e||'';
    const unsup=!!(be&&supLvls.length&&!supLvls.includes(be));
    b.classList.toggle('sel',be===(selEffort?effUsed:''));
    b.classList.toggle('unsup',unsup);
    if(unsup){
      const mapped=adaptEffortForModel(be,meta);
      b.title=`${EFF_NAMES[be]||be} adapts to ${EFF_NAMES[mapped]||mapped} on ${meta.display_name}`;
    }
  });
  document.getElementById('open-ed-lbl').textContent='Open in '+(ED_NAMES[editor]||'Editor');
  document.querySelectorAll('#ed-pop .pop-opt').forEach(b=>{const on=b.dataset.ed===editor;b.classList.toggle('sel',on);b.lastElementChild.textContent=on?'✓':'';});
}
function renderModelPop(){
  const box=document.getElementById('model-opts');
  if(!box)return;
  const defMeta=getModelMeta(activeModel);
  const defOn=selModel==='';
  let html=`<button class="pop-opt ${defOn?'sel':''}" data-m="" onclick="selModel='';syncComposerPills();renderModelPop();syncCtxRing(computeCtxMetrics().usedPct);closeAllPops()"><span>Default (${esc(fmtProviderName(defMeta.provider))} / ${esc(defMeta.display_name)})</span><span style="color:var(--accent)">${defOn?'✓':''}</span></button>`;
  const groups=new Map();
  for(const id of models){
    const meta=getModelMeta(id);
    const p=fmtProviderName(meta.provider);
    if(!groups.has(p))groups.set(p,[]);
    groups.get(p).push(meta);
  }
  for(const[prov,items]of groups){
    html+=`<div class="prov-grp-lbl">${esc(prov)}</div>`;
    for(const meta of items){
      const on=meta.id===selModel;
      html+=`<button class="pop-opt ${on?'sel':''}" data-m="${esc(meta.id)}" onclick="selModel=this.dataset.m;syncComposerPills();renderModelPop();syncCtxRing(computeCtxMetrics().usedPct);closeAllPops()"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(meta.display_name)}</span><span style="display:inline-flex;align-items:center;gap:6px;font:10.5px/1 var(--font-mono);color:var(--fg-muted);flex-shrink:0"><span>${esc(fmtCtxWin(meta.context_window))}</span><span style="color:var(--accent);min-width:10px">${on?'✓':''}</span></span></button>`;
    }
  }
  box.innerHTML=html;
}
function pickEffort(e){
  const meta=getModelMeta(selModel||activeModel);
  selEffort=e?adaptEffortForModel(e,meta):'';
  syncComposerPills();
}
async function pickExecMode(mode,quiet=false){
  execMode=['auto','review','plan'].includes(mode)?mode:'auto';
  selRole=execMode==='plan'?'plan':'code';
  syncComposerPills();closeAllPops();
  if(!quiet){
    const lbl={auto:'Full Auto',review:'Review Edits (gates file writes)',plan:'Plan Only (read-only)'}[execMode];
    toast('Mode: '+lbl);
    if(curSid&&detail&&!detail.running){
      await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'mode.set',params:{plan:execMode==='plan',gate_edits:execMode==='review'}})});
    }
  }
}
function cycleExecMode(){
  const order=['auto','review','plan'];
  pickExecMode(order[(order.indexOf(execMode)+1)%order.length]);
}
function pickEditor(ed){editor=ed;localStorage.setItem('twig_ed',ed);syncComposerPills();renderInspector();closeAllPops();}

/* Lightweight Single-Pass Client Syntax Highlighter (Code + Diffs) */
const SH_RE=/(\/\/[^\n]*|#[^\n]*)|("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*')|\b(fn|pub|let|mut|const|impl|struct|enum|trait|match|if|else|for|while|loop|return|use|mod|async|await|function|export|import|from|class|def|try|catch|None|Some|Ok|Err|true|false)\b|\b([A-Z][A-Za-z0-9_]{1,32})\b|\b(\d+(?:\.\d+)?)\b|[&<>"']/g;
function shCode(raw){
  return String(raw??'').replace(SH_RE,(m,cm,str,kw,ty,num)=>{
    if(cm)return `<span class="sh-cm">${esc(cm)}</span>`;
    if(str)return `<span class="sh-str">${esc(str)}</span>`;
    if(kw)return `<span class="sh-kw">${kw}</span>`;
    if(ty)return `<span class="sh-ty">${ty}</span>`;
    if(num)return `<span class="sh-num">${num}</span>`;
    return esc(m);
  });
}

/* Markdown + SVG + LaTeX + File Chips */
function svgDataUri(raw){try{const b=new TextEncoder().encode(raw);let s='';for(let i=0;i<b.length;i++)s+=String.fromCharCode(b[i]);return 'data:image/svg+xml;base64,'+btoa(s);}catch(_){return '';}}
const SYM={'\\alpha':'α','\\beta':'β','\\gamma':'γ','\\delta':'δ','\\theta':'θ','\\lambda':'λ','\\mu':'μ','\\pi':'π','\\sigma':'σ','\\omega':'ω','\\Delta':'Δ','\\Sigma':'∑','\\sum':'∑','\\prod':'∏','\\int':'∫','\\infty':'∞','\\pm':'±','\\times':'×','\\cdot':'·','\\leq':'≤','\\le':'≤','\\geq':'≥','\\ge':'≥','\\neq':'≠','\\ne':'≠','\\approx':'≈','\\to':'→','\\rightarrow':'→','\\Rightarrow':'⇒','\\in':'∈','\\forall':'∀','\\exists':'∃','\\partial':'∂','\\nabla':'∇'};
function fmtTex(s){
  let o=esc(s).replace(/\\frac\{([^{}]+)\}\{([^{}]+)\}/g,'($1)/($2)').replace(/\\sqrt\{([^{}]+)\}/g,'√($1)').replace(/\\text\{([^{}]+)\}/g,'$1');
  for(const[k,v]of Object.entries(SYM))o=o.split(k).join(v);
  return o.replace(/\^\{([^{}]+)\}/g,'<sup>$1</sup>').replace(/\^([0-9a-zA-Z])/g,'<sup>$1</sup>').replace(/_\{([^{}]+)\}/g,'<sub>$1</sub>').replace(/_([0-9a-zA-Z])/g,'<sub>$1</sub>');
}
function fmtFileLink(label,rawUrl){
  const clean=rawUrl.replace(/^file:\/\//,'');const[p,frag]=clean.split('#');
  const ln=frag?frag.replace(/^[Ll]/,'').split('-')[0]:'';
  return `<a class="file-chip" href="${esc(ideUri(p,ln))}" data-p="${esc(p)}" data-l="${esc(ln)}" onclick="return openFileRef(this.dataset.p,this.dataset.l,event)" oncontextmenu="return openFileCtxMenu(event,this.dataset.p,this.dataset.l)">${esc(label)}</a>`;
}
function fmtIn(s){
  const codes=[];
  let o=s.replace(/`([^`\n]+)`/g,(_,c)=>{
    const m=c.match(/^([A-Za-z0-9_./-]+\.[a-z]{1,6})(?::(\d+)|#L(\d+))?$/);
    if(m&&(c.includes('/')||m[2]||m[3]||/^(rs|ts|tsx|js|py|go|md|toml|json|html|css)$/.test(c.split('.').pop()))){
      const base=(curWt||defaultWt||'').replace(/\/$/,'');const abs=m[1].startsWith('/')?m[1]:`${base}/${m[1]}`;
      const ln=m[2]||m[3]||'';
      codes.push(`<a class="file-chip" href="${esc(ideUri(abs,ln))}" data-p="${esc(m[1])}" data-l="${esc(ln)}" onclick="return openFileRef(this.dataset.p,this.dataset.l,event)" oncontextmenu="return openFileCtxMenu(event,this.dataset.p,this.dataset.l)"><code>${esc(c)}</code></a>`);
    }else codes.push(`<code>${esc(c)}</code>`);
    return `\x00C${codes.length-1}\x00`;
  });
  o=esc(o)
    .replace(/\\\((.+?)\\\)/g,(_,m)=>`<span class="math-in">${fmtTex(m)}</span>`)
    .replace(/(^|[^\\$])\$([^\s$][^$\n]*?[^\s$]|[^\s$])\$/g,(all,p,m)=>/^[0-9.,]+$/.test(m)?all:`${p}<span class="math-in">${fmtTex(m)}</span>`)
    .replace(/\*\*(.+?)\*\*/g,'<strong>$1</strong>')
    .replace(/\[([^\]]+)\]\((file:\/\/[^\s)"']+)\)/g,(_,l,u)=>fmtFileLink(l,u))
    .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)"']+)\)/g,(_,l,u)=>`<a href="${u}" target="_blank" rel="noopener noreferrer">${l}</a>`);
  return o.replace(/\x00C(\d+)\x00/g,(_,i)=>codes[+i]);
}
function syncArtPill(){
  const btn=document.getElementById('art-btn'),lbl=document.getElementById('art-lbl');
  if(!btn)return;
  const pCnt=(detail&&Array.isArray(detail.artifacts))?detail.artifacts.length:0;
  const n=pCnt||artStore.length;
  btn.style.display='inline-flex';
  if(lbl)lbl.textContent=n>0?`Artifacts (${n})`:'Artifacts';
}
function resetArtStore(){
  artStore=[];artMap.clear();curArt=null;curArtIdx=-1;activeArtFrame=null;
  if(artOpen&&artTab!=='library')toggleArtDock(false);
  syncArtPill();
}
function registerArt(lang,raw){
  const key=lang+'::'+raw;
  if(artMap.has(key))return artMap.get(key);
  const id=artStore.length;
  artStore.push({lang,raw});
  if(artStore.length<500)artMap.set(key,id);
  syncArtPill();
  return id;
}
function renderMermaidSvg(raw){
  const lines=String(raw||'').split('\n').map(l=>l.trim()).filter(l=>l&&!l.startsWith('%%'));
  if(!lines.length)return '';
  const hdr=lines[0];
  const isLight=resolvedAppearance()==='light';
  const ac=palette==='claude'?(isLight?'#c96442':'#d97757'):palette==='codex'?'#10a37f':(isLight?'#4f46e5':'#6e7bf2');
  const nBg=isLight?'#ffffff':(palette==='claude'?'#22201d':palette==='codex'?'#212121':'#181b24');
  const nFg=isLight?'#18181b':'#eef0f6';
  const nSub=isLight?'#52525b':'#a1a1aa';
  const nBd=isLight?'#d4d4d8':'#3f3f46';
  const xmlEsc=s=>String(s||'').replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
  if(/^sequenceDiagram/i.test(hdr)){
    const parts=[],msgs=[];const pSet=new Map();
    const ensure=id=>{if(!pSet.has(id)){pSet.set(id,id);parts.push(id);}};
    for(const l of lines.slice(1)){
      const pm=l.match(/^participant\s+([^\s]+)(?:\s+as\s+(.+))?$/i);
      if(pm){pSet.set(pm[1],pm[2]||pm[1]);if(!parts.includes(pm[1]))parts.push(pm[1]);continue;}
      const mm=l.match(/^([^\s-]+?)\s*(->>|-->>|->|-->)\s*([^\s:]+)\s*:\s*(.+)$/);
      if(mm){ensure(mm[1]);ensure(mm[3]);msgs.push({a:mm[1],op:mm[2],b:mm[3],t:mm[4]});}
    }
    if(!parts.length)return '';
    const gap=156,w=Math.max(320,parts.length*gap+40),h=92+msgs.length*44;
    let g=`<defs><marker id="ma" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto"><path d="M0,1 L8,4 L0,7 z" fill="${ac}"/></marker></defs>`;
    parts.forEach((p,i)=>{
      const x=20+i*gap+gap/2,lbl=xmlEsc((pSet.get(p)||p).slice(0,22));
      g+=`<line x1="${x}" y1="44" x2="${x}" y2="${h-16}" stroke="${nBd}" stroke-dasharray="4 4"/>`;
      g+=`<rect x="${x-62}" y="12" width="124" height="30" rx="7" fill="${nBg}" stroke="${ac}"/><text x="${x}" y="31" text-anchor="middle" fill="${nFg}" font-family="system-ui,sans-serif" font-size="12" font-weight="600">${lbl}</text>`;
    });
    msgs.forEach((m,i)=>{
      const x1=20+parts.indexOf(m.a)*gap+gap/2,x2=20+parts.indexOf(m.b)*gap+gap/2,y=74+i*44;
      const dash=m.op.startsWith('--')?'stroke-dasharray="5 4"':'';
      g+=`<line x1="${x1}" y1="${y}" x2="${x2}" y2="${y}" stroke="${ac}" stroke-width="1.6" ${dash} marker-end="url(#ma)"/>`;
      g+=`<text x="${(x1+x2)/2}" y="${y-6}" text-anchor="middle" fill="${nSub}" font-family="ui-monospace,monospace" font-size="11">${xmlEsc(m.t.slice(0,38))}</text>`;
    });
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}">${g}</svg>`;
  }
  const lr=/\bLR\b/i.test(hdr);
  const nodes=new Map(),edges=[];
  const parseNode=rawTok=>{
    const m=rawTok.trim().match(/^([A-Za-z0-9_.-]+)(?:\s*[\[\(\{]+"?([^\]\)\}]+?)"?[\]\)\}]+)?$/);
    if(!m)return null;
    const id=m[1];if(!nodes.has(id))nodes.set(id,m[2]||id);else if(m[2])nodes.set(id,m[2]);
    return id;
  };
  for(const l of lines.slice(1)){
    if(/^(subgraph|end|style|classDef|class)\b/i.test(l))continue;
    const em=l.match(/^(.+?)\s*(?:-->|-\.->|==>|---)\s*(?:\|([^|]+)\|\s*)?(.+)$/);
    if(em){const a=parseNode(em[1]),b=parseNode(em[3]);if(a&&b)edges.push({a,b,lbl:em[2]||''});}
    else parseNode(l);
  }
  if(!nodes.size)return '';
  const rank=new Map();for(const k of nodes.keys())rank.set(k,0);
  for(let it=0;it<nodes.size;it++)for(const e of edges)rank.set(e.b,Math.max(rank.get(e.b)||0,Math.min(nodes.size,(rank.get(e.a)||0)+1)));
  const cols=new Map();
  for(const[k,r]of rank){if(!cols.has(r))cols.set(r,[]);cols.get(r).push(k);}
  const pos=new Map();let maxR=0,maxPer=1;
  for(const[r,arr]of cols){maxR=Math.max(maxR,r);maxPer=Math.max(maxPer,arr.length);arr.forEach((k,idx)=>pos.set(k,{r,idx,cnt:arr.length}));}
  const nw=152,nh=36,gx=lr?196:176,gy=lr?58:74;
  const w=lr?(maxR+1)*gx+32:Math.max(300,maxPer*gx+32),h=lr?Math.max(140,maxPer*gy+32):(maxR+1)*gy+28;
  const xy=k=>{const p=pos.get(k);return lr?{x:20+p.r*gx+nw/2,y:(h-(p.cnt-1)*gy)/2+p.idx*gy}:{x:(w-(p.cnt-1)*gx)/2+p.idx*gx,y:20+p.r*gy+nh/2};};
  let g=`<defs><marker id="fa" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto"><path d="M0,1 L8,4 L0,7 z" fill="${ac}"/></marker></defs>`;
  for(const e of edges){
    const p1=xy(e.a),p2=xy(e.b);
    const x1=lr?p1.x+nw/2:p1.x,y1=lr?p1.y:p1.y+nh/2,x2=lr?p2.x-nw/2:p2.x,y2=lr?p2.y:p2.y-nh/2;
    g+=`<path d="M${x1},${y1} C${(x1+x2)/2},${y1} ${(x1+x2)/2},${y2} ${x2},${y2}" fill="none" stroke="${ac}" stroke-width="1.6" marker-end="url(#fa)"/>`;
    if(e.lbl)g+=`<text x="${(x1+x2)/2}" y="${(y1+y2)/2-4}" text-anchor="middle" fill="${nSub}" font-family="system-ui,sans-serif" font-size="10.5">${xmlEsc(e.lbl.slice(0,24))}</text>`;
  }
  for(const[k,lbl]of nodes){
    const c=xy(k);
    g+=`<rect x="${c.x-nw/2}" y="${c.y-nh/2}" width="${nw}" height="${nh}" rx="8" fill="${nBg}" stroke="${nBd}" stroke-width="1.3"/>`;
    g+=`<text x="${c.x}" y="${c.y+4}" text-anchor="middle" fill="${nFg}" font-family="system-ui,sans-serif" font-size="12" font-weight="500">${xmlEsc(lbl.slice(0,22))}</text>`;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}">${g}</svg>`;
}
function openArtByIdx(id){
  const it=artStore[id];if(!it)return;
  curArt=it;curArtIdx=id;artTab='preview';
  toggleArtDock(true);
}
function onArtSelectChange(val){
  if(String(val).startsWith('pv:')&&curArt&&curArt.pArt){
    openPersistentArtifact(curArt.pArt.id,+String(val).slice(3));
  }else openArtByIdx(+val);
}
async function openPersistentArtifact(id,version){
  if(!id)return;
  const q=`id=${encodeURIComponent(id)}`+(version?`&v=${encodeURIComponent(version)}`:'');
  const d=await api('/api/artifacts?'+q);
  if(d.error)return toast(d.error);
  const key=`part::${d.id}`;
  const entry={lang:d.kind||'markdown',raw:d.content||'',pArt:d};
  let idx=artMap.get(key);
  if(idx==null){idx=artStore.length;artStore.push(entry);artMap.set(key,idx);}
  else artStore[idx]=entry;
  curArt=entry;curArtIdx=idx;artTab='preview';
  syncArtPill();toggleArtDock(true);
}
async function loadArtifactLibrary(){
  const d=await api('/api/artifacts');
  if(Array.isArray(d.items))artLib=d.items;
  if(artOpen&&artTab==='library')renderArtDock();
}
async function deletePersistentArtifact(id){
  const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'delete',id})});
  if(r.error)return toast(r.error);
  if(curArt?.pArt?.id===id){curArt=null;activeArtFrame=null;}
  toast('Deleted artifact');
  await loadArtifactLibrary();
  if(curSid)openSid(curSid,false,true);
}
async function approvePlanArtifact(id,version){
  const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'approve',id,version})});
  if(r.error)return toast(r.error);
  if(execMode==='plan')await pickExecMode('auto',true);
  toast('✓ Plan approved — executing step by step');
  if(curArt?.pArt?.id===id)curArt.pArt.approved_version=r.approved_version;
  lastHtml='';if(curSid)await openSid(curSid,false,true);
  if(artOpen)renderArtDock();
  if(r.prompt&&!(detail&&detail.running))await sendPrompt(r.prompt);
}
async function promptArtifactComment(id,version,target='',prefill=''){
  const p=curArt&&curArt.pArt;
  const aid=id||(p&&p.id);
  const aver=version||(p&&p.version)||1;
  if(!aid){
    toggleSideChat('Regarding the active preview: ');
    return;
  }
  const sub=target?`Target: ${target} (${aid} v${aver})`:`Artifact: ${aid} (v${aver}) — agent will surgically patch it`;
  const note=await openInputModal({title:'Comment & Revise Artifact',sub,placeholder:'Describe what to change or refine…',value:prefill,okText:'Send Revision'});
  if(!note||!note.trim())return;
  const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'comment',id:aid,version:aver,target:target||'',text:note.trim()})});
  if(r.error)return toast(r.error);
  if(detail&&detail.running){
    reviewNotes.push({loc:`artifact:${aid}${target?' ('+target+')':''}`,note:note.trim()});
    renderAttachments();
    toast('Queued artifact revision note in composer');
  }else if(r.prompt){
    await sendPrompt(r.prompt);
  }
}
window.addEventListener('message',async e=>{
  const d=e.data;
  if(d&&typeof d.__twig_vis_h==='number'&&d.vid!=null){
    const vf=document.getElementById('ivis-fr-'+d.vid);
    if(vf&&e.source===vf.contentWindow){
      vf.style.height=Math.min(800,Math.max(96,Math.ceil(d.__twig_vis_h)+8))+'px';
    }
    return;
  }
  if(!activeArtFrame||e.source!==activeArtFrame.frame.contentWindow)return;
  if(!d||!d.__twig_art||d.id!==activeArtFrame.id)return;
  const reply=(val,err)=>activeArtFrame?.frame?.contentWindow?.postMessage({__twig_art_res:true,reqId:d.reqId,value:val,error:err},'*');
  try{
    if(d.op==='db_get'){const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'kv_get',id:d.id,key:d.key})});reply(r.found?r.value:undefined,r.error);}
    else if(d.op==='db_set'){const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'kv_set',id:d.id,key:d.key,value:d.value})});reply(true,r.error);}
    else if(d.op==='db_del'){const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'kv_del',id:d.id,key:d.key})});reply(true,r.error);}
    else if(d.op==='db_all'){const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'kv_all',id:d.id})});reply(r.kv||{},r.error);}
    else if(d.op==='comment'){promptArtifactComment(d.id,curArt?.pArt?.version||1,d.target||'',d.text||'');reply(true);}
  }catch(err){reply(undefined,String(err));}
});
async function refreshLocalPorts(){
  const wt=curWt||defaultWt||'';
  const r=await api('/api/terminal'+(wt?'?wt='+encodeURIComponent(wt):''));
  if(Array.isArray(r.ports)){localPorts=r.ports;if(!activePort&&localPorts.length)activePort=localPorts[0];}
  if(artOpen&&artTab==='port')renderArtDock();
}
function setArtTab(t){artTab=t;renderArtDock();}
function toggleArtVp(){artVp=artVp==='desktop'?'mobile':'desktop';renderArtDock();}
function toggleArtWide(){
  artWide=!artWide;
  document.getElementById('art-dock').classList.toggle('wide',artWide);
  document.getElementById('av-wide')?.classList.toggle('active',artWide);
}
function renderArtDock(){
  if(!artOpen)return;
  document.getElementById('av-prev').classList.toggle('active',artTab==='preview');
  document.getElementById('av-src').classList.toggle('active',artTab==='source');
  document.getElementById('av-lib')?.classList.toggle('active',artTab==='library');
  document.getElementById('av-port')?.classList.toggle('active',artTab==='port');
  const vpBtn=document.getElementById('av-vp');
  vpBtn.textContent=artVp==='mobile'?'Mobile 375':'Desktop';
  vpBtn.classList.toggle('active',artVp==='mobile');
  const pArt=curArt&&curArt.pArt;
  const extLnk=document.getElementById('av-ext'),cmtBtn=document.getElementById('av-cmt');
  if(extLnk){
    extLnk.style.display=(pArt&&artTab!=='library'&&artTab!=='port')?'inline-flex':'none';
    if(pArt)extLnk.href=`/artifacts/${encodeURIComponent(pArt.id)}?v=${pArt.version||1}`;
  }
  if(cmtBtn)cmtBtn.style.display=(curArt&&artTab!=='library'&&artTab!=='port')?'inline-flex':'none';
  const selEl=document.getElementById('art-sel');
  if(selEl){
    if(artTab==='library'||artTab==='port')selEl.style.display='none';
    else if(pArt&&Array.isArray(pArt.versions)&&pArt.versions.length>0){
      selEl.style.display='inline-block';
      selEl.innerHTML=pArt.versions.map(v=>`<option value="pv:${v.version}" ${v.version===pArt.version?'selected':''}>v${v.version} - ${esc(v.label||'')}</option>`).join('');
    }else{
      selEl.style.display=artStore.length>1?'inline-block':'none';
      if(artStore.length>1)selEl.innerHTML=artStore.map((a,i)=>`<option value="${i}" ${i===curArtIdx?'selected':''}>#${i+1}/${artStore.length} (${esc(a.lang.toUpperCase())})</option>`).join('');
    }
  }
  const box=document.getElementById('art-canvas');
  if(artTab==='port'){
    activeArtFrame=null;
    const p=activePort||localPorts[0]||0;
    document.getElementById('art-title').textContent=p?`Live Port :${p}`:'Live Port Preview';
    const pills=localPorts.map(pt=>`<button class="f-pill ${pt===p?'active':''}" onclick="activePort=${pt};renderArtDock()">:${pt}</button>`).join('');
    box.innerHTML=`<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:8px">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap">
        <div style="display:flex;align-items:center;gap:4px;flex-wrap:wrap">${pills||'<span style="font-size:12px;color:var(--fg-muted)">No local servers detected</span>'}</div>
        <div style="display:flex;align-items:center;gap:4px">
          <input class="stg-in" id="port-custom-in" type="number" min="1024" max="65535" placeholder="port" value="${p||''}" style="width:76px;height:24px;font-family:var(--font-mono)" onkeydown="if(event.key==='Enter'){activePort=+this.value||0;renderArtDock();}">
          <button class="btn-xs" onclick="activePort=+(document.getElementById('port-custom-in')?.value||0);renderArtDock()">Go</button>
          <button class="btn-xs" onclick="refreshLocalPorts()">↻ Scan</button>
          ${p?`<a class="btn-xs" href="http://localhost:${p}" target="_blank" rel="noopener noreferrer" style="text-decoration:none">↗</a>`:''}
        </div>
      </div>
      ${p?`<iframe class="art-iframe${artVp==='mobile'?' mob':''}" style="flex:1" src="http://localhost:${p}"></iframe>`:`<div style="flex:1;display:flex;align-items:center;justify-content:center;color:var(--fg-muted);font-size:13px">Start a local dev server in Terminal or enter a localhost port above.</div>`}
    </div>`;
    return;
  }
  if(artTab==='library'){
    activeArtFrame=null;
    document.getElementById('art-title').textContent='Artifacts Library';
    const ico=k=>k==='plan'?'📋':k==='html'?'⚡':(k==='svg'||k==='mermaid')?'◈':'📄';
    const curItems=artLib.filter(x=>curSid&&x.sid===curSid);
    const othItems=artLib.filter(x=>!curSid||x.sid!==curSid);
    const rowHtml=a=>`<div class="art-card ${a.kind==='plan'?'plan':''}" style="cursor:pointer" data-id="${esc(a.id)}" onclick="openPersistentArtifact(this.dataset.id)">
      <div style="min-width:0;flex:1">
        <div style="display:flex;align-items:center;gap:6px"><strong style="font-size:13px;color:var(--fg)">${ico(a.kind)} ${esc(a.title)}</strong><span class="f-pill" style="height:19px;font-size:10.5px">v${a.version} / ${esc(a.kind)}</span>${a.kv_keys?`<span class="f-pill" style="height:19px;font-size:10.5px;color:var(--ok)">db:${a.kv_keys}</span>`:''}</div>
        <div style="font-size:11.5px;color:var(--fg-muted);margin-top:2px">${esc(a.label||a.id)}</div>
      </div>
      <div style="display:flex;align-items:center;gap:5px" onclick="event.stopPropagation()">
        <a class="btn-xs" href="/artifacts/${encodeURIComponent(a.id)}" target="_blank" rel="noopener noreferrer" style="text-decoration:none" title="Open standalone app">↗</a>
        <button class="icon-btn" data-id="${esc(a.id)}" onclick="deletePersistentArtifact(this.dataset.id)" title="Delete artifact">×</button>
      </div>
    </div>`;
    let lHtml='<div class="art-lib-list">';
    if(curItems.length){lHtml+=`<div class="stg-sub" style="font-weight:600">Current Thread (${curItems.length})</div>`+curItems.map(rowHtml).join('');}
    if(othItems.length){lHtml+=`<div class="stg-sub" style="font-weight:600;margin-top:6px">All Saved Artifacts (${othItems.length})</div>`+othItems.map(rowHtml).join('');}
    if(!artLib.length)lHtml+='<div style="color:var(--fg-muted);font-size:13px;padding:12px 4px">No persistent artifacts yet. Ask the agent to create an interactive HTML app, architecture diagram, walkthrough, or plan!</div>';
    lHtml+='</div>';
    box.innerHTML=lHtml;
    return;
  }
  if(!curArt){box.innerHTML='<div style="color:var(--fg-muted);font-size:13px">Select an artifact from Library or click ▶ Preview on any artifact card or code block.</div>';return;}
  document.getElementById('art-title').textContent=pArt?`${pArt.title} (v${pArt.version})`:`${curArt.lang.toUpperCase()} Preview`;
  if(artTab==='source'){
    activeArtFrame=null;
    box.innerHTML=`<div class="code-box" style="width:100%;height:100%;margin:0;overflow:auto"><pre><code>${shCode(curArt.raw)}</code></pre></div>`;
    return;
  }
  if(curArt.lang==='codefile'){
    activeArtFrame=null;
    const m=curArt.meta||{};
    const edHref=ideUri(m.abs_path||m.path||'',m.line||'');
    box.innerHTML=`<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:8px">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;font-size:12px">
        <span style="font-family:ui-monospace,monospace;color:var(--fg)">${esc(m.path||'file')}${m.line?':'+m.line:''} <span style="color:var(--fg-muted)">(lines ${m.start_line||1}-${m.end_line||1} of ${m.total_lines||1})</span></span>
        <a class="btn-xs" style="text-decoration:none" href="${esc(edHref)}">Open in ${esc(ED_NAMES[editor]||'IDE')}${m.line?' :'+m.line:''} ↗</a>
      </div>
      <div class="code-box" style="width:100%;flex:1;margin:0;overflow:auto"><pre><code>${shCode(curArt.raw)}</code></pre></div>
    </div>`;
    return;
  }
  if(curArt.lang==='markdown'||curArt.lang==='plan'){
    activeArtFrame=null;
    const isPlan=curArt.lang==='plan'||(pArt&&pArt.request_feedback);
    const planBanner=(pArt&&isPlan)?`<div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding:8px 12px;margin-bottom:12px;border-radius:9px;background:var(--bg);border:1px solid var(--border-hi)">
      <span style="font-size:12px;color:var(--fg-dim)">${pArt.approved_version===pArt.version?`✓ Approved v${pArt.version}`:'Review plan sections or click 💬 to request changes before executing'}</span>
      ${pArt.approved_version===pArt.version?'':`<button class="btn-pri" style="height:26px;font-size:12px" data-id="${esc(pArt.id)}" data-v="${pArt.version}" onclick="approvePlanArtifact(this.dataset.id,+this.dataset.v)">✓ Approve &amp; Proceed</button>`}
    </div>`:'';
    let docHtml=fmtMd(curArt.raw);
    if(pArt){
      docHtml=docHtml.replace(/<h([234])>([\s\S]*?)<\/h\1>/g,(_,lv,inner)=>{
        const plain=inner.replace(/<[^>]+>/g,'').trim().slice(0,80);
        return `<h${lv}><span>${inner}</span><button class="meta-lnk" style="font-size:11px;font-weight:500" data-id="${esc(pArt.id)}" data-v="${pArt.version}" data-t="${esc(plain)}" onclick="promptArtifactComment(this.dataset.id,+this.dataset.v,this.dataset.t)">💬 Comment</button></h${lv}>`;
      });
    }
    box.innerHTML=`<div class="art-doc-view">${planBanner}${docHtml}</div>`;
    return;
  }
  if(curArt.lang==='image'){
    activeArtFrame=null;
    box.innerHTML=`<img src="${esc(curArt.raw)}" alt="preview" style="max-width:100%;max-height:100%;border-radius:10px;border:1px solid var(--border)">`;
    return;
  }
  if(curArt.lang==='svg'||curArt.lang==='mermaid'){
    activeArtFrame=null;
    const svg=curArt.lang==='mermaid'?renderMermaidSvg(curArt.raw):curArt.raw;
    const uri=svgDataUri(svg);
    box.innerHTML=uri?`<div class="svg-card" style="width:100%;margin:0"><img src="${uri}" alt="diagram" style="margin:0 auto"></div>`:`<pre>${esc(curArt.raw)}</pre>`;
    return;
  }
  box.innerHTML='';
  const fr=document.createElement('iframe');
  fr.className='art-iframe'+(artVp==='mobile'?' mob':'');
  fr.setAttribute('sandbox','allow-scripts');
  fr.srcdoc=(pArt&&pArt.injected_html)?pArt.injected_html:curArt.raw;
  box.appendChild(fr);
  activeArtFrame=pArt?{frame:fr,id:pArt.id}:null;
}
function downloadArt(){
  if(!curArt)return toast('No active artifact');
  const ext=curArt.lang==='mermaid'?'svg':curArt.lang==='svg'?'svg':(curArt.lang==='markdown'||curArt.lang==='plan')?'md':'html';
  const body=curArt.lang==='mermaid'?(renderMermaidSvg(curArt.raw)||curArt.raw):curArt.raw;
  const mime=ext==='svg'?'image/svg+xml':ext==='md'?'text/markdown':'text/html';
  const name=curArt.pArt?`${curArt.pArt.id}-v${curArt.pArt.version||1}.${ext}`:`artifact.${ext}`;
  const blob=new Blob([body],{type:mime});
  const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download=name;a.click();
}

function buildVisualThemeDoc(rawHtml,vid){
  const cs=getComputedStyle(document.documentElement);
  const g=k=>cs.getPropertyValue(k).trim();
  const bg=g('--bg')||'#1a1917',fg=g('--fg')||'#ece9e2',card=g('--card')||'#22201d',muted=g('--hover')||'#2a2824',mfg=g('--fg-muted')||'#9c978d',bd=g('--border-hi')||'rgba(255,255,255,.14)',pri=g('--accent')||'#d97757',pfg=g('--accent-fg')||'#ffffff';
  const tokCss=`:root{--background:${bg};--foreground:${fg};--card:${card};--card-foreground:${fg};--muted:${muted};--muted-foreground:${mfg};--border:${bd};--primary:${pri};--primary-foreground:${pfg};--chart-1:${pri};--chart-2:#34d399;--chart-3:#38bdf8;--chart-4:#f59e0b;--chart-5:#a855f7}html,body{margin:0;padding:0;background:transparent;color:var(--foreground);font:400 13.5px/1.5 system-ui,-apple-system,sans-serif}*{box-sizing:border-box}`;
  const resizeJs=`<script>(function(){var send=function(){var h=Math.max(document.documentElement.scrollHeight||0,document.body?document.body.scrollHeight:0);parent.postMessage({__twig_vis_h:h,vid:${JSON.stringify(vid)}},'*');};window.addEventListener('load',send);if(window.ResizeObserver&&document.documentElement)new ResizeObserver(send).observe(document.documentElement);setTimeout(send,80);})();<\/script>`;
  if(/<head[\s>]/i.test(rawHtml))return rawHtml.replace(/<head([^>]*)>/i,`<head$1><style>${tokCss}</style>`)+resizeJs;
  return`<!doctype html><html><head><meta charset="utf-8"><style>${tokCss}</style></head><body><div style="padding:12px">${rawHtml}</div>${resizeJs}</body></html>`;
}
async function hydrateInlineVisuals(){
  const cards=document.querySelectorAll('.inline-visual-card[data-vis-idx]');
  for(const card of cards){
    if(card.dataset.hydrated==='1')continue;
    card.dataset.hydrated='1';
    const idx=+card.dataset.visIdx,spec=inlineVisStore[idx];if(!spec)continue;
    const fr=card.querySelector('iframe');if(!fr)continue;
    let html=spec.raw||'';
    if(!html&&spec.artId){
      const d=await api('/api/artifacts?id='+encodeURIComponent(spec.artId));
      if(!d.error)html=d.injected_html||d.content||'';
    }
    if(html)fr.srcdoc=buildVisualThemeDoc(html,idx);
  }
}

function fmtMd(src){
  const lines=(src||'').replace(/\r\n/g,'\n').split('\n');
  let out='',i=0;
  while(i<lines.length){
    const ln=lines[i],tr=ln.trim();
    const vm=tr.match(/^::(?:twig|orca)-visual\{([^}]*)\}\s*$/);
    if(vm){
      const kv=vm[1],idM=kv.match(/(?:id|file)\s*=\s*"([^"]+)"/),tM=kv.match(/title\s*=\s*"([^"]+)"/);
      const artId=idM?idM[1]:'',ttl=tM?tM[1]:(artId||'Interactive Visual');
      const vIdx=inlineVisStore.length;inlineVisStore.push({artId,title:ttl,raw:''});
      out+=`<div class="inline-visual-card" data-vis-idx="${vIdx}"><div class="inline-visual-bar"><strong style="color:var(--fg)">◈ ${esc(ttl)}</strong><span style="display:inline-flex;gap:8px">${artId?`<button class="meta-lnk" style="color:var(--accent)" data-id="${esc(artId)}" onclick="openPersistentArtifact(this.dataset.id)">▶ Dock</button><a class="meta-lnk" style="text-decoration:none" href="/artifacts/${encodeURIComponent(artId)}" target="_blank" rel="noopener noreferrer">↗ Open</a>`:''}</span></div><iframe class="inline-visual-frame" id="ivis-fr-${vIdx}" sandbox="allow-scripts"></iframe></div>`;
      i++;continue;
    }
    if(tr.startsWith('<agent-embed')){
      const tM=tr.match(/title\s*=\s*"([^"]+)"/);const ttl=tM?tM[1]:'Interactive Visual';
      let buf=[];
      if(tr.includes('</agent-embed>')){
        buf.push(tr.replace(/^<agent-embed[^>]*>/,'').replace(/<\/agent-embed>\s*$/,''));i++;
      }else{
        const firstRest=ln.replace(/^\s*<agent-embed[^>]*>/,'');if(firstRest.trim())buf.push(firstRest);
        i++;while(i<lines.length&&!lines[i].includes('</agent-embed>')){buf.push(lines[i]);i++;}
        if(i<lines.length){const tail=lines[i].replace(/<\/agent-embed>.*$/,'');if(tail.trim())buf.push(tail);i++;}
      }
      const rawEmb=buf.join('\n');
      const aid=registerArt('html',rawEmb);
      const vIdx=inlineVisStore.length;inlineVisStore.push({artId:'',title:ttl,raw:rawEmb});
      out+=`<div class="inline-visual-card" data-vis-idx="${vIdx}"><div class="inline-visual-bar"><strong style="color:var(--fg)">◈ ${esc(ttl)}</strong><button class="meta-lnk" style="color:var(--accent)" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">▶ Dock</button></div><iframe class="inline-visual-frame" id="ivis-fr-${vIdx}" sandbox="allow-scripts"></iframe></div>`;
      continue;
    }
    if(tr.startsWith('```')){
      const lang=tr.slice(3).trim().toLowerCase();i++;let buf=[];
      while(i<lines.length&&!lines[i].trim().startsWith('```')){buf.push(lines[i]);i++;}
      i++;
      const raw=buf.join('\n');
      if(lang==='math'||lang==='latex'||lang==='tex')out+=`<div class="math-blk">${fmtTex(raw)}</div>`;
      else if(lang==='mermaid'){
        const aid=registerArt('mermaid',raw),svg=renderMermaidSvg(raw),uri=svg?svgDataUri(svg):'';
        out+=uri?`<div class="code-box"><div class="code-bar"><span>mermaid diagram</span><span style="display:inline-flex;gap:10px"><button class="meta-lnk" style="color:var(--accent)" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">▶ Preview</button><button class="meta-lnk" data-aid="${aid}" onclick="copyText(artStore[+this.dataset.aid].raw,'Copied mermaid',this)">Copy</button></span></div><div style="padding:14px;background:var(--card)"><img src="${uri}" alt="mermaid diagram" style="max-width:100%;height:auto;display:block;margin:0 auto"></div></div>`:`<div class="code-box"><pre><code>${esc(raw)}</code></pre></div>`;
      }else if(lang==='svg'||raw.trim().startsWith('<svg')){
        const aid=registerArt('svg',raw),uri=svgDataUri(raw);
        out+=uri?`<div class="code-box"><div class="code-bar"><span>svg</span><span style="display:inline-flex;gap:10px"><button class="meta-lnk" style="color:var(--accent)" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">▶ Preview</button><button class="meta-lnk" data-aid="${aid}" onclick="copyText(artStore[+this.dataset.aid].raw,'Copied svg',this)">Copy</button></span></div><div style="padding:14px;background:var(--card)"><img src="${uri}" alt="diagram" style="max-width:100%;height:auto;display:block"></div></div>`:`<div class="code-box"><pre><code>${esc(raw)}</code></pre></div>`;
      }else{
        const isHtml=lang==='html'||lang==='htm';
        const aid=isHtml?registerArt('html',raw):-1;
        const lnCnt=buf.length,longCls=lnCnt>32?' collapsed':'';
        const prevBtn=isHtml?`<button class="meta-lnk" style="color:var(--accent);font-weight:600" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">▶ Preview</button>`:'';
        const expBar=lnCnt>32?`<button class="code-exp-bar" onclick="const b=this.closest('.code-box');b.classList.toggle('collapsed');this.textContent=b.classList.contains('collapsed')?'↕ Expand all ${lnCnt} lines':'↑ Collapse'">↕ Expand all ${lnCnt} lines</button>`:'';
        out+=`<div class="code-box${longCls}"><div class="code-bar"><span>${esc(lang||'code')} (${lnCnt}L)</span><span style="display:inline-flex;gap:10px">${prevBtn}<button class="meta-lnk" onclick="this.closest('.code-box').classList.toggle('wrap')">Wrap</button><button class="meta-lnk" onclick="copyText(this.closest('.code-bar').nextElementSibling.textContent,'Copied code',this)">Copy</button></span></div><pre><code>${shCode(raw)}</code></pre>${expBar}</div>`;
      }
      continue;
    }
    if(tr.startsWith('$$')||tr.startsWith('\\[')){
      const cl=tr.startsWith('$$')?'$$':'\\]';
      if(tr.length>2&&tr.endsWith(cl)){out+=`<div class="math-blk">${fmtTex(tr.slice(2,-2))}</div>`;i++;continue;}
      let buf=[tr.slice(2)];i++;
      while(i<lines.length&&!lines[i].trim().endsWith(cl)){buf.push(lines[i]);i++;}
      if(i<lines.length){buf.push(lines[i].trim().slice(0,-2));i++;}
      out+=`<div class="math-blk">${fmtTex(buf.join(' '))}</div>`;continue;
    }
    if(tr.includes('|')&&i+1<lines.length&&/^\|?[\s:-]+\|[\s|:-]*$/.test(lines[i+1].trim())){
      const cells=r=>r.trim().replace(/^\||\|$/g,'').split('|').map(c=>c.trim());
      const hdr=cells(ln);i+=2;let rows='';
      while(i<lines.length&&lines[i].trim().includes('|')){rows+=`<tr>${cells(lines[i]).map(c=>`<td>${fmtIn(c)}</td>`).join('')}</tr>`;i++;}
      out+=`<table><thead><tr>${hdr.map(c=>`<th>${fmtIn(c)}</th>`).join('')}</tr></thead><tbody>${rows}</tbody></table>`;continue;
    }
    if(!tr){i++;continue;}
    const hm=tr.match(/^(#{1,4})\s+(.+)$/);
    if(hm){const lv=hm[1].length+1;out+=`<h${lv}>${fmtIn(hm[2])}</h${lv}>`;i++;continue;}
    if(/^[-*]\s+/.test(tr)){
      let items='';while(i<lines.length&&/^[-*]\s+/.test(lines[i].trim())){items+=`<li>${fmtIn(lines[i].trim().replace(/^[-*]\s+/,''))}</li>`;i++;}
      out+=`<ul>${items}</ul>`;continue;
    }
    out+=`<p>${fmtIn(ln)}</p>`;i++;
  }
  return out;
}

/* Diff Parser + Granular Line Review Comments */
function intralineDiff(a,b){
  let p=0,la=a.length,lb=b.length,lim=Math.min(la,lb);
  while(p<lim&&a[p]===b[p])p++;
  let s=0,rem=Math.min(la-p,lb-p);
  while(s<rem&&a[la-1-s]===b[lb-1-s])s++;
  if(p+s<2)return null;
  return[
    `${esc(a.slice(0,p))}<mark class="d-int-del">${esc(a.slice(p,la-s))}</mark>${esc(a.slice(la-s))}`,
    `${esc(b.slice(0,p))}<mark class="d-int-add">${esc(b.slice(p,lb-s))}</mark>${esc(b.slice(lb-s))}`
  ];
}
function parseDiffFiles(rawDiff){
  if(!rawDiff||!rawDiff.trim())return[];
  return rawDiff.split(/(?=^diff --git )/m).filter(Boolean).map((c,idx)=>{
    const m=c.match(/^diff --git a\/(.+?) b\/(.+)$/m);
    const name=m?m[2]:`patch-${idx+1}`;
    let ins=0,del=0,oLn=0,nLn=0,rows=[];
    for(const l of c.split('\n')){
      if(l.startsWith('diff --git')||l.startsWith('index ')||l.startsWith('--- ')||l.startsWith('+++ '))continue;
      const hm=l.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@(.*)$/);
      if(hm){oLn=+hm[1];nLn=+hm[2];rows.push({t:'h',txt:l});continue;}
      if(l.startsWith('+')){ins++;rows.push({t:'a',o:'',n:nLn++,txt:l.slice(1)});}
      else if(l.startsWith('-')){del++;rows.push({t:'d',o:oLn++,n:'',txt:l.slice(1)});}
      else{rows.push({t:'c',o:oLn++,n:nLn++,txt:l.startsWith(' ')?l.slice(1):l});}
    }
    for(let i=0;i+1<rows.length;i++){
      if(rows[i].t==='d'&&rows[i+1].t==='a'){
        const pair=intralineDiff(rows[i].txt,rows[i+1].txt);
        if(pair){rows[i].hl=pair[0];rows[i+1].hl=pair[1];i++;}
      }
    }
    return{idx,name,ins,del,rows};
  });
}
async function addLineReview(file,ln){
  const note=await openInputModal({title:`Review comment · ${file}:${ln}`,sub:'Attached automatically to your next prompt',placeholder:'Describe what should change on this line…',okText:'Queue Comment'});
  if(!note||!note.trim())return;
  reviewNotes.push({loc:`${file}:${ln}`,note:note.trim()});
  renderAttachments();
  toast(`Queued comment on ${file}:${ln}`);
}
async function discardFileChanges(file){
  const ok=await openInputModal({title:`Discard changes in ${file}?`,sub:'Reverts uncommitted modifications in this single file back to HEAD.',okText:'Discard File',confirmOnly:true});
  if(!ok)return;
  const r=await api('/api/discard',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,file})});
  if(r.error)return toast(r.error);
  toast(`Reverted ${file}`);lastDiffSig='';
  if(curSid)openSid(curSid);else await loadMeta();
  loadList();
}
function isTestFilePath(p){
  return/(?:^|\/)(?:tests?|__tests__|spec)\/|\.(?:test|spec)\.[a-z0-9]+$|_test\.(?:rs|go|py)$/i.test(p||'');
}
async function fetchScopedDiffIfNeeded(){
  const needCustom=diffScope!=='uncommitted'||diffIgnoreWs;
  if(!needCustom){scopedDiffText=null;scopedDiffKey='';return;}
  const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
  const key=`${curSid}::${wt}::${diffScope}::${diffIgnoreWs?1:0}`;
  if(key===scopedDiffKey&&scopedDiffText!==null)return;
  scopedDiffKey=key;
  const r=await api(`/api/diff?sid=${encodeURIComponent(curSid||'')}&wt=${encodeURIComponent(wt)}&scope=${encodeURIComponent(diffScope)}&ignore_ws=${diffIgnoreWs?1:0}`);
  if(!r.error){
    scopedDiffText=r.diff||'';
    scopedDiffTurns=r.turn_count||0;
    lastDiffSig='';
    renderDiffDock();
  }
}
function setDiffScope(sc){diffScope=sc||'uncommitted';scopedDiffKey='';lastDiffSig='';fetchScopedDiffIfNeeded().then(()=>renderDiffDock());}
function toggleDiffWs(){diffIgnoreWs=!diffIgnoreWs;document.getElementById('df-ws')?.classList.toggle('active',diffIgnoreWs);scopedDiffKey='';lastDiffSig='';fetchScopedDiffIfNeeded().then(()=>renderDiffDock());}
function toggleDiffHideTests(){diffHideTests=!diffHideTests;document.getElementById('df-tests')?.classList.toggle('active',diffHideTests);lastDiffSig='';renderDiffDock();}
function toggleViewedFile(sig){viewedDiffFiles[sig]=!viewedDiffFiles[sig];lastDiffSig='';renderDiffDock();}
function renderDiffDock(){
  if(!diffOpen)return;
  const snapCnt=Math.max(scopedDiffTurns,((detail&&detail.snapshots)||[]).filter(Boolean).length);
  const scopeSel=document.getElementById('dd-scope');
  if(scopeSel){
    let opts=`<option value="uncommitted" ${diffScope==='uncommitted'?'selected':''}>Uncommitted</option><option value="branch" ${diffScope==='branch'?'selected':''}>Branch vs base</option>`;
    for(let t=1;t<=snapCnt;t++){const v=`turn:${t}`;opts+=`<option value="${v}" ${diffScope===v?'selected':''}>Turn ${t}</option>`;}
    scopeSel.innerHTML=opts;
  }
  if((diffScope!=='uncommitted'||diffIgnoreWs)&&scopedDiffText===null){fetchScopedDiffIfNeeded();return;}
  const raw=(diffScope!=='uncommitted'||diffIgnoreWs)?(scopedDiffText||''):((detail&&detail.diff)||'');
  const sig=`${diffMode}::${diffScope}::${diffIgnoreWs?1:0}::${diffHideTests?1:0}::${JSON.stringify(viewedDiffFiles)}::${raw}`;
  if(sig===lastDiffSig)return;
  lastDiffSig=sig;
  let files=parseDiffFiles(raw);
  if(diffHideTests)files=files.filter(f=>!isTestFilePath(f.name));
  const totA=files.reduce((s,f)=>s+f.ins,0),totD=files.reduce((s,f)=>s+f.del,0);
  document.getElementById('dd-stat').innerHTML=files.length?`<span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span>`:'clean';
  document.getElementById('dd-files').innerHTML=files.map(f=>`<button class="df-pill" onclick="document.getElementById('dfb-${f.idx}')?.scrollIntoView({behavior:'smooth'})"><span>${esc(f.name.split('/').pop())}</span><span class="c-add">+${f.ins}</span><span class="c-del">-${f.del}</span></button>`).join('');
  if(!files.length){document.getElementById('dd-body').innerHTML=`<div style="padding:24px;color:var(--fg-muted);font-size:13px">No changes in ${esc(diffScope)} scope.</div>`;return;}
  document.getElementById('dd-body').innerHTML=files.map(f=>{
    const abs=`${(curWt||defaultWt||'').replace(/\/$/,'')}/${f.name}`;
    const vSig=`${f.name}::${f.ins}:${f.del}`;
    const isViewed=!!viewedDiffFiles[vSig];
    let trs='';
    for(const r of f.rows){
      const ln=r.n||r.o||1;
      const codeHtml=r.hl||shCode(r.txt);
      const cmtBtn=`<button class="d-cmt-btn" data-f="${esc(f.name)}" data-l="${ln}" onclick="event.stopPropagation();addLineReview(this.dataset.f,this.dataset.l)" title="Comment on line ${ln}">+</button>`;
      if(diffMode==='split'){
        if(r.t==='h')trs+=`<tr class="d-hunk-row"><td colspan="4">${esc(r.txt)}</td></tr>`;
        else if(r.t==='d')trs+=`<tr><td class="d-ln" style="background:var(--del-num);color:var(--err)">${cmtBtn}${r.o}</td><td style="background:var(--del-line)">${codeHtml}</td><td class="d-ln"></td><td></td></tr>`;
        else if(r.t==='a')trs+=`<tr><td class="d-ln"></td><td></td><td class="d-ln" style="background:var(--add-num);color:var(--ok)">${cmtBtn}${r.n}</td><td style="background:var(--add-line)">${codeHtml}</td></tr>`;
        else trs+=`<tr><td class="d-ln">${r.o}</td><td>${codeHtml}</td><td class="d-ln">${cmtBtn}${r.n}</td><td>${codeHtml}</td></tr>`;
      }else{
        if(r.t==='h')trs+=`<tr class="d-hunk-row"><td colspan="3">${esc(r.txt)}</td></tr>`;
        else{
          const cls=r.t==='a'?'d-add-row':r.t==='d'?'d-del-row':'';
          const pfx=r.t==='a'?'+':r.t==='d'?'-':' ';
          trs+=`<tr class="${cls}"><td class="d-ln">${r.o}</td><td class="d-ln">${cmtBtn}${r.n}</td><td>${pfx}${codeHtml}</td></tr>`;
        }
      }
    }
    const cols=diffMode==='split'?'<colgroup><col style="width:44px"><col><col style="width:44px"><col></colgroup>':'<colgroup><col style="width:44px"><col style="width:44px"><col></colgroup>';
    return `<div class="df-block ${isViewed?'viewed':''}" id="dfb-${f.idx}">
      <div class="df-hdr">
        <a class="file-chip" style="background:none;padding:0" href="${esc(ideUri(abs,''))}">${esc(f.name)}</a>
        <div style="display:flex;align-items:center;gap:10px">
          <label style="display:inline-flex;align-items:center;gap:4px;font-size:11px;color:var(--fg-muted);cursor:pointer"><input type="checkbox" ${isViewed?'checked':''} data-vs="${esc(vSig)}" onchange="toggleViewedFile(this.dataset.vs)"> Viewed</label>
          ${diffScope==='uncommitted'?`<button class="meta-lnk" style="color:var(--err)" data-f="${esc(f.name)}" onclick="discardFileChanges(this.dataset.f)" title="Revert uncommitted changes in this file">↺ Discard</button>`:''}
          <button class="meta-lnk" data-f="${esc(f.name)}" onclick="copyText(this.dataset.f,'Copied path',this)">Copy path</button>
          <span><span class="c-add">+${f.ins}</span> <span class="c-del">-${f.del}</span></span>
        </div>
      </div>
      <table class="d-table">${cols}<tbody>${trs}</tbody></table>
    </div>`;
  }).join('');
}

/* Metadata, Project-Grouped Sidebar & Dynamic Tab Title */
async function loadMeta(explicitWt){
  const qWt=explicitWt||curWt||defaultWt||'';
  const m=await api('/api/meta'+(qWt?'?wt='+encodeURIComponent(qWt):''));
  if(m.version)document.getElementById('ver').textContent='v'+m.version;
  if(m.default_repo){defaultWt=m.default_repo;if(!curWt)curWt=defaultWt;}
  if(typeof m.branch==='string')defaultBranch=m.branch||'main';
  if(typeof m.diff==='string'){defaultDiff=m.diff;if(!curSid&&detail){detail.diff=defaultDiff;lastDiffSig='';}}
  if(m.active_model)activeModel=m.active_model;
  if(!effortInit){effortInit=true;if(m.effort)selEffort=m.effort;}
  if(Array.isArray(m.model_catalog))modelCatalog=m.model_catalog;
  if(Array.isArray(m.models))models=m.models;
  if(Array.isArray(m.skills))skills=m.skills;
  if(Array.isArray(m.ports)){localPorts=m.ports;if(!activePort&&localPorts.length)activePort=localPorts[0];}
  syncProjBar();syncComposerPills();renderModelPop();renderInspector();renderDiffDock();syncContextStrip();
  ensureRepoFiles();
}
async function ensureRepoFiles(){
  const wt=curWt||defaultWt;
  if(!wt||wt===filesWt)return;
  filesWt=wt;
  const r=await api('/api/files?wt='+encodeURIComponent(wt));
  if(Array.isArray(r.files))repoFiles=r.files;
}
function setFilter(f){
  filter=f;
  ['all','active','diff'].forEach(k=>document.getElementById('f-'+k.slice(0,3)).classList.toggle('active',f===k));
  renderList();
}
function toggleAllRepos(){
  allRepos=!allRepos;
  const b=document.getElementById('scope-btn');
  b.textContent=allRepos?'All':'Repo';
  b.classList.toggle('active',allRepos);
  syncProjBar();renderProjPop();
  loadList();
}
function updateDocTitle(){
  const waitCnt=sessions.filter(s=>s.status==='approval'||s.status==='awaiting_parent').length;
  const runCnt=sessions.filter(s=>s.status==='running').length;
  const cur=sessions.find(s=>s.sid===curSid);
  const name=(detail&&detail.title)||(cur&&cur.label)||'twig';
  if(waitCnt)document.title=`(${waitCnt}) Action needed - ${name}`;
  else if(runCnt)document.title=`Working - ${name}`;
  else if(unreadSids.size)document.title=`(${unreadSids.size}) ${name} - twig`;
  else document.title=`${name} - twig`;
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
  const el=ev.currentTarget;
  thrHoverTm=setTimeout(async()=>{
    if(!el||!el.isConnected||innerWidth<=760)return;
    let d=thrHoverCache[sid];
    if(!d){d=await api('/api/session/'+sid);if(!d.error)thrHoverCache[sid]=d;}
    if(!d||d.error)return;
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
function onThrCardLeave(){clearTimeout(thrHoverTm);document.getElementById('thr-hover-pop')?.classList.remove('open');}
function renderList(){
  if(sbMode==='auto'){renderAutoSidebar();return;}
  const q=(document.getElementById('q').value||'').trim().toLowerCase();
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
    if(q&&!`${s.label} ${s.branch||''} ${s.worktree||''} ${s.sid}`.toLowerCase().includes(q))return false;
    return true;
  };
  const card=(s,child=false)=>{
    const proj=baseName(s.worktree||defaultWt);
    const isPin=pinned.has(s.sid);
    const hasDraft=!!(drafts[s.sid]&&drafts[s.sid].trim());
    const isUnread=unreadSids.has(s.sid);
    let stHtml=`<span class="t-status calm">${isUnread?'<span style="color:var(--ok);font-weight:600">● Ready</span> ':''}${hasDraft?'<span class="draft-pill">draft</span> ':''}${esc(shortAge(s.age))}</span>`;
    if(s.status==='approval')stHtml=`<span class="t-status st-wait">⛨ Approval</span>`;
    else if(s.status==='awaiting_parent')stHtml=`<span class="t-status st-wait">↳ Ask parent</span>`;
    else if(s.status==='running')stHtml=`<span class="t-status st-run shimmer">● Working</span>`;
    const isWait=s.status==='approval'||s.status==='awaiting_parent';
    const glowCls=(s.status==='running'||isWait)?`sb-active${isWait?' wait-amber':''}`:'';
    const diffHtml=(s.diff_add||s.diff_del)?`<span class="c-add">+${s.diff_add||0}</span><span class="c-del">-${s.diff_del||0}</span>`:`<span style="opacity:.6">t${s.turns||0}</span>`;
    return `<div class="t-card ${child?'child':''} ${glowCls} ${s.status==='settled'?'settled':''} ${s.sid===curSid?'active':''}" data-sid="${esc(s.sid)}" onclick="onThrCardLeave();openSid(this.dataset.sid)" onmouseenter="onThrCardEnter(event,this.dataset.sid)" onmouseleave="onThrCardLeave()">
      <div class="t-row1">
        ${child?'<span>↳</span>':projFav(proj)}
        <span class="proj-name">${esc(child?(s.role||'subagent'):proj)}</span>
        ${stHtml}
        <span class="t-hover-acts">
          ${child?'':`<button class="t-act-ic ${isPin?'pinned':''}" data-sid="${esc(s.sid)}" title="Pin thread" onclick="event.stopPropagation();togglePin(this.dataset.sid)">★</button>`}
          <button class="t-act-ic" data-sid="${esc(s.sid)}" title="Archive thread" onclick="event.stopPropagation();archiveSid(this.dataset.sid)">×</button>
        </span>
      </div>
      <div class="t-title">${esc(s.label)}</div>
      <div class="t-row3"><span class="t-branch"><span class="ico sm"><svg viewBox="0 0 24 24"><line x1="6" y1="3" x2="6" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/></svg></span>${esc(s.branch||'main')}</span><span class="t-stat">${diffHtml}</span></div>
    </div>`;
  };

  const activeMonitor=!q?sessions.filter(s=>s.status==='running'||s.status==='approval'||s.status==='awaiting_parent'||unreadSids.has(s.sid)):[];
  const activeSids=new Set(activeMonitor.map(s=>s.sid));
  const visibleRoots=roots.filter(r=>match(r)||(byParent[r.sid]||[]).some(match));
  const pinRoots=visibleRoots.filter(r=>pinned.has(r.sid)&&!activeSids.has(r.sid));
  const restRoots=visibleRoots.filter(r=>!pinned.has(r.sid)&&!activeSids.has(r.sid));

  let html='';
  if(activeMonitor.length){
    html+=`<div class="grp-hdr"><span style="color:var(--accent)">⚡ Active Now</span><span>${activeMonitor.length}</span></div><div class="act-mon-box" id="act-mon-box" style="max-height:${actMonH}px">${activeMonitor.map(s=>card(s,!!s.parent_sid)).join('')}</div><div class="act-mon-grip" title="Drag to resize Active Now monitor" onmousedown="startActMonResize(event)"></div>`;
  }
  if(pinRoots.length){
    html+=`<div class="grp-hdr"><span>★ Pinned</span><span>${pinRoots.length}</span></div>`;
    for(const r of pinRoots){html+=card(r,false);for(const k of(byParent[r.sid]||[]))if(match(k)&&!activeSids.has(k.sid))html+=card(k,true);}
  }
  const byProj={};
  for(const r of restRoots){const p=baseName(r.worktree||defaultWt);(byProj[p]=byProj[p]||[]).push(r);}
  const projKeys=Object.keys(byProj);
  for(const p of projKeys){
    const shut=!!shutGroups[p];
    if(projKeys.length>1||pinRoots.length||activeMonitor.length){
      html+=`<div class="grp-hdr" data-p="${esc(p)}" onclick="shutGroups[this.dataset.p]=!shutGroups[this.dataset.p];renderList()"><span>${shut?'▸':'▾'} ${esc(p)}</span><span>${byProj[p].length}</span></div>`;
    }
    if(!shut){
      for(const r of byProj[p]){html+=card(r,false);for(const k of(byParent[r.sid]||[]))if(match(k)&&!activeSids.has(k.sid))html+=card(k,true);}
    }
  }
  if(q.length>=2&&searchHits.length){
    html+=`<div class="grp-hdr"><span>✦ Transcript Matches</span><span>${searchHits.length}</span></div>`;
    for(const h of searchHits){
      const snip=(h.matches&&h.matches[0])||'';
      html+=`<div class="t-card ${h.sid===curSid?'active':''}" data-sid="${esc(h.sid)}" onclick="jumpToSearchHit(this.dataset.sid)">
        <div class="t-row1"><span class="proj-name" style="color:var(--accent)">${esc(h.sid.slice(0,12))}</span></div>
        <div class="t-title" style="font-size:11.5px;white-space:normal;line-height:1.35">${esc(snip)}</div>
      </div>`;
    }
  }
  document.getElementById('slist').innerHTML=html||'<div style="padding:18px 12px;font-size:12.5px;color:var(--fg-muted)">No matching threads</div>';
  document.getElementById('sb-count').textContent=`${sessions.length} thread${sessions.length===1?'':'s'}`;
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
  for(const s of list){
    const prev=prevStates[s.sid];
    if(prev==='running'&&s.status!=='running'&&(s.sid!==curSid||document.hidden)){
      unreadSids.add(s.sid);
    }
    if(notifOn&&('Notification'in window)&&Notification.permission==='granted'&&prev&&prev!==s.status&&document.hidden){
      if(s.status==='approval'||s.status==='awaiting_parent')new Notification('twig - Action needed',{body:s.label});
      else if(prev==='running'&&s.status!=='running')new Notification('twig - Turn complete',{body:s.label});
    }
    prevStates[s.sid]=s.status;
  }
  updateDocTitle();
}
async function loadList(){
  const qs=allRepos?'?all=1':(defaultWt?'?repo='+encodeURIComponent(defaultWt):'');
  const d=await api('/api/sessions'+qs);
  if(!d.sessions)return;
  if(!defaultWt&&d.default_repo){defaultWt=d.default_repo;syncProjBar();}
  if(!curWt&&defaultWt)curWt=defaultWt;
  sessions=d.sessions;
  maybeNotify(sessions);
  renderList();
  if(!curSid&&!draftNew){
    if(sessions.length)openSid(sessions[0].sid);
    else newThread(false);
  }
}

/* Thread Navigation & Timeline */
function ensureThreadsMode(){
  if(sbMode!=='threads'){
    sbMode='threads';
    document.getElementById('m-thr').classList.add('active');
    document.getElementById('m-aut').classList.remove('active');
    document.getElementById('sb-thr-filters').style.display='flex';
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
async function openSid(sid,resetScroll=false,fromPoll=false){
  if(!fromPoll)ensureThreadsMode();
  const changed=sid!==curSid||draftNew;
  if(!fromPoll&&changed)saveCurDraft();
  draftNew=false;newWt=false;
  if(changed){forceTail=true;stickToBottom=true;resetArtStore();}
  if(resetScroll){forceTail=true;stickToBottom=true;}
  curSid=sid;
  if(!fromPoll){unreadSids.delete(sid);editingUIdx=-1;}
  if(!fromPoll&&changed)restoreCurDraft();
  if(!fromPoll&&innerWidth<=760)closeMobilePanels();
  const fetched=await api('/api/session/'+sid);
  if(curSid!==sid)return;
  detail=fetched;
  curWt=detail.worktree||curWt||defaultWt;
  if(!fromPoll&&changed&&detail){
    const hasReply=!detail.running&&Array.isArray(detail.messages)&&detail.messages.some(m=>m.role==='assistant');
    lastOrbStatus=hasReply?'complete':'idle';
  }
  if(!fromPoll&&detail){
    const nextMode=detail.plan?'plan':detail.gate_edits?'review':'auto';
    if(nextMode!==execMode)pickExecMode(nextMode,true);
  }
  ensureRepoFiles();syncWtUi();render();renderList();
}
function openParent(){if(detail&&detail.parent_sid)openSid(detail.parent_sid,true);}
function newThread(withWorktree=false){
  ensureThreadsMode();
  saveCurDraft();
  draftNew=true;curSid='';curWt=defaultWt;newWt=!!withWorktree;lastOrbStatus='idle';
  forceTail=true;stickToBottom=true;lastHtml='';resetArtStore();
  detail={messages:[],pending:[],todos:[],children:[],usage:{},diff:defaultDiff,branch:defaultBranch,worktree:defaultWt,running:false};
  restoreCurDraft();
  if(innerWidth<=760)closeMobilePanels();
  syncWtUi();render();renderList();
  document.getElementById('inp').focus();
}
function toggleNewWt(){
  if(curSid){newThread(true);toast('Started isolated worktree thread');return;}
  newWt=!newWt;syncWtUi();
}
function syncWtUi(){
  const b=document.getElementById('wt-toggle'),lbl=document.getElementById('wt-lbl'),inp=document.getElementById('wt-slug');
  b.classList.toggle('active',!curSid&&newWt);
  lbl.textContent=(!curSid&&newWt)?'New worktree':'Worktree';
  inp.classList.toggle('show',!curSid&&newWt);
}
function syncContextStrip(){
  const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
  const proj=baseName(wt);
  const br=(detail&&detail.branch)||defaultBranch||'main';
  document.getElementById('ctx-repo').textContent=proj;
  document.getElementById('ctx-branch').textContent=br;
  document.getElementById('crumb-proj').innerHTML=`${projFav(proj)}<span>${esc(proj)}</span>`;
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
  if(name==='bash')return['Bash',a.command||'command'];
  if(name==='grep')return['Search',`${a.pattern||''} ${a.path||''}`.trim()];
  if(name==='glob')return['Glob',a.pattern||'*'];
  if(name==='subagent')return[`Subagent (${a.role||'scout'})`,a.task||'task'];
  if(name==='skill')return['Skill',a.name||a.query||'catalog'];
  if(name==='artifact')return['Artifact',`${a.action||'save'} ${a.title||a.id||'artifact'}`];
  if(name==='web_fetch')return['Fetch',a.url||'url'];
  if(name==='web_search')return['Web Search',a.query||'query'];
  if(name==='memory')return['Memory',`${a.action||'search'} ${a.query||a.content||a.id||''}`.trim()];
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
function toggleWorklog(id){openLogs[id]=!openLogs[id];document.getElementById(id)?.classList.toggle('open',!!openLogs[id]);}
function toggleToolItem(id){openTools[id]=!openTools[id];document.getElementById(id)?.classList.toggle('open',!!openTools[id]);}

function renderHero(){
  const proj=baseName(curWt||defaultWt);
  return `<div class="hero">
    <span class="hero-badge"><span style="color:var(--accent)">✻</span> Studio Cockpit · <kbd>⌘K</kbd> Command Palette · <kbd>Ctrl+;</kbd> Side Chat</span>
    <h1 class="hero-title">What should we build in <span class="hero-proj-pill">${projFav(proj)}<span>${esc(proj)}</span></span>?</h1>
    <p class="hero-sub">Run parallel Git worktree threads, inspect side-by-side diffs with inline line comments, or launch autonomous multi-wave goals.</p>
    <div class="hero-grid">
      <button class="starter" onclick="prefillCmd('/goal ')">
        <span class="starter-t"><span style="color:var(--accent)">✦</span> Autonomous /goal</span>
        <span class="starter-d">Execute end-to-end waves with todo tracking & blocker-gated review</span>
      </button>
      <button class="starter" onclick="newThread(true)">
        <span class="starter-t"><span style="color:var(--ok)">⑂</span> Isolated worktree feature</span>
        <span class="starter-d">Spin up a clean branch checkout without touching your main tree</span>
      </button>
      <button class="starter" onclick="setQuickPrompt('Audit uncommitted changes for bugs, security risks, and missing edge-case tests.')">
        <span class="starter-t"><span style="color:var(--warn)">⛨</span> Deep diff & security review</span>
        <span class="starter-d">Cross-check current changes for regressions and boundary bugs</span>
      </button>
      <button class="starter" onclick="setQuickPrompt('Map the architecture of this repository, module boundaries, and key entrypoints.')">
        <span class="starter-t"><span>◈</span> Architecture walkthrough</span>
        <span class="starter-d">Trace core dataflow, entrypoints, and invariants with file links</span>
      </button>
    </div>
  </div>`;
}
function setQuickPrompt(t){const inp=document.getElementById('inp');inp.value=t;autoGrow(inp);inp.focus();}

function renderInspector(){
  const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
  const proj=baseName(wt);
  const br=(detail&&detail.branch)||defaultBranch||'main';
  document.getElementById('env-proj').textContent=proj;
  document.getElementById('env-wt').textContent=wt||'—';
  document.getElementById('env-branch').textContent=br;
  document.getElementById('open-ed').href=ideUri(wt,'');

  const pr=detail&&detail.pr;
  const prSlot=document.getElementById('env-pr-slot');
  if(pr&&pr.url){
    const num=pr.number||String(pr.url).split('/').pop()||'PR';
    prSlot.innerHTML=`<a class="pr-badge" href="${esc(pr.url)}" target="_blank" rel="noopener noreferrer">PR #${esc(num)} ↗</a>`;
  }else prSlot.innerHTML='';

  const files=parseDiffFiles((detail&&detail.diff)||'');
  const totA=files.reduce((s,f)=>s+f.ins,0),totD=files.reduce((s,f)=>s+f.del,0);
  document.getElementById('env-diff-stat').innerHTML=files.length?`<span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span>`:'clean';
  document.getElementById('top-diff-stat').innerHTML=files.length?`Diff <span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span>`:'Diff';

  renderTaskProgress();

  const kids=(detail&&detail.children)||[];
  const subCard=document.getElementById('sub-card');
  subCard.style.display=kids.length?'block':'none';
  if(kids.length){
    document.getElementById('sub-list').innerHTML=kids.map(k=>`<div class="t-card" style="padding:7px 8px;margin:0;border:1px solid var(--border)" data-sid="${esc(k.sid)}" onclick="openSid(this.dataset.sid)">
      <div class="t-row1"><span style="color:var(--ok);font-weight:600">${esc(k.role||'sub')}</span><span class="t-status">${k.tool_count||0} tools</span></div>
      <div class="t-title" style="font-size:12px">${esc(k.task||k.sid)}</div>
      <div style="display:flex;justify-content:flex-end;margin-top:4px"><button class="meta-lnk" style="color:var(--accent)" data-sid="${esc(k.sid)}" onclick="event.stopPropagation();applySubagentPatch(this.dataset.sid)">Apply patch</button></div>
    </div>`).join('');
  }

  const u=(detail&&detail.usage)||{};
  const inp=u.input_tokens||0,out=u.output_tokens||0,cached=u.cached_input_tokens||0;
  const pct=inp>0?Math.min(100,Math.round((cached*100)/inp)):0;
  const fmtK=n=>n>=1000?(n/1000).toFixed(1)+'k':String(n);
  document.getElementById('usage-kv').textContent=`${fmtK(inp)} in / ${fmtK(out)} out / cache ${pct}%`;
  document.getElementById('cache-bar').style.width=pct+'%';

  const ctxM=computeCtxMetrics();
  const ctxPct=Math.min(100,Math.round(ctxM.usedPct));
  const ctxBar=document.getElementById('ctx-bar');
  document.getElementById('ctx-kv').textContent=`Context ${fmtTok1(ctxM.usedTok)} / ${fmtTok1(ctxM.winTok)} (${ctxM.usedPct.toFixed(1)}%)`;
  ctxBar.style.width=ctxPct+'%';
  ctxBar.style.background=ctxM.usedPct>82?'var(--warn)':'var(--ok)';
  syncCtxRing(ctxM.usedPct);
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
/* 1:1 Agy Powertools 128-Particle 10-Mode 3D Morphing ProgressOrb + WebGL SDF Beam + Dual Popovers */
const ORB_N=128;
const ORB_SEEDS=(()=>{
  const arr=[],ga=Math.PI*(3-Math.sqrt(5));
  for(let i=0;i<ORB_N;i++){
    const y=1-(i/(ORB_N-1))*2,rr=Math.sqrt(Math.max(0,1-y*y)),th=ga*i;
    arr.push({i,fx:Math.cos(th)*rr,fy:y,fz:Math.sin(th)*rr,th,row:Math.floor(i/16),col:i%16,ph:(i*0.6180339887)%1});
  }
  return arr;
})();
const orbSt={pts:ORB_SEEDS.map(s=>({x:s.fx,y:s.fy,z:s.fz,a:0.55,r:1.5})),ch:{edge:0,check:0,stop:0,err:0},lastMs:0,raf:0,tx:0,ty:0,ttx:0,tty:0};
function onOrbPointerMove(ev){
  const r=ev.currentTarget.getBoundingClientRect();
  const nx=((ev.clientX-r.left)/Math.max(1,r.width))*2-1;
  const ny=((ev.clientY-r.top)/Math.max(1,r.height))*2-1;
  orbSt.tty=Math.max(-0.28,Math.min(0.28,nx*0.28));
  orbSt.ttx=Math.max(-0.28,Math.min(0.28,-ny*0.28));
  ensureOrbLoop();
}
function onOrbPointerLeave(){orbSt.ttx=0;orbSt.tty=0;ensureOrbLoop();}
function resolveProgressOrbMode(){
  const pend=(detail&&detail.pending)||[];
  if(pend.length)return 'breathing';
  if(detail&&detail.running){
    if(curSid&&liveText[curSid])return 'composing';
    if(curSid&&liveReasoning[curSid])return 'solving';
    const tl=curSid&&liveTool[curSid];
    if(tl){
      const sig=`${tl[0]||''} ${tl[1]||''}`;
      if(/read|grep|glob|outline|search|fetch|memory|skill/i.test(sig))return 'searching';
      if(/subagent|delegate|spawn/i.test(sig))return 'connecting';
      return 'working';
    }
    return 'connecting';
  }
  if(lastOrbStatus==='error')return 'error';
  if(lastOrbStatus==='stopped')return 'stopped';
  if(lastOrbStatus==='complete'||(detail&&Array.isArray(detail.messages)&&detail.messages.some(m=>m.role==='assistant')))return 'complete';
  return 'idle';
}
function orbTargetFor(s,mode,t){
  const i=s.i,tau=Math.PI*2;
  if(mode==='solving'){
    const u=(s.col/16)*tau,v=((s.row+0.5)/8)*Math.PI;
    const dir=s.row%2===0?1:-1,spin=u+dir*t*1.45+Math.sin(t*0.85+s.row*0.5)*0.42;
    const sv=Math.sin(v),cv=Math.cos(v);
    return{x:Math.cos(spin)*sv,y:cv,z:Math.sin(spin)*sv,a:0.45+0.48*sv,r:1.35+0.7*sv};
  }
  if(mode==='searching'){
    const rot=t*0.62,ca=Math.cos(rot),sa=Math.sin(rot);
    const x=s.fx*ca-s.fz*sa,z=s.fx*sa+s.fz*ca,y=s.fy;
    const ang=(Math.atan2(z,x)+tau)%tau,scan=(t*2.1)%tau;
    const d=Math.min(Math.abs(ang-scan),tau-Math.abs(ang-scan));
    const hit=Math.max(0,1-d/0.52);
    const sc=1+hit*0.08;
    return{x:x*sc,y:y*sc,z:z*sc,a:0.28+hit*0.72,r:1.25+hit*1.35};
  }
  if(mode==='working'){
    const swirl=s.th+t*(1.7+0.6*s.ph)+s.fy*1.4;
    const rr=Math.sqrt(Math.max(0.04,1-s.fy*s.fy))*(0.92+0.12*Math.sin(t*3.1+i));
    return{x:Math.cos(swirl)*rr,y:s.fy*0.94+0.06*Math.cos(t*2.4+i),z:Math.sin(swirl)*rr,a:0.42+0.45*s.ph,r:1.3+0.85*s.ph};
  }
  if(mode==='composing'){
    const u=(s.col/16)*tau,v=((s.row+0.5)/8)*Math.PI;
    const sv=Math.sin(v),rip=0.96+Math.sin(u*2-t*2.8+s.row*0.65)*0.12*sv;
    const a=u+t*0.55;
    return{x:Math.cos(a)*sv*rip,y:Math.cos(v)*rip,z:Math.sin(a)*sv*rip,a:0.38+0.54*sv,r:1.3+0.75*sv};
  }
  if(mode==='connecting'){
    if(i<26){
      const ga=Math.PI*(3-Math.sqrt(5)),yy=1-(i/25)*2,rr=Math.sqrt(Math.max(0,1-yy*yy))*0.92;
      const a=ga*i+t*0.38+0.14*Math.sin(t*1.3+i);
      return{x:Math.cos(a)*rr,y:yy*0.92+0.08*Math.cos(t*1.1+i),z:Math.sin(a)*rr,a:0.92,r:2.15};
    }
    const a=s.th-t*0.22,rr=1.05+0.12*s.ph;
    return{x:Math.cos(a)*rr*0.7,y:s.fy*0.78,z:Math.sin(a)*rr*0.7,a:0.14,r:0.95};
  }
  if(mode==='breathing'){
    const br=0.88+0.12*Math.sin(t*1.9);
    if(i<84){
      const a=(i/84)*tau+t*0.48;
      return{x:Math.cos(a)*0.96*br,y:Math.sin(a)*0.96*br,z:0.16*Math.sin(a*3+t),a:0.78,r:1.65};
    }
    const j=i-84,a=(j/44)*tau-t*0.72;
    return{x:Math.cos(a)*0.56*br,y:Math.sin(a)*0.56*br,z:-0.16*Math.cos(a*2-t),a:0.62,r:1.4};
  }
    if(mode==='complete'||mode==='stopped'||mode==='error'){
      if(i%3!==0)return{x:s.fx*0.92,y:s.fy*0.92,z:s.fz*0.92,a:0,r:1.0};
      const ringIdx=Math.floor(i/3),ringTotal=Math.ceil(ORB_N/3);
      const a=(ringIdx/ringTotal)*tau;
      const jit=mode==='error'?((ringIdx%2===0?0.055:-0.055)):0;
      const br=0.92+jit;
      return{x:Math.cos(a)*br,y:Math.sin(a)*br,z:0,a:0.68,r:1.4};
    }
    if(i%4!==0)return{x:s.fx*0.84,y:s.fy*0.84,z:s.fz*0.84,a:0,r:1.0};
    return{x:s.fx*0.86,y:s.fy*0.86,z:s.fz*0.86,a:0.46,r:1.3};
  }
function ensureOrbLoop(){
  if(orbSt.raf)return;
  orbSt.lastMs=performance.now();
  const frame=now=>{
    const cv=document.getElementById('tp-sphere'),insp=document.getElementById('insp');
    if(!cv||document.hidden||tpCollapsed||(insp&&insp.classList.contains('shut'))){orbSt.raf=0;return;}
    const dpr=Math.min(3,Math.max(2,window.devicePixelRatio||2));
    const wantPx=56*dpr;
    if(cv.width!==wantPx||cv.height!==wantPx){cv.width=wantPx;cv.height=wantPx;}
    const dt=Math.min(0.08,Math.max(0.001,(now-orbSt.lastMs)/1000));
    orbSt.lastMs=now;
    const k=1-Math.exp(-dt*6.2),t=now/1000;
    const mode=resolveProgressOrbMode();
    const isAnimated=!['idle','complete','stopped','error'].includes(mode)&&inForeground();
    const pill=document.getElementById('tp-mode-pill');if(pill&&pill.textContent!==mode)pill.textContent=mode;
    const wantCh={edge:mode==='connecting'?1:0,check:mode==='complete'?1:0,stop:mode==='stopped'?1:0,err:mode==='error'?1:0};
    let maxD=0;
    for(const ck of['edge','check','stop','err']){
      const d=wantCh[ck]-orbSt.ch[ck];maxD=Math.max(maxD,Math.abs(d));orbSt.ch[ck]+=d*k;
    }
    orbSt.tx+=(orbSt.ttx-orbSt.tx)*k;orbSt.ty+=(orbSt.tty-orbSt.ty)*k;
    maxD=Math.max(maxD,Math.abs(orbSt.ttx-orbSt.tx),Math.abs(orbSt.tty-orbSt.ty));
    for(let i=0;i<ORB_N;i++){
      const tg=orbTargetFor(ORB_SEEDS[i],mode,isAnimated?t:0),p=orbSt.pts[i];
      maxD=Math.max(maxD,Math.abs(tg.x-p.x),Math.abs(tg.y-p.y),Math.abs(tg.z-p.z),Math.abs(tg.a-p.a));
      p.x+=(tg.x-p.x)*k;p.y+=(tg.y-p.y)*k;p.z+=(tg.z-p.z)*k;p.a+=(tg.a-p.a)*k;p.r+=(tg.r-p.r)*k;
    }
    const ctx=cv.getContext('2d'),w=cv.width,h=cv.height,cx=w/2,cy=h/2,rad=w*0.36,scPx=w/64;
    ctx.clearRect(0,0,w,h);
    const cs=getComputedStyle(document.documentElement);
    const ok=cs.getPropertyValue('--ok').trim()||'#4ade80';
    const er=cs.getPropertyValue('--err').trim()||'#f87171';
    const wn=cs.getPropertyValue('--warn').trim()||'#f59e0b';
    const isDark=resolvedAppearance()==='dark';
    const monoRgb=isDark?'244,244,246':'24,24,27';
    const cxA=Math.cos(orbSt.tx),sxA=Math.sin(orbSt.tx),cyA=Math.cos(orbSt.ty),syA=Math.sin(orbSt.ty);
    const proj=orbSt.pts.map((p,idx)=>{
      const x1=p.x*cyA+p.z*syA,z1=-p.x*syA+p.z*cyA;
      const y2=p.y*cxA-z1*sxA,z2=p.y*sxA+z1*cxA;
      const s=3.4/(3.4-z2);
      return{idx,sx:cx+x1*rad*s,sy:cy+y2*rad*s,z:z2,s,a:p.a,r:p.r,x:x1,y:y2};
    });
    if(orbSt.ch.edge>0.02){
      const nodes=proj.slice(0,26),edges=[];
      ctx.strokeStyle=`rgb(${monoRgb})`;ctx.lineWidth=1.05*scPx;
      for(let i=0;i<nodes.length;i++){
        for(let j=i+1;j<nodes.length;j++){
          const dx=nodes[i].x-nodes[j].x,dy=nodes[i].y-nodes[j].y,dz=nodes[i].z-nodes[j].z;
          const dist=Math.sqrt(dx*dx+dy*dy+dz*dz);
          if(dist<0.95){
            edges.push([nodes[i],nodes[j]]);
            ctx.globalAlpha=orbSt.ch.edge*(1-dist/0.95)*0.3;
            ctx.beginPath();ctx.moveTo(nodes[i].sx,nodes[i].sy);ctx.lineTo(nodes[j].sx,nodes[j].sy);ctx.stroke();
          }
        }
      }
      if(edges.length){
        ctx.fillStyle=`rgb(${monoRgb})`;
        for(let pk=0;pk<Math.min(4,edges.length);pk++){
          const e=edges[(pk*5)%edges.length],u=(t*0.85+pk*0.33)%1;
          ctx.globalAlpha=orbSt.ch.edge*0.9;
          ctx.beginPath();ctx.arc(e[0].sx+(e[1].sx-e[0].sx)*u,e[0].sy+(e[1].sy-e[0].sy)*u,1.9*scPx,0,Math.PI*2);ctx.fill();
        }
      }
    }
    proj.sort((a,b)=>a.z-b.z);
    ctx.fillStyle=`rgb(${monoRgb})`;
    for(const q of proj){
      if(q.a<0.015)continue;
      const dNorm=Math.max(0,Math.min(1,(q.z+1.15)/2.3));
      const shade=0.16+0.84*Math.pow(dNorm,1.15);
      ctx.globalAlpha=Math.max(0.04,Math.min(0.96,q.a*shade));
      ctx.beginPath();ctx.arc(q.sx,q.sy,Math.max(0.75*scPx,q.r*q.s*scPx*0.58),0,Math.PI*2);ctx.fill();
    }
    ctx.lineCap='round';ctx.lineJoin='round';ctx.lineWidth=3.0*scPx;
    if(orbSt.ch.check>0.02){
      ctx.strokeStyle=ok;ctx.globalAlpha=orbSt.ch.check;
      ctx.beginPath();ctx.moveTo(cx-11*scPx,cy+1*scPx);ctx.lineTo(cx-3*scPx,cy+9*scPx);ctx.lineTo(cx+13*scPx,cy-8*scPx);ctx.stroke();
    }
    if(orbSt.ch.stop>0.02){
      ctx.fillStyle=wn;ctx.globalAlpha=orbSt.ch.stop;
      ctx.beginPath();
      if(ctx.roundRect)ctx.roundRect(cx-8*scPx,cy-8*scPx,16*scPx,16*scPx,3.5*scPx);
      else ctx.rect(cx-8*scPx,cy-8*scPx,16*scPx,16*scPx);
      ctx.fill();
    }
    if(orbSt.ch.err>0.02){
      ctx.strokeStyle=er;ctx.fillStyle=er;ctx.globalAlpha=orbSt.ch.err;
      ctx.beginPath();ctx.moveTo(cx,cy-11*scPx);ctx.lineTo(cx,cy+3*scPx);ctx.stroke();
      ctx.beginPath();ctx.arc(cx,cy+10*scPx,2.2*scPx,0,Math.PI*2);ctx.fill();
    }
    ctx.globalAlpha=1;
    if(detail&&detail.running)updateLiveTaskClock();
    if(isAnimated||maxD>=0.004)orbSt.raf=requestAnimationFrame(frame);
    else orbSt.raf=0;
  };
  orbSt.raf=requestAnimationFrame(frame);
}

/* 1:1 Agy Powertools v2.19.0 Rounded-Rect Arc-Length SDF ComposerWorkingBeam */
const BEAM_VERT=`attribute vec2 a_pos;void main(){gl_Position=vec4(a_pos,0.0,1.0);}`;
const BEAM_FRAG=`precision mediump float;
uniform vec2 u_res;uniform vec2 u_half;uniform float u_rad;uniform float u_time;uniform float u_fade;uniform float u_glow;
uniform vec3 u_c1;uniform vec3 u_c2;uniform vec3 u_c3;uniform vec3 u_c4;
float sdRoundBox(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return min(max(q.x,q.y),0.0)+length(max(q,0.0))-r;}
float perimeterParam(vec2 p,vec2 halfB,float r){
  vec2 inner=max(halfB-vec2(r),vec2(1.0));
  float sx=inner.x*2.0,sy=inner.y*2.0,arc=1.5707963*r;
  float total=2.0*(sx+sy)+4.0*arc;
  float a=atan(p.y,p.x);
  return fract((a+3.14159265)/6.2831853+0.0*(total));
}
vec2 boundaryPoint(float u,vec2 halfB,float r){
  float a=u*6.2831853-3.14159265;
  vec2 dir=vec2(cos(a),sin(a));
  vec2 sc=abs(dir)/max(halfB,vec2(1.0));
  float t=1.0/max(sc.x,sc.y);
  vec2 boxP=dir*t;
  vec2 inner=max(halfB-vec2(r),vec2(0.0));
  vec2 clamped=clamp(boxP,-inner,inner);
  vec2 dc=boxP-clamped;
  float dl=length(dc);
  return dl>0.001?clamped+dc*(r/dl):boxP;
}
vec3 pal(float u){
  float s=fract(u)*4.0;
  if(s<1.0)return mix(u_c1,u_c2,s);
  if(s<2.0)return mix(u_c2,u_c3,s-1.0);
  if(s<3.0)return mix(u_c3,u_c4,s-2.0);
  return mix(u_c4,u_c1,s-3.0);
}
void main(){
  vec2 p=gl_FragCoord.xy-0.5*u_res;
  float d=sdRoundBox(p,u_half,u_rad);
  float u=perimeterParam(p,u_half,u_rad);
  float head=fract(u_time);
  float da=fract(head-u);
  float arc=exp(-da*6.2)*0.94+0.06;
  float rim=exp(-abs(d)*1.45);
  float orbitGlowBlobs=0.0;
  for(int i=0;i<16;i++){
    float fi=float(i)/16.0;
    vec2 bp=boundaryPoint(fract(head-fi*0.32),u_half,u_rad);
    float dd=length(p-bp);
    orbitGlowBlobs+=exp(-(dd*dd)/(u_glow*u_glow*5.2))*(1.0-fi)*0.095;
  }
  float hFade=u_fade*u_fade*(3.0-2.0*u_fade);
  float a=clamp((rim*arc+orbitGlowBlobs)*hFade,0.0,1.0);
  vec3 col=pal(u-u_time*0.35);
  gl_FragColor=vec4(col*a,a);
}`;
function hexToRgb01(h){
  const s=String(h||'#4285F4').replace('#','');
  if(s.length!==6)return[0.26,0.52,0.96];
  return[parseInt(s.slice(0,2),16)/255,parseInt(s.slice(2,4),16)/255,parseInt(s.slice(4,6),16)/255];
}
function initBeamGl(cv){
  if(beamGlSt!==null)return beamGlSt;
  try{
    const gl=cv.getContext('webgl',{alpha:true,premultipliedAlpha:true,antialias:true});
    if(!gl){beamGlSt=false;return false;}
    const mk=(tp,src)=>{const sh=gl.createShader(tp);gl.shaderSource(sh,src);gl.compileShader(sh);return gl.getShaderParameter(sh,gl.COMPILE_STATUS)?sh:null;};
    const vs=mk(gl.VERTEX_SHADER,BEAM_VERT),fs=mk(gl.FRAGMENT_SHADER,BEAM_FRAG);
    if(!vs||!fs){beamGlSt=false;return false;}
    const pr=gl.createProgram();gl.attachShader(pr,vs);gl.attachShader(pr,fs);gl.linkProgram(pr);
    if(!gl.getProgramParameter(pr,gl.LINK_STATUS)){beamGlSt=false;return false;}
    const buf=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,buf);
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,-1,1,1,-1,1,1]),gl.STATIC_DRAW);
    const loc=gl.getAttribLocation(pr,'a_pos');gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);
    beamGlSt={gl,pr,fade:0,raf:0,lastMs:0,u:{
      res:gl.getUniformLocation(pr,'u_res'),half:gl.getUniformLocation(pr,'u_half'),rad:gl.getUniformLocation(pr,'u_rad'),
      time:gl.getUniformLocation(pr,'u_time'),fade:gl.getUniformLocation(pr,'u_fade'),glow:gl.getUniformLocation(pr,'u_glow'),
      c1:gl.getUniformLocation(pr,'u_c1'),c2:gl.getUniformLocation(pr,'u_c2'),c3:gl.getUniformLocation(pr,'u_c3'),c4:gl.getUniformLocation(pr,'u_c4')
    }};
    return beamGlSt;
  }catch(_){beamGlSt=false;return false;}
}
function syncComposerBeam(){
  const card=document.getElementById('comp-card'),cv=document.getElementById('comp-beam-cv');
  if(!card||!cv)return;
  const want=!!(beamOn&&((detail&&detail.running)||beamPreview));
  const st=initBeamGl(cv);
  if(!st){
    cv.classList.remove('on');
    card.classList.toggle('beam-css-fb',want);
    return;
  }
  card.classList.remove('beam-css-fb');
  if(want)cv.classList.add('on');
  if(st.raf)return;
  st.lastMs=performance.now();
  const step=now=>{
    const active=!!(beamOn&&((detail&&detail.running)||beamPreview)&&inForeground());
    const dt=Math.min(0.08,Math.max(0.001,(now-st.lastMs)/1000));st.lastMs=now;
    st.fade=active?Math.min(1,st.fade+dt/0.48):Math.max(0,st.fade-dt/0.55);
    const gl=st.gl;
    if(st.fade<=0.002&&!active){
      gl.clearColor(0,0,0,0);gl.clear(gl.COLOR_BUFFER_BIT);
      cv.classList.remove('on');st.raf=0;return;
    }
    const dpr=Math.min(2,window.devicePixelRatio||1);
    const rw=Math.max(32,Math.round(cv.clientWidth*dpr)),rh=Math.max(32,Math.round(cv.clientHeight*dpr));
    if(cv.width!==rw||cv.height!==rh){cv.width=rw;cv.height=rh;}
    gl.viewport(0,0,rw,rh);gl.useProgram(st.pr);
    const pad=14*dpr;
    gl.uniform2f(st.u.res,rw,rh);
    gl.uniform2f(st.u.half,Math.max(8,rw*0.5-pad),Math.max(8,rh*0.5-pad));
    gl.uniform1f(st.u.rad,16*dpr);
    gl.uniform1f(st.u.time,(now/1000)*0.42*Math.max(0.25,beamSpeed));
    gl.uniform1f(st.u.fade,st.fade);
    gl.uniform1f(st.u.glow,resolvedAppearance()==='dark'?12.5:9.0);
    const stops=resolvedBeamStops().map(hexToRgb01);
    gl.uniform3fv(st.u.c1,stops[0]);gl.uniform3fv(st.u.c2,stops[1]);gl.uniform3fv(st.u.c3,stops[2]);gl.uniform3fv(st.u.c4,stops[3]);
    gl.drawArrays(gl.TRIANGLES,0,6);
    st.raf=requestAnimationFrame(step);
  };
  st.raf=requestAnimationFrame(step);
}

function updateLiveTaskClock(){
  const stTxt=document.getElementById('tp-status-txt'),stSub=document.getElementById('tp-status-sub');
  const tel=(detail&&detail.telemetry)||{};
  const ts=tel.turn_stats||[],lastTurn=ts.length?ts[ts.length-1]:null;
  if(!(detail&&detail.running)){
    const mode=resolveProgressOrbMode();
    if(stTxt){
      if(detail&&detail.pending&&detail.pending.length)stTxt.textContent='Waiting for your input';
      else if(mode==='error')stTxt.textContent='Last step reported an error';
      else if(mode==='stopped')stTxt.textContent='Turn stopped';
      else if(mode==='complete')stTxt.textContent='Turn completed';
      else stTxt.textContent='Ready';
    }
    if(stSub){
      if(lastRetryReason&&(mode==='error'||mode==='stopped'))stSub.textContent=lastRetryReason;
      else if(mode==='complete'&&lastTurn)stSub.textContent=`${fmtTok1((lastTurn.input_tokens||0)+(lastTurn.output_tokens||0))} tok in ${fmtDurShort(lastTurn.elapsed_ms||0)}`;
      else stSub.textContent='';
    }
    return;
  }
  const stMs=tel.active_start_ms||streamStartMs||Date.now();
  const elMs=Math.max(0,Date.now()-stMs);
  const actTl=curSid&&liveTool[curSid];
  const sec=Math.max(0,Math.floor(elMs/1000));
  if(stTxt){
    if(curSid&&liveText[curSid])stTxt.textContent=`Composing response (${sec}s)`;
    else if(curSid&&liveReasoning[curSid])stTxt.textContent=`Reasoning deeply (${sec}s)`;
    else if(actTl)stTxt.textContent=`${actTl[0]} (${sec}s)`;
    else stTxt.textContent=`Connecting & planning (${sec}s)`;
  }
  if(stSub)stSub.textContent=lastRetryReason||(actTl&&actTl[1]?String(actTl[1]).slice(0,52):'');
  const fr=document.getElementById('tp-foot-r');
  if(fr)fr.textContent=`Elapsed ${fmtClock(elMs)}`;
}
function renderDotProgress(done,total,running){
  const pct=total>0?Math.min(100,Math.round((done*100)/total)):0;
  const lit=total>0?Math.round((done/total)*20):0;
  let pips='';
  for(let i=0;i<20;i++)pips+=`<span class="pt-dot-pip ${i<lit?'on':(i===lit&&running?'cur':'')}"></span>`;
  return `<div class="pt-dot-prog"><span class="pt-dot-fill" style="width:${pct}%"></span>${pct>0&&pct<100?`<span class="pt-dot-edge" style="left:calc(${pct}% - 1px)"></span>`:''}${pips}</div>`;
}
function renderTaskProgress(){
  const todos=(detail&&detail.todos)||[];
  const tel=(detail&&detail.telemetry)||{};
  const recent=tel.recent_tools||[];
  const turnStats=tel.turn_stats||[];
  const lastTurn=turnStats.length?turnStats[turnStats.length-1]:null;
  const running=!!(detail&&detail.running);
  const mode=resolveProgressOrbMode();
  const todoCard=document.getElementById('todo-card');
  if(todoCard)todoCard.style.display='block';

  const totalCalls=lastTurn?lastTurn.tools:recent.length;
  const doneCnt=todos.filter(t=>t.status==='completed').length;
  const pctVal=todos.length?Math.round((doneCnt*100)/todos.length):0;
  document.getElementById('todo-ttl').textContent='Task progress';
  document.getElementById('tp-cnt').textContent=String(todos.length||totalCalls||turnStats.length||0);
  const pctEl=document.getElementById('tp-pct');
  if(pctEl)pctEl.textContent=todos.length?`${pctVal}%`:'';
  const foldBtn=document.getElementById('tp-fold-btn');
  foldBtn.style.display=(todos.length&&recent.length)?'inline-block':'none';
  foldBtn.textContent=tpShowTools?'Hide tools':`Tools (${recent.length})`;
  const bodyWrap=document.getElementById('tp-body-wrap');
  if(bodyWrap)bodyWrap.style.display=tpCollapsed?'none':'block';
  updateLiveTaskClock();
  ensureOrbLoop();

  const dotsSlot=document.getElementById('tp-dots-slot');
  const todoBox=document.getElementById('todo-list');
  if(todos.length){
    dotsSlot.innerHTML=renderDotProgress(doneCnt,todos.length,running);
    todoBox.innerHTML=todos.map(t=>{
      const paused=!running&&mode==='stopped'&&t.status!=='completed';
      const g=t.status==='completed'?'✓':paused?'⏸':t.status==='in_progress'?'●':'○';
      const col=t.status==='completed'?'var(--ok)':paused?'var(--warn)':t.status==='in_progress'?'var(--accent)':'var(--fg-muted)';
      return `<div class="todo-it ${t.status==='completed'?'done':''}"><span style="color:${col}">${g}</span><span>${esc(t.content)}</span></div>`;
    }).join('');
  }else{dotsSlot.innerHTML='';todoBox.innerHTML='';}

  const tlBox=document.getElementById('tp-tl');
  const showTl=!todos.length||tpShowTools;
  if(showTl&&recent.length){
    tlBox.innerHTML=recent.slice(-6).map(r=>{
      const dotCls=r.running?'run':(r.ok===false?'err':'');
      const dur=r.running?'live':fmtDurShort(r.elapsed_ms||0);
      return `<div class="tp-step"><span class="tp-dot ${dotCls}"></span><span class="tp-lbl" title="${esc(r.label)}">${esc(r.label)}</span><span class="tp-dur">${esc(dur)}</span></div>`;
    }).join('');
  }else tlBox.innerHTML='';

  const elMs=running?Math.max(0,Date.now()-(tel.active_start_ms||Date.now())):(lastTurn?lastTurn.elapsed_ms:0);
  document.getElementById('tp-foot-l').textContent=todos.length?`Steps ${todos.filter(t=>t.status==='completed').length}/${todos.length}`:`Turns ${turnStats.length} / Tools ${totalCalls}`;
  document.getElementById('tp-foot-r').textContent=`Elapsed ${fmtClock(elMs)}`;
}

function getCacheTtlRemSec(){
  const tel=(detail&&detail.telemetry)||{};
  if(!tel.claude_cacheable)return 0;
  const touch=Math.max(tel.last_cache_touch_ms||0,(curSid&&lastKeepaliveMs[curSid])||0);
  if(!touch)return 0;
  return Math.max(0,300-Math.floor((Date.now()-touch)/1000));
}
function fmtTok1(n){
  const v=Math.max(0,Math.round(n||0));
  if(v>=1e6)return(v/1e6).toFixed(1)+'M';
  if(v>=1e3)return(v/1e3).toFixed(1)+'k';
  return String(v);
}
function fmtDurLong(ms){
  const raw=Math.max(0,ms||0);
  if(raw>0&&raw<1000)return(raw/1000).toFixed(1)+'s';
  const tot=Math.round(raw/1000),h=Math.floor(tot/3600),m=Math.floor((tot%3600)/60),s=tot%60;
  if(h>0)return`${h}h ${m}m ${s}s`;
  if(m>0)return`${m}m ${s}s`;
  return`${s}s`;
}
function estCostUsd(u,meta){
  const p=(meta&&meta.pricing)||{};
  const inR=typeof p.input_per_mtok==='number'?p.input_per_mtok:2.5;
  const outR=typeof p.output_per_mtok==='number'?p.output_per_mtok:10.0;
  const caR=typeof p.cache_read_per_mtok==='number'?p.cache_read_per_mtok:(inR*0.1);
  const totIn=u?.input_tokens||0,cac=Math.min(totIn,u?.cached_input_tokens||0),unc=Math.max(0,totIn-cac),out=u?.output_tokens||0;
  return(unc*inR+cac*caR+out*outR)/1e6;
}
function computeCtxMetrics(){
  const mdl=(detail&&detail.model)||selModel||activeModel;
  const meta=getModelMeta(mdl);
  const winTok=Math.max(1000,Number(meta.context_window)||200000);
  const tel=(detail&&detail.telemetry)||{};
  const bd=tel.breakdown||{};
  const ts=tel.turn_stats||[];
  const lastTurn=ts.length?ts[ts.length-1]:null;
  const kids=(detail&&detail.children)||[];
  const sysPromptTok=Math.round((bd.system_prompt_bytes||3200)/4);
  const sysToolsTok=Math.round((bd.system_tools_bytes||6400)/4);
  const skillsTok=Math.round((bd.skills_bytes||0)/4);
  const subTok=kids.reduce((s,k)=>s+Math.min(2000,Math.round((k.context_bytes||0)/16)),0);
  const pluginsTok=Math.round((bd.plugins_bytes||0)/4);
  const mcpTok=Math.round((bd.mcp_bytes||0)/4);
  const rulesTok=Math.round((bd.rules_bytes||0)/4);
  const overhead=sysPromptTok+sysToolsTok+skillsTok+subTok+pluginsTok+mcpTok+rulesTok;
  const rawMsgTok=Math.round(((tel.user_bytes||0)+(tel.assistant_bytes||0)+(tel.tool_bytes||0))/4);
  let msgTok=rawMsgTok;
  if(lastTurn&&(lastTurn.input_tokens||0)>overhead){
    msgTok=Math.max(rawMsgTok,(lastTurn.input_tokens||0)+(lastTurn.output_tokens||0)-overhead);
  }
  const hasSession=!!(curSid&&(rawMsgTok>0||ts.length>0));
  const usedTok=hasSession?Math.min(winTok,msgTok+overhead):overhead;
  const otherTok=Math.max(0,usedTok-(hasSession?msgTok+overhead:overhead));
  const freeTok=Math.max(0,winTok-usedTok);
  const usedPct=Math.min(100,(usedTok*100)/winTok);
  return{meta,winTok,usedTok,usedPct,msgTok:hasSession?msgTok:0,sysPromptTok,sysToolsTok,skillsTok,subTok,pluginsTok,mcpTok,rulesTok,otherTok,freeTok,lastTurn,kids,tel};
}
function largestRemainderPcts(toks,total){
  if(total<=0)return toks.map(()=>0);
  const exact=toks.map(t=>(Math.max(0,t)*1000)/total);
  const floors=exact.map(x=>Math.floor(x));
  let rem=1000-floors.reduce((a,b)=>a+b,0);
  const order=exact.map((x,i)=>({i,f:x-floors[i]})).sort((a,b)=>b.f-a.f);
  for(let k=0;k<order.length&&rem>0;k++){floors[order[k].i]++;rem--;}
  return floors.map(x=>x/10);
}
function getSessionSpeedPoints(){
  const tel=(detail&&detail.telemetry)||{};
  const ts=tel.turn_stats||[];
  const pts=ts.filter(t=>(t.output_tokens||0)>0&&(t.model_ms||0)>80).map((t,idx)=>({
    spd:+((t.output_tokens*1000)/t.model_ms).toFixed(1),
    model:shortModel(t.model||(detail&&detail.model)||activeModel),
    ts:t.ts||0,
    turn:idx+1,
  }));
  if(speedSamples.length&&detail&&detail.running){
    speedSamples.slice(-6).forEach(s=>pts.push({spd:s,model:shortModel(selModel||activeModel),ts:Date.now(),turn:pts.length+1}));
  }
  return pts.slice(-14);
}
function getSessionSpeedSeries(){
  return getSessionSpeedPoints().map(p=>p.spd);
}
function syncCtxRing(ctxPct){
  const val=typeof ctxPct==='number'?ctxPct:computeCtxMetrics().usedPct;
  const btn=document.getElementById('ctx-ring-btn'),arc=document.getElementById('ctx-ring-arc'),lbl=document.getElementById('ctx-ring-lbl');
  if(btn)btn.classList.toggle('crit',val>=85);
  const circ=47.1,off=String((circ*(1-Math.min(100,val)/100)).toFixed(1));
  const stroke=val>=85?'#ef4444':val>65?'var(--warn)':'var(--accent)';
  const txt=`${val.toFixed(1)}%`;
  if(arc&&lbl){
    arc.style.strokeDashoffset=off;arc.style.stroke=stroke;
    const ttl=getCacheTtlRemSec();
    if(ttl>0)lbl.innerHTML=`<span class="cache-dot" title="Claude 5m cache warm"></span><span>${txt}</span>`;
    else lbl.textContent=txt;
  }
  syncSpeedDial();
  if(beamPalette==='quota'){
    const stops=resolvedBeamStops();
    stops.forEach((c,i)=>document.documentElement.style.setProperty(`--sb-c${i+1}`,c));
  }
}
function switchTelPop(which){
  const trig=lastTelTrig||document.getElementById(which==='spd'?'spd-dial-btn':'ctx-ring-btn');
  if(which==='spd')openSpdPop(trig,true);
  else openCtxPop(trig,true);
}
function syncSpeedDial(){
  const btn=document.getElementById('spd-dial-btn'),nd=document.getElementById('spd-needle-g'),arc=document.getElementById('spd-dial-arc'),lbl=document.getElementById('spd-dial-lbl');
  if(!nd||!arc||!lbl)return;
  const series=getSessionSpeedSeries();
  const curSpd=series.length?series[series.length-1]:0;
  if(btn)btn.classList.toggle('live',curSpd>0);
  const ratio=Math.min(1,Math.max(0,curSpd/180));
  const ang=(-125+ratio*250).toFixed(1);
  nd.setAttribute('transform',`rotate(${ang} 10 11)`);
  arc.style.strokeDashoffset=String((33.5*(1-ratio)).toFixed(1));
  lbl.textContent=curSpd>0?`${curSpd.toFixed(1)} tok/s`:'—';
}
function hlCtxSeg(idx){
  const w=document.getElementById('ctx-pop-wrap');if(!w)return;
  w.setAttribute('data-hl',String(idx));
  w.querySelectorAll('[data-si]').forEach(el=>el.setAttribute('data-on',el.dataset.si===String(idx)?'1':'0'));
}
function clearCtxHl(){
  const w=document.getElementById('ctx-pop-wrap');if(!w)return;
  w.removeAttribute('data-hl');
  w.querySelectorAll('[data-si]').forEach(el=>el.removeAttribute('data-on'));
}
function openCtxPop(btn,keepOpen=false){
  if(btn)lastTelTrig=btn;
  const m=computeCtxMetrics();
  const u=(detail&&detail.usage)||{};
  const ts=(m.tel&&m.tel.turn_stats)||[];
  const compactedPending=!!((m.tel.compactions||0)>0&&(!m.lastTurn||m.tel.compacted_after_reply));
  const segs=[
    {n:'Messages',tok:m.msgTok,c:'#3b82f6'},
    {n:'System prompt',tok:m.sysPromptTok,c:'#ea580c'},
    {n:'System tools',tok:m.sysToolsTok,c:'#10b981'},
    {n:'Skills',tok:m.skillsTok,c:'#78716c'},
    {n:'Subagents',tok:m.subTok,c:'#6366f1'},
    {n:'Plugins',tok:m.pluginsTok,c:'#a855f7'},
    {n:'Mcp Tools',tok:m.mcpTok,c:'#94a3b8'},
    {n:'Rules',tok:m.rulesTok,c:'#94a3b8'},
    {n:'Other',tok:m.otherTok,c:'#64748b'},
    {n:'Free space',tok:m.freeTok,c:'',free:true},
  ];
  const segPcts=largestRemainderPcts(segs.map(s=>s.tok),m.winTok);
  const lastIn=(m.lastTurn&&m.lastTurn.input_tokens)||u.input_tokens||0;
  const lastCac=Math.min(lastIn,(m.lastTurn&&m.lastTurn.cached_input_tokens)||u.cached_input_tokens||0);
  const newIn=Math.max(0,lastIn-lastCac);
  const caDen=Math.max(1,lastIn);
  const caPct=lastIn>0?(lastCac*100)/caDen:0;
  const nwPct=lastIn>0?(newIn*100)/caDen:0;
  const orchMap=new Map();
  for(const t of ts){if(t.model)orchMap.set(t.model,t);}
  const orchHtml=orchMap.size>1?`
    <div style="border-top:1px solid var(--border);padding-top:7px;display:flex;flex-direction:column;gap:4px">
      <div style="font-size:11px;color:var(--fg-muted)">Orchestrator context (${orchMap.size} models)</div>
      ${[...orchMap.entries()].map(([mid,lt])=>{
        const mm=getModelMeta(mid),mw=Math.max(1000,Number(mm.context_window)||m.winTok);
        const mu=Math.min(mw,(lt.input_tokens||0)+(lt.output_tokens||0));
        return`<div style="display:flex;justify-content:space-between;font:11.5px/1.3 var(--font-mono)"><span style="color:var(--fg-dim)">${esc(mm.display_name||shortModel(mid))}</span><span>${fmtTok1(mu)} / ${fmtTok1(mw)} (${((mu*100)/mw).toFixed(1)}%)</span></div>`;
      }).join('')}
    </div>`:'';
  const subHtml=m.kids.length?`
    <div style="border-top:1px solid var(--border);padding-top:8px;display:flex;flex-direction:column;gap:6px">
      <div style="display:flex;align-items:center;gap:6px;color:var(--fg-muted);font-size:12px"><span>🤖 Subagents</span><span class="tp-badge">${m.kids.length}</span></div>
      <div style="display:flex;flex-direction:column;gap:6px;max-height:220px;overflow-y:auto">
        ${m.kids.map(k=>{
          const sm=getModelMeta(k.model||activeModel);
          const swin=Math.max(1000,Number(sm.context_window)||m.winTok);
          const sctx=Math.min(swin,Math.max(Math.round((k.context_bytes||0)/4),(k.usage?.input_tokens||0)>0?Math.round((k.usage.input_tokens||0)/Math.max(1,k.requests||1)):0));
          const spct=Math.min(100,(sctx*100)/swin);
          const su=k.usage||{};
          const stot=(su.input_tokens||0)+(su.output_tokens||0);
          const scac=(su.input_tokens||0)>0?((su.cached_input_tokens||0)*100)/(su.input_tokens||1):0;
          const scost=estCostUsd(su,sm);
          return`<div class="pt-sub-card ${selSubSid===k.sid?'sel':''}" data-sid="${esc(k.sid)}" onclick="selSubSid=this.dataset.sid;closeAllPops();openSid(this.dataset.sid)">
            <div style="display:flex;align-items:center;gap:6px;font-size:12px">
              <span style="width:7px;height:7px;border-radius:99px;background:#22c55e;flex-shrink:0"></span>
              <strong style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(k.task||k.role||k.sid)}</strong>
              <span class="f-pill" style="height:17px;padding:0 5px;font-size:10px">${esc(sm.display_name||shortModel(k.model))}</span>
              <span class="tp-badge" style="min-width:16px;height:16px;font-size:10px">${k.turns||1}</span>
              <strong style="font-family:var(--font-mono);font-size:11.5px">${spct.toFixed(1)}%</strong>
            </div>
            <div style="display:flex;align-items:center;gap:8px">
              <div class="pt-sub-bar" style="flex:1"><span style="width:${spct.toFixed(1)}%"></span></div>
              <span style="font:11px/1 var(--font-mono);color:var(--fg-muted)">${fmtTok1(sctx)} / ${fmtTok1(swin)}</span>
            </div>
            <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;font:11px/1.2 var(--font-mono);color:var(--fg-muted)">
              <span>Total ${fmtTok1(stot)}</span>
              <span>Cache ${scac.toFixed(1)}%</span>
              <span>$${scost.toFixed(2)}</span>
            </div>
          </div>`;
        }).join('')}
      </div>
    </div>`:'';
  const pop=document.getElementById('ctx-pop');
  const compBadge=compactedPending?'Compacted (est.)':`Compacted ${m.tel.compactions||0}x`;
  pop.innerHTML=`
    <div class="ctx-pop-wrap" id="ctx-pop-wrap" style="display:flex;flex-direction:column;gap:9px;font-size:12.5px">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
        <div class="sb-seg" style="flex:1;display:grid;grid-template-columns:1fr 1fr">
          <button class="active" onclick="event.stopPropagation();switchTelPop('ctx')">Context</button>
          <button onclick="event.stopPropagation();switchTelPop('spd')">Session stats</button>
        </div>
        <span class="f-pill" style="height:22px;font-size:11px;cursor:default">${esc(compBadge)}</span>
      </div>
      <div style="display:flex;justify-content:space-between;align-items:baseline">
        <strong style="font-size:13.5px">${compactedPending?'~':''}${m.usedPct.toFixed(1)}% used</strong>
        <span style="font:12px/1.2 var(--font-mono);color:var(--fg-muted)">${compactedPending?'~':''}${fmtTok1(m.usedTok)} / ${fmtTok1(m.winTok)}</span>
      </div>
      <div class="ctx-seg-bar" onmouseleave="clearCtxHl()">
        ${segs.map((s,i)=>!s.free&&s.tok>0?`<span data-si="${i}" onmouseenter="hlCtxSeg(${i})" style="width:${Math.max(0.4,segPcts[i]).toFixed(2)}%;background:${s.c}"></span>`:'').join('')}
      </div>
      <div style="display:flex;flex-direction:column;gap:2px" onmouseleave="clearCtxHl()">
        ${segs.map((s,i)=>`<div class="ctx-leg-row" data-si="${i}" onmouseenter="hlCtxSeg(${i})">
          <span style="display:inline-flex;align-items:center;gap:8px;color:var(--fg-dim)"><i class="pt-ctx-sw ${s.free?'free':''}" ${s.free?'':`style="background:${s.c}"`}></i><span>${s.n}</span></span>
          <span style="display:inline-flex;align-items:center;gap:10px;font:12px/1.2 var(--font-mono)"><span style="color:var(--fg-muted)">${fmtTok1(s.tok)}</span><strong style="min-width:42px;text-align:right;color:var(--fg)">${segPcts[i].toFixed(1)}%</strong></span>
        </div>`).join('')}
      </div>
      <div style="border-top:1px solid var(--border);padding-top:7px;display:flex;flex-direction:column;gap:5px">
        <div class="ctx-seg-bar">
          <span style="width:${caPct.toFixed(1)}%;background:#2563eb"></span>
          <span style="width:${nwPct.toFixed(1)}%;background:#eab308"></span>
        </div>
        <div class="ctx-leg-row" style="cursor:default">
          <span style="display:inline-flex;align-items:center;gap:8px;color:var(--fg-dim)"><i style="width:8px;height:8px;border-radius:99px;background:#2563eb;display:inline-block"></i><span>Cached context</span></span>
          <span style="display:inline-flex;align-items:center;gap:10px;font:12px/1.2 var(--font-mono)"><span style="color:var(--fg-muted)">${fmtTok1(lastCac)}</span><strong style="min-width:42px;text-align:right">${caPct.toFixed(1)}%</strong></span>
        </div>
        <div class="ctx-leg-row" style="cursor:default">
          <span style="display:inline-flex;align-items:center;gap:8px;color:var(--fg-dim)"><i style="width:8px;height:8px;border-radius:99px;background:#eab308;display:inline-block"></i><span>New input</span></span>
          <span style="display:inline-flex;align-items:center;gap:10px;font:12px/1.2 var(--font-mono)"><span style="color:var(--fg-muted)">${fmtTok1(newIn)}</span><strong style="min-width:42px;text-align:right">${nwPct.toFixed(1)}%</strong></span>
        </div>
      </div>
      ${orchHtml}
      ${subHtml}
      <div style="display:flex;justify-content:space-between;gap:6px;padding-top:4px;border-top:1px solid var(--border)">
        <button class="btn-xs" onclick="closeAllPops();compactCurrent()">Compact</button>
        <button class="btn-pri" style="height:26px;font-size:11.5px" onclick="closeAllPops();openUsageModal('overview')">Dashboard</button>
      </div>
    </div>`;
  openPop('ctx-pop',btn,keepOpen);
}
function buildSmoothTpSvg(arr,avgSpd){
  if(arr.length<2)return`<div style="font-size:11.5px;color:var(--fg-muted);padding:8px 0">Stream or complete a turn to plot throughput</div>`;
  const W=276,H=54,padT=8,padB=6,spanH=H-padT-padB;
  const mx=Math.max(20,...arr)*1.12;
  const pts=arr.map((v,i)=>({x:(i/(arr.length-1))*(W-8)+4,y:padT+spanH-(v/mx)*spanH}));
  let d=`M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for(let i=0;i<pts.length-1;i++){
    const p0=pts[Math.max(0,i-1)],p1=pts[i],p2=pts[i+1],p3=pts[Math.min(pts.length-1,i+2)];
    const cp1x=p1.x+(p2.x-p0.x)/6,cp1y=Math.min(H-2,Math.max(2,p1.y+(p2.y-p0.y)/6));
    const cp2x=p2.x-(p3.x-p1.x)/6,cp2y=Math.min(H-2,Math.max(2,p2.y-(p3.y-p1.y)/6));
    d+=` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  const last=pts[pts.length-1];
  const area=`${d} L ${last.x.toFixed(1)} ${H} L ${pts[0].x.toFixed(1)} ${H} Z`;
  const avgY=(padT+spanH-(avgSpd/mx)*spanH).toFixed(1);
  return`<svg viewBox="0 0 ${W} ${H}" style="width:100%;height:${H}px;overflow:visible;cursor:crosshair" onmousemove="onSpdSparkHover(event)" onmouseleave="onSpdSparkLeave(${arr.length},${Math.round(avgSpd)})">
    <defs><linearGradient id="pt-tp-grad" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#3b82f6" stop-opacity="0.34"/><stop offset="100%" stop-color="#3b82f6" stop-opacity="0.0"/></linearGradient></defs>
    <path d="${area}" fill="url(#pt-tp-grad)"/>
    <line x1="4" y1="${avgY}" x2="${W-4}" y2="${avgY}" stroke="var(--fg-muted)" stroke-opacity="0.38" stroke-width="1" stroke-dasharray="3 3"/>
    <path d="${d}" fill="none" stroke="#3b82f6" stroke-width="1.8" stroke-linecap="round"/>
    <line id="spd-xhair" x1="${last.x.toFixed(1)}" y1="2" x2="${last.x.toFixed(1)}" y2="${H-2}" stroke="#93c5fd" stroke-width="1" stroke-dasharray="2 2" style="opacity:0"/>
    <circle id="spd-xdot" cx="${last.x.toFixed(1)}" cy="${last.y.toFixed(1)}" r="3.4" fill="#eff6ff" stroke="#3b82f6" stroke-width="1.4" style="opacity:0"/>
    <circle cx="${last.x.toFixed(1)}" cy="${last.y.toFixed(1)}" r="5.5" fill="#3b82f6" fill-opacity="0.28"/>
    <circle cx="${last.x.toFixed(1)}" cy="${last.y.toFixed(1)}" r="2.6" fill="#93c5fd"/>
  </svg>`;
}
function onSpdSparkHover(ev){
  const pts=getSessionSpeedPoints();if(pts.length<2)return;
  const r=ev.currentTarget.getBoundingClientRect();
  const idx=Math.min(pts.length-1,Math.max(0,Math.round(((ev.clientX-r.left)/Math.max(1,r.width))*(pts.length-1))));
  const p=pts[idx],W=276,H=54,padT=8,padB=6,spanH=H-padT-padB;
  const mx=Math.max(20,...pts.map(x=>x.spd))*1.12;
  const cx=(idx/(pts.length-1))*(W-8)+4,cy=padT+spanH-(p.spd/mx)*spanH;
  const xh=document.getElementById('spd-xhair'),xd=document.getElementById('spd-xdot');
  if(xh){xh.setAttribute('x1',cx.toFixed(1));xh.setAttribute('x2',cx.toFixed(1));xh.style.opacity='0.85';}
  if(xd){xd.setAttribute('cx',cx.toFixed(1));xd.setAttribute('cy',cy.toFixed(1));xd.style.opacity='1';}
  const ro=document.getElementById('spd-hover-ro');
  const tm=p.ts?new Date(p.ts).toLocaleTimeString([],{hour:'2-digit',minute:'2-digit'}):`#${p.turn}`;
  if(ro)ro.textContent=`${p.model} (${tm}) ${p.spd} tok/s`;
}
function onSpdSparkLeave(n,avg){
  const xh=document.getElementById('spd-xhair'),xd=document.getElementById('spd-xdot'),ro=document.getElementById('spd-hover-ro');
  if(xh)xh.style.opacity='0';if(xd)xd.style.opacity='0';
  if(ro)ro.textContent=n?`Last ${n} avg ${avg} tok/s`:'No samples yet';
}
function renderSpdPopBody(){
  const pop=document.getElementById('spd-pop');if(!pop)return;
  const tel=(detail&&detail.telemetry)||{};
  const u=(detail&&detail.usage)||{};
  const ts=tel.turn_stats||[];
  const kids=(detail&&detail.children)||[];
  const mdl=(detail&&detail.model)||selModel||activeModel;
  const meta=getModelMeta(mdl);
  const totTools=ts.reduce((s,t)=>s+(t.tools||0),0);
  const totSteps=ts.reduce((s,t)=>s+Math.max(1,(t.tools||0)+1),0);
  const totErrs=(tel.recent_tools||[]).filter(r=>r.ok===false).length;
  const totIn=u.input_tokens||0,totCac=u.cached_input_tokens||0,totOut=u.output_tokens||0,totThink=u.reasoning_tokens||ts.reduce((s,t)=>s+(t.reasoning_tokens||0),0);
  const totTok=totIn+totOut;
  const mainCost=estCostUsd(u,meta);
  const arr=getSessionSpeedSeries();
  const avgSpd=arr.length?arr.reduce((a,b)=>a+b,0)/arr.length:0;
  const peakSpd=arr.length?Math.max(...arr):0;
  const latestSpd=arr.length?arr[arr.length-1]:0;
  const cacheHit=totIn>0?(totCac*100)/totIn:0;
  const totModelMs=ts.reduce((s,t)=>s+(t.model_ms||0),0);
  const totToolMs=ts.reduce((s,t)=>s+(t.tool_ms||0),0);
  const ttftMs=firstTokMs||(ts.length&&totModelMs>0?Math.min(18000,Math.round(totModelMs/Math.max(1,ts.length*3))):0);
  const subTok=kids.reduce((s,k)=>s+((k.usage?.input_tokens||0)+(k.usage?.output_tokens||0)),0);
  const subIn=kids.reduce((s,k)=>s+(k.usage?.input_tokens||0),0);
  const subCac=kids.reduce((s,k)=>s+(k.usage?.cached_input_tokens||0),0);
  const subCachePct=subIn>0?(subCac*100)/subIn:0;
  const subReqs=kids.reduce((s,k)=>s+(k.requests||k.turns||0),0);
  const subTools=kids.reduce((s,k)=>s+(k.tool_count||0),0);
  const subCost=kids.reduce((s,k)=>s+estCostUsd(k.usage||{},getModelMeta(k.model||activeModel)),0);
  pop.innerHTML=`
    <div style="display:flex;flex-direction:column;gap:6px;font-size:12.5px">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:2px">
        <div class="sb-seg" style="flex:1;display:grid;grid-template-columns:1fr 1fr">
          <button onclick="event.stopPropagation();switchTelPop('ctx')">Context</button>
          <button class="active" onclick="event.stopPropagation();switchTelPop('spd')">Session stats</button>
        </div>
      </div>
      <div class="pt-stat-row"><span class="k">Turns / steps</span><span class="v">${ts.length} / ${totSteps}</span></div>
      <div class="pt-stat-row"><span class="k">Total tokens</span><span class="v">${fmtTok1(totTok)}</span></div>
      <div class="pt-stat-row"><span class="k">API equivalent</span><span class="v">$${mainCost.toFixed(2)}</span></div>
      <div class="pt-stat-row"><span class="k">Average speed</span><span class="v">${Math.round(avgSpd)} tok/s</span></div>
      <div class="pt-stat-row"><span class="k">Peak request speed</span><span class="v">${peakSpd.toFixed(1)} tok/s</span></div>
      <div class="pt-stat-row"><span class="k">Latest speed</span><span class="v">${latestSpd.toFixed(1)} tok/s</span></div>
      <div class="pt-tp-card" style="margin:3px 0">
        <div style="display:flex;justify-content:space-between;align-items:center;font-size:11.5px;color:var(--fg-muted)">
          <span>Recent throughput</span>
          <span id="spd-hover-ro" style="font-family:var(--font-mono)">${arr.length?`Last ${arr.length} avg ${Math.round(avgSpd)} tok/s`:'No samples yet'}</span>
        </div>
        ${buildSmoothTpSvg(arr,avgSpd)}
      </div>
      <div class="pt-stat-row"><span class="k">Cache hit</span><span class="v">${cacheHit.toFixed(1)}%</span></div>
      <button class="pt-more-btn" onclick="event.stopPropagation();spdMoreOpen=!spdMoreOpen;renderSpdPopBody()">
        <span>More statistics</span><span style="color:var(--fg-muted)">${spdMoreOpen?'▾':'›'}</span>
      </button>
      ${spdMoreOpen?`
        <div style="border-top:1px solid var(--border);padding-top:6px;display:flex;flex-direction:column;gap:4px">
          <div class="pt-stat-row"><span class="k">Input</span><span class="v">${fmtTok1(totIn)}</span></div>
          <div class="pt-stat-row"><span class="k">Cache read</span><span class="v">${fmtTok1(totCac)}</span></div>
          <div class="pt-stat-row"><span class="k">Output</span><span class="v">${fmtTok1(totOut)}</span></div>
          <div class="pt-stat-row"><span class="k">Thinking tokens</span><span class="v">${fmtTok1(totThink)}</span></div>
          <div class="pt-stat-row"><span class="k">Request count</span><span class="v">${u.calls||ts.length}</span></div>
          <div class="pt-stat-row"><span class="k">Tool calls / errors</span><span class="v">${totTools} / ${totErrs}</span></div>
          <div class="pt-stat-row"><span class="k">Model time</span><span class="v">${fmtDurLong(totModelMs)}</span></div>
          <div class="pt-stat-row"><span class="k">Tool time</span><span class="v">${fmtDurLong(totToolMs)}</span></div>
          <div class="pt-stat-row"><span class="k">First token latency</span><span class="v">${ttftMs?fmtDurLong(ttftMs):'—'}</span></div>
          <div style="border-top:1px solid var(--border);margin-top:4px;padding-top:6px;display:flex;flex-direction:column;gap:4px">
            <div style="display:flex;align-items:center;gap:6px;color:var(--fg-muted);font-size:12px;margin-bottom:2px"><span>🤖 Subagents</span><span class="tp-badge">${kids.length}</span></div>
            <div class="pt-stat-row"><span class="k">Subagent tokens</span><span class="v">${fmtTok1(subTok)}</span></div>
            <div class="pt-stat-row"><span class="k">Combined total</span><span class="v">${fmtTok1(totTok+subTok)}</span></div>
            <div class="pt-stat-row"><span class="k">Requests / tools</span><span class="v">${subReqs} / ${subTools}</span></div>
            <div class="pt-stat-row"><span class="k">Subagent cache</span><span class="v">${subCachePct.toFixed(1)}%</span></div>
            <div class="pt-stat-row"><span class="k">Subagent est. cost</span><span class="v">$${subCost.toFixed(2)}</span></div>
            <div class="pt-stat-row"><span class="k">Combined est. cost</span><span class="v">$${(mainCost+subCost).toFixed(2)}</span></div>
          </div>
        </div>`:''}
    </div>`;
}
function openSpdPop(btn,keepOpen=false){
  if(btn)lastTelTrig=btn;
  renderSpdPopBody();
  openPop('spd-pop',btn,keepOpen);
}

function syncJumpPill(){
  const pill=document.getElementById('jump-latest');if(!pill)return;
  const show=sbMode==='threads'&&!stickToBottom&&!!(detail&&((detail.messages&&detail.messages.length)||detail.running));
  pill.classList.toggle('show',show);
  const live=!!(detail&&detail.running);
  pill.classList.toggle('live',live);
  pill.textContent=live?'↓ Live output / Jump to latest':'↓ Jump to bottom';
}
function jumpToBottom(){
  const pane=document.getElementById('pane');
  stickToBottom=true;progScroll=true;
  pane.scrollTo({top:pane.scrollHeight,behavior:'smooth'});
  setTimeout(()=>{progScroll=false;syncJumpPill();},260);
}

function syncActionBtn(){
  const actBtn=document.getElementById('act-btn'),actIco=document.getElementById('act-ico'),stopPill=document.getElementById('stop-pill-btn');
  const running=!!(detail&&detail.running);
  const hasTxt=!!(document.getElementById('inp')?.value.trim());
  actBtn.classList.remove('stop','steer');
  stopPill.classList.toggle('show',running&&hasTxt);
  if(running&&hasTxt){
    actBtn.classList.add('steer');actBtn.title='Steer active turn live (Enter)';
    actIco.innerHTML='<svg viewBox="0 0 24 24"><path d="M9 10l-5 5 5 5"/><path d="M20 4v7a4 4 0 0 1-4 4H4"/></svg>';
  }else if(running){
    actBtn.classList.add('stop');actBtn.title='Stop active turn';
    actIco.innerHTML='<svg viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none"/></svg>';
  }else{
    actBtn.title='Send (Enter)';
    actIco.innerHTML='<svg viewBox="0 0 24 24"><path d="M12 19V5M5 12l7-7 7 7"/></svg>';
  }
}

function toggleInspectorPin(){inspPinned=!inspPinned;applyLayoutPrefs();toast(inspPinned?'Pinned Overview panel open':'Unpinned Overview panel');}
function computeTabGhost(){
  if(!detail||detail.running||(detail.pending&&detail.pending.length))return '';
  const inp=document.getElementById('inp');if(inp&&inp.value.trim())return '';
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
  if(g)txt.textContent=`Suggested next: ${g}`;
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
  const badge=rtok?`${rtok} thinking tok`:`${Math.max(1,Math.round(raw.length/4))} est tok`;
  return `<div class="think-box ${isOpen?'open':''}">
    <div class="think-hdr" data-tk="${esc(key)}" onclick="toggleThinkBox(this.dataset.tk)">
      <span>${live?'● Thinking live…':'💭 Thought process'} <span style="opacity:.7">(${esc(badge)})</span></span>
      <span style="display:inline-flex;align-items:center;gap:8px">
        ${!live?`<span class="meta-lnk" data-tk="${esc(key)}" onclick="event.stopPropagation();translateThink(this.dataset.tk)">Translate</span>`:''}
        <span>${isOpen?'▾':'▸'}</span>
      </span>
    </div>
    <div class="think-body">${esc(shown)}</div>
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
    lastHtml='';render();return;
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

function render(){
  if(sbMode==='auto'){renderAutoStage();return;}
  if(!detail)return;
  document.querySelector('.composer-dock').style.display='';
  document.getElementById('parent-btn').style.display=detail.parent_sid?'inline-flex':'none';
  const sMeta=sessions.find(s=>s.sid===curSid);
  const stEl=document.getElementById('stitle');
  if(!stEl.querySelector('input'))stEl.textContent=detail.title||(sMeta&&sMeta.label)||(curSid?curSid:'New thread');
  syncContextStrip();renderInspector();renderDiffDock();updateDocTitle();syncActionBtn();syncComposerBeam();syncTabGhost();

  const pane=document.getElementById('pane'),inner=document.getElementById('tl-inner');
  if(forceTail)stickToBottom=true;
  inlineVisStore=[];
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

  let html='';
  if(!grouped.length&&!pending.length&&!detail.running){
    html=renderHero();
  }else{
    const renderedThinkTurns=new Set();
    html+=grouped.map(it=>{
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
        const editBtn=!detail.running?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="startInlineEdit(+this.dataset.u)" title="Edit message in place & resend">✎ Edit</button>`:'';
        const revCodeBtn=(!detail.running&&it.hasSnap)?`<button class="meta-lnk" style="color:var(--accent)" data-u="${it.uIdx}" onclick="rewindTurn(+this.dataset.u,true)" title="Restore worktree files & chat to before this turn">↺ Restore</button>`:'';
        const revChatBtn=!detail.running?`<button class="meta-lnk" data-u="${it.uIdx}" onclick="rewindTurn(+this.dataset.u,false)" title="Rewind conversation to this turn without reverting files">↶ Rewind</button>`:'';
        return `<div class="u-row" id="u-turn-${it.uIdx}">
          <div class="u-bubble">${imgRow}${esc(it.txt)}</div>
          <div class="msg-acts">
            ${editBtn}${revCodeBtn}${revChatBtn}
            <button class="meta-lnk" data-u="${it.uIdx}" onclick="copyText(userTurnTexts[+this.dataset.u]||'','Copied prompt',this)">Copy</button>
            <button class="meta-lnk" data-u="${it.uIdx}" onclick="forkFromTurn(+this.dataset.u)" title="Create a new branch session up through this turn">⑂ Fork here</button>
          </div>
        </div>`;
      }
      if(it.kind==='work'){
        const counts={};for(const c of it.calls)counts[c.verb]=(counts[c.verb]||0)+1;
        const bd=Object.entries(counts).map(([k,v])=>`${v} ${k.toLowerCase()}`).join(', ');
        const isOpen=!!openLogs[it.id];
        const ts=turnStats[it.uIdx];
        let thinkHtml='';
        if(ts&&ts.reasoning&&!renderedThinkTurns.has(it.uIdx)){
          renderedThinkTurns.add(it.uIdx);
          thinkHtml=renderThinkCard(`th-${it.uIdx}`,ts.reasoning,ts.reasoning_tokens||0,false);
        }
        const durLbl=(ts&&ts.elapsed_ms>0)?`Worked for ${fmtDurShort(ts.elapsed_ms)}`:'Worked';
        let wlMeta='';
        if(turnMetaOn&&ts&&(ts.input_tokens||ts.output_tokens)){
          const ch=ts.input_tokens?Math.round((ts.cached_input_tokens||0)*100/ts.input_tokens):0;
          const mTag=shortModel(ts.model||(detail&&detail.model)||activeModel);
          const uCost=estCostUsd({input_tokens:ts.input_tokens||0,cached_input_tokens:ts.cached_input_tokens||0,output_tokens:ts.output_tokens||0},getModelMeta(ts.model||(detail&&detail.model)||activeModel));
          wlMeta=`<span class="wl-meta-inline">[${esc(mTag)}] Cache ${ch}% In ${fmtTok1(ts.input_tokens||0)} / Out ${fmtTok1(ts.output_tokens||0)} $${uCost.toFixed(2)}</span>`;
        }
        const rows=it.calls.map(c=>{
          const tId=`ti-${c.id}`;
          const tDur=toolTimings[c.id]!=null?`<span style="margin-left:auto;font:11px/1 var(--font-mono);color:var(--fg-muted)">${fmtDurShort(toolTimings[c.id])}</span>`:'';
          return `<div class="wl-item ${openTools[tId]?'open':''}" id="${esc(tId)}">
            <button class="wl-hdr" data-tid="${esc(tId)}" onclick="toggleToolItem(this.dataset.tid)">
              <span style="font-weight:600;color:var(--fg)">${esc(c.verb)}</span>
              <span class="wl-arg">${esc(c.arg)}</span>
              ${tDur}
            </button>
            <div class="wl-out">${esc((c.out||'(no output)').slice(0,2400))}</div>
          </div>`;
        }).join('');
        return `${thinkHtml}<div class="worklog ${isOpen?'open':''}" id="${esc(it.id)}">
          <button class="wl-sum" data-wid="${esc(it.id)}" onclick="toggleWorklog(this.dataset.wid)">
            <span>${esc(durLbl)} (${it.calls.length} tool${it.calls.length===1?'':'s'}: ${esc(bd)})</span>
            ${wlMeta}
            <span class="wl-chev"><span class="ico sm"><svg viewBox="0 0 24 24"><path d="m9 18 6-6-6-6"/></svg></span></span>
          </button>
          <div class="wl-items">${rows}</div>
        </div>`;
      }
      if(it.kind==='artifact_card'){
        const baseA=it.art||{};
        const liveA=((detail&&detail.artifacts)||[]).find(x=>x.id===baseA.id)||baseA;
        const ico=liveA.kind==='plan'?'📋':liveA.kind==='html'?'⚡':(liveA.kind==='svg'||liveA.kind==='mermaid')?'◈':'📄';
        const needApprove=liveA.request_feedback||liveA.kind==='plan';
        const isApproved=liveA.approved_version&&liveA.approved_version>=baseA.version;
        const appBtn=needApprove?(isApproved?`<span class="f-pill" style="color:var(--ok);border-color:var(--ok)">✓ Approved v${liveA.approved_version}</span>`:`<button class="btn-pri" style="height:26px;font-size:12px" data-id="${esc(baseA.id)}" data-v="${baseA.version}" onclick="approvePlanArtifact(this.dataset.id,+this.dataset.v)">✓ Approve &amp; Proceed</button>`):'';
        const cleanBtn=liveA.kind==='plan'?`<button class="btn-xs" data-id="${esc(baseA.id)}" data-t="${esc(liveA.title||baseA.id)}" data-v="${baseA.version}" onclick="handoffPlanToCleanThread(this.dataset.id,this.dataset.t,+this.dataset.v)" title="Execute this plan in a fresh Smart-Zone thread">⑂ Clean Thread</button>`:'';
        return `<div class="art-card ${liveA.kind==='plan'?'plan':''}">
          <div style="min-width:0;flex:1">
            <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap"><strong style="font-size:13.5px;color:var(--fg)">${ico} ${esc(liveA.title||baseA.id)}</strong><span class="f-pill" style="height:19px;font-size:10.5px">v${baseA.version} / ${esc(liveA.kind||'doc')}</span></div>
            <div style="font-size:11.5px;color:var(--fg-muted);margin-top:2px">${esc(baseA.label||`/artifacts/${baseA.id}`)}</div>
          </div>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
            <button class="btn-xs" data-id="${esc(baseA.id)}" data-v="${baseA.version}" onclick="openPersistentArtifact(this.dataset.id,+this.dataset.v)">▶ Preview</button>
            <a class="btn-xs" style="text-decoration:none" href="/artifacts/${encodeURIComponent(baseA.id)}?v=${baseA.version}" target="_blank" rel="noopener noreferrer">↗ Open</a>
            <button class="btn-xs" data-id="${esc(baseA.id)}" data-v="${baseA.version}" onclick="promptArtifactComment(this.dataset.id,+this.dataset.v,'')">💬 Comment</button>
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
      replyTexts[it.uIdx]=it.txt;
      return `${thinkPre}<div class="a-row">${fmtMd(it.txt)}${metaFoot}<div class="msg-acts" style="justify-content:flex-end;margin-top:4px">
        <button class="meta-lnk" data-u="${it.uIdx}" onclick="copyText(replyTexts[+this.dataset.u]||'','Copied reply',this)">Copy</button>
        <button class="meta-lnk" data-u="${it.uIdx}" onclick="forkFromTurn(+this.dataset.u)" title="Fork conversation through this turn">⑂ Fork here</button>
        <button class="meta-lnk" onclick="toggleSideChat('Explain this part in more detail: ')">💬 Ask Side chat</button>
      </div></div>`;
    }).join('');

    if(kids.length){
      html+=`<div class="sub-swarm">${kids.map(k=>`<div class="sub-tile">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px">
          <span class="f-pill" style="color:var(--ok);height:20px">↳ ${esc(k.role||'scout')}</span>
          <span style="font:11px/1 var(--font-mono);color:var(--fg-muted)">${k.tool_count||0} tools / ${k.turns||0}t</span>
        </div>
        <div style="font-size:12.5px;color:var(--fg);white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(k.task||k.sid)}</div>
        <div style="display:flex;align-items:center;justify-content:space-between;margin-top:2px">
          <button class="meta-lnk" data-sid="${esc(k.sid)}" onclick="openSid(this.dataset.sid)">Inspect thread →</button>
          <button class="meta-lnk" style="color:var(--accent)" data-sid="${esc(k.sid)}" onclick="applySubagentPatch(this.dataset.sid)">Apply patch</button>
        </div>
      </div>`).join('')}</div>`;
    }

    if(steered)html+=`<div class="wl-sum" style="color:var(--accent)">↳ Queued live steer: ${esc(steered)}</div>`;
    if(streamReason)html+=renderThinkCard('th-live',streamReason,0,true);
    if(streamTxt)html+=`<div class="a-row">${fmtMd(streamTxt)}<span class="live-cursor"></span></div>`;
    if(detail.running){
      const actLbl=activeTl?`● ${activeTl[0]} - ${activeTl[1]}`:'● Working…';
      html+=`<div class="wl-sum shimmer">${esc(actLbl)}</div>`;
    }
    html+=pending.map(a=>{
      if(a.name==='ask_user'){
        const qs=(a.args&&Array.isArray(a.args.questions))?a.args.questions:[];
        return `<div class="ask-user-card">
          <div class="ap-eyebrow" style="color:var(--accent)">💬 Decision requested by agent</div>
          ${qs.map((q,qi)=>{
            const sel=new Set(askSelections[`${a.id}:${qi}`]||[]);
            return `<div class="ask-q-blk">
              <strong style="font-size:13px;color:var(--fg)">${esc(q.question)}${q.multi_select?' <span style="font-weight:400;font-size:11px;color:var(--fg-muted)">(Select all that apply)</span>':''}</strong>
              ${(q.options||[]).map((opt,oi)=>`<button class="ask-opt-btn ${sel.has(oi)?'sel':''}" onclick="toggleAskOpt(${esc(JSON.stringify(a.id))},${qi},${oi},${!!q.multi_select})"><span>${sel.has(oi)?(q.multi_select?'☑':'◉'):(q.multi_select?'☐':'○')}</span><span>${esc(opt)}</span></button>`).join('')}
            </div>`;
          }).join('')}
          <input class="ap-note-in" id="ap-note-${esc(a.id)}" placeholder="Optional custom answer or nuance…">
          <div class="ap-btns">
            <button class="ap-allow" data-id="${esc(a.id)}" onclick="submitAskUser(this.dataset.id)">Submit answer</button>
            <button class="ap-deny" data-id="${esc(a.id)}" onclick="approve(this.dataset.id,false,false)">Skip</button>
          </div>
        </div>`;
      }
      return `<div class="ap-card">
        <div class="ap-eyebrow">⛨ Approval needed - ${esc(a.name)}</div>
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
      html+=`<div class="changes-card">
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
  }

  if(html!==lastHtml){
    const prevTop=pane.scrollTop;
    inner.innerHTML=html;
    lastHtml=html;
    hydrateInlineVisuals();
    if(stickToBottom){progScroll=true;pane.scrollTop=pane.scrollHeight;progScroll=false;}
    else pane.scrollTop=prevTop;
  }else if(forceTail){
    progScroll=true;pane.scrollTop=pane.scrollHeight;progScroll=false;
  }
  forceTail=false;
  syncJumpPill();
  syncActiveTurnOutline();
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
function closeAc(){acItems=[];document.getElementById('ac-menu').classList.remove('open');}
function updateAc(){
  const inp=document.getElementById('inp'),pos=inp.selectionStart||0,before=inp.value.slice(0,pos);
  const m=before.match(/(?:^|\s)([/@$][A-Za-z0-9_./-]*)$/);
  if(!m)return closeAc();
  const tok=m[1],sig=tok[0],q=tok.slice(1).toLowerCase();
  let list=[];
  if(sig==='/'&&before.trim()===tok){
    list=SLASH_CMDS.filter(x=>x.k.toLowerCase().includes('/'+q)).map(x=>({ins:x.k,lbl:x.k.trim(),desc:x.d,full:true}));
  }else if(sig==='@'){
    const specials=[{ins:'@diff ',lbl:'@diff',desc:'Attach uncommitted git diff'},{ins:'@staged ',lbl:'@staged',desc:'Attach staged git diff'},{ins:'@terminal ',lbl:'@terminal',desc:'Attach recent stateful terminal output'}];
    const fHits=repoFiles.filter(f=>f.toLowerCase().includes(q)).slice(0,12).map(f=>({ins:`@${f} `,lbl:`@${f}`,desc:'Repository file'}));
    list=[...specials.filter(x=>x.lbl.includes(q)),...fHits];
  }else if(sig==='$'){
    list=skills.filter(s=>s.name.toLowerCase().includes(q)).slice(0,12).map(s=>({ins:`$${s.name} `,lbl:`$${s.name}`,desc:`[${s.scope}] ${s.desc}`}));
  }
  if(!list.length)return closeAc();
  acItems=list;acIdx=0;renderAc();
}
function renderAc(){
  const menu=document.getElementById('ac-menu');
  menu.classList.add('open');
  menu.innerHTML=acItems.map((it,i)=>`<button class="ac-row ${i===acIdx?'sel':''}" onmousedown="event.preventDefault();applyAc(${i})"><span class="ac-key">${esc(it.lbl)}</span><span class="ac-desc">${esc(it.desc)}</span></button>`).join('');
}
function applyAc(i){
  const it=acItems[i];if(!it)return;
  const inp=document.getElementById('inp'),pos=inp.selectionStart||0,before=inp.value.slice(0,pos),after=inp.value.slice(pos);
  if(it.full){inp.value=it.ins;}
  else{
    const next=before.replace(/([/@$][A-Za-z0-9_./-]*)$/,it.ins);
    inp.value=next+after;
    inp.selectionStart=inp.selectionEnd=next.length;
  }
  closeAc();autoGrow(inp);inp.focus();
}

/* Global Command Palette (Ctrl+K / Cmd+K) */
function openCmdk(){
  document.getElementById('cmdk').classList.add('open');
  const inp=document.getElementById('cmdk-in');inp.value='';cmdkIdx=0;
  renderCmdk();setTimeout(()=>inp.focus(),20);
}
function closeCmdk(){document.getElementById('cmdk').classList.remove('open');}
function renderCmdk(){
  const q=(document.getElementById('cmdk-in').value||'').trim().toLowerCase();
  const base=[
    {t:'Browse Persistent Artifacts Library',h:'Artifacts',fn:()=>{artTab='library';toggleArtDock(true);loadArtifactLibrary();}},
    {t:'Usage, Cache Health & 53-Week Activity Heatmap',h:'Telemetry',fn:()=>openUsageModal()},
    {t:'Open Settings & Appearance',h:'Ctrl+,',fn:()=>openSettings('general')},
    {t:'Settings · Customize Style & Workflow Packs',h:'Customize',fn:()=>openSettings('customize')},
    {t:'Settings · Per-Role Model Routing',h:'Roles',fn:()=>openSettings('roles')},
    {t:'Settings · Skills & Cold Vault Manager',h:'Skills',fn:()=>openSettings('skills')},
    {t:'Settings · MCP Servers & Memory',h:'MCP',fn:()=>openSettings('mcp')},
    {t:'Add Local Git Project Workspace…',h:'Project',fn:()=>addLocalProject()},
    {t:'New thread',h:'Action',fn:()=>newThread(false)},
    {t:'New isolated Git worktree thread',h:'Worktree',fn:()=>newThread(true)},
    {t:'Scheduled Routines & GitHub Automations',h:'Routines',fn:()=>setSbMode('auto')},
    {t:'Smart Commit active worktree',h:'Git',fn:()=>smartCommit(false)},
    {t:'Ship Pull Request (zero AI trailers)',h:'PR',fn:()=>shipPr()},
    {t:'Move active thread into isolated Worktree',h:'Branch',fn:()=>moveToWorktree()},
    {t:'Toggle Artifacts & Diagram Preview Dock',h:'Preview',fn:()=>toggleArtDock()},
    {t:'Toggle Diff Review Panel',h:'Ctrl+D',fn:()=>toggleDiffPanel()},
    {t:'Toggle Contextual Side Chat (/btw)',h:'Ctrl+;',fn:()=>toggleSideChat()},
    {t:'Toggle Quick Worktree Terminal',h:'Ctrl+`',fn:()=>toggleTerminal()},
    {t:'Fork active thread',h:'Branch',fn:()=>forkCurrent()},
    {t:'Export active thread as Markdown (.md)',h:'Export',fn:()=>exportThreadMd()},
    {t:'Compact session context',h:'Memory',fn:()=>compactCurrent()},
    {t:'Palette: Claude Organic (Warm Terracotta & Cream)',h:'Design',fn:()=>setPalette('claude')},
    {t:'Palette: Codex Neutral (Monochrome & Emerald)',h:'Design',fn:()=>setPalette('codex')},
    {t:'Palette: Twig Studio (Linear Indigo)',h:'Design',fn:()=>setPalette('studio')},
    {t:'Palette: Pure Obsidian (OLED Contrast)',h:'Design',fn:()=>setPalette('obsidian')},
    {t:'Appearance: Follow System Dark/Light',h:'Auto',fn:()=>setColorMode('system')},
    {t:'Appearance: Force Dark Mode',h:'Dark',fn:()=>setColorMode('dark')},
    {t:'Appearance: Force Light Mode',h:'Light',fn:()=>setColorMode('light')},
    ...projects.map(p=>({t:`Project · ${p.name} (${p.branch||'repo'})`,h:'Switch',fn:()=>switchProject(p.path)})),
    ...sessions.slice(0,20).map(s=>({t:`Thread · ${s.label}`,h:shortAge(s.age),fn:()=>openSid(s.sid)})),
  ];
  cmdkItems=base.filter(x=>!q||x.t.toLowerCase().includes(q));
  cmdkIdx=Math.min(cmdkIdx,Math.max(0,cmdkItems.length-1));
  document.getElementById('cmdk-list').innerHTML=cmdkItems.map((x,i)=>`<button class="cmdk-it ${i===cmdkIdx?'sel':''}" onclick="runCmdk(${i})"><span>${esc(x.t)}</span><kbd>${esc(x.h)}</kbd></button>`).join('');
}
function runCmdk(i){const it=cmdkItems[i];closeCmdk();if(it)it.fn();}
function onCmdkKey(e){
  if(e.isComposing||e.keyCode===229)return;
  if(e.key==='Escape'){e.preventDefault();closeCmdk();}
  else if(e.key==='ArrowDown'){e.preventDefault();cmdkIdx=(cmdkIdx+1)%Math.max(1,cmdkItems.length);renderCmdk();}
  else if(e.key==='ArrowUp'){e.preventDefault();cmdkIdx=(cmdkIdx-1+Math.max(1,cmdkItems.length))%Math.max(1,cmdkItems.length);renderCmdk();}
  else if(e.key==='Enter'){e.preventDefault();runCmdk(cmdkIdx);}
}
function switchAdjacentThread(delta){
  if(!sessions.length)return;
  const idx=sessions.findIndex(s=>s.sid===curSid);
  const next=idx<0?0:(idx+delta+sessions.length)%sessions.length;
  openSid(sessions[next].sid,true);
}
document.addEventListener('keydown',e=>{
  if(e.isComposing||e.keyCode===229)return;
  if(e.key==='Escape'){
    if(document.getElementById('ask-modal').classList.contains('open')){e.preventDefault();resolveAskModal(null);return;}
    if(document.getElementById('usage-modal')?.classList.contains('open')){e.preventDefault();closeUsageModal();return;}
    if(document.getElementById('stg-modal').classList.contains('open')){e.preventDefault();closeSettings();return;}
    if(editingUIdx>=0){e.preventDefault();editingUIdx=-1;lastHtml='';render();return;}
    if(!document.getElementById('cmdk').classList.contains('open')&&!acItems.length){closeAllPops();closeMobilePanels();}
  }
  else if(e.shiftKey&&e.key==='Tab'){e.preventDefault();cycleExecMode();}
  else if(e.altKey&&e.key==='ArrowUp'){e.preventDefault();switchAdjacentThread(-1);}
  else if(e.altKey&&e.key==='ArrowDown'){e.preventDefault();switchAdjacentThread(1);}
  else if((e.metaKey||e.ctrlKey)&&e.key===','){e.preventDefault();openSettings('general');}
  else if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){e.preventDefault();openCmdk();}
  else if((e.metaKey||e.ctrlKey)&&e.key===';'){e.preventDefault();toggleSideChat();}
  else if((e.metaKey||e.ctrlKey)&&e.key==='`'){e.preventDefault();toggleTerminal();}
  else if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='d'&&document.activeElement?.tagName!=='INPUT'){e.preventDefault();toggleDiffPanel();}
  else if(e.key==='/'&&!['INPUT','TEXTAREA','SELECT'].includes(document.activeElement?.tagName||'')){e.preventDefault();document.getElementById('inp')?.focus();}
});

/* Studio Settings Modal (6 Tabs: General, Customize & Packs, Roles, Runtime & Hooks, Skills & Vault, MCP & Memory) */
let stgTab='general',stgData=null,stgSkillQ='';
const STG_TITLES={general:'General & System Appearance',customize:'Customize Style & Workflow Packs',roles:'Models & Per-Role Routing',runtime:'Runtime Guardrails & Project Hooks',skills:'3-Tier Skills & Cold Vault',mcp:'MCP Servers & Persistent Memory'};
const STYLE_PRESETS=[
  {id:'ponytail',t:'Ponytail Minimal',d:'Shortest working solution, stdlib before dependencies, zero speculative abstractions (YAGNI).',txt:'- Favor the simplest, shortest working implementation (YAGNI).\n- Reach for standard library primitives before adding dependencies.\n- Keep answers concise with clickable file:line references.'},
  {id:'architect',t:'Architect Walkthrough',d:'Lead with module boundaries, invariants, dataflow tradeoffs, and explicit verification plans.',txt:'- Explain root causes, invariants, and module boundary tradeoffs clearly.\n- Cite exact file:line locations and verify edge cases before concluding.'},
  {id:'tdd',t:'Strict Test-First (TDD)',d:'Reproduce bugs or specify behavior with a failing test first, then write minimal code to pass.',txt:'- Always add or update a targeted test reproducing the requirement/bug before changing implementation.\n- Run the test suite to confirm green status before finishing.'},
  {id:'security',t:'Security & Boundary Audit',d:'Scrutinize auth, CSRF/Origin checks, path confinement, injection surfaces, and error handling.',txt:'- Audit every change for path confinement, auth/token leaks, injection surfaces, and resource bounds.\n- Never weaken sandbox, permission, or verification gates.'},
];

async function openSettings(tab='general'){
  stgTab=tab;
  document.getElementById('stg-modal').classList.add('open');
  syncStgNav();
  document.getElementById('stg-body').innerHTML='<div style="color:var(--fg-muted);font-size:13px">Loading configuration…</div>';
  stgData=await api('/api/settings?wt='+encodeURIComponent(curWt||defaultWt||''));
  renderStgBody();
}
function closeSettings(){document.getElementById('stg-modal').classList.remove('open');}
function switchStgTab(t){stgTab=t;syncStgNav();renderStgBody();}
function syncStgNav(){
  document.getElementById('stg-title').textContent=STG_TITLES[stgTab]||'Settings';
  document.querySelectorAll('.stg-tab').forEach(b=>b.classList.toggle('active',b.dataset.st===stgTab));
}
function setSendKey(m){sendKeyMode=m;localStorage.setItem('twig_send_key',m);renderStgBody();syncActionBtn();}
async function signOutWeb(){
  await api('/api/logout',{method:'POST',body:'{}'});
  location.reload();
}
async function applyStylePreset(id){
  const p=STYLE_PRESETS.find(x=>x.id===id);if(!p||!stgData)return;
  const mem=stgData.memory||{};
  const cur=(presetScope==='project'?mem.project:mem.global)||'';
  const next=(cur.trim()?cur.trim()+'\n\n':'')+`## Style Preset: ${p.t}\n${p.txt}\n`;
  const body={section:'memory',worktree:curWt||defaultWt};
  if(presetScope==='project')body.project=next;else body.global=next;
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify(body)});
  if(r.error)return toast(r.error);
  toast(`Applied "${p.t}" to ${presetScope} preferences`);refreshStg();
}
async function activateWorkflowPack(pack){
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'bundle',worktree:curWt||defaultWt,pack})});
  if(r.error)return toast(r.error);
  toast(r.summary||'Activated workflow pack');refreshStg();
}
function renderStgBody(){
  const box=document.getElementById('stg-body');
  if(!stgData)return;
  if(stgTab==='general'){
    const pals=[
      {id:'claude',n:'Claude Organic',sub:'Pampas Cream & Terracotta',dk:'#1a1917',lt:'#faf9f5',a:'#d97757'},
      {id:'codex',n:'Codex Neutral',sub:'Graphite Monochrome & Emerald',dk:'#171717',lt:'#ffffff',a:'#10a37f'},
      {id:'studio',n:'Twig Studio',sub:'Linear Slate & Indigo',dk:'#0b0c10',lt:'#f6f7f9',a:'#6e7bf2'},
      {id:'obsidian',n:'Pure Obsidian',sub:'True OLED Black & Alabaster',dk:'#000000',lt:'#fafafa',a:'#6366f1'},
    ];
    const eff=resolvedAppearance();
    const pairUrl=location.origin;
    box.innerHTML=`
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">Appearance Mode</div><div class="stg-sub">Follows OS \`prefers-color-scheme\` live (currently resolved to <strong>${eff}</strong>)</div></div>
          <div style="display:flex;gap:4px">
            <button class="f-pill ${colorMode==='system'?'active':''}" onclick="setColorMode('system')">◐ System</button>
            <button class="f-pill ${colorMode==='dark'?'active':''}" onclick="setColorMode('dark')">☾ Dark</button>
            <button class="f-pill ${colorMode==='light'?'active':''}" onclick="setColorMode('light')">☀ Light</button>
          </div>
        </div>
        <div class="stg-lbl" style="margin-top:2px">Brand Design System</div>
        <div class="pal-grid">${pals.map(p=>`<button class="pal-card ${palette===p.id?'active':''}" onclick="setPalette('${p.id}')">
          <span style="display:flex;align-items:center;gap:6px">
            <span style="width:24px;height:16px;border-radius:5px;border:1px solid var(--border-hi);background:linear-gradient(135deg,${p.dk} 50%,${p.lt} 50%)"></span>
            <span style="width:10px;height:10px;border-radius:99px;background:${p.a}"></span>
          </span>
          <span style="font-size:12px;font-weight:600">${p.n}</span>
          <span style="font-size:10.5px;color:var(--fg-muted);line-height:1.25">${p.sub}</span>
        </button>`).join('')}</div>
      </div>
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">External IDE URI Scheme</div><div class="stg-sub">Used when clicking file chips, diff headers, or Open in Editor</div></div>
          <div style="display:flex;gap:4px">${Object.entries(ED_NAMES).map(([k,v])=>`<button class="f-pill ${editor===k?'active':''}" onclick="pickEditor('${k}');renderStgBody()">${v}</button>`).join('')}</div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Composer Send Shortcut</div><div class="stg-sub">IME composition (\`isComposing\`) is always protected against premature send</div></div>
          <div style="display:flex;gap:4px">
            <button class="f-pill ${sendKeyMode==='enter'?'active':''}" onclick="setSendKey('enter')">Enter</button>
            <button class="f-pill ${sendKeyMode==='mod_enter'?'active':''}" onclick="setSendKey('mod_enter')">Ctrl/⌘ + Enter</button>
          </div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Background Browser Notifications</div><div class="stg-sub">Alert when an unfocused thread finishes or pauses for approval</div></div>
          <button class="sw-btn ${notifOn?'on':''}" onclick="toggleNotif().then(()=>renderStgBody())"></button>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-lbl">Agy Powertools v2.19.0 Visuals &amp; Ergonomics</div>
        <div class="stg-row">
          <div><div class="stg-lbl">Compact Conversation Density</div><div class="stg-sub">Tighter 1.42 line-height, compact bubbles, and denser tool worklogs</div></div>
          <button class="sw-btn ${compactMode?'on':''}" onclick="compactMode=!compactMode;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">WebGL SDF Composer Border Beam</div><div class="stg-sub">True rounded-rect arc-length SDF perimeter glow with Hermite fade</div></div>
          <div style="display:flex;align-items:center;gap:6px">
            <button class="f-pill ${beamPreview?'active':''}" onclick="beamPreview=!beamPreview;applyLayoutPrefs();renderStgBody()">Preview</button>
            <button class="sw-btn ${beamOn?'on':''}" onclick="beamOn=!beamOn;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>
          </div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Beam Color Palette</div><div class="stg-sub">Applies to both Composer WebGL Beam and Sidebar Running Beam</div></div>
          <div style="display:flex;gap:4px;flex-wrap:wrap">
            ${['gemini','aurora','colorful','neon','accent','quota'].map(p=>`<button class="f-pill ${beamPalette===p?'active':''}" onclick="beamPalette='${p}';applyLayoutPrefs();renderStgBody()">${p}</button>`).join('')}
          </div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Beam Speed (${beamSpeed.toFixed(2)}x)</div><div class="stg-sub">Adjust orbit &amp; sweep velocity (0.25x to 2.00x)</div></div>
          <input type="range" min="0.25" max="2" step="0.05" value="${beamSpeed}" oninput="beamSpeed=+this.value;applyLayoutPrefs()" onchange="renderStgBody()">
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Sidebar Running Beam Mode</div><div class="stg-sub">Auto-switches to amber when a thread awaits approval or ask_user</div></div>
          <div style="display:flex;gap:4px;flex-wrap:wrap">
            ${[['off','Off'],['sweep','Sweep'],['pulse-inner','Inner Rim'],['pulse-outside','Outer Halo']].map(([k,l])=>`<button class="f-pill ${sbBeamMode===k?'active':''}" onclick="sbBeamMode='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}
          </div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Muted &amp; Icon-Only Telemetry Indicators</div><div class="stg-sub">Dim idle rings or show compact icon-only Context Ring &amp; Speedometer</div></div>
          <div style="display:flex;align-items:center;gap:6px">
            <button class="f-pill ${indCompact?'active':''}" onclick="indCompact=!indCompact;applyLayoutPrefs();renderStgBody()">Icon-only</button>
            <button class="sw-btn ${indMuted?'on':''}" onclick="indMuted=!indMuted;applyLayoutPrefs();renderStgBody()"></button>
          </div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Disable Code Ligatures</div><div class="stg-sub">Helix Mono / JetBrains Mono NL zero-ligature alignment in diffs &amp; code</div></div>
          <button class="sw-btn ${noLigatures?'on':''}" onclick="noLigatures=!noLigatures;applyLayoutPrefs();renderStgBody()"></button>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Custom UI Font &amp; Weight</div><div class="stg-sub">Optional local font family &amp; weight override</div></div>
          <div style="display:flex;gap:6px;align-items:center">
            <input class="stg-in" placeholder="System UI default" value="${esc(customFont)}" onchange="customFont=this.value;applyLayoutPrefs()" style="width:140px">
            <select class="stg-in" onchange="customFw=this.value;applyLayoutPrefs()">
              ${['300','400','450','500'].map(w=>`<option value="${w}" ${customFw===w?'selected':''}>w${w}</option>`).join('')}
            </select>
          </div>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Collapse Long Pastes (&gt;2.4 KB) to Attachment Chip</div><div class="stg-sub">Keep composer clean when pasting large logs, diffs, or stack traces</div></div>
          <button class="sw-btn ${pasteCollapseOn?'on':''}" onclick="pasteCollapseOn=!pasteCollapseOn;applyLayoutPrefs();renderStgBody()"></button>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Per-Turn Telemetry Footer</div><div class="stg-sub">Show token usage, cache hit %, thinking tokens, and duration under replies</div></div>
          <button class="sw-btn ${turnMetaOn?'on':''}" onclick="turnMetaOn=!turnMetaOn;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">User Prompt Bubble Tint &amp; Custom Color</div><div class="stg-sub">Strength &ge;60% automatically flips text contrast (${bubbleStr}%)</div></div>
          <div style="display:flex;gap:4px;flex-wrap:wrap;align-items:center">
            ${[['none','Default'],['accent','Accent'],['ocean','Ocean'],['sage','Sage'],['sand','Sand'],['plum','Plum'],['custom','Custom']].map(([k,lbl])=>`<button class="f-pill ${bubbleTint===k?'active':''}" onclick="bubbleTint='${k}';applyLayoutPrefs();renderStgBody()">${lbl}</button>`).join('')}
            <input type="color" value="${esc(bubbleHex)}" onchange="bubbleHex=this.value;bubbleTint='custom';applyLayoutPrefs();renderStgBody()" style="width:26px;height:24px;border:0;background:none;cursor:pointer">
            <input type="range" min="10" max="100" step="5" value="${bubbleStr}" oninput="bubbleStr=+this.value;if(bubbleTint!=='custom')bubbleTint='custom';applyLayoutPrefs()" onchange="renderStgBody()" style="width:84px">
          </div>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">Mobile & LAN Companion URL</div><div class="stg-sub" style="font-family:ui-monospace,monospace">${esc(pairUrl)} · sign in with terminal token</div></div>
          <div style="display:flex;gap:6px">
            <button class="btn-xs" onclick="copyText(${esc(JSON.stringify(pairUrl))},'Copied companion URL',this)">Copy URL</button>
            <button class="btn-xs" style="color:var(--err)" onclick="signOutWeb()">Sign out</button>
          </div>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-lbl">Studio Keyboard Shortcuts</div>
        <div class="stg-row"><span class="stg-sub">Global Command Palette</span><kbd>Ctrl+K / ⌘K</kbd></div>
        <div class="stg-row"><span class="stg-sub">Cycle Execution Mode (Auto ⇄ Review Edits ⇄ Plan)</span><kbd>Shift+Tab</kbd></div>
        <div class="stg-row"><span class="stg-sub">Switch Previous / Next Thread</span><kbd>Alt+↑ / Alt+↓</kbd></div>
        <div class="stg-row"><span class="stg-sub">Settings & Configuration</span><kbd>Ctrl+, / ⌘,</kbd></div>
        <div class="stg-row"><span class="stg-sub">Contextual Side Chat (/btw)</span><kbd>Ctrl+;</kbd></div>
        <div class="stg-row"><span class="stg-sub">Worktree Quick Terminal</span><kbd>Ctrl+\`</kbd></div>
        <div class="stg-row"><span class="stg-sub">Diff Review Dock</span><kbd>Ctrl+D</kbd></div>
      </div>`;
    return;
  }
  if(stgTab==='customize'){
    const mem=stgData.memory||{};
    const agDoc=(mem.agents_md||'').trim();
    box.innerHTML=`
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">Coding & Response Style Presets</div><div class="stg-sub">1-click Claude-style behavioral profiles written cleanly to \`preferences.md\`</div></div>
          <div style="display:flex;gap:4px">
            <button class="f-pill ${presetScope==='project'?'active':''}" onclick="presetScope='project';renderStgBody()">Project</button>
            <button class="f-pill ${presetScope==='global'?'active':''}" onclick="presetScope='global';renderStgBody()">Global</button>
          </div>
        </div>
        <div class="preset-grid">${STYLE_PRESETS.map(p=>`<button class="preset-card" onclick="applyStylePreset('${p.id}')">
          <strong style="font-size:12.5px;color:var(--fg)">✧ ${esc(p.t)}</strong>
          <span class="stg-sub">${esc(p.d)}</span>
        </button>`).join('')}</div>
      </div>
      <div class="stg-card">
        <div><div class="stg-lbl">Curated Workflow & Plugin Packs</div><div class="stg-sub">Zero-token-bloat capability bundles combining hooks, multi-model routing, and MCP</div></div>
        <div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
          <div style="flex:1"><strong style="font-size:12.5px">⛨ Auto Verification Gate</strong><div class="stg-sub">Auto-detect Cargo / npm / pytest / Go checks and bind \`.twig/project.json\` turn hooks</div></div>
          <button class="btn-xs" onclick="activateWorkflowPack('verify_hooks')">Activate</button>
        </div>
        <div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
          <div style="flex:1"><strong style="font-size:12.5px">✻ Cross-Model Adversarial Reviewer</strong><div class="stg-sub">Route \`reviewer\` role to independent local \`cli:codex\` / \`cli:claude\` at high reasoning effort</div></div>
          <button class="btn-xs" onclick="activateWorkflowPack('cross_review')">Activate</button>
        </div>
        <div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
          <div style="flex:1"><strong style="font-size:12.5px">◈ REA Architecture MCP Scaffold</strong><div class="stg-sub">Wire lazy stdio Repository Entropy & Architecture server in \`.twig/mcp.json\`</div></div>
          <button class="btn-xs" onclick="activateWorkflowPack('rea_pack')">Activate</button>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">Project Instructions (\`AGENTS.md\` / \`CLAUDE.md\`)</div><div class="stg-sub">${agDoc?`Loaded automatically (${agDoc.length} chars)`:'No AGENTS.md or CLAUDE.md found in project root'}</div></div>
          <button class="btn-xs" onclick="switchStgTab('mcp')">Edit Memory →</button>
        </div>
        ${agDoc?`<pre style="max-height:120px;overflow:auto;padding:8px 10px;border-radius:8px;background:var(--code-bg);border:1px solid var(--border);font:11.5px/1.45 ui-monospace,monospace;color:var(--fg-dim);white-space:pre-wrap">${esc(agDoc.slice(0,900))}${agDoc.length>900?'\n…':''}</pre>`:''}
      </div>`;
    return;
  }
  if(stgTab==='roles'){
    const rows=stgData.roles||[];
    const allM=[...new Set([...models,...(stgData.cli_runners||[]),...rows.map(r=>r.model).filter(Boolean)])];
    const provCnt=new Map();
    for(const id of allM){const p=fmtProviderName(getModelMeta(id).provider);provCnt.set(p,(provCnt.get(p)||0)+1);}
    const provSummary=[...provCnt.entries()].map(([p,c])=>`${p} (${c})`).join(' / ')||'none';
    box.innerHTML=`
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">Gateway Endpoint &amp; Detected Providers</div><div class="stg-sub" style="font-family:ui-monospace,monospace">${esc(stgData.gateway_base||'http://127.0.0.1:3425/v1')} — ${esc(provSummary)}</div></div>
          <span class="f-pill">CLI bridges: ${esc((stgData.cli_runners||[]).join(', ')||'none')}</span>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-row"><div class="stg-lbl">Per-Role Model &amp; Reasoning Effort</div><button class="btn-xs" onclick="resetAllRoles()">Reset defaults</button></div>
        <div class="stg-sub">Route specialized roles across gateway models or local CLI agents (\`cli:codex\`, \`cli:claude\`, \`cli:agy\`, \`cli:gemini\`).</div>
        ${rows.map(r=>`<div class="stg-row" style="padding-top:6px;border-top:1px solid var(--border)">
          <div style="min-width:110px"><strong style="font-size:12.5px;font-family:ui-monospace,monospace">${esc(r.role)}</strong><div class="stg-sub">${esc(r.source)}</div></div>
          <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
            <input class="stg-in role-m-in" data-role="${esc(r.role)}" list="stg-m-list" value="${esc(r.model)}" style="width:210px;font-family:ui-monospace,monospace">
            <select class="stg-in role-e-in" data-role="${esc(r.role)}">
              ${['off','low','medium','high','xhigh','max','ultra'].map(e=>`<option value="${e}" ${r.effort===e?'selected':''}>effort: ${e}</option>`).join('')}
            </select>
          </div>
        </div>`).join('')}
        <datalist id="stg-m-list">${allM.map(m=>`<option value="${esc(m)}">`).join('')}</datalist>
        <div style="display:flex;justify-content:flex-end;margin-top:4px"><button class="btn-pri" onclick="saveRoleMatrix()">Save Role Routing</button></div>
      </div>`;
    return;
  }
  if(stgTab==='runtime'){
    const h=stgData.harness||{},hk=stgData.hooks||{};
    box.innerHTML=`
      <div class="stg-card">
        <div class="stg-lbl">OS Sandbox & Network (\`~/.config/twig/harness.json\`)</div>
        <div class="stg-row">
          <div><div class="stg-lbl">Linux Bubblewrap Isolation (\`isolation\`)</div><div class="stg-sub">Confine main-agent shell processes inside \`bwrap\` namespaces</div></div>
          <button class="sw-btn ${h.isolation?'on':''}" id="hz-iso" onclick="this.classList.toggle('on')"></button>
        </div>
        <div class="stg-row">
          <div><div class="stg-lbl">Sandbox Network Access (\`network\`)</div><div class="stg-sub">Permit outbound network when \`bwrap\` isolation is enabled</div></div>
          <button class="sw-btn ${h.network?'on':''}" id="hz-net" onclick="this.classList.toggle('on')"></button>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-lbl">Execution Budgets & Loop Guards</div>
        <div class="stg-row"><span class="stg-sub">Max turns per run (5–80)</span><input class="stg-in" type="number" id="hz-turns" min="5" max="80" value="${h.max_turns||40}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Stall guard turns (2–20)</span><input class="stg-in" type="number" id="hz-stall" min="2" max="20" value="${h.stall_turns||6}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Bash timeout seconds (5–600)</span><input class="stg-in" type="number" id="hz-timeout" min="5" max="600" value="${h.bash_timeout_secs||120}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Parallel subagents (1–8)</span><input class="stg-in" type="number" id="hz-sub" min="1" max="8" value="${h.subagent_concurrency||3}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Max lines per read (50–2000)</span><input class="stg-in" type="number" id="hz-lines" min="50" max="2000" value="${h.read_max_lines||200}" style="width:90px"></div>
      </div>
      <div class="stg-card">
        <div class="stg-lbl">Project Lifecycle, Failover &amp; Worktree Hooks (\`.twig/project.json\`)</div>
        <div><div class="stg-sub" style="margin-bottom:4px">Turn Acceptance Check Command (\`check\`)</div><input class="stg-in" id="hk-check" value="${esc(hk.check||'')}" placeholder="e.g. cargo test --quiet" style="width:100%;font-family:var(--font-mono)"></div>
        <div><div class="stg-sub" style="margin-bottom:4px">Post-Edit Lint/Check Command (\`post_edit_check\`)</div><input class="stg-in" id="hk-post" value="${esc(hk.post_edit_check||'')}" placeholder="e.g. cargo check --quiet" style="width:100%;font-family:var(--font-mono)"></div>
        <div><div class="stg-sub" style="margin-bottom:4px">PreToolUse Gate (\`pre_tool_hook\` — exit code 2 blocks &amp; feeds stderr to model)</div><input class="stg-in" id="hk-pre" value="${esc(hk.pre_tool_hook||'')}" placeholder="e.g. ./scripts/guard-tool.sh" style="width:100%;font-family:var(--font-mono)"></div>
        <div><div class="stg-sub" style="margin-bottom:4px">SessionStart Context Hook (\`session_start_hook\`)</div><input class="stg-in" id="hk-start" value="${esc(hk.session_start_hook||'')}" placeholder="e.g. git status -sb" style="width:100%;font-family:var(--font-mono)"></div>
        <div style="display:grid;grid-template-columns:1.4fr .8fr 1fr;gap:8px">
          <div><div class="stg-sub" style="margin-bottom:4px">Fallback Models (\`fallback_models\`)</div><input class="stg-in" id="hk-fb" value="${esc(Array.isArray(hk.fallback_models)?hk.fallback_models.join(', '):(hk.fallback_models||''))}" placeholder="e.g. claude-sonnet-4-5, gpt-5" style="width:100%;font-family:var(--font-mono)"></div>
          <div><div class="stg-sub" style="margin-bottom:4px">Max Budget USD (\`max_budget_usd\`)</div><input class="stg-in" id="hk-bud" type="number" step="0.1" min="0" value="${hk.max_budget_usd||''}" placeholder="unlimited" style="width:100%;font-family:var(--font-mono)"></div>
          <div><div class="stg-sub" style="margin-bottom:4px">Worktree Symlinks (\`worktree_symlinks\`)</div><input class="stg-in" id="hk-sym" value="${esc(Array.isArray(hk.worktree_symlinks)?hk.worktree_symlinks.join(', '):(hk.worktree_symlinks||''))}" placeholder="node_modules, .venv" style="width:100%;font-family:var(--font-mono)"></div>
        </div>
        <div style="display:flex;justify-content:flex-end"><button class="btn-pri" onclick="saveRuntimeSettings()">Save Runtime &amp; Hooks</button></div>
      </div>`;
    return;
  }
  if(stgTab==='skills'){
    const sk=stgData.skills||{items:[]};
    const items=(sk.items||[]).filter(x=>!stgSkillQ||`${x.name} ${x.desc} ${x.scope}`.toLowerCase().includes(stgSkillQ.toLowerCase()));
    box.innerHTML=`
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">${sk.active_count||0} Active · ${sk.vault_count||0} in Cold Vault</div><div class="stg-sub">Cold vault skills cost 0 system-prompt tokens until enabled or invoked via \`$skill\`</div></div>
          <span class="f-pill" style="color:${sk.healthy?'var(--ok)':'var(--warn)'}">${sk.healthy?'Doctor: OK':'Doctor: Check'}</span>
        </div>
        <input class="stg-in" placeholder="Filter skills…" value="${esc(stgSkillQ)}" oninput="stgSkillQ=this.value;renderStgBody()" style="width:100%">
        <div style="display:flex;flex-direction:column;gap:6px;max-height:330px;overflow-y:auto">
          ${items.map(it=>{
            const on=it.scope==='global'||it.scope==='project'||it.scope==='builtin';
            const locked=it.scope==='builtin';
            return `<div class="stg-row" style="padding:6px 8px;border-radius:8px;background:var(--bg);border:1px solid var(--border)">
              <div style="min-width:0;flex:1">
                <div style="display:flex;align-items:center;gap:6px"><strong style="font-size:12.5px;font-family:ui-monospace,monospace">$${esc(it.name)}</strong><span class="f-pill" style="height:18px;font-size:10px">${esc(it.scope)}</span></div>
                <div class="stg-sub" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(it.desc)}</div>
              </div>
              ${locked?'<span class="stg-sub">built-in</span>':`<button class="sw-btn ${on?'on':''}" data-sn="${esc(it.name)}" data-sc="${esc(it.scope)}" onclick="toggleSkillItem(this.dataset.sn,this.dataset.sc)"></button>`}
            </div>`;
          }).join('')}
        </div>
      </div>`;
    return;
  }
  if(stgTab==='mcp'){
    if(!memLoaded)loadL1Memory();
    const mcps=stgData.mcp||[],mem=stgData.memory||{};
    const hl=memHealth||{total_lines:0,healthy:true};
    box.innerHTML=`
      <div class="stg-card">
        <div class="stg-row"><div class="stg-lbl">MCP Servers &amp; Computer Use (\`.twig/mcp.json\`)</div><button class="btn-xs" onclick="mcpInitRea()">+ Scaffold REA</button></div>
        <div class="stg-sub">Multimodal MCP \`image\` screenshots stream directly to vision models and render inline in chat. One-click curated presets:</div>
        <div style="display:flex;gap:5px;flex-wrap:wrap">
          <button class="f-pill" onclick="addPresetMcp('chrome-devtools','npx','-y chrome-devtools-mcp@latest')">+ Chrome DevTools</button>
          <button class="f-pill" onclick="addPresetMcp('playwright','npx','-y @playwright/mcp@latest')">+ Playwright</button>
          <button class="f-pill" onclick="addPresetMcp('context7','npx','-y @upstash/context7-mcp@latest')">+ Context7 Docs</button>
          <button class="f-pill" onclick="addPresetMcp('dbhub','npx','-y @bytebase/dbhub@latest')">+ DBHub SQL</button>
          <button class="f-pill" onclick="addPresetMcp('computer-use','npx','-y @anthropic-ai/computer-use-mcp@latest')">+ Computer Use</button>
        </div>
        ${mcps.length?mcps.map(m=>`<div class="stg-row" style="padding:6px 8px;border-radius:8px;background:var(--bg);border:1px solid var(--border)">
          <div style="min-width:0;flex:1">
            <strong style="font-size:12.5px;font-family:var(--font-mono)">${esc(m.name)}</strong> <span class="stg-sub">[${esc(m.scope)}${m.url?' / http':''}]</span>
            <div class="stg-sub" style="font-family:var(--font-mono)">${m.url?esc(m.url):`${esc(m.command)} ${esc((m.args||[]).join(' '))}`}</div>
          </div>
          <div style="display:flex;align-items:center;gap:6px">
            <button class="sw-btn ${m.disabled?'':'on'}" data-mn="${esc(m.name)}" data-dis="${m.disabled?'1':'0'}" onclick="toggleMcpSrv(this.dataset.mn,this.dataset.dis==='1')"></button>
            <button class="icon-btn" data-mn="${esc(m.name)}" onclick="removeMcpSrv(this.dataset.mn)" title="Remove">×</button>
          </div>
        </div>`).join(''):'<div class="stg-sub">No MCP servers configured yet.</div>'}
        <div style="display:flex;gap:6px;flex-wrap:wrap;padding-top:4px">
          <input class="stg-in" id="mcp-n" placeholder="name" style="width:96px;font-family:var(--font-mono)">
          <input class="stg-in" id="mcp-c" placeholder="command OR https://url" style="width:176px;font-family:var(--font-mono)">
          <input class="stg-in" id="mcp-a" placeholder="args OR Authorization: Bearer ${TOKEN}" style="flex:1;min-width:160px;font-family:var(--font-mono)">
          <button class="btn-xs" onclick="addMcpSrv()">Add Server</button>
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-row">
          <div>
            <div class="stg-lbl">L1 BM25 Memory Ledger (\`.twig/memories.jsonl\`)</div>
            <div class="stg-sub">Frozen-snapshot safe (0 mid-session system[0] edits), secret-scrubbed, reference_only tagged</div>
          </div>
          <div style="display:flex;gap:6px;align-items:center">
            <span class="f-pill" style="color:${hl.healthy?'var(--ok)':'var(--warn)'}">L0 Rules: ${hl.total_lines||0}/200 lines</span>
            <button class="btn-xs" onclick="dreamConsolidateMemory()" title="Deduplicate L1 &amp; promote multi-session/explicit facts to preferences.md">✦ Dream</button>
            <button class="btn-xs" onclick="closeSettings();sendPrompt('/evolve')" title="Run Guard-First Ratchet reflection">✦ Evolve</button>
          </div>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <select class="stg-in" id="l1-scope"><option value="project">project</option><option value="global">global</option></select>
          <input class="stg-in" id="l1-txt" placeholder="Add durable explicit fact or convention…" style="flex:1;min-width:180px">
          <button class="btn-xs" onclick="addL1Memory()">+ Save Fact</button>
        </div>
        <div style="display:flex;flex-direction:column;gap:5px;max-height:180px;overflow-y:auto">
          ${memEntries.length?memEntries.slice(0,25).map(e=>`<div class="stg-row" style="padding:5px 8px;border-radius:7px;background:var(--bg);border:1px solid var(--border)">
            <div style="min-width:0;flex:1">
              <span class="f-pill" style="height:17px;font-size:9.5px">${esc(e.scope)}/${esc(e.kind)}</span>
              <span style="font-size:12px;color:var(--fg);margin-left:6px">${esc(e.content)}</span>
            </div>
            <button class="icon-btn" data-id="${esc(e.id)}" onclick="forgetL1Memory(this.dataset.id)" title="Tombstone forget">×</button>
          </div>`).join(''):'<div class="stg-sub">No L1 memories stored yet.</div>'}
        </div>
      </div>
      <div class="stg-card">
        <div class="stg-lbl">L0 Project &amp; Global Instructions</div>
        <div><div class="stg-sub" style="margin-bottom:4px">Project Preferences (\`.twig/preferences.md\`)</div><textarea class="stg-ta" id="mem-proj" placeholder="Repo-specific conventions, test commands, architectural rules…">${esc(mem.project||'')}</textarea></div>
        <div><div class="stg-sub" style="margin-bottom:4px">Global Preferences (\`~/.config/twig/preferences.md\`)</div><textarea class="stg-ta" id="mem-glob" placeholder="Personal coding style and cross-project rules…">${esc(mem.global||'')}</textarea></div>
        <div style="display:flex;justify-content:flex-end"><button class="btn-pri" onclick="saveMemorySettings()">Save L0 Preferences</button></div>
      </div>`;
  }
}

async function refreshStg(){stgData=await api('/api/settings?wt='+encodeURIComponent(curWt||defaultWt||''));await loadMeta();renderStgBody();}
async function saveRoleMatrix(){
  const items=[...document.querySelectorAll('.role-m-in')].map(el=>{
    const role=el.dataset.role;
    const eff=document.querySelector(`.role-e-in[data-role="${role}"]`)?.value||'';
    return{role,model:el.value.trim(),effort:eff};
  });
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'roles',worktree:curWt||defaultWt,items})});
  if(r.error)return toast(r.error);
  toast('Saved per-role model routing');refreshStg();
}
async function resetAllRoles(){
  await api('/api/settings',{method:'POST',body:JSON.stringify({section:'roles',action:'reset'})});
  toast('Reset roles to default');refreshStg();
}
async function saveRuntimeSettings(){
  const patch={
    isolation:document.getElementById('hz-iso').classList.contains('on'),
    network:document.getElementById('hz-net').classList.contains('on'),
    max_turns:+document.getElementById('hz-turns').value,
    stall_turns:+document.getElementById('hz-stall').value,
    bash_timeout_secs:+document.getElementById('hz-timeout').value,
    subagent_concurrency:+document.getElementById('hz-sub').value,
    read_max_lines:+document.getElementById('hz-lines').value,
  };
  const budRaw=document.getElementById('hk-bud')?.value.trim()||'';
  const hooks={
    check:document.getElementById('hk-check').value,
    post_edit_check:document.getElementById('hk-post').value,
    pre_tool_hook:document.getElementById('hk-pre')?.value||'',
    session_start_hook:document.getElementById('hk-start')?.value||'',
    fallback_models:document.getElementById('hk-fb')?.value||'',
    max_budget_usd:budRaw?+budRaw:null,
    worktree_symlinks:document.getElementById('hk-sym')?.value||'',
  };
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'harness',worktree:curWt||defaultWt,patch,hooks})});
  if(r.error)return toast(r.error);
  toast('Saved runtime guardrails & hooks');refreshStg();
}
async function toggleSkillItem(name,scope){
  const enable=scope==='vault';
  const project=scope==='project';
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'skill',worktree:curWt||defaultWt,name,enable,project})});
  if(r.error)return toast(r.error);
  toast(enable?`Enabled $${name}`:`Disabled $${name}`);refreshStg();
}
async function toggleMcpSrv(server,enable){
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'mcp',worktree:curWt||defaultWt,action:enable?'enable':'disable',server})});
  if(r.error)return toast(r.error);
  toast(r.summary||'Updated MCP server');refreshStg();
}
async function mcpInitRea(){
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'mcp',worktree:curWt||defaultWt,action:'init_rea'})});
  toast(r.summary||r.error||'Scaffolded REA');refreshStg();
}
async function addPresetMcp(server,command,args){
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'mcp',worktree:curWt||defaultWt,action:'add',server,command,args})});
  if(r.error)return toast(r.error);
  toast(`Added ${server} MCP preset`);refreshStg();
}
async function addMcpSrv(){
  const server=document.getElementById('mcp-n').value.trim(),cmdOrUrl=document.getElementById('mcp-c').value.trim(),extra=document.getElementById('mcp-a').value.trim();
  if(!server||!cmdOrUrl)return toast('Server name and command or URL required');
  const isHttp=/^https?:\/\//i.test(cmdOrUrl);
  const payload=isHttp?{section:'mcp',worktree:curWt||defaultWt,action:'add',server,url:cmdOrUrl,headers:extra}:{section:'mcp',worktree:curWt||defaultWt,action:'add',server,command:cmdOrUrl,args:extra};
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify(payload)});
  if(r.error)return toast(r.error);
  toast(isHttp?'Added remote HTTP MCP server':'Added MCP server');refreshStg();
}
async function removeMcpSrv(server){
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'mcp',worktree:curWt||defaultWt,action:'remove',server})});
  if(r.error)return toast(r.error);
  toast('Removed MCP server');refreshStg();
}
async function saveMemorySettings(){
  const project=document.getElementById('mem-proj').value,global=document.getElementById('mem-glob').value;
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'memory',worktree:curWt||defaultWt,project,global})});
  if(r.error)return toast(r.error);
  toast('Saved L0 preferences');memLoaded=false;refreshStg();
}
async function loadL1Memory(){
  memLoaded=true;
  const r=await api('/api/memory',{method:'POST',body:JSON.stringify({action:'list',repo:curWt||defaultWt})});
  if(!r.error){memEntries=r.entries||[];memHealth=r.l0_health||null;if(stgTab==='mcp')renderStgBody();}
}
async function addL1Memory(){
  const content=(document.getElementById('l1-txt')?.value||'').trim();
  const scope=document.getElementById('l1-scope')?.value||'project';
  if(content.length<4)return toast('Memory fact needs at least 4 characters');
  const r=await api('/api/memory',{method:'POST',body:JSON.stringify({action:'save',scope,kind:'explicit',content,sid:curSid||undefined,repo:curWt||defaultWt})});
  if(r.error)return toast(r.error);
  memEntries=r.entries||[];memHealth=r.l0_health||null;toast('Saved secret-scrubbed L1 fact');renderStgBody();
}
async function forgetL1Memory(id){
  const r=await api('/api/memory',{method:'POST',body:JSON.stringify({action:'forget',id,repo:curWt||defaultWt})});
  if(r.error)return toast(r.error);
  memEntries=r.entries||[];memHealth=r.l0_health||null;toast('Tombstoned memory');renderStgBody();
}
async function dreamConsolidateMemory(){
  toast('✦ Running anti-feedback-loop Dream consolidation…');
  const r=await api('/api/memory',{method:'POST',body:JSON.stringify({action:'dream',repo:curWt||defaultWt})});
  if(r.error)return toast(r.error);
  memEntries=r.entries||[];memHealth=r.l0_health||null;
  const d=r.dream||{};
  toast(`Dream complete: ${d.promoted_to_preferences||0} promoted, ${d.deduplicated||0} merged`);
  refreshStg();
}
async function sharpenComposerDraft(){
  const inp=document.getElementById('inp'),draft=(inp?.value||'').trim();
  if(!draft)return toast('Write a rough prompt draft first, then click ✦ Sharpen');
  const btn=document.getElementById('sharpen-btn');
  if(btn){btn.disabled=true;btn.textContent='✦ Sharpening…';}
  try{
    const r=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'sharpen',repo:curWt||defaultWt,draft})});
    if(r.error)return toast(r.error);
    if(r.sharpened){inp.value=r.sharpened;autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();toast('✦ Draft sharpened — review and press Enter');}
  }finally{if(btn){btn.disabled=false;btn.textContent='✦ Sharpen';}}
}
async function runWalkthroughQuiz(){
  toast('✦ Generating interactive Walkthrough + 3-Question Quiz Artifact…');
  const r=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'walkthrough_artifact',repo:curWt||defaultWt,sid:curSid||undefined})});
  if(r.error)return toast(r.error);
  toast('✦ Walkthrough & Quiz ready');
  if(r.id)await openPersistentArtifact(r.id,r.version);
}

/* Voice Dictation (Web Speech API) */
function toggleDictation(){
  const SR=window.SpeechRecognition||window.webkitSpeechRecognition;
  if(!SR)return toast('Speech recognition is not supported in this browser');
  const btn=document.getElementById('mic-btn');
  if(recog){recog.stop();recog=null;btn.classList.remove('rec');return;}
  recog=new SR();recog.continuous=false;recog.interimResults=false;
  btn.classList.add('rec');toast('Listening…');
  recog.onresult=e=>{
    const tr=Array.from(e.results).map(r=>r[0].transcript).join(' ');
    const inp=document.getElementById('inp');
    inp.value=(inp.value?inp.value+' ':'')+tr;
    autoGrow(inp);inp.focus();
  };
  recog.onend=()=>{btn.classList.remove('rec');recog=null;};
  recog.onerror=()=>{btn.classList.remove('rec');recog=null;toast('Voice capture ended');};
  recog.start();
}

/* Attachments, RPC Actions, Quick Shell & Side Chat */
function renderAttachments(){
  const row=document.getElementById('att-row');
  row.classList.toggle('has',images.length>0||reviewNotes.length>0||pastedSnippets.length>0);
  const imgHtml=images.map((im,i)=>`<span class="att-chip"><img src="${im.url}" alt=""><span>${esc(im.label)}</span><button class="meta-lnk" onclick="images.splice(${i},1);renderAttachments()">×</button></span>`).join('');
  const revHtml=reviewNotes.map((rn,i)=>`<span class="att-chip rev"><span>${esc(rn.loc)}: ${esc(rn.note.slice(0,36))}</span><button class="meta-lnk" onclick="reviewNotes.splice(${i},1);renderAttachments()">×</button></span>`).join('');
  const pstHtml=pastedSnippets.map((ps,i)=>`<span class="att-chip"><span>📄 ${esc(ps.label)}</span><button class="meta-lnk" title="Expand back into composer" onclick="expandPastedSnippet(${i})">↗</button><button class="meta-lnk" onclick="pastedSnippets.splice(${i},1);renderAttachments()">×</button></span>`).join('');
  row.innerHTML=revHtml+pstHtml+imgHtml;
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
function primaryAction(){
  if(detail&&detail.running){
    if(document.getElementById('inp').value.trim())steerActiveTurn();
    else cancelRun();
  }else sendPrompt();
}

async function sendPrompt(overridePrompt){
  const inp=document.getElementById('inp');
  let text=(typeof overridePrompt==='string'?overridePrompt:inp.value).trim();
  const isOverride=typeof overridePrompt==='string';
  if(!isOverride&&!text&&!images.length&&!reviewNotes.length&&!pastedSnippets.length)return;
  if(!isOverride&&text==='/walkthrough'){
    inp.value='';saveCurDraft();autoGrow(inp);
    return runWalkthroughQuiz();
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
  lastOrbStatus='idle';
  const origDraft=inp.value,savedPaste=[...pastedSnippets],savedRev=[...reviewNotes],savedImgs=[...images];
  if(!isOverride&&pastedSnippets.length){
    const blocks=pastedSnippets.splice(0,pastedSnippets.length).map((p,i)=>`<pasted_text index="${i+1}" summary="${p.label}">\n${p.text}\n</pasted_text>`).join('\n\n');
    text=text?`${blocks}\n\n${text}`:blocks;
  }
  if(!isOverride&&reviewNotes.length){
    const notes=reviewNotes.splice(0,reviewNotes.length).map(n=>`- \`${n.loc}\`: ${n.note}`).join('\n');
    text=`Address these inline diff review comments:\n${notes}${text?'\n\n'+text:''}`;
  }
  if(!isOverride){inp.value='';saveCurDraft();}
  histIdx=-1;histDraft='';autoGrow(inp);closeAc();forceTail=true;stickToBottom=true;syncActionBtn();
  const slug=(!curSid&&newWt)?(document.getElementById('wt-slug').value.trim()||text.toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'').slice(0,24)||'task'):'';
  const imgs=isOverride?[]:images.splice(0,images.length);renderAttachments();
  const effOut=adaptEffortForModel(selEffort,getModelMeta(selModel||activeModel));
  const r=await api('/api/send',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,new_worktree_slug:slug,role:selRole,gate_edits:execMode==='review',model:selModel,effort:effOut,prompt:text,images:imgs})});
  if(r.error){
    if(!isOverride){inp.value=origDraft;pastedSnippets.push(...savedPaste);reviewNotes.push(...savedRev);images.push(...savedImgs);saveCurDraft();autoGrow(inp);renderAttachments();syncActionBtn();}
    return toast(r.error);
  }
  if(r.sid){draftNew=false;newWt=false;curSid=r.sid;liveText[curSid]='';liveTool[curSid]=null;liveSteer[curSid]='';if(r.worktree)curWt=r.worktree;syncWtUi();setTimeout(()=>openSid(curSid,true),160);}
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
  const inp=document.getElementById('inp'),text=inp.value.trim();
  if(!text)return;
  inp.value='';saveCurDraft();autoGrow(inp);closeAc();syncActionBtn();
  const r=await api('/api/steer',{method:'POST',body:JSON.stringify({sid:curSid,input:text})});
  if(r.error)return toast(r.error);
  if(r.idle){inp.value=text;return sendPrompt();}
  liveSteer[curSid]=text;lastHtml='';render();
  toast('↳ Queued live steer for next boundary');
}
async function rewindTurn(uIdx,restoreCode){
  if(!curSid||!detail)return;
  const totalU=userTurnTexts.length;
  const turns=totalU-uIdx;
  if(turns<=0)return;
  const origTxt=userTurnTexts[uIdx]||'';
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.rewind',params:{turns,restore_code:!!restoreCode}})});
  if(r.error)return toast(r.error);
  toast(restoreCode?'↺ Restored worktree & rewound chat':`↶ Rewound ${r.rewound_turns||turns} turn(s)`);
  const inp=document.getElementById('inp');
  lastHtml='';await openSid(curSid,true);loadList();
  if(origTxt&&!inp.value.trim()){inp.value=origTxt;saveCurDraft();autoGrow(inp);inp.focus();}
}
async function cancelRun(){if(!curSid)return;const r=await api('/api/cancel',{method:'POST',body:JSON.stringify({sid:curSid})});toast(r.stopped?'Interrupted active turn':'No active process');setTimeout(()=>openSid(curSid),220);}
async function archiveSid(sid){const r=await api('/api/archive',{method:'POST',body:JSON.stringify({sid})});if(r.error)return toast(r.error);delete drafts[sid];toast('Archived thread');if(curSid===sid)newThread(false);loadList();}
async function approve(id,allow,remember=false){
  const noteEl=document.getElementById('ap-note-'+id);
  const note=noteEl?noteEl.value.trim():'';
  const wasSingle=(detail&&detail.pending&&detail.pending.length===1);
  const r=await api('/api/approve',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,id,allow,remember,note:note||undefined})});
  if(r.error)return toast(r.error);
  toast(allow?(remember?'Allowed & remembered pattern':'Allowed'):(note?'Declined with guidance':'Declined'));
  if(r.resumed_live){
    if(detail)detail.pending=(detail.pending||[]).filter(p=>p.id!==id);
    lastHtml='';render();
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
      md+=`<details>\n<summary>Worked · ${it.calls.length} tool(s)</summary>\n\n`;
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
  }
  busyRpc=true;toast('✦ Generating smart commit…');
  try{
    const r=await api('/api/commit',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,hint})});
    toast(r.summary||r.error||'Committed changes');openSid(curSid);loadList();
  }finally{busyRpc=false;}
}
async function shipPr(){
  if(!curSid)return toast('Open an active thread first');
  if(busyRpc)return;
  busyRpc=true;toast('⇪ Pushing branch & creating zero-trailer Pull Request…');
  try{
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'git.pr',params:{}})});
    if(r.error)return toast(r.error);
    toast(r.url?`Shipped PR #${r.number||''}`:(r.summary||'Pull Request created'));
    openSid(curSid);loadList();
  }finally{busyRpc=false;}
}
async function moveToWorktree(){
  if(!curSid)return toast('Open an active thread first');
  if(busyRpc)return;
  const def=(document.getElementById('stitle').textContent||'feature').toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'').slice(0,24)||'feature';
  const slug=await openInputModal({title:'Move thread to isolated Worktree',sub:'Creates a new Git branch worktree and carries over all uncommitted changes',placeholder:'branch-slug',value:def,okText:'Move Thread'});
  if(slug===null)return;
  busyRpc=true;toast('⑂ Provisioning worktree & carrying uncommitted state…');
  try{
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'git.worktree',params:{arg:slug.trim()||def}})});
    if(r.error)return toast(r.error);
    if(r.worktree)curWt=r.worktree;
    toast(r.branch?`Switched to ${r.branch}`:'Moved to isolated worktree');
    openSid(curSid);loadList();
  }finally{busyRpc=false;}
}
async function applySubagentPatch(childSid){
  if(!curSid||!childSid)return;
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

function fmtUsgNum(n){
  const v=Number(n||0);
  if(usgUnit==='zh'){
    if(v>=1e8)return(v/1e8).toFixed(2)+'亿';
    if(v>=1e4)return(v/1e4).toFixed(1)+'万';
    return String(Math.round(v));
  }
  return v>=1e9?(v/1e9).toFixed(2)+'B':v>=1e6?(v/1e6).toFixed(2)+'M':v>=1e3?(v/1e3).toFixed(1)+'K':String(Math.round(v));
}
function fmtUsgCost(usd,digits=2){
  const v=Number(usd||0)*(usgCurrency==='CNY'?7.25:1);
  return(usgCurrency==='CNY'?'¥':'$')+v.toFixed(digits);
}
function syncUsageHeaderBtns(){
  const cb=document.getElementById('usg-cur-btn'),ub=document.getElementById('usg-unit-btn');
  if(cb)cb.textContent=usgCurrency==='CNY'?'¥ CNY':'$ USD';
  if(ub)ub.textContent=usgUnit==='zh'?'万 / 亿':'K / M';
  document.querySelectorAll('#usg-tabs button').forEach(b=>b.classList.toggle('active',b.dataset.ut===usgTab));
}
function setUsageTab(tab){usgTab=tab;syncUsageHeaderBtns();renderUsageBody();}
function setUsageHmMode(m){usgHmMode=m;renderUsageBody();}
function toggleUsageCurrency(){
  usgCurrency=usgCurrency==='USD'?'CNY':'USD';
  localStorage.setItem('twig_usg_cur',usgCurrency);
  syncUsageHeaderBtns();renderUsageBody();
}
function toggleUsageUnit(){
  usgUnit=usgUnit==='en'?'zh':'en';
  localStorage.setItem('twig_usg_unit',usgUnit);
  syncUsageHeaderBtns();renderUsageBody();
}
async function openQuickUsagePop(btn,ev){
  if(ev&&ev.shiftKey)return openUsageModal('overview');
  const pop=document.getElementById('quick-usg-pop');if(!pop)return openUsageModal('overview');
  if(!usageData){pop.innerHTML='<div style="font-size:12px;color:var(--fg-muted)">Loading summary…</div>';openPop('quick-usg-pop',btn);}
  const d=usageData||await api('/api/usage');
  if(!d.error)usageData=d;
  const t=(d&&d.totals)||{};
  pop.innerHTML=`
    <div style="display:flex;flex-direction:column;gap:8px;font-size:12px">
      <div style="display:flex;justify-content:space-between;align-items:center">
        <strong>Usage Quick Overview</strong>
        <span style="font:600 12px/1 var(--font-mono);color:var(--ok)">${fmtUsgCost(t.usd||0,2)}</span>
      </div>
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:6px;font:11px/1.4 var(--font-mono);color:var(--fg-dim)">
        <span>Requests: ${fmtUsgNum(t.requests)}</span>
        <span>Cache hit: ${t.cache_hit_pct||0}%</span>
        <span>Input: ${fmtUsgNum(t.input_tokens)}</span>
        <span>Output: ${fmtUsgNum(t.output_tokens)}</span>
        <span>Thinking: ${fmtUsgNum(t.reasoning_tokens||0)}</span>
        <span>Keep-alives: ${t.keepalives||0}</span>
      </div>
      <div style="display:flex;justify-content:space-between;gap:6px;padding-top:4px;border-top:1px solid var(--border)">
        <button class="btn-xs" onclick="usageData=null;openQuickUsagePop(document.getElementById('usage-top-btn'))">Refresh</button>
        <button class="btn-pri" style="height:26px;font-size:11.5px" onclick="closeAllPops();openUsageModal('overview')">Full 4-Tab Dashboard →</button>
      </div>
    </div>`;
  openPop('quick-usg-pop',btn,true);
}
function openUsageModal(tab){
  if(tab)usgTab=tab;
  syncUsageHeaderBtns();
  document.getElementById('usage-modal')?.classList.add('open');
  loadUsageDashboard();
}
function closeUsageModal(){document.getElementById('usage-modal')?.classList.remove('open');}
async function loadUsageDashboard(){
  const box=document.getElementById('usage-body');if(!box)return;
  if(!usageData)box.innerHTML='<div style="color:var(--fg-muted);font-size:13px">Scanning local session ledgers…</div>';
  const d=await api('/api/usage');
  if(d.error){box.innerHTML=`<div style="color:var(--err);font-size:13px">${esc(d.error)}</div>`;return;}
  usageData=d;syncUsageHeaderBtns();renderUsageBody();
}
function buildProjectDonutCard(projs){
  if(!projs||!projs.length)return '';
  const pal=['#3b82f6','#10b981','#f59e0b','#a855f7','#ec4899','#22d3ee'];
  const valP=p=>usgHmMode==='cost'?(p.usd||0):usgHmMode==='requests'?(p.requests||0):(p.tokens||0);
  const tot=Math.max(1e-9,projs.reduce((s,p)=>s+valP(p),0));
  const R=54,circ=2*Math.PI*R;
  let off=0;
  const arcs=projs.slice(0,6).map((p,i)=>{
    const frac=valP(p)/tot,len=frac*circ,col=pal[i%pal.length];
    const dim=usgProjFilter&&usgProjFilter!==p.name?'opacity:.28;':'';
    const seg=`<circle cx="72" cy="72" r="${R}" fill="none" stroke="${col}" stroke-width="18" stroke-dasharray="${len.toFixed(2)} ${(circ-len).toFixed(2)}" stroke-dashoffset="${(-off).toFixed(2)}" transform="rotate(-90 72 72)" style="cursor:pointer;${dim}" data-pn="${esc(p.name)}" onclick="usgProjFilter=usgProjFilter===this.dataset.pn?'':this.dataset.pn;renderUsageBody()"><title>${esc(`${p.name}: ${(frac*100).toFixed(1)}%`)}</title></circle>`;
    off+=len;
    return seg;
  }).join('');
  const centerLbl=usgHmMode==='cost'?fmtUsgCost(tot,2):fmtUsgNum(tot);
  const rows=projs.slice(0,6).map((p,i)=>{
    const col=pal[i%pal.length],frac=(valP(p)*100)/tot;
    const days=Array.isArray(p.days_28)?p.days_28:[];
    const mxD=Math.max(1,...days);
    const cells=Array.from({length:28},(_,di)=>{
      const dv=days[di]||0,op=dv>0?Math.max(0.24,Math.min(1,dv/mxD)):0.08;
      return`<span style="width:6px;height:10px;border-radius:1.5px;background:${dv>0?col:'var(--fg-muted)'};opacity:${op.toFixed(2)};display:inline-block"></span>`;
    }).join('');
    const on=usgProjFilter===p.name;
    return`<div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding:4px 6px;border-radius:7px;cursor:pointer;background:${on?'var(--active)':'transparent'}" data-pn="${esc(p.name)}" onclick="usgProjFilter=usgProjFilter===this.dataset.pn?'':this.dataset.pn;renderUsageBody()">
      <span style="display:inline-flex;align-items:center;gap:7px;min-width:0"><i style="width:8px;height:8px;border-radius:2px;background:${col};display:inline-block"></i><strong style="font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:120px">${esc(p.name)}</strong></span>
      <span style="display:inline-flex;align-items:center;gap:2px">${cells}</span>
      <span style="font:600 11.5px/1 var(--font-mono);min-width:86px;text-align:right">${usgHmMode==='cost'?fmtUsgCost(p.usd||0,2):fmtUsgNum(valP(p))} (${frac.toFixed(0)}%)</span>
    </div>`;
  }).join('');
  return`<div class="stg-card">
    <div class="stg-row"><span class="stg-lbl">Project Usage Distribution &amp; 28-Day Activity</span>${usgProjFilter?`<button class="f-pill active" onclick="usgProjFilter='';renderUsageBody()">Filter: ${esc(usgProjFilter)} ×</button>`:'<span class="stg-sub">Click slice or project to filter</span>'}</div>
    <div class="usg-proj-grid">
      <svg viewBox="0 0 144 144" style="width:148px;height:148px;margin:0 auto;display:block">
        <circle cx="72" cy="72" r="${R}" fill="none" stroke="var(--hover)" stroke-width="18"/>
        ${arcs}
        <text x="72" y="69" text-anchor="middle" fill="var(--fg)" font-family="var(--font-mono)" font-size="13" font-weight="600">${esc(centerLbl)}</text>
        <text x="72" y="85" text-anchor="middle" fill="var(--fg-muted)" font-size="10">${esc(usgHmMode)}</text>
      </svg>
      <div style="display:flex;flex-direction:column;gap:3px">${rows}</div>
    </div>
  </div>`;
}
function renderUsageBody(){
  const box=document.getElementById('usage-body');if(!box||!usageData)return;
  const d=usageData,t=d.totals||{},daily=d.daily||[],mRows=d.models||[],pRows=d.projects||[],errs=d.errors||[],pricing=d.pricing||[];
  const recent=(d.recent||[]).filter(r=>!usgProjFilter||r.project===usgProjFilter);
  if(usgTab==='requests'){
    box.innerHTML=`<div class="stg-card">
      <div class="stg-row"><span class="stg-lbl">Recent Model Requests (${recent.length})</span><span class="stg-sub">Click any row to open session</span></div>
      ${recent.length?`<div style="overflow-x:auto"><table class="usg-tbl">
        <thead><tr><th>Time</th><th>Session</th><th>Model</th><th>In / Cached / Out / Think</th><th>Cost</th><th>Flags</th></tr></thead>
        <tbody>${recent.map(r=>{
          const tm=r.ts?new Date(r.ts).toLocaleString([],{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'}):'—';
          const flags=(r.cache_drop?'<span class="anom-pill">CACHE DROP</span> ':'')+(r.after_compaction?'<span class="comp-pill">COMPACTED</span>':'')||'<span style="color:var(--ok)">OK</span>';
          return `<tr style="cursor:pointer" data-sid="${esc(r.sid)}" onclick="closeUsageModal();openSid(this.dataset.sid,true)">
            <td style="color:var(--fg-muted)">${esc(tm)}</td>
            <td style="color:var(--fg);max-width:190px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(r.title||r.sid)}</td>
            <td>${esc(r.model)}</td>
            <td>${fmtUsgNum(r.input_tokens)} / ${fmtUsgNum(r.cached_input_tokens)} / ${fmtUsgNum(r.output_tokens)} / ${fmtUsgNum(r.reasoning_tokens||0)}</td>
            <td>${fmtUsgCost(r.usd||0,4)}</td>
            <td>${flags}</td>
          </tr>`;
        }).join('')}</tbody>
      </table></div>`:'<div class="stg-sub">No requests recorded yet.</div>'}
    </div>`;
    return;
  }
  if(usgTab==='errors'){
    box.innerHTML=`<div class="stg-card">
      <div class="stg-row"><span class="stg-lbl">Tool Non-Zero Exits &amp; Guard Trips (${errs.length})</span><span class="stg-sub">&lt;5m cache drops: ${t.cache_anomalies||0}</span></div>
      ${errs.length?`<div style="overflow-x:auto"><table class="usg-tbl">
        <thead><tr><th>Time</th><th>Session</th><th>Kind</th><th>Detail</th></tr></thead>
        <tbody>${errs.map(er=>{
          const tm=er.ts?new Date(er.ts).toLocaleString([],{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'}):'—';
          return `<tr style="cursor:pointer" data-sid="${esc(er.sid)}" onclick="closeUsageModal();openSid(this.dataset.sid,true)">
            <td style="color:var(--fg-muted)">${esc(tm)}</td>
            <td style="color:var(--fg)">${esc(er.title||er.sid)}</td>
            <td><span class="anom-pill">${esc(er.kind)}</span></td>
            <td style="color:var(--fg-dim);max-width:340px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(er.detail)}</td>
          </tr>`;
        }).join('')}</tbody>
      </table></div>`:'<div class="stg-sub">Zero tool or guard errors in local ledgers.</div>'}
    </div>`;
    return;
  }
  if(usgTab==='pricing'){
    box.innerHTML=`<div class="stg-card">
      <div class="stg-row"><span class="stg-lbl">Reference Per-1M Token Rates (${usgCurrency})</span><span class="stg-sub">Cached input billed at 10% of uncached rate</span></div>
      <div style="overflow-x:auto"><table class="usg-tbl">
        <thead><tr><th>Model Family</th><th>Match Key</th><th>Input / 1M</th><th>Cached / 1M</th><th>Output / 1M</th></tr></thead>
        <tbody>${pricing.map(p=>`<tr>
          <td style="color:var(--fg)">${esc(p.family)}</td>
          <td style="color:var(--fg-muted)">${esc(p.match)}</td>
          <td>${fmtUsgCost(p.in_m,2)}</td>
          <td style="color:var(--ok)">${fmtUsgCost(p.cache_m,2)}</td>
          <td>${fmtUsgCost(p.out_m,2)}</td>
        </tr>`).join('')}</tbody>
      </table></div>
    </div>`;
    return;
  }
  const valOf=c=>usgHmMode==='cost'?(c.usd||0):usgHmMode==='requests'?(c.requests||0):(c.tokens||0);
  const maxVal=Math.max(1e-9,...daily.map(valOf));
  let rects='';
  for(let c=0;c<53;c++){
    for(let r=0;r<7;r++){
      const cell=daily[c*7+r]||{requests:0,tokens:0,usd:0,epoch_day:0};
      const dt=cell.epoch_day?new Date(cell.epoch_day*86400000).toISOString().slice(0,10):'';
      const v=valOf(cell),ratio=v/maxVal;
      const pct=v>0?(ratio>0.66?92:ratio>0.33?68:ratio>0.1?44:26):0;
      const fill=pct?`color-mix(in srgb,var(--ok) ${pct}%,var(--hover))`:'var(--hover)';
      rects+=`<rect x="${c*13}" y="${r*13}" width="10" height="10" rx="2" fill="${fill}"><title>${esc(`${dt} | ${cell.requests||0} reqs | ${fmtUsgNum(cell.tokens||0)} tok | ${fmtUsgCost(cell.usd||0,3)}`)}</title></rect>`;
    }
  }
  box.innerHTML=`
    <div class="usg-kpis">
      <div class="usg-kpi"><span class="usg-kpi-v">${fmtUsgNum(t.requests)}</span><span class="usg-kpi-l">Total Requests</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v" style="color:var(--ok)">${t.cache_hit_pct||0}%</span><span class="usg-kpi-l">Cache Hit (${fmtUsgNum(t.cached_input_tokens)} / ${fmtUsgNum(t.input_tokens)})</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v">${fmtUsgNum(t.output_tokens)}</span><span class="usg-kpi-l">Output Tokens</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v">${fmtUsgCost(t.usd||0,2)}</span><span class="usg-kpi-l">Estimated Spend</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v" style="color:var(--accent)">${fmtUsgNum(t.reasoning_tokens||0)}</span><span class="usg-kpi-l">Thinking Tokens</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v" style="color:var(--ok)">${t.keepalives||0}</span><span class="usg-kpi-l">OMP 5m Keep-Alives</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v" style="color:${(t.cache_anomalies||0)>0?'var(--err)':'var(--fg)'}">${t.cache_anomalies||0}</span><span class="usg-kpi-l">&lt;5m Cache Drops</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v">${t.compactions||0}</span><span class="usg-kpi-l">Compactions</span></div>
    </div>
    <div class="stg-card">
      <div class="stg-row">
        <span class="stg-lbl">53-Week Activity Heatmap</span>
        <div class="sb-seg">
          <button class="${usgHmMode==='tokens'?'active':''}" onclick="setUsageHmMode('tokens')">Tokens</button>
          <button class="${usgHmMode==='cost'?'active':''}" onclick="setUsageHmMode('cost')">Cost</button>
          <button class="${usgHmMode==='requests'?'active':''}" onclick="setUsageHmMode('requests')">Requests</button>
        </div>
      </div>
      <div class="usg-hm-wrap"><svg viewBox="0 0 689 91" style="width:100%;min-width:560px;height:auto;display:block">${rects}</svg></div>
    </div>
    ${buildProjectDonutCard(pRows)}
    <div class="stg-card">
      <div class="stg-lbl">Per-Model Share &amp; Cache Efficiency</div>
      ${mRows.length?`<div style="overflow-x:auto"><table class="usg-tbl">
        <thead><tr><th>Model</th><th>Reqs</th><th>Input</th><th>Cache %</th><th>Output</th><th>Think</th><th>Drops</th><th>Spend</th></tr></thead>
        <tbody>${mRows.map(m=>`<tr>
          <td style="color:var(--fg)">${esc(m.model)}</td>
          <td>${fmtUsgNum(m.requests)}</td>
          <td>${fmtUsgNum(m.input_tokens)}</td>
          <td style="color:${(m.cache_hit_pct||0)>=50?'var(--ok)':'var(--fg-dim)'}">${m.cache_hit_pct||0}%</td>
          <td>${fmtUsgNum(m.output_tokens)}</td>
          <td>${fmtUsgNum(m.reasoning_tokens||0)}</td>
          <td>${m.cache_drops?`<span class="anom-pill">${m.cache_drops}</span>`:'0'}</td>
          <td>${fmtUsgCost(m.usd||0,3)}</td>
        </tr>`).join('')}</tbody>
      </table></div>`:'<div class="stg-sub">No model requests recorded yet.</div>'}
    </div>`;
}
async function compactCurrent(){
  if(!curSid)return toast('Open a thread first');
  toast('Compacting session context…');
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.compact',params:{}})});
  if(r.error)return toast(r.error);
  toast(r.compacted?'Context compacted':'Context already compact');openSid(curSid);
}
async function askSideChat(){
  if(!curSid)return toast('Open a thread first to ask contextual Side Chat');
  const inp=document.getElementById('sc-in'),q=inp.value.trim();if(!q)return;
  inp.value='';
  const box=document.getElementById('sc-body');
  box.insertAdjacentHTML('beforeend',`<div class="sc-q">${esc(q)}</div><div class="sc-a shimmer">Thinking…</div>`);
  box.scrollTop=box.scrollHeight;
  const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'session.btw',params:{question:q}})});
  box.lastElementChild.remove();
  box.insertAdjacentHTML('beforeend',`<div class="sc-a">${r.error?esc(r.error):fmtMd(r.answer||'')}</div>`);
  box.scrollTop=box.scrollHeight;
}
function renderTerminalOut(){
  const out=document.getElementById('td-out'),cwdEl=document.getElementById('td-cwd'),fixSlot=document.getElementById('td-fix-slot');
  if(cwdEl&&termCwd)cwdEl.textContent=baseName(termCwd)||termCwd;
  if(fixSlot){
    fixSlot.innerHTML=lastFailedCmd?`<button class="td-chip" style="color:var(--err);border-color:rgba(248,113,113,.45)" onclick="fixTerminalInChat()">✦ Fix in Chat (exit ${lastFailedCmd.code})</button>`:'';
  }
  if(!out)return;
  if(!termHist.length){out.textContent='Ready. Stateful worktree shell (cd persists; mention @terminal in chat).';return;}
  out.textContent=termHist.slice(-10).map(h=>{
    const body=((h.stdout||'')+(h.stderr?'\n'+h.stderr:'')).trimEnd();
    return`$ ${h.cmd}  [exit ${h.exit_code}]${body?'\n'+body:''}`;
  }).join('\n\n');
  out.scrollTop=out.scrollHeight;
}
async function loadTerminalState(){
  const wt=curWt||defaultWt||'';
  const r=await api('/api/terminal'+(wt?'?wt='+encodeURIComponent(wt):''));
  if(r.error)return;
  if(r.cwd)termCwd=r.cwd;
  if(Array.isArray(r.history))termHist=r.history;
  if(Array.isArray(r.ports)){localPorts=r.ports;if(!activePort&&localPorts.length)activePort=localPorts[0];}
  const last=termHist.length?termHist[termHist.length-1]:null;
  lastFailedCmd=(last&&last.exit_code!==0)?{cmd:last.cmd,code:last.exit_code,out:((last.stdout||'')+'\n'+(last.stderr||'')).trim()}:null;
  renderTerminalOut();
}
async function clearTerminal(){
  const r=await api('/api/terminal',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,action:'clear'})});
  termHist=[];lastFailedCmd=null;if(r.cwd)termCwd=r.cwd;
  renderTerminalOut();
}
function fixTerminalInChat(){
  if(!lastFailedCmd)return;
  const inp=document.getElementById('inp');
  inp.value=`Fix the failing command \`${lastFailedCmd.cmd}\` (exit ${lastFailedCmd.code}) using @terminal context.`;
  autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();
}
async function runQuickCmd(cmd){
  const c=(cmd||'').trim();if(!c)return;
  const out=document.getElementById('td-out');
  if(out)out.textContent=(out.textContent?out.textContent+'\n\n':'')+`$ ${c}\nRunning…`;
  const r=await api('/api/terminal',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,command:c})});
  if(r.error){if(out)out.textContent=`$ ${c}\n[error] ${r.error}`;return;}
  if(r.cwd)termCwd=r.cwd;
  if(Array.isArray(r.ports)){localPorts=r.ports;if(!activePort&&localPorts.length)activePort=localPorts[0];}
  termHist.push({cmd:c,exit_code:r.exit_code,stdout:r.stdout||'',stderr:r.stderr||''});
  lastFailedCmd=r.exit_code!==0?{cmd:c,code:r.exit_code,out:((r.stdout||'')+'\n'+(r.stderr||'')).trim()}:null;
  renderTerminalOut();
  if(curSid)openSid(curSid,false,true);
}

/* Scheduled Routines & GitHub Automations Mode (Threads | Routines) */
async function setSbMode(m){
  sbMode=m;
  document.getElementById('m-thr').classList.toggle('active',m==='threads');
  document.getElementById('m-aut').classList.toggle('active',m==='auto');
  document.getElementById('sb-thr-filters').style.display=m==='auto'?'none':'flex';
  if(m==='auto'){await loadAutomations();}
  else{document.querySelector('.composer-dock').style.display='';renderList();lastHtml='';render();}
}
async function loadAutomations(){
  const[ad,sd]=await Promise.all([
    api('/api/automations?wt='+encodeURIComponent(curWt||defaultWt||'')),
    api('/api/schedules'),
  ]);
  autoData=ad;
  schedules=Array.isArray(sd.schedules)?sd.schedules:[];
  if(sbMode==='auto'){renderAutoSidebar();renderAutoStage();}
}
function renderAutoSidebar(){
  const items=(autoData&&autoData.items)||[];
  const q=(document.getElementById('q').value||'').trim().toLowerCase();
  const filtSch=schedules.filter(s=>!q||`${s.name} ${s.prompt} ${s.worktree}`.toLowerCase().includes(q));
  const filtIt=items.filter(it=>!q||`${it.title} #${it.number} ${it.state}`.toLowerCase().includes(q));
  document.getElementById('sb-count').textContent=`${schedules.length} routine${schedules.length===1?'':'s'} · ${items.length} queued`;
  let html='';
  if(filtSch.length){
    html+=`<div class="grp-hdr"><span>⟳ Scheduled</span><span>${filtSch.length}</span></div>`;
    html+=filtSch.map(s=>`<div class="t-card" data-sid="${esc(s.last_sid||'')}" onclick="if(this.dataset.sid)openSid(this.dataset.sid);else renderAutoStage()">
      <div class="t-row1"><span class="proj-name">${esc(baseName(s.worktree))}</span><span class="t-status" style="color:${s.enabled?'var(--ok)':'var(--fg-muted)'}">${s.enabled?`every ${s.interval_mins}m`:'paused'}</span></div>
      <div class="t-title">${esc(s.name)}</div>
      <div class="t-row3"><span class="t-branch">${esc(s.role)}</span><span class="t-stat">${s.last_sid?'last run →':'ready'}</span></div>
    </div>`).join('');
  }
  if(filtIt.length){
    html+=`<div class="grp-hdr"><span>⇪ GitHub Queue</span><span>${filtIt.length}</span></div>`;
    html+=filtIt.map(it=>{
      const col=it.state==='done'?'var(--ok)':it.state==='failed'?'var(--err)':it.state==='needs_attention'?'var(--warn)':'var(--accent)';
      return `<div class="t-card" data-sid="${esc(it.last_sid||'')}" onclick="if(this.dataset.sid)openSid(this.dataset.sid,true);else renderAutoStage()">
        <div class="t-row1"><span class="proj-name">#${it.number} · ${esc(it.kind)}</span><span class="t-status" style="color:${col}">${esc(it.state)}</span></div>
        <div class="t-title">${esc(it.title)}</div>
        <div class="t-row3"><span class="t-branch">${esc(it.repository||'')}</span><span class="t-stat">${it.last_sid?'inspect →':''}</span></div>
      </div>`;
    }).join('');
  }
  document.getElementById('slist').innerHTML=html||'<div style="padding:18px 12px;font-size:12.5px;color:var(--fg-muted)">No active routines or queued tasks yet. Create one on the right.</div>';
}
function prefillSchedule(name,mins,role,prompt){
  const nEl=document.getElementById('sch-name'),mEl=document.getElementById('sch-mins'),rEl=document.getElementById('sch-role'),pEl=document.getElementById('sch-prompt');
  if(nEl)nEl.value=name;if(mEl)mEl.value=String(mins);if(rEl)rEl.value=role;if(pEl){pEl.value=prompt;pEl.focus();}
}
async function addScheduleRoutine(){
  const name=document.getElementById('sch-name')?.value.trim();
  const interval_mins=+(document.getElementById('sch-mins')?.value||60);
  const role=document.getElementById('sch-role')?.value||'plan';
  const prompt=document.getElementById('sch-prompt')?.value.trim();
  if(!name||!prompt)return toast('Routine name and prompt required');
  const r=await api('/api/schedules',{method:'POST',body:JSON.stringify({action:'add',name,interval_mins,role,prompt,worktree:curWt||defaultWt})});
  if(r.error)return toast(r.error);
  toast(`Scheduled "${name}" every ${interval_mins}m`);loadAutomations();
}
async function toggleSchedule(id){
  const r=await api('/api/schedules',{method:'POST',body:JSON.stringify({action:'toggle',id})});
  if(r.error)return toast(r.error);
  loadAutomations();
}
async function runScheduleNow(id){
  const r=await api('/api/schedules',{method:'POST',body:JSON.stringify({action:'run_now',id})});
  if(r.error)return toast(r.error);
  toast('Dispatched routine turn');
  await loadList();
  if(r.sid)openSid(r.sid,true);else loadAutomations();
}
async function removeSchedule(id){
  const r=await api('/api/schedules',{method:'POST',body:JSON.stringify({action:'remove',id})});
  if(r.error)return toast(r.error);
  toast('Removed routine');loadAutomations();
}
function renderAutoStage(){
  document.querySelector('.composer-dock').style.display='none';
  document.getElementById('stitle').textContent='Scheduled Routines & Automations';
  const d=autoData||{items:[]},cfg=d.config||{},items=d.items||[];
  const repo=cfg.repository||d.suggested_repo||'owner/repo';
  const html=`<div class="auto-wrap">
    <div class="stg-card">
      <div class="stg-row">
        <div><div class="stg-lbl">Scheduled Recurring Routines (\`~/.config/twig/schedules.json\`)</div><div class="stg-sub">Local background routines (Claude Scheduled + Codex Automations) dispatched automatically in \`${esc(baseName(curWt||defaultWt))}\`.</div></div>
        <div style="display:flex;gap:5px;flex-wrap:wrap">
          <button class="td-chip" onclick="prefillSchedule('Hourly Test & Lint Sweep',60,'plan','Run tests and static checks, and report any regressions or flaky failures.')">+ Test Sweep</button>
          <button class="td-chip" onclick="prefillSchedule('Daily Security & Debt Audit',1440,'plan','Audit recent commits and dependencies for security risks, dead code, or boundary violations.')">+ Daily Audit</button>
        </div>
      </div>
      <div style="display:grid;grid-template-columns:1.3fr .8fr .8fr;gap:8px">
        <input class="stg-in" id="sch-name" placeholder="Routine name (e.g. Nightly CI Health)">
        <select class="stg-in" id="sch-mins">
          <option value="15">Every 15 min</option>
          <option value="30">Every 30 min</option>
          <option value="60" selected>Hourly (60m)</option>
          <option value="360">Every 6 hours</option>
          <option value="1440">Daily (24h)</option>
        </select>
        <select class="stg-in" id="sch-role">
          <option value="plan" selected>◈ Plan / Audit (RO)</option>
          <option value="code">⚡ Full Auto (Code)</option>
        </select>
      </div>
      <div style="display:flex;gap:8px">
        <input class="stg-in" id="sch-prompt" placeholder="Prompt or $skill instruction to run on schedule…" style="flex:1">
        <button class="btn-pri" onclick="addScheduleRoutine()">+ Schedule</button>
      </div>
      ${schedules.length?`<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">${schedules.map(s=>`<div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
        <div style="min-width:0;flex:1">
          <div style="display:flex;align-items:center;gap:7px"><strong style="font-size:13px">${esc(s.name)}</strong><span class="f-pill" style="height:20px">every ${s.interval_mins}m · ${esc(s.role)}</span><span class="stg-sub">${esc(baseName(s.worktree))}</span></div>
          <div class="stg-sub" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(s.prompt)}</div>
        </div>
        <div style="display:flex;align-items:center;gap:6px">
          ${s.last_sid?`<button class="btn-xs" data-sid="${esc(s.last_sid)}" onclick="openSid(this.dataset.sid,true)">Last thread →</button>`:''}
          <button class="btn-xs" data-id="${esc(s.id)}" onclick="runScheduleNow(this.dataset.id)">▶ Run now</button>
          <button class="sw-btn ${s.enabled?'on':''}" data-id="${esc(s.id)}" onclick="toggleSchedule(this.dataset.id)" title="Enable / pause schedule"></button>
          <button class="icon-btn" data-id="${esc(s.id)}" onclick="removeSchedule(this.dataset.id)" title="Delete routine">×</button>
        </div>
      </div>`).join('')}</div>`:'<div class="stg-sub">No recurring schedules configured yet.</div>'}
    </div>
    <div class="stg-card">
      <div class="stg-row">
        <div><div class="stg-lbl">Durable GitHub & Worktree Automation (\`.twig/automation.json\`)</div><div class="stg-sub">Isolates each queued Issue/PR in its own worktree, runs acceptance checks + reviewer gate, and pauses before shipping.</div></div>
        <div style="display:flex;gap:6px">
          ${d.configured?`<button class="btn-xs" onclick="triggerAutoRun('run_local')">${d.running?'● Running…':'▶ Run Queued'}</button><button class="btn-pri" onclick="triggerAutoRun('poll_once')">↻ Sync GitHub & Run</button>`:''}
        </div>
      </div>
      <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:8px;padding-top:4px">
        <div><div class="stg-sub">GitHub owner/repo</div><input class="stg-in" id="au-repo" value="${esc(repo)}" style="width:100%;font-family:ui-monospace,monospace"></div>
        <div><div class="stg-sub">Label filter</div><input class="stg-in" id="au-lbl" value="${esc(cfg.label||'twig')}" style="width:100%;font-family:ui-monospace,monospace"></div>
        <div><div class="stg-sub">Verification check command</div><input class="stg-in" id="au-chk" value="${esc(cfg.check_command||'cargo test --quiet')}" style="width:100%;font-family:ui-monospace,monospace"></div>
      </div>
      <div class="stg-row" style="padding-top:4px">
        <label style="display:inline-flex;align-items:center;gap:6px;font-size:12px;color:var(--fg-dim);cursor:pointer"><input type="checkbox" id="au-prs" ${cfg.include_pull_requests?'checked':''}> Include open PRs</label>
        <label style="display:inline-flex;align-items:center;gap:6px;font-size:12px;color:var(--fg-dim);cursor:pointer"><input type="checkbox" id="au-ship" ${cfg.create_pr?'checked':''}> Permit push + PR creation</label>
        <button class="btn-xs" onclick="saveAutoCfg()">Save Automation Config</button>
      </div>
    </div>
    ${d.configured?`<div class="stg-card">
      <div class="stg-lbl">Enqueue Task Manually</div>
      <div style="display:flex;gap:6px;flex-wrap:wrap">
        <input class="stg-in" id="au-t-ttl" placeholder="Issue / maintenance task title…" style="flex:1;min-width:200px">
        <input class="stg-in" id="au-t-body" placeholder="Acceptance criteria / reproduction notes…" style="flex:1;min-width:200px">
        <button class="btn-pri" onclick="enqueueAutoTask()">+ Enqueue</button>
      </div>
    </div>`:''}
    <div class="stg-card">
      <div class="stg-lbl">Queue Ledger (${items.length})</div>
      ${items.length?items.map(it=>`<div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
        <div style="min-width:0;flex:1">
          <div style="display:flex;align-items:center;gap:7px"><strong style="font-size:13px">#${it.number} · ${esc(it.title)}</strong><span class="f-pill" style="height:20px">${esc(it.state)}</span></div>
          <div class="stg-sub" style="font-family:ui-monospace,monospace">${esc(it.id)}${it.worktree?' · '+esc(it.worktree):''}</div>
        </div>
        <div style="display:flex;align-items:center;gap:6px">
          ${it.last_sid?`<button class="btn-xs" data-sid="${esc(it.last_sid)}" onclick="openSid(this.dataset.sid,true)">Inspect thread →</button>`:''}
          ${it.url?`<a class="btn-xs" href="${esc(it.url)}" target="_blank" rel="noopener noreferrer" style="text-decoration:none">GitHub ↗</a>`:''}
          ${it.state==='needs_attention'?`<button class="btn-xs" data-id="${esc(it.id)}" data-act="${esc(it.pending_action||'create_pr')}" onclick="resolveAutoShip(this.dataset.id,this.dataset.act,true)">Confirm Shipped</button>`:''}
        </div>
      </div>`).join(''):'<div class="stg-sub">No work items queued yet.</div>'}
    </div>
  </div>`;
  document.getElementById('tl-inner').innerHTML=html;
  lastHtml='';
}
async function saveAutoCfg(){
  const body={
    action:'save_config',worktree:curWt||defaultWt,
    repository:document.getElementById('au-repo').value.trim(),
    label:document.getElementById('au-lbl').value.trim(),
    check_command:document.getElementById('au-chk').value.trim(),
    include_pull_requests:document.getElementById('au-prs').checked,
    create_pr:document.getElementById('au-ship').checked,
  };
  const r=await api('/api/automations',{method:'POST',body:JSON.stringify(body)});
  if(r.error)return toast(r.error);
  toast('Saved .twig/automation.json');loadAutomations();
}
async function enqueueAutoTask(){
  const title=document.getElementById('au-t-ttl').value.trim(),body=document.getElementById('au-t-body').value.trim();
  if(!title)return toast('Task title required');
  const r=await api('/api/automations',{method:'POST',body:JSON.stringify({action:'enqueue',worktree:curWt||defaultWt,title,body})});
  if(r.error)return toast(r.error);
  document.getElementById('au-t-ttl').value='';document.getElementById('au-t-body').value='';
  toast('Enqueued automation task');loadAutomations();
}
async function triggerAutoRun(action){
  const r=await api('/api/automations',{method:'POST',body:JSON.stringify({action,worktree:curWt||defaultWt})});
  if(r.error)return toast(r.error);
  toast(action==='poll_once'?'Polling GitHub & executing queue…':'Executing queued items in isolated worktrees…');
  loadAutomations();
}
async function resolveAutoShip(id,shipping_action,completed){
  const r=await api('/api/automations',{method:'POST',body:JSON.stringify({action:'resolve_shipping',worktree:curWt||defaultWt,id,shipping_action,completed})});
  if(r.error)return toast(r.error);
  toast('Resolved shipping state');loadAutomations();
}

/* Real-Time SSE Stream (/api/events) with Graceful Fallback */
let rafPend=false;
function scheduleLiveRender(){
  if(rafPend)return;rafPend=true;
  requestAnimationFrame(()=>{rafPend=false;if(sbMode==='threads'&&curSid)render();});
}
function connectSse(){
  try{
    const es=new EventSource('/api/events');
    es.onopen=()=>{sseOk=true;document.getElementById('sse-dot')?.classList.add('live');};
    es.onerror=()=>{sseOk=false;document.getElementById('sse-dot')?.classList.remove('live');};
    es.onmessage=e=>{
      let d;try{d=JSON.parse(e.data);}catch(_){return;}
      const sid=d.sid||'';
      if(d.ev==='automation.updated'){if(sbMode==='auto')loadAutomations();if(d.error)toast('Automation: '+d.error);return;}
      if(d.ev==='schedule.updated'){if(sbMode==='auto')loadAutomations();loadList();return;}
      if(d.ev==='artifact.updated'){
        const aid=d.artifact&&d.artifact.id;
        if(curSid&&(!sid||sid===curSid))openSid(curSid,false,true);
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
      if(d.ev==='session.started'){
        loadList();
        if(sid===curSid){
          streamStartMs=Date.now();firstTokMs=0;streamChars=0;
          if(detail){detail.running=true;scheduleLiveRender();}
        }
        return;
      }
      if(d.ev==='model.reasoning'&&sid){
        liveReasoning[sid]=(liveReasoning[sid]||'')+(d.text||'');
        if(sid===curSid){
          if(!streamStartMs)streamStartMs=Date.now();
          if(!firstTokMs)firstTokMs=Math.max(1,Date.now()-streamStartMs);
          if(detail)detail.running=true;
          scheduleLiveRender();
        }
        return;
      }
      if(d.ev==='model.delta'&&sid){
        liveText[sid]=(liveText[sid]||'')+(d.text||'');
        if(sid===curSid){
          if(!streamStartMs)streamStartMs=Date.now();
          if(!firstTokMs)firstTokMs=Math.max(1,Date.now()-streamStartMs);
          streamChars+=(d.text||'').length;
          const el=(Date.now()-streamStartMs)/1000;
          if(el>0.12){
            const tps=Math.max(1,Math.round((streamChars/4)/el));
            speedSamples.push(tps);if(speedSamples.length>24)speedSamples.shift();
          }
          if(detail)detail.running=true;
          scheduleLiveRender();
        }
        return;
      }
      if(d.ev==='tool.started'&&sid){
        liveTool[sid]=summarizeToolCall(d.tool,d.args);
        if(sid===curSid)scheduleLiveRender();
        return;
      }
      if(d.ev==='steering.queued'&&sid){
        liveSteer[sid]=d.text||'';
        if(sid===curSid)scheduleLiveRender();
        return;
      }
      if(d.ev==='model.retry'&&sid){
        if(sid===curSid){lastRetryReason=classifyRetryReason(d.reason||`Retrying on ${d.to||''}`);updateLiveTaskClock();}
        return;
      }
      if(d.ev==='tool.completed'||d.ev==='approval.requested'||d.ev==='turn.completed'||d.ev==='session.idle'||d.ev==='session.settled'){
        delete thrHoverCache[sid];
        if(d.ev==='turn.completed'||d.ev==='session.settled'){
          liveText[sid]='';liveReasoning[sid]='';liveTool[sid]=null;
          if(sid===curSid){
            scopedDiffKey='';
            if(d.reason==='cancelled')lastOrbStatus='stopped';
            else if(d.error){lastOrbStatus='error';lastRetryReason=classifyRetryReason(d.error);}
            else if(d.ev==='session.settled'||d.reason==='final'){lastOrbStatus='complete';lastRetryReason='';}
          }
          if(d.ev==='session.settled'){
            liveSteer[sid]='';
            maybeAutoTitleSession(sid);
          }
        }
        loadList();
        if(sid===curSid&&sbMode==='threads')openSid(curSid,false,true);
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
  const raw=(typeof uMsgs[0].content==='string'?uMsgs[0].content:'').replace(/<pasted_text[\s\S]*?<\/pasted_text>/g,'').replace(/<terminal_context[\s\S]*?<\/terminal_context>/g,'').trim();
  const clean=raw.split('\n').map(l=>l.trim()).find(Boolean)||'';
  const words=clean.replace(/^[/@$]\S+\s*/,'').slice(0,48).trim();
  if(words.length<4)return;
  autoTitledSids.add(sid);
  await api('/api/rpc',{method:'POST',body:JSON.stringify({sid,worktree:d.worktree||curWt||defaultWt,method:'session.rename',params:{title:words}})});
  loadList();if(sid===curSid)openSid(curSid,false,true);
}

const inpEl=document.getElementById('inp'),compCard=document.querySelector('.composer-card'),paneEl=document.getElementById('pane');
document.addEventListener('visibilitychange',()=>{if(!document.hidden){ensureOrbLoop();syncComposerBeam();}});
window.addEventListener('focus',()=>{ensureOrbLoop();syncComposerBeam();});
window.addEventListener('blur',()=>{syncComposerBeam();});
paneEl.addEventListener('scroll',()=>{
  if(progScroll)return;
  stickToBottom=(paneEl.scrollHeight-paneEl.scrollTop-paneEl.clientHeight)<52;
  syncJumpPill();
  syncActiveTurnOutline();
},{passive:true});
inpEl.addEventListener('input',()=>{autoGrow(inpEl);updateAc();syncActionBtn();syncTabGhost();saveCurDraft();});
inpEl.addEventListener('keydown',e=>{
  if(e.isComposing||e.keyCode===229)return;
  if(acItems.length){
    if(e.key==='ArrowDown'){e.preventDefault();acIdx=(acIdx+1)%acItems.length;renderAc();return;}
    if(e.key==='ArrowUp'){e.preventDefault();acIdx=(acIdx-1+acItems.length)%acItems.length;renderAc();return;}
    if(e.key==='Tab'||(e.key==='Enter'&&!e.shiftKey)){e.preventDefault();applyAc(acIdx);return;}
    if(e.key==='Escape'){e.preventDefault();closeAc();return;}
  }
  if(e.key==='Tab'&&!inpEl.value.trim()){
    const g=computeTabGhost();
    if(g){e.preventDefault();inpEl.value=g;autoGrow(inpEl);syncActionBtn();syncTabGhost();return;}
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
inpEl.addEventListener('paste',e=>{
  if(!pasteCollapseOn)return;
  const items=[...(e.clipboardData?.items||[])];
  if(items.some(it=>it.type.startsWith('image/')))return;
  const txt=e.clipboardData?.getData('text/plain')||'';
  const lines=txt?txt.split('\n').length:0;
  if(txt.length>=2400||lines>=45){
    e.preventDefault();
    pastedSnippets.push({label:`Pasted ${lines} lines (${(txt.length/1024).toFixed(1)}KB)`,text:txt});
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
loadMeta().then(()=>loadProjects());loadList();connectSse();
setInterval(()=>{
  if(sbMode==='auto')return;
  loadList();
  if(curSid&&!sseOk)openSid(curSid,false,true);
},3500);
