/* Twig Web Cockpit - Module 2/6: Panels, Popovers, Markdown, Syntax Highlighting, Artifacts & Diff */
/* Panels & Responsive Shell */
function toggleSidebar(){
  const sb=document.getElementById('sidebar'),mask=document.getElementById('mob-mask');
  if(innerWidth<=760){const shut=sb.classList.toggle('mob-shut');mask.classList.toggle('show',!shut);return;}
  sbCollapsed=!sbCollapsed;
  applyLayoutPrefs();
}
function toggleSbSearch(force){
  if(sbCollapsed&&force!==false){sbCollapsed=false;applyLayoutPrefs();}
  const leavingSpecial=sbMode!=='threads'&&force!==false;
  if(leavingSpecial)ensureThreadsMode(true);
  sbSearchOpen=typeof force==='boolean'?force:(leavingSpecial?true:!sbSearchOpen);
  if(!sbSearchOpen){
    const qEl=document.getElementById('q');
    if(qEl&&qEl.value){qEl.value='';searchQ='';searchHits=[];lastListSig='';}
  }
  if(typeof syncSidebarModeDom==='function')syncSidebarModeDom();
  else{
    document.getElementById('sidebar')?.classList.toggle('search-open',sbSearchOpen);
    document.getElementById('sb-search-btn')?.classList.toggle('active',sbSearchOpen);
  }
  if(sbMode==='threads')renderList();
  if(sbSearchOpen){
    setTimeout(()=>{
      document.getElementById('q')?.focus();
      const row=document.getElementById('sb-thr-filters');
      if(row&&window.TwigMotion)TwigMotion.syncSegThumb(row);
    },45);
  }
}
function closeMobilePanels(){
  document.getElementById('sidebar').classList.add('mob-shut');
  document.getElementById('insp').classList.remove('mob-open');
  if(innerWidth<=1080){
    diffOpen=false;scOpen=false;artOpen=false;termOpen=false;
    document.getElementById('diff-dock')?.classList.remove('open');
    document.getElementById('sidechat')?.classList.remove('open');
    document.getElementById('art-dock')?.classList.remove('open');
    document.getElementById('term-dock')?.classList.remove('open');
    document.getElementById('diff-toggle-btn')?.classList.remove('on');
    document.getElementById('sc-btn')?.classList.remove('on');
    document.getElementById('art-btn')?.classList.remove('on');
    document.getElementById('term-btn')?.classList.remove('on');
  }
  document.getElementById('mob-mask').classList.remove('show');
}
function closeSideDocks(except){
  if(except!=='diff'){diffOpen=false;document.getElementById('diff-dock')?.classList.remove('open');document.getElementById('diff-toggle-btn')?.classList.remove('on');}
  if(except!=='sc'){scOpen=false;document.getElementById('sidechat')?.classList.remove('open');document.getElementById('sc-btn')?.classList.remove('on');}
  if(except!=='art'){artOpen=false;document.getElementById('art-dock')?.classList.remove('open');document.getElementById('art-btn')?.classList.remove('on');}
  if(except!=='term'){termOpen=false;document.getElementById('term-dock')?.classList.remove('open');document.getElementById('term-btn')?.classList.remove('on');}
}
function toggleInspector(){
  const el=document.getElementById('insp'),b=document.getElementById('insp-btn');
  if(innerWidth<=1080){
    const open=el.classList.toggle('mob-open');
    b.classList.toggle('on',open);
    document.getElementById('mob-mask').classList.toggle('show',open);
    if(open)ensureOrbLoop();
    return;
  }
  if((diffOpen||scOpen||artOpen||termOpen)&&innerWidth<1640){
    closeSideDocks('');
    el.classList.remove('shut');b.classList.add('on');
    inspOpenPref=true;localStorage.setItem('twig_right_card','1');
    ensureOrbLoop();
    return;
  }
  const shut=el.classList.toggle('shut');
  b.classList.toggle('on',!shut);
  inspOpenPref=!shut;
  localStorage.setItem('twig_right_card',inspOpenPref?'1':'0');
  if(!shut)ensureOrbLoop();
}
function syncMobMask(){
  if(innerWidth>1080){document.getElementById('mob-mask')?.classList.remove('show');return;}
  const sbOpen=innerWidth<=760&&!document.getElementById('sidebar')?.classList.contains('mob-shut');
  const inspOpen=document.getElementById('insp')?.classList.contains('mob-open');
  const anyDock=diffOpen||scOpen||artOpen||termOpen;
  document.getElementById('mob-mask')?.classList.toggle('show',!!(sbOpen||inspOpen||anyDock));
}
function toggleDiffPanel(forceOpen){
  const dock=document.getElementById('diff-dock'),b=document.getElementById('diff-toggle-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  diffOpen=typeof forceOpen==='boolean'?forceOpen:!diffOpen;
  if(diffOpen)closeSideDocks('diff');
  dock.classList.toggle('open',diffOpen);
  b.classList.toggle('on',diffOpen);
  if(diffOpen){
    if(window.TwigMotion)TwigMotion.animateDock(dock);
    if(innerWidth<1640&&innerWidth>1080){insp.classList.add('shut');ib.classList.remove('on');}
    if(innerWidth<=1080){insp.classList.remove('mob-open');ib.classList.remove('on');}
    lastDiffSig='';renderDiffDock();
  }else if((inspPinned||inspOpenPref)&&innerWidth>1080&&insp.classList.contains('shut')){
    insp.classList.remove('shut');ib.classList.add('on');
  }
  syncMobMask();syncArtPill();
}
function toggleSideChat(prefill){
  const sc=document.getElementById('sidechat'),b=document.getElementById('sc-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  scOpen=prefill?true:!scOpen;
  if(scOpen)closeSideDocks('sc');
  sc.classList.toggle('open',scOpen);
  b.classList.toggle('on',scOpen);
  if(scOpen){
    if(typeof renderSideChat==='function')renderSideChat();
    if(window.TwigMotion)TwigMotion.animateDock(sc);
    if(innerWidth<1640&&innerWidth>1080){insp.classList.add('shut');ib.classList.remove('on');}
    if(innerWidth<=1080){insp.classList.remove('mob-open');ib.classList.remove('on');}
    const inp=document.getElementById('sc-in');
    if(typeof prefill==='string'&&prefill){inp.value=prefill;if(typeof autoSizeSideInput==='function')autoSizeSideInput(inp);}
    setTimeout(()=>inp.focus(),40);
  }else if((inspPinned||inspOpenPref)&&innerWidth>1080&&insp.classList.contains('shut')){
    insp.classList.remove('shut');ib.classList.add('on');
  }
  syncMobMask();syncArtPill();
}
function toggleArtDock(forceOpen,triggerEl){
  const dock=document.getElementById('art-dock'),b=document.getElementById('art-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  artOpen=typeof forceOpen==='boolean'?forceOpen:!artOpen;
  if(artOpen)closeSideDocks('art');
  dock.classList.toggle('open',artOpen);
  b.classList.toggle('on',artOpen);
  if(artOpen){
    if(window.TwigMotion){
      if(triggerEl)TwigMotion.animateDockOrigin(dock,triggerEl);
      else TwigMotion.animateDock(dock);
    }
    if(innerWidth<1640&&innerWidth>1080){insp.classList.add('shut');ib.classList.remove('on');}
    if(innerWidth<=1080){insp.classList.remove('mob-open');ib.classList.remove('on');}
    if(!curArt){artTab='library';loadArtifactLibrary();}
    renderArtDock();
  }else if((inspPinned||inspOpenPref)&&innerWidth>1080&&insp.classList.contains('shut')){
    insp.classList.remove('shut');ib.classList.add('on');
  }
  syncMobMask();syncArtPill();
}
let termWide=false;
function toggleTerminal(forceOpen){
  const dock=document.getElementById('term-dock'),b=document.getElementById('term-btn'),insp=document.getElementById('insp'),ib=document.getElementById('insp-btn');
  termOpen=typeof forceOpen==='boolean'?forceOpen:!termOpen;
  if(termOpen)closeSideDocks('term');
  dock?.classList.toggle('open',termOpen);
  b?.classList.toggle('on',termOpen);
  if(termOpen){
    if(window.TwigMotion)TwigMotion.animateDock(dock);
    if(innerWidth<1640&&innerWidth>1080){insp?.classList.add('shut');ib?.classList.remove('on');}
    if(innerWidth<=1080){insp?.classList.remove('mob-open');ib?.classList.remove('on');}
    loadTerminalState();
    setTimeout(()=>document.getElementById('td-in')?.focus(),40);
  }else if((inspPinned||inspOpenPref)&&innerWidth>1080&&insp?.classList.contains('shut')){
    insp.classList.remove('shut');ib?.classList.add('on');
  }
  syncMobMask();
}
function toggleTermWide(){
  termWide=!termWide;
  const dock=document.getElementById('term-dock');
  if(dock){
    if(termWide){
      dock.dataset.preZoomW=dock.style.width||'';
      dock.style.width='';
      dock.classList.add('wide');
    }else{
      dock.classList.remove('wide');
      if(dock.dataset.preZoomW)dock.style.width=dock.dataset.preZoomW;
    }
  }
  document.getElementById('tdk-wide-btn')?.classList.toggle('active',termWide);
}
let uiFontScale=(()=>{try{const v=parseFloat(localStorage.getItem('twig_font_scale')||'1');return Number.isFinite(v)?Math.max(.85,Math.min(1.3,v)):1;}catch(_){return 1;}})();
function applyUiFontScale(){
  document.documentElement.style.setProperty('--ui-font-scale',String(uiFontScale.toFixed(2)));
}
function adjustUiFontScale(delta){
  uiFontScale=delta===0?1:Math.max(.85,Math.min(1.3,Math.round((uiFontScale+delta)*20)/20));
  applyUiFontScale();
  try{localStorage.setItem('twig_font_scale',String(uiFontScale));}catch(_){}
  toast(`Content font size ${Math.round(uiFontScale*100)}%`);
}
applyUiFontScale();
function initDockResizers(){
  const limits={
    sidechat:[280,680],
    'diff-dock':[340,1040],
    'art-dock':[340,1080],
    'term-dock':[320,1040],
    insp:[250,480]
  };
  document.querySelectorAll('.dock-resizer[data-dock]').forEach(handle=>{
    const id=handle.dataset.dock;
    const dock=document.getElementById(id);
    if(!dock)return;
    const [minW,maxAbs]=limits[id]||[300,980];
    try{
      const saved=parseInt(localStorage.getItem('twig_dock_w_'+id)||'',10);
      if(Number.isFinite(saved)&&saved>=minW&&saved<=maxAbs)dock.style.width=saved+'px';
    }catch(_){}
    const clearWideState=()=>{
      dock.classList.remove('wide');
      if(id==='term-dock'){termWide=false;document.getElementById('tdk-wide-btn')?.classList.remove('active');}
      if(id==='art-dock'){artWide=false;document.getElementById('av-wide')?.classList.remove('active');}
    };
    handle.addEventListener('dblclick',e=>{
      e.preventDefault();
      dock.style.width='';
      clearWideState();
      try{localStorage.removeItem('twig_dock_w_'+id);}catch(_){}
      toast('Reset panel width');
    });
    handle.addEventListener('pointerdown',e=>{
      if(e.button!==0||innerWidth<=1080)return;
      e.preventDefault();
      const startX=e.clientX;
      const startW=dock.getBoundingClientRect().width;
      handle.classList.add('dragging');
      document.body.classList.add('dock-resizing');
      clearWideState();
      handle.setPointerCapture?.(e.pointerId);
      const onMove=ev=>{
        const splitW=document.querySelector('.body-split')?.getBoundingClientRect().width||window.innerWidth;
        const inspEl=document.getElementById('insp');
        const otherW=(id!=='insp'&&inspEl&&!inspEl.classList.contains('shut'))?inspEl.getBoundingClientRect().width:0;
        const maxW=Math.max(minW,Math.min(Math.floor(splitW-332-otherW),Math.floor(window.innerWidth*0.74),maxAbs));
        const next=Math.max(minW,Math.min(maxW,Math.round(startW+(startX-ev.clientX))));
        dock.style.width=next+'px';
      };
      const onUp=ev=>{
        handle.classList.remove('dragging');
        document.body.classList.remove('dock-resizing');
        handle.releasePointerCapture?.(ev.pointerId);
        window.removeEventListener('pointermove',onMove);
        window.removeEventListener('pointerup',onUp);
        window.removeEventListener('pointercancel',onUp);
        const finalW=Math.round(dock.getBoundingClientRect().width);
        try{localStorage.setItem('twig_dock_w_'+id,String(finalW));}catch(_){}
      };
      window.addEventListener('pointermove',onMove);
      window.addEventListener('pointerup',onUp);
      window.addEventListener('pointercancel',onUp);
    });
  });
  const sbHandle=document.getElementById('sb-resizer'),sb=document.getElementById('sidebar');
  if(sbHandle&&sb){
    const maxSbW=()=>Math.max(196,Math.min(460,Math.floor(window.innerWidth*0.40),window.innerWidth-440));
    sbHandle.addEventListener('dblclick',e=>{
      e.preventDefault();
      sbCollapsed=false;sbWidth=256;
      applyLayoutPrefs();
      toast('Reset sidebar width');
    });
    sbHandle.addEventListener('pointerdown',e=>{
      if(e.button!==0||innerWidth<=760)return;
      e.preventDefault();
      const startX=e.clientX;
      const startW=sbCollapsed?56:(sb.getBoundingClientRect().width||sbWidth||256);
      sbHandle.classList.add('dragging');
      document.body.classList.add('dock-resizing');
      sbHandle.setPointerCapture?.(e.pointerId);
      const onMove=ev=>{
        const raw=startW+(ev.clientX-startX);
        const mx=maxSbW();
        if(!sbCollapsed&&raw<132){
          sbCollapsed=true;
          sb.classList.add('rail');
        }else if(sbCollapsed&&raw>=148){
          sbCollapsed=false;
          sb.classList.remove('rail');
          sbWidth=Math.max(176,Math.min(mx,Math.round(raw)));
          document.documentElement.style.setProperty('--sb-w',`${sbWidth}px`);
        }else if(!sbCollapsed){
          sbWidth=Math.max(176,Math.min(mx,Math.round(raw)));
          document.documentElement.style.setProperty('--sb-w',`${sbWidth}px`);
        }
      };
      const onUp=ev=>{
        sbHandle.classList.remove('dragging');
        document.body.classList.remove('dock-resizing');
        sbHandle.releasePointerCapture?.(ev.pointerId);
        window.removeEventListener('pointermove',onMove);
        window.removeEventListener('pointerup',onUp);
        window.removeEventListener('pointercancel',onUp);
        applyLayoutPrefs();
      };
      window.addEventListener('pointermove',onMove);
      window.addEventListener('pointerup',onUp);
      window.addEventListener('pointercancel',onUp);
    });
    window.addEventListener('resize',()=>{
      if(innerWidth>760&&!sbCollapsed){
        const clamped=Math.max(176,Math.min(maxSbW(),sbWidth));
        document.documentElement.style.setProperty('--sb-w',`${clamped}px`);
      }
    });
  }
}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',initDockResizers);
else initDockResizers();
function setDiffMode(m){
  diffMode=m;lastDiffSig='';
  document.getElementById('dm-uni').classList.toggle('active',m==='unified');
  document.getElementById('dm-spl').classList.toggle('active',m==='split');
  renderDiffDock();
}

/* Popovers & Pickers */
let activePopBtn=null;
function closeAllPops(restoreFocus=false){
  document.querySelectorAll('.pop.open').forEach(p=>p.classList.remove('open'));
  const prev=activePopBtn;
  if(activePopBtn){activePopBtn.classList.remove('open');activePopBtn=null;}
  document.querySelectorAll('.pill-trig.open,.proj-sel-btn.open,.ctx-ring-btn.open,.top-pill.open,.crumb-proj-btn.open,.crumb-thr-btn.open').forEach(b=>b.classList.remove('open'));
  if(restoreFocus&&prev&&typeof prev.focus==='function')prev.focus();
}
function openPop(id,btn,keepOpen=false){
  const el=document.getElementById(id),prevBtn=activePopBtn;
  const trig=btn||(keepOpen?prevBtn:null);
  const was=!!(el&&el.classList.contains('open')&&(trig===prevBtn||(trig&&trig.classList.contains('open'))));
  closeAllPops(false);if(!el||(was&&!keepOpen))return;
  if(id==='model-pop'&&!keepOpen)renderModelPop(true);
  el.classList.add('open');
  if(trig){trig.classList.add('open');activePopBtn=trig;}
  if(!trig)return;
  const r=trig.getBoundingClientRect(),pw=Math.max(220,el.offsetWidth||220);
  const vw=Math.max(260,Math.min(innerWidth,document.documentElement?.clientWidth||innerWidth,window.visualViewport?.width||innerWidth));
  const vh=Math.max(220,Math.min(innerHeight,document.documentElement?.clientHeight||innerHeight,window.visualViewport?.height||innerHeight));
  const alignLeft=r.left<380;
  const left=Math.max(8,Math.min(vw-pw-8,alignLeft?r.left:r.right-pw));
  const openAbove=r.top>vh*0.45;
  const maxCap=Math.min(620,Math.round(vh*0.78));
  const origX=Math.max(12,Math.min(pw-12,Math.round((r.left+r.width/2)-left)));
  el.dataset.popDir=openAbove?'up':'down';
  el.style.transformOrigin=`${origX}px ${openAbove?'100%':'0%'}`;
  if(openAbove){
    el.style.bottom=Math.max(8,innerHeight-r.top+6)+'px';
    el.style.top='auto';
    el.style.maxHeight=Math.max(120,Math.min(maxCap,r.top-14))+'px';
  }else{
    el.style.top=Math.max(8,r.bottom+6)+'px';
    el.style.bottom='auto';
    el.style.maxHeight=Math.max(120,Math.min(maxCap,vh-r.bottom-14))+'px';
  }
  el.style.left=left+'px';
  if(window.TwigMotion)TwigMotion.animatePopover(el);
  if(id==='model-pop'&&!keepOpen&&innerWidth>760)setTimeout(()=>document.getElementById('model-q-in')?.focus(),20);
}
window.addEventListener('resize',()=>{closeAllPops();syncMobMask();});
window.addEventListener('blur',()=>{closeAllPops();});
document.addEventListener('click',e=>{
  const path=typeof e.composedPath==='function'?e.composedPath():[];
  const inPop=path.length?path.some(n=>n&&n.classList&&n.classList.contains('pop')):!!(e.target&&e.target.closest&&e.target.closest('.pop'));
  const inTrig=!!(activePopBtn&&(path.length?path.includes(activePopBtn):(activePopBtn.contains&&activePopBtn.contains(e.target))));
  if(!inPop&&!inTrig)closeAllPops();
  const inAc=path.length?path.some(n=>n&&(n.id==='inp'||(n.classList&&n.classList.contains('ac-menu')))):(!!(e.target&&e.target.closest&&e.target.closest('.ac-menu'))||(e.target&&e.target.id==='inp'));
  if(!inAc)closeAc();
});
function renderThrSwitchPop(rebuildInput=true){
  const box=document.getElementById('thr-pop');if(!box)return;
  const q=(thrPopQ||'').trim().toLowerCase();
  const list=(sessions||[]).filter(s=>!q||`${s.label} ${s.branch||''} ${s.sid}`.toLowerCase().includes(q)).slice(0,28);
  const rows=list.length?list.map(s=>{
    const on=s.sid===curSid&&sbMode!=='auto';
    const isWait=s.status==='approval'||s.status==='awaiting_parent';
    const dot=s.status==='running'?'<span class="t-dot run"></span>':isWait?'<span class="t-dot wait"></span>':unreadSids.has(s.sid)?'<span class="t-dot unread"></span>':'';
    const hasDiff=!!(s.diff_add||s.diff_del);
    const right=isWait?'<span style="color:var(--warn);font:500 11px/1 var(--font-mono)">Input</span>':s.status==='running'?'<span class="shimmer" style="font:500 11px/1 var(--font-mono)">Live</span>':hasDiff?`<span style="font:500 10.5px/1 var(--font-mono)"><span class="c-add">+${s.diff_add||0}</span> <span class="c-del">-${s.diff_del||0}</span></span>`:`<span style="font:11px/1 var(--font-mono);color:var(--fg-muted)">${esc(shortAge(s.age))}</span>`;
    return `<button class="pop-opt ${on?'sel':''}" data-sid="${esc(s.sid)}" onclick="closeAllPops();openSid(this.dataset.sid)">
      <span style="display:inline-flex;align-items:center;gap:7px;min-width:0;flex:1">${dot}<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(s.label)}</span></span>
      ${right}
    </button>`;
  }).join(''):'<div style="padding:10px 9px;font-size:12px;color:var(--fg-muted)">No matching threads</div>';
  if(!rebuildInput){
    const slot=document.getElementById('thr-pop-rows');
    if(slot){slot.innerHTML=rows;return;}
  }
  box.innerHTML=`
    <div class="thr-pop-search">
      <span class="ico sm" style="color:var(--fg-muted)"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg></span>
      <input id="thr-pop-in" placeholder="Jump to thread…" value="${esc(thrPopQ)}" oninput="thrPopQ=this.value;renderThrSwitchPop(false)">
    </div>
    <div style="display:flex;gap:4px;padding:2px 2px 4px;flex-wrap:wrap">
      <button class="f-pill" onclick="closeAllPops();newThread(false)">+ New</button>
      <button class="f-pill" onclick="closeAllPops();newThread(true)">+ Worktree</button>
      ${curSid?`<button class="f-pill" onclick="closeAllPops();renameCurrent()">Rename</button><button class="f-pill" onclick="closeAllPops();forkCurrent()">Fork</button>`:''}
      <button class="f-pill ${sbMode==='auto'?'active':''}" onclick="closeAllPops();setSbMode(sbMode==='auto'?'threads':'auto')">Routines</button>
    </div>
    <div class="pop-sep"></div>
    <div id="thr-pop-rows" style="display:flex;flex-direction:column;gap:1px;max-height:320px;overflow-y:auto">${rows}</div>`;
}
function openThrSwitchPop(btn){
  if(btn&&btn.querySelector('input'))return;
  thrPopQ='';renderThrSwitchPop(true);openPop('thr-pop',btn);
  setTimeout(()=>document.getElementById('thr-pop-in')?.focus(),20);
}

async function loadProjects(){
  const d=await api('/api/projects');
  if(Array.isArray(d.projects))projects=d.projects;
  syncProjBar();renderProjPop();
}
function syncProjBar(){
  const active=defaultWt||curWt||'';
  const found=projects.find(p=>p.path===active);
  const nm=found?found.name:(active?baseName(active):'Project');
  const br=(found&&found.branch)||defaultBranch||'main';
  document.getElementById('sb-proj-ico').innerHTML=`<span class="ico"><svg viewBox="0 0 24 24">${SVG_PATHS.folder}</svg></span>`;
  document.getElementById('sb-proj-name').textContent=allRepos?'All projects':nm;
  document.getElementById('sb-proj-br').textContent=allRepos?`${projects.length||1} repos`:br;
}
function renderProjPop(){
  const box=document.getElementById('proj-pop');if(!box)return;
  const active=defaultWt||curWt||'';
  const list=projects.length?projects:(active?[{name:baseName(active),path:active,branch:defaultBranch||'main',is_default:true}]:[]);
  box.innerHTML=`<div class="pop-lbl">Project Repositories (Workshops)</div>`+
    (list.length?list.map(p=>{
      const on=!allRepos&&p.path===active&&sbMode==='threads';
      const rmBtn=(p.is_saved&&!p.is_default)?`<span role="button" tabindex="0" class="icon-btn sm" style="width:18px;height:18px;opacity:.55" data-p="${esc(p.path)}" title="Remove from saved projects" onclick="event.stopPropagation();removeSavedProject(this.dataset.p)">×</span>`:'';
      return `<button class="pop-opt ${on?'sel':''}" data-p="${esc(p.path)}" onclick="switchProject(this.dataset.p)">
        <span style="display:inline-flex;align-items:center;gap:7px;min-width:0">${projFav(p.name)}<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(p.name)}</span>${p.has_agents_md?'<span class="draft-pill">AGENTS</span>':''}</span>
        <span style="display:inline-flex;align-items:center;gap:5px;font:11px/1 ui-monospace,monospace;color:var(--fg-muted)"><span>${on?'✓':esc(p.branch||'')}</span>${rmBtn}</span>
      </button>`;
    }).join(''):'<div style="padding:8px 9px;font-size:12px;color:var(--fg-muted)">Loading repositories…</div>')+
    `<div class="pop-sep"></div>
     <button class="pop-opt ${allRepos?'sel':''}" onclick="closeAllPops();if(!allRepos)toggleAllRepos()"><span style="display:inline-flex;align-items:center;gap:7px">${svgIco('globe')}<span>Show threads across all projects</span></span><span>${allRepos?'✓':''}</span></button>
     <button class="pop-opt" onclick="closeAllPops();setSbMode('bots')"><span style="display:inline-flex;align-items:center;gap:7px">${svgIco('bot')}<span>Specialist Bots Desk (~/.config/twig/bots)</span></span><span>→</span></button>
     <button class="pop-opt" style="color:var(--accent)" onclick="closeAllPops();addLocalProject()"><span>+ Add local Git project…</span><span></span></button>`;
}
function openProjPop(btn){
  renderProjPop();
  openPop('proj-pop',btn);
  loadProjects().then(()=>{
    const pop=document.getElementById('proj-pop');
    if(pop&&pop.classList.contains('open')&&activePopBtn===btn)openPop('proj-pop',btn,true);
  });
}
async function removeSavedProject(path){
  if(!path)return;
  const r=await api('/api/projects',{method:'POST',body:JSON.stringify({action:'remove',path})});
  if(r.error)return toast(r.error);
  toast('Removed project from list');
  await loadProjects();
}
async function switchProject(path){
  closeAllPops();
  if(!path)return;
  saveCurDraft();
  if(sbMode!=='threads')ensureThreadsMode();
  allRepos=false;curBotName='';curBotDetail=null;
  const sb=document.getElementById('scope-btn');
  if(sb){sb.textContent='Repo';sb.classList.remove('active');}
  defaultWt=path;curWt=path;curSid='';filesWt='';draftNew=false;
  syncProjBar();
  await Promise.all([loadMeta(path,true),loadProjects(),loadList()]);
  loadMeta(path,false);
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
const CLI_SUBMODEL_PRESETS={
  'cli:codex':['','gpt-5.3-codex','gpt-5.2-codex','o3','o4-mini'],
  'cli:claude':['','opus','sonnet','haiku'],
  'cli:agy':['','gemini-4-neon','gemini-4-carbon','gemini-4-hydrogen','gemini-4-argon','gemini-pro-orchestrator-neon','claude-opus-5-5','claude-sonnet-4-6','gemini-3.8-flash'],
  'cli:gemini':['','gemini-2.5-pro','gemini-2.5-flash']
};
const CLI_SUBMODEL_LABELS={
  'gemini-4-neon':'Neon',
  'gemini-4-carbon':'Carbon',
  'gemini-4-hydrogen':'Hydrogen',
  'gemini-4-argon':'Argon',
  'gemini-pro-orchestrator-neon':'Orchestrator (Neon)',
  'gemini-pro-orchestrator':'Orchestrator',
  'claude-opus-5-5':'Opus 5.5',
  'claude-sonnet-5-5':'Sonnet 5.5',
  'claude-sonnet-4-6':'Sonnet 4.6',
  'claude-opus-4-6':'Opus 4.6',
  'gemini-3.8-flash':'3.8 Flash'
};
function cliSubLabel(sub){
  if(!sub)return 'Default';
  return CLI_SUBMODEL_LABELS[sub]||sub;
}
function cliBaseEngine(id){
  const s=String(id||'').trim();
  if(!s.startsWith('cli:'))return '';
  const parts=s.split(':');
  return parts.length>=2?`cli:${parts[1]}`:s;
}
function cliSubmodelOf(id){
  const s=String(id||'').trim();
  if(!s.startsWith('cli:'))return '';
  const idx=s.indexOf(':',4);
  return idx>=0?s.slice(idx+1).trim():'';
}
function cliLevelsFor(baseId,sub){
  if(baseId==='cli:agy'){
    const low=String(sub||'').toLowerCase();
    if(low.includes('neon')||low.includes('hydrogen'))return ['medium','high','xhigh'];
    if(low.includes('carbon'))return ['medium','high'];
    if(low.includes('argon'))return ['low','medium','high'];
    return ['low','medium','high','xhigh','max'];
  }
  if(baseId==='cli:claude')return ['low','medium','high','max'];
  if(baseId==='cli:codex')return ['low','medium','high','xhigh'];
  if(baseId==='cli:gemini')return [];
  return ['low','medium','high'];
}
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
  if(raw.startsWith('cli:')){
    const base=cliBaseEngine(raw),sub=cliSubmodelOf(raw);
    const baseCat=modelCatalog.find(m=>m&&m.id===base);
    const lvls=sub?cliLevelsFor(base,sub):(Array.isArray(baseCat?.reasoning_levels)?baseCat.reasoning_levels:cliLevelsFor(base,''));
    const eng=base.slice(4);
    const disp=sub?`${eng}:${cliSubLabel(sub)}`:raw;
    return{id:raw,base_cli:base,submodel:sub,provider:'cli',display_name:disp,context_window:200000,max_output_tokens:32000,reasoning_levels:lvls};
  }
  const found=modelCatalog.find(m=>m&&m.id===raw);
  if(found)return found;
  const slash=raw.indexOf('/');
  const prov=slash>0?raw.slice(0,slash):'gateway';
  const disp=slash>0?raw.slice(slash+1):raw;
  return{id:raw,provider:prov,display_name:disp,context_window:200000,max_output_tokens:32000,reasoning_levels:EFF_ORDER};
}
function adaptEffortForModel(eff,meta){
  if(!eff)return '';
  const hasExplicit=Array.isArray(meta?.reasoning_levels);
  const lvls=hasExplicit?meta.reasoning_levels.filter(x=>EFF_ORDER.includes(x)):EFF_ORDER;
  if(!lvls.length)return '';
  if(lvls.includes(eff))return eff;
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
  const hasLvls=!Array.isArray(meta.reasoning_levels)||meta.reasoning_levels.length>0;
  const effUsed=hasLvls?adaptEffortForModel(selEffort,meta):'';
  const effLbl=EFF_NAMES[effUsed]||(effUsed?effUsed[0].toUpperCase()+effUsed.slice(1):'');
  document.getElementById('model-lbl').textContent=`${meta.display_name}${effLbl?' '+effLbl:''}`;
  const supEl=document.getElementById('eff-sup-lbl');
  if(supEl){
    supEl.textContent=!hasLvls?'Managed by CLI':(meta.provider==='cli'?`${meta.base_cli||meta.display_name} CLI`:`${fmtProviderName(meta.provider)} (${fmtCtxWin(meta.context_window)})`);
  }
  const modeNames={auto:'Auto',minimal:'Minimal',adaptive:'Adaptive',review:'Review',plan:'Plan'};
  const modeIcos={auto:svgIco('bolt'),minimal:svgIco('term'),adaptive:svgIco('spark'),review:svgIco('shield'),plan:svgIco('eye')};
  const rl=document.getElementById('role-lbl');
  if(rl)rl.innerHTML=`<span style="display:inline-flex;align-items:center;gap:5px">${modeIcos[execMode]||modeIcos.auto}<span>${modeNames[execMode]||'Auto'}</span></span>`;
  ['auto','minimal','adaptive','review','plan'].forEach(k=>{
    const el=document.getElementById('ro-'+k);
    if(el){el.classList.toggle('sel',execMode===k);el.lastElementChild.textContent=execMode===k?'✓':'';}
  });
  const supLvls=Array.isArray(meta.reasoning_levels)?meta.reasoning_levels.filter(x=>EFF_ORDER.includes(x)):EFF_ORDER;
  const effSeg=document.getElementById('eff-seg');
  if(effSeg)effSeg.style.opacity=hasLvls?'1':'.45';
  document.querySelectorAll('#eff-seg button').forEach(b=>{
    const be=b.dataset.e||'';
    const unsup=!hasLvls?!!be:!!(be&&supLvls.length&&!supLvls.includes(be));
    b.disabled=!hasLvls&&!!be;
    b.classList.toggle('sel',be===(effUsed||''));
    b.classList.toggle('unsup',unsup);
    if(!hasLvls&&be){
      b.title=`${meta.display_name} manages reasoning natively`;
    }else if(unsup){
      const mapped=adaptEffortForModel(be,meta);
      b.title=`${EFF_NAMES[be]||be} maps to ${EFF_NAMES[mapped]||mapped} on ${meta.display_name}`;
    }else{
      b.title='';
    }
  });
  document.getElementById('open-ed-lbl').textContent='Open in '+(ED_NAMES[editor]||'Editor');
  document.querySelectorAll('#ed-pop .pop-opt').forEach(b=>{const on=b.dataset.ed===editor;b.classList.toggle('sel',on);b.lastElementChild.textContent=on?'✓':'';});
}
function pickModel(id,keepOpen){
  selModel=String(id||'');
  try{if(selModel)localStorage.setItem('twig_model',selModel);else localStorage.removeItem('twig_model');}catch(_){}
  syncComposerPills();renderModelPop(false);
  if(typeof computeCtxMetrics==='function'&&typeof syncCtxRing==='function')syncCtxRing(computeCtxMetrics().usedPct);
  const stay=keepOpen!==undefined?keepOpen:selModel.startsWith('cli:');
  if(!stay)closeAllPops();
  else if(window.TwigMotion){const seg=document.getElementById('eff-seg');if(seg)TwigMotion.syncSegThumb(seg);}
}
function applyCliSubmodel(baseCli,sub){
  const clean=String(sub||'').trim();
  pickModel(clean?`${baseCli}:${clean}`:baseCli,true);
}
function renderModelPop(resetSearch=false){
  const box=document.getElementById('model-opts');
  if(!box)return;
  if(resetSearch){modelPopQ='';const qIn=document.getElementById('model-q-in');if(qIn)qIn.value='';}
  const q=String(modelPopQ||'').trim().toLowerCase();
  const defMeta=getModelMeta(activeModel);
  const defOn=selModel==='';
  let html=!q?`<button class="pop-opt ${defOn?'sel':''}" data-m="" onclick="pickModel('',false)"><span>Default (${esc(fmtProviderName(defMeta.provider))} / ${esc(defMeta.display_name)})</span><span style="color:var(--accent)">${defOn?'✓':''}</span></button>`:'';
  const groups=new Map();
  for(const id of models){
    const meta=getModelMeta(id);
    if(q&&!`${meta.id} ${meta.display_name} ${meta.provider}`.toLowerCase().includes(q))continue;
    const p=fmtProviderName(meta.provider);
    if(!groups.has(p))groups.set(p,[]);
    groups.get(p).push(meta);
  }
  const activeCliBase=cliBaseEngine(selModel||activeModel);
  const activeCliSub=(selModel||'').startsWith('cli:')?cliSubmodelOf(selModel):cliSubmodelOf(activeModel);
  for(const[prov,items]of groups){
    html+=`<div class="prov-grp-lbl">${esc(prov)}</div>`;
    for(const meta of items){
      const isCli=meta.provider==='cli';
      const baseId=isCli?(meta.base_cli||meta.id):meta.id;
      const on=isCli?(selModel&&(cliBaseEngine(selModel)===baseId)):(meta.id===selModel);
      const curSub=(on&&activeCliBase===baseId)?activeCliSub:'';
      const rightTag=isCli?(curSub?`:${curSub}`:'CLI'):fmtCtxWin(meta.context_window);
      html+=`<button class="pop-opt ${on?'sel':''}" data-m="${esc(baseId)}" onclick="pickModel(this.dataset.m,${isCli?'true':'false'})"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(meta.display_name)}</span><span style="display:inline-flex;align-items:center;gap:6px;font:10.5px/1 var(--font-mono);color:var(--fg-muted);flex-shrink:0"><span>${esc(rightTag)}</span><span style="color:var(--accent);min-width:10px">${on?'✓':''}</span></span></button>`;
      if(isCli&&on){
        const presets=CLI_SUBMODEL_PRESETS[baseId]||[''];
        const chips=presets.map(p=>{
          const pOn=p===curSub;
          const lbl=cliSubLabel(p);
          return `<button type="button" class="cli-sub-chip${pOn?' active':''}" data-b="${esc(baseId)}" data-s="${esc(p)}" title="${esc(p?`${baseId}:${p}`:`${baseId} (default)`)}" onclick="event.stopPropagation();applyCliSubmodel(this.dataset.b,this.dataset.s)">${esc(lbl)}</button>`;
        }).join('');
        html+=`<div class="cli-sub-box" onclick="event.stopPropagation()">
          <div class="cli-sub-chips">${chips}</div>
          <div class="cli-sub-row">
            <input class="cli-sub-in" value="${esc(curSub)}" data-b="${esc(baseId)}" placeholder="Custom ${esc(baseId.slice(4))} model id…" onkeydown="if(event.key==='Enter'){event.preventDefault();applyCliSubmodel(this.dataset.b,this.value);}">
            <button type="button" class="btn-xs" style="height:22px;padding:0 8px;font-size:11px" onclick="const inp=this.previousElementSibling;applyCliSubmodel(inp.dataset.b,inp.value)">Apply</button>
          </div>
        </div>`;
      }
    }
  }
  if(!html)html=`<div style="padding:10px 9px;font-size:12px;color:var(--fg-muted)">No matching models${q.includes(':')?` — press Enter to use <code>${esc(modelPopQ.trim())}</code>`:''}</div>`;
  box.innerHTML=html;
}
function pickEffort(e){
  const meta=getModelMeta(selModel||activeModel);
  selEffort=e?adaptEffortForModel(e,meta):'';
  try{
    localStorage.setItem('twig_effort',selEffort);
    localStorage.setItem('twig_effort_set','1');
  }catch(_){}
  syncComposerPills();
  if(window.TwigMotion){const seg=document.getElementById('eff-seg');if(seg)TwigMotion.syncSegThumb(seg);}
}
async function pickExecMode(mode,quiet=false){
  execMode=['auto','minimal','adaptive','review','plan'].includes(mode)?mode:'auto';
  selRole=execMode==='plan'?'plan':'code';
  try{localStorage.setItem('twig_exec_mode',execMode);}catch(_){}
  syncComposerPills();closeAllPops();
  if(!quiet){
    const lbl={auto:'Auto (surgical tools)',minimal:'Minimal (FreeHand single-bash + transcript.json)',adaptive:'Adaptive (frontier -> Minimal, mid-tier -> Surgical)',review:'Review Edits (gates file writes)',plan:'Plan Only (read-only)'}[execMode];
    toast('Mode: '+lbl);
    if(curSid&&detail&&!detail.running){
      await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:curSid,worktree:curWt,method:'mode.set',params:{plan:execMode==='plan',gate_edits:execMode==='review',minimal:execMode==='minimal',adaptive:execMode==='adaptive'}})});
    }
  }
}
function cycleExecMode(){
  const order=['auto','minimal','adaptive','plan','review'];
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
const SYM={'\\alpha':'α','\\beta':'β','\\gamma':'γ','\\delta':'δ','\\theta':'θ','\\lambda':'λ','\\mu':'μ','\\pi':'π','\\sigma':'σ','\\omega':'ω','\\Delta':'Δ','\\Sigma':'∑','\\sum':'∑','\\prod':'∏','\\int':'∫','\\infty':'∞','\\pm':'±','\\times':'×','\\cdot':'\u22c5','\\leq':'≤','\\le':'≤','\\geq':'≥','\\ge':'≥','\\neq':'≠','\\ne':'≠','\\approx':'≈','\\to':'→','\\rightarrow':'→','\\Rightarrow':'⇒','\\in':'∈','\\forall':'∀','\\exists':'∃','\\partial':'∂','\\nabla':'∇'};
function fmtTex(s,opts={}){
  if(window.TwigMath&&typeof window.TwigMath.renderMathML==='function'){
    const res=window.TwigMath.renderMathML(s,opts);
    return res.html;
  }
  let o=esc(s).replace(/\\frac\{([^{}]+)\}\{([^{}]+)\}/g,'($1)/($2)').replace(/\\sqrt\{([^{}]+)\}/g,'√($1)').replace(/\\text\{([^{}]+)\}/g,'$1');
  for(const[k,v]of Object.entries(SYM))o=o.split(k).join(v);
  return o.replace(/\^\{([^{}]+)\}/g,'<sup>$1</sup>').replace(/\^([0-9a-zA-Z])/g,'<sup>$1</sup>').replace(/_\{([^{}]+)\}/g,'<sub>$1</sub>').replace(/_([0-9a-zA-Z])/g,'<sub>$1</sub>');
}
function renderMathBlockHtml(raw,dialectHint,closed,slotKey){
  const candidate=closed?raw:balanceStreamingTex(raw);
  const dialect=(window.TwigMath&&window.TwigMath.detectMathDialect)?window.TwigMath.detectMathDialect(candidate,dialectHint):'tex';
  const html=candidate?fmtTex(candidate,{display:true,dialect}):'';
  if(closed&&html)rememberGoodVisual(slotKey,html);
  const shown=html||lastGoodVisualCache.get(slotKey)||'&nbsp;';
  const tag=dialect==='typst'?'Typst':'TeX';
  return `<div class="math-blk${closed?'':' stale-visual'}" data-math-src="${esc(raw)}"><div class="math-blk-inner">${shown}</div><span class="math-blk-tools"><span class="math-dialect-tag">${tag}</span><button class="meta-lnk" type="button" onclick="copyFormulaSource(this,event)" title="Copy formula source">Copy</button></span></div>`;
}
function midTruncPath(raw,maxLen=42){
  const s=String(raw||'');
  if(s.length<=maxLen)return s;
  const slash=s.lastIndexOf('/');
  if(slash>0&&s.length-slash<maxLen-6){
    const tail=s.slice(slash);
    const headBudget=Math.max(4,maxLen-tail.length-1);
    return s.slice(0,headBudget)+'\u2026'+tail;
  }
  const half=Math.floor((maxLen-1)/2);
  return s.slice(0,half)+'\u2026'+s.slice(s.length-(maxLen-1-half));
}
function fmtFileLink(label,rawUrl){
  const clean=rawUrl.replace(/^file:\/\//,'');const[p,frag]=clean.split('#');
  const ln=frag?frag.replace(/^[Ll]/,'').split('-')[0]:'';
  const shown=label.includes('/')?midTruncPath(label,40):label;
  return `<a class="file-chip" href="${esc(ideUri(p,ln))}" title="${esc(clean)}" data-p="${esc(p)}" data-l="${esc(ln)}" onclick="return openFileRef(this.dataset.p,this.dataset.l,event)" oncontextmenu="return openFileCtxMenu(event,this.dataset.p,this.dataset.l)">${esc(shown)}</a>`;
}
function fmtIn(s){
  const slots=[];
  const stash=html=>{slots.push(html);return `\x00C${slots.length-1}\x00`;};
  let o=s.replace(/`([^`\n]+)`/g,(_,c)=>{
    const m=c.match(/^([A-Za-z0-9_./-]+\.[a-z]{1,6})(?::(\d+)|#L(\d+))?$/);
    if(m&&(c.includes('/')||m[2]||m[3]||/^(rs|ts|tsx|js|py|go|md|toml|json|html|css)$/.test(c.split('.').pop()))){
      const base=(curWt||defaultWt||'').replace(/\/$/,'');const abs=m[1].startsWith('/')?m[1]:`${base}/${m[1]}`;
      const ln=m[2]||m[3]||'';
      return stash(`<a class="file-chip" href="${esc(ideUri(abs,ln))}" data-p="${esc(m[1])}" data-l="${esc(ln)}" onclick="return openFileRef(this.dataset.p,this.dataset.l,event)" oncontextmenu="return openFileCtxMenu(event,this.dataset.p,this.dataset.l)"><code>${esc(c)}</code></a>`);
    }
    return stash(`<code>${esc(c)}</code>`);
  });
  o=o.replace(/\[([^\]]+)\]\((file:\/\/[^\s)"']+)\)/g,(_,l,u)=>stash(fmtFileLink(l,u)));
  if(renderMathOn){
    o=o
      .replace(/\\\(([^\x00]+?)\\\)/g,(_,m)=>stash(`<span class="math-in" data-math-src="${esc(m)}" title="${esc(m)} (click to copy)" onclick="copyFormulaSource(this,event)">${fmtTex(m,{display:false})}</span>`))
      .replace(/(^|[^\\$])\$([^\s$\x00][^$\n\x00]*?[^\s$\x00]|[^\s$\x00])\$(?!\d)/g,(all,p,m)=>{
        if(/^[0-9.,]+(?:\s*\(|[-–—/]|$)/.test(m)||/^[0-9]+(?:\.[0-9]+)?\s*[kKmMbB]?\b/.test(m)&&!/[=^_\\+\-*<>]/.test(m))return all;
        if(/^[A-Z_][A-Z0-9_]*\/$/.test(m))return all;
        return `${p}${stash(`<span class="math-in" data-math-src="${esc(m)}" title="${esc(m)} (click to copy)" onclick="copyFormulaSource(this,event)">${fmtTex(m,{display:false})}</span>`)}`;
      });
  }
  o=esc(o)
    .replace(/\*\*(.+?)\*\*/g,'<strong>$1</strong>')
    .replace(/~~(.+?)~~/g,'<del>$1</del>')
    .replace(/(^|[\s(])\*([^*\n]+?)\*(?=[\s).,!?:;]|$)/g,'$1<em>$2</em>')
    .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)"']+)\)/g,(_,l,u)=>{
      let host='';try{host=new URL(u.replace(/&amp;/g,'&')).hostname.replace(/^www\./,'');}catch(_){}
      const isCite=/^\[?\d{1,3}\]?$/.test(l.trim());
      if(isCite){
        const num=l.trim().replace(/^\[|\]$/g,'');
        return `<a class="cite-pill" href="${u}" target="_blank" rel="noopener noreferrer" title="${host?`${esc(host)} — `:''}${u}"><span>${num}</span>${host?`<span class="cite-host">${esc(host)}</span>`:''}</a>`;
      }
      return `<a href="${u}" target="_blank" rel="noopener noreferrer"${host?` title="${esc(host)}"`:''}>${l}</a>`;
    });
  return o.replace(/\x00C(\d+)\x00/g,(_,i)=>slots[+i]);
}
function syncArtPill(){
  const btn=document.getElementById('art-btn'),lbl=document.getElementById('art-lbl');
  if(!btn)return;
  const pCnt=(detail&&Array.isArray(detail.artifacts))?detail.artifacts.length:0;
  const n=pCnt||artStore.length;
  btn.style.display='inline-flex';
  if(lbl)lbl.textContent=n>0?String(n):'';
}
function resetArtStore(){
  artStore=[];artMap.clear();lastGoodVisualCache.clear();curArt=null;curArtIdx=-1;activeArtFrame=null;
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
async function openPersistentArtifact(id,version,triggerEl){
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
  syncArtPill();toggleArtDock(true,triggerEl);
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
  const dock=document.getElementById('art-dock');
  if(dock){
    if(artWide){
      dock.dataset.preZoomW=dock.style.width||'';
      dock.style.width='';
      dock.classList.add('wide');
    }else{
      dock.classList.remove('wide');
      if(dock.dataset.preZoomW)dock.style.width=dock.dataset.preZoomW;
    }
  }
  document.getElementById('av-wide')?.classList.toggle('active',artWide);
}
function renderArtDock(){
  if(!artOpen)return;
  document.getElementById('av-prev').classList.toggle('active',artTab==='preview');
  document.getElementById('av-src').classList.toggle('active',artTab==='source');
  document.getElementById('av-lib')?.classList.toggle('active',artTab==='library');
  document.getElementById('av-port')?.classList.toggle('active',artTab==='port');
  const vpBtn=document.getElementById('av-vp'),vpLbl=document.getElementById('av-vp-lbl');
  if(vpLbl)vpLbl.textContent=artVp==='mobile'?'Mobile':'Desktop';
  vpBtn?.classList.toggle('active',artVp==='mobile');
  if(vpBtn)vpBtn.style.display=(artTab==='library'||artTab==='source')?'none':'inline-flex';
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
    const isLocalHost=location.hostname==='localhost'||location.hostname==='127.0.0.1'||location.hostname==='[::1]';
    const previewUrl=p?(isLocalHost?`http://localhost:${p}`:`/api/preview/${p}/`):'';
    const sandboxAttr=isLocalHost?'':' sandbox="allow-scripts allow-forms allow-popups"';
    document.getElementById('art-title').textContent=p?`Live Port :${p}`:'Live Port Preview';
    const pills=localPorts.map(pt=>`<button class="f-pill ${pt===p?'active':''}" onclick="activePort=${pt};renderArtDock()">:${pt}</button>`).join('');
    box.innerHTML=`<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:8px">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap">
        <div style="display:flex;align-items:center;gap:4px;flex-wrap:wrap">${pills||'<span style="font-size:12px;color:var(--fg-muted)">No local servers detected</span>'}</div>
        <div style="display:flex;align-items:center;gap:4px">
          <input class="stg-in" id="port-custom-in" type="number" min="1024" max="65535" placeholder="port" value="${p||''}" style="width:76px;height:24px;font-family:var(--font-mono)" onkeydown="if(event.key==='Enter'){activePort=+this.value||0;renderArtDock();}">
          <button class="btn-xs" onclick="activePort=+(document.getElementById('port-custom-in')?.value||0);renderArtDock()">Go</button>
          <button class="btn-xs" onclick="refreshLocalPorts()">↻ Scan</button>
          ${p?`<a class="btn-xs" href="${previewUrl}" target="_blank" rel="noopener noreferrer" style="text-decoration:none">↗</a>`:''}
        </div>
      </div>
      ${p?`<iframe class="art-iframe${artVp==='mobile'?' mob':''}" style="flex:1" src="${previewUrl}"${sandboxAttr}></iframe>`:`<div style="flex:1;display:flex;align-items:center;justify-content:center;color:var(--fg-muted);font-size:13px">Start a local dev server in Terminal or enter a localhost port above.</div>`}
    </div>`;
    return;
  }
  if(artTab==='library'){
    activeArtFrame=null;
    document.getElementById('art-title').textContent='Artifacts Library';
    const ico=k=>k==='plan'?svgIco('plan','var(--accent)'):k==='html'?svgIco('bolt','var(--accent)'):(k==='svg'||k==='mermaid')?svgIco('cube','var(--accent)'):svgIco('doc');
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
    if(m.table&&Array.isArray(m.table.headers)&&artTab==='preview'){
      const t=m.table;
      const th=t.headers.map(h=>`<th>${esc(h)}</th>`).join('');
      const trs=(t.rows||[]).map(r=>`<tr>${t.headers.map((_,ci)=>`<td>${esc(r[ci]??'')}</td>`).join('')}</tr>`).join('');
      box.innerHTML=`<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:8px">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;font-size:12px">
          <span style="font-family:ui-monospace,monospace;color:var(--fg)">${esc(m.path||'table')} <span style="color:var(--fg-muted)">(${t.total_rows||0} rows${t.truncated?' - showing first '+t.rows.length:''})</span></span>
          <a class="btn-xs" style="text-decoration:none" href="${esc(edHref)}">Open in ${esc(ED_NAMES[editor]||'IDE')} ↗</a>
        </div>
        <div class="csv-tbl-wrap"><table class="csv-tbl"><thead><tr>${th}</tr></thead><tbody>${trs}</tbody></table></div>
      </div>`;
      return;
    }
    box.innerHTML=`<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:8px">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;font-size:12px">
        <span style="font-family:ui-monospace,monospace;color:var(--fg)">${esc(m.path||'file')}${m.line?':'+m.line:''} <span style="color:var(--fg-muted)">(lines ${m.start_line||1}-${m.end_line||1} of ${m.total_lines||1})</span></span>
        <a class="btn-xs" style="text-decoration:none" href="${esc(edHref)}">Open in ${esc(ED_NAMES[editor]||'IDE')}${m.line?' :'+m.line:''} ↗</a>
      </div>
      <div class="code-box" style="width:100%;flex:1;margin:0;overflow:auto"><pre><code>${shCode(curArt.raw)}</code></pre></div>
    </div>`;
    return;
  }
  if(curArt.lang==='ghostdoc'&&curArt.ghostOpts){
    activeArtFrame=null;
    document.getElementById('art-title').textContent=curArt.ghostOpts.title||'Document Editor';
    box.innerHTML='<div id="wdoc-host" style="width:100%;height:100%"></div>';
    if(window.TwigDocEditor){
      window.TwigDocEditor.mountGhostDocEditor(document.getElementById('wdoc-host'),{
        ...curArt.ghostOpts,
        markdown:curArt.raw,
        onChange:md=>{curArt.raw=md;},
        onSave:async md=>{
          curArt.raw=md;
          if(curArt.ghostOpts.onSave)return await curArt.ghostOpts.onSave(md);
          return true;
        }
      });
    }
    return;
  }
  if(curArt.lang==='markdown'||curArt.lang==='plan'){
    activeArtFrame=null;
    const isPlan=curArt.lang==='plan'||(pArt&&pArt.request_feedback);
    const approved=pArt&&pArt.approved_version===pArt.version;
    if(curArt.editing&&window.TwigDocEditor){
      box.innerHTML='<div id="wdoc-host" style="width:100%;height:100%"></div>';
      window.TwigDocEditor.mountGhostDocEditor(document.getElementById('wdoc-host'),{
        title:pArt?`${pArt.title} (v${pArt.version})`:'Document',
        subtitle:'Ghost-Stop WYSIWYG - click any block to edit, Ctrl+S to save new version, Alt+C to comment',
        markdown:curArt.raw,
        saveLabel:pArt?`Save v${(pArt.version||1)+1}`:'Save',
        syncAgentLabel:isPlan?'Save & Sync Agent':'Send Edits',
        onChange:md=>{curArt.raw=md;},
        onSave:async md=>{
          curArt.raw=md;
          if(!pArt)return true;
          const r=await api('/api/artifacts',{method:'POST',body:JSON.stringify({action:'save',id:pArt.id,kind:pArt.kind||curArt.lang,title:pArt.title,content:md,label:'User WYSIWYG edit',request_feedback:!!pArt.request_feedback,sid:curSid||pArt.sid||'',worktree:curWt||defaultWt||'.'})});
          if(r.error){toast(r.error);return false;}
          const nextV=r.version||(pArt.version+1);
          pArt.version=nextV;pArt.content=md;
          document.getElementById('art-title').textContent=`${pArt.title} (v${nextV})`;
          toast(`Saved ${pArt.title} v${nextV}`);
          return true;
        },
        onSyncAgent:async(md,diff)=>{
          const summary=diff?`\n\`\`\`diff\n${diff}\n\`\`\``:'';
          const msg=pArt?`I edited artifact \`${pArt.title}\` (\`artifact:${pArt.id}\`). Follow my updated version.${summary}`:`Updated document:\n\n${md}`;
          if(detail&&detail.running){
            reviewNotes.push({loc:pArt?`artifact:${pArt.id}`:'document',note:diff||'Updated document in WYSIWYG editor'});
            renderAttachments();toast('Queued document edits in composer');
          }else{
            await sendPrompt(msg);
          }
        },
        onComment:(sel)=>{if(pArt)promptArtifactComment(pArt.id,pArt.version,sel.slice(0,80));},
        onClose:()=>{curArt.editing=false;renderArtDock();}
      });
      return;
    }
    const planBanner=`<div class="plan-approve-bar${approved?' approved':''}">
      <div class="plan-approve-copy">
        <span class="plan-approve-dot">${approved?'✓':'✦'}</span>
        <span>${pArt&&isPlan?(approved?`Approved v${pArt.version} — ready to execute`:'Review, edit inline, or comment before execution'):'Double-click any section to co-edit in Ghost-Stop WYSIWYG'}</span>
      </div>
      <div style="display:inline-flex;align-items:center;gap:6px">
        <button class="btn-xs" onclick="if(curArt){curArt.editing=true;renderArtDock();}">✎ Edit</button>
        ${(pArt&&isPlan&&!approved)?`<button class="plan-approve-btn" data-id="${esc(pArt.id)}" data-v="${pArt.version}" onclick="approvePlanArtifact(this.dataset.id,+this.dataset.v)">✓ Approve &amp; Proceed</button>`:''}
      </div>
    </div>`;
    let docHtml=fmtMd(curArt.raw);
    if(pArt){
      docHtml=docHtml.replace(/<h([234])>([\s\S]*?)<\/h\1>/g,(_,lv,inner)=>{
        const plain=inner.replace(/<[^>]+>/g,'').trim().slice(0,80);
        return `<h${lv}><span>${inner}</span><button class="meta-lnk" style="font-size:11px;font-weight:500" data-id="${esc(pArt.id)}" data-v="${pArt.version}" data-t="${esc(plain)}" onclick="promptArtifactComment(this.dataset.id,+this.dataset.v,this.dataset.t)">💬 Comment</button></h${lv}>`;
      });
    }
    box.innerHTML=`<div class="art-doc-view" ondblclick="if(curArt&&!event.target.closest('button,a')){curArt.editing=true;renderArtDock();}">${planBanner}${docHtml}</div>`;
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
  const rawDoc=(pArt&&pArt.injected_html)?pArt.injected_html:(curArt.raw||'');
  if(!/<html[\s>]/i.test(rawDoc)){
    fr.srcdoc=buildVisualThemeDoc(rawDoc,-1);
  }else{
    const cs=getComputedStyle(document.documentElement);
    const bg=cs.getPropertyValue('--card').trim()||'#22201d',fg=cs.getPropertyValue('--fg').trim()||'#ece9e2';
    const baseStyle=`<style>:where(html){background:${bg};color:${fg}}</style>`;
    fr.srcdoc=/<head[\s>]/i.test(rawDoc)?rawDoc.replace(/<head([^>]*)>/i,`<head$1>${baseStyle}`):baseStyle+rawDoc;
  }
  box.appendChild(fr);
  activeArtFrame=pArt?{frame:fr,id:pArt.id}:null;
}
function downloadArt(){
  if(!curArt)return toast('No active artifact');
  const ext=curArt.lang==='mermaid'?'svg':curArt.lang==='svg'?'svg':(curArt.lang==='markdown'||curArt.lang==='plan'||curArt.lang==='ghostdoc')?'md':'html';
  const body=curArt.lang==='mermaid'?(renderMermaidSvg(curArt.raw)||curArt.raw):curArt.raw;
  const mime=ext==='svg'?'image/svg+xml':ext==='md'?'text/markdown':'text/html';
  const name=curArt.pArt?`${curArt.pArt.id}-v${curArt.pArt.version||1}.${ext}`:`artifact.${ext}`;
  const blob=new Blob([body],{type:mime});
  const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download=name;a.click();
}

function buildVisualThemeDoc(rawHtml,vid){
  const cs=getComputedStyle(document.documentElement);
  const g=k=>cs.getPropertyValue(k).trim();
  const bg=g('--bg')||'#1a1917',fg=g('--fg')||'#ece9e2',card=g('--card')||'#22201d',muted=g('--hover')||'#2a2824',mfg=g('--fg-muted')||'#9c978d',bd=g('--border-hi')||'rgba(255,255,255,.14)',pri=g('--accent')||'#d97757',pfg=g('--accent-fg')||'#ffffff',ok=g('--ok')||'#22c55e',wn=g('--warn')||'#f59e0b',er=g('--err')||'#ef4444';
  const tokCss=`:root{--background:${bg};--foreground:${fg};--card:${card};--card-foreground:${fg};--muted:${muted};--muted-foreground:${mfg};--surface-subtle:${muted};--border:${bd};--primary:${pri};--primary-foreground:${pfg};--success:${ok};--warning:${wn};--error:${er};--info:#3b82f6;--chart-1:${pri};--chart-2:${ok};--chart-3:#38bdf8;--chart-4:${wn};--chart-5:#a855f7}html,body{margin:0;padding:0;background:transparent;color:var(--foreground);font:400 13.5px/1.55 system-ui,-apple-system,sans-serif}*{box-sizing:border-box}`;
  const resizeJs=`<script>(function(){var send=function(){var h=Math.max(document.documentElement.scrollHeight||0,document.body?document.body.scrollHeight:0);parent.postMessage({__twig_vis_h:h,vid:${JSON.stringify(vid)}},'*');};window.addEventListener('load',send);if(window.ResizeObserver&&document.documentElement)new ResizeObserver(send).observe(document.documentElement);setTimeout(send,80);})();<\/script>`;
  if(/<head[\s>]/i.test(rawHtml))return rawHtml.replace(/<head([^>]*)>/i,`<head$1><style>${tokCss}</style>`)+resizeJs;
  return`<!doctype html><html><head><meta charset="utf-8"><style>${tokCss}</style></head><body><div style="padding:4px 2px">${rawHtml}</div>${resizeJs}</body></html>`;
}
async function hydrateInlineVisuals(force=false){
  const cards=document.querySelectorAll('.inline-visual-card[data-vis-idx]');
  for(const card of cards){
    if(!force&&card.dataset.hydrated==='1')continue;
    card.dataset.hydrated='1';
    const idx=+card.dataset.visIdx,spec=inlineVisStore[idx];if(!spec)continue;
    const fr=card.querySelector('iframe');if(!fr)continue;
    let html=spec.raw||'';
    if(!html&&spec.artId){
      const d=await api('/api/artifacts?id='+encodeURIComponent(spec.artId));
      if(!d.error){html=d.injected_html||d.content||'';spec.raw=html;}
    }
    if(html)fr.srcdoc=buildVisualThemeDoc(html,idx);
  }
}

const lastGoodVisualCache=new Map();
function balanceStreamingTex(raw){
  let s=String(raw||'').replace(/\\[a-zA-Z]*$/,'').trim();
  let depth=0;
  for(let i=0;i<s.length;i++){
    if(s[i]==='\\'){i++;continue;}
    if(s[i]==='{')depth++;
    else if(s[i]==='}'&&depth>0)depth--;
  }
  if(depth>0)s+='}'.repeat(depth);
  return s;
}
function rememberGoodVisual(key,val){
  if(lastGoodVisualCache.size>96)lastGoodVisualCache.clear();
  lastGoodVisualCache.set(key,val);
}
function fmtMd(src){
  const lines=(src||'').replace(/\r\n/g,'\n').split('\n');
  let out='',i=0,visSeq=0;
  const sidPrefix=(typeof curSid==='string'&&curSid)?curSid:'draft';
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
    const fm=tr.match(/^(`{3,}|~{3,})(.*)$/);
    if(fm){
      const fch=fm[1][0],flen=fm[1].length;
      const lang=fm[2].trim().split(/\s+/)[0].toLowerCase();i++;let buf=[];
      const closeRe=new RegExp(`^${fch}{${flen},}\\s*$`);
      while(i<lines.length&&!closeRe.test(lines[i].trim())){buf.push(lines[i]);i++;}
      const closedFence=i<lines.length;
      i++;
      const raw=buf.join('\n');
      const slotKey=`${sidPrefix}:${lang}:${visSeq++}`;
      if(renderMathOn&&(lang==='math'||lang==='latex'||lang==='tex'||lang==='typst')){
        const dHint=lang==='typst'?'typst':(lang==='math'?'auto':'tex');
        out+=renderMathBlockHtml(raw,dHint,closedFence,slotKey);
      }else if(lang==='mermaid'){
        const aid=registerArt('mermaid',raw),svg=renderMermaidSvg(raw),uri=svg?svgDataUri(svg):'';
        if(uri)rememberGoodVisual(slotKey,uri);
        const effUri=uri||(!closedFence?lastGoodVisualCache.get(slotKey):'')||'';
        out+=effUri?`<div class="code-box"><div class="code-bar"><span>mermaid diagram${closedFence?'':' (streaming)'}</span><span style="display:inline-flex;gap:10px"><button class="meta-lnk" style="color:var(--accent)" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">▶ Preview</button><button class="meta-lnk" data-aid="${aid}" onclick="copyText(artStore[+this.dataset.aid].raw,'Copied mermaid',this)">Copy</button></span></div><div class="${uri?'':'stale-visual'}" style="padding:14px;background:var(--card);min-height:96px"><img src="${effUri}" alt="mermaid diagram" style="max-width:100%;height:auto;display:block;margin:0 auto"></div></div>`:(!closedFence?`<div class="code-box"><div class="code-bar"><span>mermaid diagram (streaming…)</span></div><div class="stale-visual" style="padding:18px;background:var(--card);min-height:96px;display:flex;align-items:center;justify-content:center;color:var(--fg-muted);font:12px/1.4 var(--font-mono)">Synthesizing diagram…</div></div>`:`<div class="code-box"><pre><code>${esc(raw)}</code></pre></div>`);
      }else if(lang==='svg'||raw.trim().startsWith('<svg')){
        const hasEnd=/<\/svg>\s*$/i.test(raw.trim());
        const aid=registerArt('svg',raw),uri=(closedFence||hasEnd)?svgDataUri(raw):'';
        if(uri)rememberGoodVisual(slotKey,uri);
        const effUri=uri||(!closedFence?lastGoodVisualCache.get(slotKey):'')||'';
        out+=effUri?`<div class="code-box"><div class="code-bar"><span>svg${closedFence?'':' (streaming)'}</span><span style="display:inline-flex;gap:10px"><button class="meta-lnk" style="color:var(--accent)" data-aid="${aid}" onclick="openArtByIdx(+this.dataset.aid)">▶ Preview</button><button class="meta-lnk" data-aid="${aid}" onclick="copyText(artStore[+this.dataset.aid].raw,'Copied svg',this)">Copy</button></span></div><div class="${uri?'':'stale-visual'}" style="padding:14px;background:var(--card);min-height:96px"><img src="${effUri}" alt="diagram" style="max-width:100%;height:auto;display:block"></div></div>`:(!closedFence?`<div class="code-box"><div class="code-bar"><span>svg (streaming…)</span></div><div class="stale-visual" style="padding:18px;background:var(--card);min-height:96px;display:flex;align-items:center;justify-content:center;color:var(--fg-muted);font:12px/1.4 var(--font-mono)">Rendering vector graphic…</div></div>`:`<div class="code-box"><pre><code>${esc(raw)}</code></pre></div>`);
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
    if(renderMathOn&&(tr.startsWith('$$')||tr.startsWith('\\['))){
      const cl=tr.startsWith('$$')?'$$':'\\]';
      const slotKey=`${sidPrefix}:dispmath:${visSeq++}`;
      const closePos=tr.length>2?tr.indexOf(cl,2):-1;
      if(closePos>=2){
        out+=renderMathBlockHtml(tr.slice(2,closePos),'auto',true,slotKey);
        const tail=tr.slice(closePos+2).trim();
        if(tail)out+=`<p>${fmtIn(tail)}</p>`;
        i++;continue;
      }
      let buf=[tr.slice(2)];i++;
      while(i<lines.length&&!lines[i].trim().endsWith(cl)){buf.push(lines[i]);i++;}
      const closedMath=i<lines.length;
      if(closedMath){buf.push(lines[i].trim().slice(0,-2));i++;}
      out+=renderMathBlockHtml(buf.join('\n'),'auto',closedMath,slotKey);continue;
    }
    if(tr.includes('|')&&i+1<lines.length&&/^\|?[\s:-]+\|[\s|:-]*$/.test(lines[i+1].trim())){
      const cells=r=>r.trim().replace(/^\||\|$/g,'').split('|').map(c=>c.trim());
      const hdr=cells(ln);i+=2;let rows='';
      while(i<lines.length&&lines[i].trim().includes('|')){rows+=`<tr>${cells(lines[i]).map(c=>`<td>${fmtIn(c)}</td>`).join('')}</tr>`;i++;}
      out+=`<table><thead><tr>${hdr.map(c=>`<th>${fmtIn(c)}</th>`).join('')}</tr></thead><tbody>${rows}</tbody></table>`;continue;
    }
    if(!tr){i++;continue;}
    if(/^(?:---|\*\*\*|___)\s*$/.test(tr)){out+='<hr>';i++;continue;}
    const hm=tr.match(/^(#{1,4})\s+(.+)$/);
    if(hm){const lv=hm[1].length+1;out+=`<h${lv}>${fmtIn(hm[2])}</h${lv}>`;i++;continue;}
    if(/^>\s?/.test(tr)){
      const qLines=[];
      while(i<lines.length&&/^>\s?/.test(lines[i].trim())){qLines.push(lines[i].trim().replace(/^>\s?/,''));i++;}
      const am=qLines[0]&&qLines[0].match(/^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*(.*)$/i);
      if(am){
        const kind=am[1].toLowerCase(),lbl=am[1].toUpperCase();
        const body=[am[2],...qLines.slice(1)].filter(Boolean).map(fmtIn).join('<br>');
        out+=`<blockquote class="md-alert ${kind}"><div class="md-alert-hdr">${lbl}</div>${body?`<div>${body}</div>`:''}</blockquote>`;
      }else out+=`<blockquote>${qLines.map(l=>l?fmtIn(l):'<br>').join('<br>')}</blockquote>`;
      continue;
    }
    if(/^[-*]\s+/.test(tr)){
      let items='';
      while(i<lines.length&&/^[-*]\s+/.test(lines[i].trim())){
        const rawLi=lines[i].trim().replace(/^[-*]\s+/,'');
        const cm=rawLi.match(/^\[([ xX])\]\s+(.+)$/);
        if(cm){
          const done=cm[1].toLowerCase()==='x';
          items+=`<li class="md-task${done?' done':''}"><span class="md-chk${done?' on':''}">${done?'✓':''}</span><span>${fmtIn(cm[2])}</span></li>`;
        }else items+=`<li>${fmtIn(rawLi)}</li>`;
        i++;
      }
      out+=`<ul>${items}</ul>`;continue;
    }
    const om=tr.match(/^(\d+)[.)]\s+(.+)$/);
    if(om){
      const start=+om[1];let items='';
      while(i<lines.length&&/^\d+[.)]\s+/.test(lines[i].trim())){items+=`<li>${fmtIn(lines[i].trim().replace(/^\d+[.)]\s+/,''))}</li>`;i++;}
      out+=`<ol${start!==1?` start="${start}"`:''}>${items}</ol>`;continue;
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
  const lineNo=parseInt(ln,10)||1;
  const note=await openInputModal({title:`Review comment - ${file}:${lineNo}`,sub:'Attached as structured <twig_context> hunk chip to your next prompt',placeholder:'Describe what should change on this line…',okText:'Queue Comment'});
  if(!note||!note.trim())return;
  const raw=(diffScope!=='uncommitted'||diffIgnoreWs)?(scopedDiffText||''):((detail&&detail.diff)||'');
  const fObj=parseDiffFiles(raw).find(f=>f.name===file);
  let hunk='';
  if(fObj&&Array.isArray(fObj.rows)){
    let idx=fObj.rows.findIndex(r=>(r.n||r.o)===lineNo);
    if(idx<0)idx=0;
    const s=Math.max(0,idx-4),e=Math.min(fObj.rows.length,idx+5);
    hunk=fObj.rows.slice(s,e).map(r=>r.t==='h'?r.txt:`${r.t==='a'?'+':r.t==='d'?'-':' '}${String(r.n||r.o||'').padStart(4,' ')} | ${r.txt}`).join('\n');
  }
  const id='rc-'+Date.now().toString(36)+'-'+Math.random().toString(36).slice(2,5);
  reviewNotes.push({id,kind:'review-comment',loc:`${file}:${lineNo}`,file,line:lineNo,hunk,note:note.trim()});
  renderAttachments();
  toast(`Queued review chip on ${file}:${lineNo}`);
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
let revertingHunk=false;
async function revertDiffHunk(file,hunkIdx,hunkHeader){
  if(revertingHunk)return;
  revertingHunk=true;
  try{
    const wt=(detail&&detail.worktree)||curWt||defaultWt||'';
    const r=await api('/api/diff/revert-hunk',{method:'POST',body:JSON.stringify({worktree:wt,file,hunk_index:Number(hunkIdx),hunk_header:hunkHeader||''})});
    if(r.error)return toast(r.error);
    toast(r.message||`Reverted hunk #${Number(hunkIdx)+1} in ${file}`);
    lastDiffSig='';scopedDiffKey='';scopedDiffText=null;
    if(curSid)await openSid(curSid);else await loadMeta();
    loadList();
  }finally{revertingHunk=false;}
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
function diffFileRisk(name){
  const p=String(name||'').toLowerCase();
  if(/(auth|policy|sandbox|isolation|secret|token|security|cargo\.toml|package\.json|\.github\/workflows|\.env|permissions)/.test(p))return 'high';
  if(/(runtime|acp|web\/mod|server|router|migrations|schema)/.test(p))return 'med';
  return 'low';
}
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
  const revCnt=files.filter(f=>!!viewedDiffFiles[`${f.name}::${f.ins}:${f.del}`]).length;
  const revPct=files.length?Math.round((revCnt*100)/files.length):0;
  const progHtml=files.length?`<span class="dd-rev-prog" title="Files marked viewed in this diff"><span class="dd-rev-bar"><i style="width:${revPct}%"></i></span><span>${revCnt}/${files.length}</span></span>`:'';
  document.getElementById('dd-stat').innerHTML=files.length?`<span class="c-add">+${totA}</span> <span class="c-del">-${totD}</span>${progHtml}`:'clean';
  document.getElementById('dd-files').innerHTML=files.map(f=>{
    const vSig=`${f.name}::${f.ins}:${f.del}`;
    const viewed=!!viewedDiffFiles[vSig];
    const rk=diffFileRisk(f.name);
    return `<button class="df-pill risk-${rk} ${viewed?'viewed':''}" title="${esc(`${f.name} (${rk} risk)`)}" onclick="document.getElementById('dfb-${f.idx}')?.scrollIntoView({behavior:'smooth'})"><span>${esc(f.name.split('/').pop())}</span><span class="c-add">+${f.ins}</span><span class="c-del">-${f.del}</span></button>`;
  }).join('');
  if(!files.length){document.getElementById('dd-body').innerHTML=`<div style="padding:24px;color:var(--fg-muted);font-size:13px">No changes in ${esc(diffScope)} scope.</div>`;return;}
  document.getElementById('dd-body').innerHTML=files.map(f=>{
    const abs=`${(curWt||defaultWt||'').replace(/\/$/,'')}/${f.name}`;
    const vSig=`${f.name}::${f.ins}:${f.del}`;
    const isViewed=!!viewedDiffFiles[vSig];
    let trs='',hIdx=0;
    for(const r of f.rows){
      const ln=r.n||r.o||1;
      const codeHtml=r.hl||shCode(r.txt);
      const cmtBtn=`<button class="d-cmt-btn" data-f="${esc(f.name)}" data-l="${ln}" onclick="event.stopPropagation();addLineReview(this.dataset.f,this.dataset.l)" title="Comment on line ${ln}">+</button>`;
      if(r.t==='h'){
        const curH=hIdx++;
        const revBtn=(diffScope==='uncommitted'&&!diffIgnoreWs)?`<button class="d-hunk-rev" data-f="${esc(f.name)}" data-h="${curH}" data-hh="${esc(r.txt)}" onclick="event.stopPropagation();revertDiffHunk(this.dataset.f,this.dataset.h,this.dataset.hh)" title="Revert only hunk #${curH+1} in ${esc(f.name)}">✕ Revert Hunk</button>`:'';
        const span=diffMode==='split'?4:3;
        trs+=`<tr class="d-hunk-row"><td colspan="${span}"><div class="d-hunk-flex"><span>${esc(r.txt)}</span>${revBtn}</div></td></tr>`;
      }else if(diffMode==='split'){
        if(r.t==='d')trs+=`<tr><td class="d-ln" style="background:var(--del-num);color:var(--err)">${cmtBtn}${r.o}</td><td style="background:var(--del-line)">${codeHtml}</td><td class="d-ln"></td><td></td></tr>`;
        else if(r.t==='a')trs+=`<tr><td class="d-ln"></td><td></td><td class="d-ln" style="background:var(--add-num);color:var(--ok)">${cmtBtn}${r.n}</td><td style="background:var(--add-line)">${codeHtml}</td></tr>`;
        else trs+=`<tr><td class="d-ln">${r.o}</td><td>${codeHtml}</td><td class="d-ln">${cmtBtn}${r.n}</td><td>${codeHtml}</td></tr>`;
      }else{
        const cls=r.t==='a'?'d-add-row':r.t==='d'?'d-del-row':'';
        const pfx=r.t==='a'?'+':r.t==='d'?'-':' ';
        trs+=`<tr class="${cls}"><td class="d-ln">${r.o}</td><td class="d-ln">${cmtBtn}${r.n}</td><td>${pfx}${codeHtml}</td></tr>`;
      }
    }
    const cols=diffMode==='split'?'<colgroup><col style="width:44px"><col><col style="width:44px"><col></colgroup>':'<colgroup><col style="width:44px"><col style="width:44px"><col></colgroup>';
    return `<div class="df-block ${isViewed?'viewed':''}" id="dfb-${f.idx}">
      <div class="df-hdr">
        <a class="file-chip" style="background:none;padding:0" title="${esc(f.name)}" href="${esc(ideUri(abs,''))}">${esc(midTruncPath(f.name,48))}</a>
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

