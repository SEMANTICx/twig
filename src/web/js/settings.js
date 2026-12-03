/* Twig Web Cockpit - Module 5/6: Studio Settings Modal, Usage Analytics & Routines/Automations */
/* T3-Grade Searchable Studio Settings Modal (9 Tabs + Live Search + Reset + Foldable Advanced) */
let stgTab='general',stgData=null,stgSkillQ='';
const STG_TITLES={
  general:'General & Chat',
  appearance:'Appearance & Typography',
  keybindings:'Keyboard Shortcuts',
  customize:'Customize Style & Workflow Packs',
  roles:'Models & Per-Role Routing',
  skills:'3-Tier Skills & Cold Vault',
  runtime:'Runtime Guardrails & Git',
  mcp:'MCP Servers & Persistent Memory',
  storage:'Worktrees & Storage Cleanup',
};
const STG_INDEX=[
  {id:'stg-def-mode',tab:'general',t:'Default execution mode',k:'permissions auto review plan new thread'},
  {id:'stg-def-ws',tab:'general',t:'Default workspace',k:'local worktree branch isolate new thread'},
  {id:'stg-followup',tab:'general',t:'Follow-up behavior',k:'steer queue running send message'},
  {id:'stg-tools-vis',tab:'general',t:'Tool calls visibility',k:'worklog collapsed expanded quiet zen hide'},
  {id:'stg-send-key',tab:'general',t:'Composer send shortcut',k:'enter ctrl cmd newline ime'},
  {id:'stg-sound',tab:'general',t:'Sound alerts',k:'audio chime bell tone notification finish'},
  {id:'stg-notif',tab:'general',t:'Browser notifications',k:'background alert permission'},
  {id:'stg-push',tab:'general',t:'Mobile lock-screen push (ntfy.sh / Bark / Webhook)',k:'ntfy bark push mobile lockscreen webhook slack discord pwa'},
  {id:'stg-wake',tab:'general',t:'Keep awake while agents work',k:'sleep lock screen wakelock caffeinate'},
  {id:'stg-diff-pal',tab:'general',t:'Diff color palette',k:'colorblind blue orange red green'},
  {id:'stg-diff-ws',tab:'general',t:'Default ignore whitespace (-w)',k:'diff whitespace spaces'},
  {id:'stg-pro-diff',tab:'general',t:'Proactive diff panel',k:'auto open diff changes complete'},
  {id:'stg-editor',tab:'general',t:'External IDE URI scheme',k:'cursor vscode windsurf zed open'},
  {id:'stg-paste',tab:'general',t:'Collapse long pastes',k:'attachment chip paste log'},
  {id:'stg-tmeta',tab:'general',t:'Per-turn telemetry footer',k:'tokens cache cost thinking duration'},
  {id:'stg-mode',tab:'appearance',t:'Appearance mode & brand palette',k:'dark light system claude codex studio obsidian'},
  {id:'stg-custom-th',tab:'appearance',t:'Two-color custom theme',k:'derived background accent json import export'},
  {id:'stg-chat-w',tab:'appearance',t:'Chat width',k:'readable wide full width column layout'},
  {id:'stg-html-w',tab:'appearance',t:'Inline visual / HTML width',k:'chart diagram embed width'},
  {id:'stg-prose',tab:'appearance',t:'Assistant prose typography',k:'sans serif claude editorial reading font'},
  {id:'stg-sizes',tab:'appearance',t:'Interface & code font sizes',k:'font size scale ui mono diff'},
  {id:'stg-wrap',tab:'appearance',t:'Word wrap in code & diffs',k:'wrap long lines overflow'},
  {id:'stg-math',tab:'appearance',t:'Render LaTeX math',k:'tex equations formulas dollar'},
  {id:'stg-contrast',tab:'appearance',t:'Interface contrast & motion',k:'high contrast animation speed reduced motion'},
  {id:'stg-powertools',tab:'appearance',t:'Powertools beam, quota ring, 3D orb, custom.css & ligatures',k:'webgl beam quota 5h weekly dual ring progress orb custom css compact font ligature bubble'},
  {id:'stg-kb',tab:'keybindings',t:'Custom keyboard shortcuts',k:'hotkey remap binding key'},
  {id:'stg-style-presets',tab:'customize',t:'Coding & response style presets',k:'ponytail architect tdd security preferences style'},
  {id:'stg-packs',tab:'customize',t:'Curated workflow & plugin packs',k:'verify hooks cross review rea bundle'},
  {id:'stg-role-matrix',tab:'roles',t:'Per-role model & reasoning effort routing',k:'gateway cli codex claude scout reviewer planner model'},
  {id:'stg-skill-vault',tab:'skills',t:'3-tier skills & cold vault manager',k:'skill vault swatch enable disable project'},
  {id:'stg-mcp-srvs',tab:'mcp',t:'MCP servers & computer use presets',k:'mcp chrome playwright context7 lcu server'},
  {id:'stg-mem-ledger',tab:'mcp',t:'L1 BM25 memory ledger & L0 preferences',k:'memory dream evolve preferences instructions agents'},
  {id:'stg-commit-style',tab:'runtime',t:'Commit writing style & branch prefix',k:'conventional commits git worktree branch naming'},
  {id:'stg-sandbox',tab:'runtime',t:'OS sandbox, budgets & project hooks',k:'bwrap isolation network max turns fallback budget'},
  {id:'stg-wt-clean',tab:'storage',t:'Managed worktrees & cleanup',k:'prune remove merged unchanged disk storage'},
];
const STYLE_PRESETS=[
  {id:'ponytail',t:'Ponytail Minimal',d:'Shortest working solution, stdlib before dependencies, zero speculative abstractions (YAGNI).',txt:'- Favor the simplest, shortest working implementation (YAGNI).\n- Reach for standard library primitives before adding dependencies.\n- Keep answers concise with clickable file:line references.'},
  {id:'architect',t:'Architect Walkthrough',d:'Lead with module boundaries, invariants, dataflow tradeoffs, and explicit verification plans.',txt:'- Explain root causes, invariants, and module boundary tradeoffs clearly.\n- Cite exact file:line locations and verify edge cases before concluding.'},
  {id:'tdd',t:'Strict Test-First (TDD)',d:'Reproduce bugs or specify behavior with a failing test first, then write minimal code to pass.',txt:'- Always add or update a targeted test reproducing the requirement/bug before changing implementation.\n- Run the test suite to confirm green status before finishing.'},
  {id:'security',t:'Security & Boundary Audit',d:'Scrutinize auth, CSRF/Origin checks, path confinement, injection surfaces, and error handling.',txt:'- Audit every change for path confinement, auth/token leaks, injection surfaces, and resource bounds.\n- Never weaken sandbox, permission, or verification gates.'},
];

function stgItem(id,title,sub,ctrl,resetJs){
  const rst=resetJs?`<button class="stg-reset" onclick="${resetJs}" title="Reset to default">${svgIco('reset')}</button>`:'';
  return `<div class="stg-item" id="${id}"><div class="stg-item-l"><div class="stg-item-hdr"><span class="stg-lbl">${title}</span>${rst}</div><div class="stg-sub">${sub}</div></div><div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;justify-content:flex-end">${ctrl}</div></div>`;
}
function onStgSearch(q){stgSearchQ=q||'';renderStgBody();}
function jumpToStgItem(tab,id){
  stgSearchQ='';
  const inp=document.getElementById('stg-search');if(inp)inp.value='';
  switchStgTab(tab);
  setTimeout(()=>{
    const el=document.getElementById(id);if(!el)return;
    const det=el.closest('details');if(det)det.open=true;
    el.scrollIntoView({behavior:'smooth',block:'center'});
    el.classList.remove('pulse');void el.offsetWidth;el.classList.add('pulse');
  },40);
}
async function loadManagedWorktrees(){
  wtListData=await api('/api/worktrees?wt='+encodeURIComponent(curWt||defaultWt||''));
  if(stgTab==='storage')renderStgBody();
}
async function pruneWorktrees(merged,unchanged,inactiveDays){
  const r=await api('/api/worktrees',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,action:'prune',merged,unchanged,inactive_days:inactiveDays})});
  if(r.error)return toast(r.error);
  const rm=(r.removed||[]).length,kp=(r.kept||[]).length,fl=(r.failed||[]).length;
  toast(`Pruned ${rm} worktree(s), kept ${kp}${fl?`, ${fl} failed`:''}`);
  loadManagedWorktrees();
}
async function removeSingleWorktree(path,dirty){
  if(dirty){
    const ok=await openInputModal({title:'Force-remove dirty worktree?',sub:`${path} has uncommitted changes. Removing it discards those changes.`,confirmOnly:true,okText:'Force Remove'});
    if(!ok)return;
  }
  const r=await api('/api/worktrees',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,action:'remove',path,force:!!dirty})});
  if(r.error)return toast(r.error);
  toast('Removed worktree');loadManagedWorktrees();
}
function exportCustomThemeJson(){
  const payload=JSON.stringify({name:'Twig Custom',bg:customTheme.bg,accent:customTheme.accent},null,2);
  copyText(payload,'Copied custom theme JSON');
}
async function importCustomThemeJson(){
  const raw=await openInputModal({title:'Import Custom Theme JSON',sub:'Paste JSON with {"bg":"#18181b","accent":"#7c6bf2"}',placeholder:'{"bg":"#18181b","accent":"#7c6bf2"}',okText:'Apply Theme'});
  if(!raw)return;
  try{
    const obj=JSON.parse(raw);
    if(!hexToRgb(obj.bg)||!hexToRgb(obj.accent))throw new Error('Valid 6-digit hex bg & accent required');
    customTheme={enabled:true,bg:obj.bg,accent:obj.accent};
    applyLayoutPrefs();renderStgBody();toast('Imported custom theme');
  }catch(err){toast(err.message||'Invalid theme JSON');}
}

let lastStgTrigger=null,lastUsageTrigger=null;
const STG_TAB_ORDER=['general','appearance','models','skills','mcp','keys','storage','remote'];
function renderSkeletonCards(rows=3){
  return `<div class="skel-stack">${Array.from({length:rows},()=>`<div class="skel-card"><div class="skel skel-h"></div><div class="skel skel-l"></div><div class="skel skel-s"></div></div>`).join('')}</div>`;
}
async function openSettings(tab='general',triggerEl){
  if(typeof closeAc==='function')closeAc();
  closeAllPops();
  lastStgTrigger=triggerEl||document.activeElement||document.querySelector('.sb-profile-btn');
  stgTab=tab;stgSearchQ='';recordingKeyId='';
  const si=document.getElementById('stg-search');if(si)si.value='';
  const bd=document.getElementById('stg-modal');
  bd.classList.add('open');
  if(window.TwigMotion)TwigMotion.animateModalFromTrigger(bd.querySelector('.stg-modal'),lastStgTrigger);
  syncStgNav();
  document.getElementById('stg-body').innerHTML=renderSkeletonCards(3);
  stgData=await api('/api/settings?wt='+encodeURIComponent(curWt||defaultWt||''));
  if(tab==='storage')loadManagedWorktrees();
  renderStgBody();
}
function closeSettings(){
  recordingKeyId='';
  const bd=document.getElementById('stg-modal');
  if(window.TwigMotion&&TwigMotion.closeModalAnimated)TwigMotion.closeModalAnimated(bd,bd?.querySelector('.stg-modal'),lastStgTrigger);
  else bd?.classList.remove('open');
}
function switchStgTab(t){
  const prevIdx=STG_TAB_ORDER.indexOf(stgTab),nextIdx=STG_TAB_ORDER.indexOf(t);
  stgTab=t;stgSearchQ='';recordingKeyId='';
  const si=document.getElementById('stg-search');if(si)si.value='';
  syncStgNav();
  if(t==='storage')loadManagedWorktrees();
  renderStgBody();
  if(window.TwigMotion&&TwigMotion.animateTabPane)TwigMotion.animateTabPane(document.getElementById('stg-body'),nextIdx>=prevIdx?1:-1);
}
function syncStgNav(){
  document.getElementById('stg-title').textContent=stgSearchQ.trim()?`Search: "${stgSearchQ.trim()}"`:(STG_TITLES[stgTab]||'Settings');
  document.querySelectorAll('.stg-tab').forEach(b=>b.classList.toggle('active',!stgSearchQ.trim()&&b.dataset.st===stgTab));
}
function setSendKey(m){sendKeyMode=m;localStorage.setItem('twig_send_key',m);renderStgBody();syncActionBtn();}
async function signOutWeb(){
  await api('/api/logout',{method:'POST',body:'{}'});
  location.reload();
}
async function applyStylePreset(id){
  const p=STYLE_PRESETS.find(x=>x.id===id);if(!p||!stgData)return;
  const mem=stgData.memory||{};
  const raw=(presetScope==='project'?mem.project:mem.global)||'';
  const stripped=raw.replace(/(?:^|\n)## Style Preset:[\s\S]*?(?=\n## |\s*$)/g,'').trim();
  const next=(stripped?stripped+'\n\n':'')+`## Style Preset: ${p.t}\n${p.txt}\n`;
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
  if(!box)return;
  syncStgNav();
  const sq=stgSearchQ.trim().toLowerCase();
  if(sq){
    const hits=STG_INDEX.filter(it=>`${it.t} ${it.k} ${STG_TITLES[it.tab]||''}`.toLowerCase().includes(sq));
    box.innerHTML=hits.length
      ?`<div class="stg-search-res">${hits.map(h=>`<button class="stg-search-hit" onclick="jumpToStgItem('${h.tab}','${h.id}')"><div><div class="stg-lbl">${esc(h.t)}</div><div class="stg-sub">${esc(STG_TITLES[h.tab]||h.tab)}</div></div>${svgIco('chev')}</button>`).join('')}</div>`
      :`<div class="stg-sub" style="padding:20px 4px">No settings matched "${esc(stgSearchQ.trim())}".</div>`;
    return;
  }
  if(!stgData&&!['appearance','keybindings','storage'].includes(stgTab))return;
  if(stgTab==='general'){
    const pairUrl=location.origin;
    box.innerHTML=`
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>New Thread Defaults</span></div>
        <div class="stg-group">
          ${stgItem('stg-def-mode','Default Execution Mode','Permission policy applied automatically to new threads.',
            `<div class="sb-seg">${[['auto','Full Auto'],['review','Review Edits'],['plan','Plan Only']].map(([k,l])=>`<button class="${defExecMode===k?'active':''}" onclick="defExecMode='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            defExecMode!=='auto'?"defExecMode='auto';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-def-ws','Default Workspace','Start new threads in the primary checkout or an isolated Git worktree.',
            `<div class="sb-seg">${[['local','Local'],['worktree','Worktree']].map(([k,l])=>`<button class="${defWorkspace===k?'active':''}" onclick="defWorkspace='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            defWorkspace!=='local'?"defWorkspace='local';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-followup','Follow-Up Behavior While Running','Choose whether sending mid-turn steers immediately or queues for after settlement.',
            `<div class="sb-seg">${[['steer','Steer live'],['queue','Queue next']].map(([k,l])=>`<button class="${followUpMode===k?'active':''}" onclick="followUpMode='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            followUpMode!=='steer'?"followUpMode='steer';applyLayoutPrefs();renderStgBody()":'')}
        </div>
      </div>
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>Chat &amp; Reading</span></div>
        <div class="stg-group">
          ${stgItem('stg-tools-vis','Tool Calls in Chat','Control how agent tool worklogs appear inside the conversation timeline.',
            `<div class="sb-seg">${[['collapsed','Summary'],['expanded','Expanded'],['quiet','Quiet']].map(([k,l])=>`<button class="${toolsVis===k?'active':''}" onclick="toolsVis='${k}';applyLayoutPrefs();lastHtml='';render();renderStgBody()">${l}</button>`).join('')}</div>`,
            toolsVis!=='collapsed'?"toolsVis='collapsed';applyLayoutPrefs();lastHtml='';render();renderStgBody()":'')}
          ${stgItem('stg-send-key','Composer Send Shortcut','IME composition (isComposing) is always protected against premature send.',
            `<div class="sb-seg"><button class="${sendKeyMode==='enter'?'active':''}" onclick="setSendKey('enter')">Enter</button><button class="${sendKeyMode==='mod_enter'?'active':''}" onclick="setSendKey('mod_enter')">Ctrl/⌘ + Enter</button></div>`,
            sendKeyMode!=='enter'?"setSendKey('enter')":'')}
          ${stgItem('stg-paste','Collapse Long Pastes (>2.4 KB)','Keep the composer clean by turning large pasted logs or diffs into attachment chips.',
            `<button class="sw-btn ${pasteCollapseOn?'on':''}" onclick="pasteCollapseOn=!pasteCollapseOn;applyLayoutPrefs();renderStgBody()"></button>`)}
          ${stgItem('stg-tmeta','Per-Turn Telemetry Footer','Display input/output tokens, cache hit %, thinking tokens, and duration under replies.',
            `<button class="sw-btn ${turnMetaOn?'on':''}" onclick="turnMetaOn=!turnMetaOn;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>`)}
        </div>
      </div>
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>Notifications &amp; Power</span></div>
        <div class="stg-group">
          ${stgItem('stg-sound','Sound Alerts','Play a gentle synthesized tone when a turn completes or requests approval.',
            `<div class="sb-seg">${[['off','Off'],['subtle','Subtle'],['chime','Chime']].map(([k,l])=>`<button class="${soundMode===k?'active':''}" onclick="soundMode='${k}';applyLayoutPrefs();if(soundMode!=='off')playUiTone('done');renderStgBody()">${l}</button>`).join('')}</div>`,
            soundMode!=='subtle'?"soundMode='subtle';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-notif','Background Browser Notifications','Desktop alert when an unfocused thread finishes or pauses for approval.',
            `<button class="sw-btn ${notifOn?'on':''}" onclick="toggleNotif().then(()=>renderStgBody())"></button>`)}
          ${stgItem('stg-wake','Keep Awake While Agents Work','Uses the browser Screen Wake Lock API during active runs to prevent lock-screen pauses.',
            `<button class="sw-btn ${keepAwakeOn?'on':''}" onclick="keepAwakeOn=!keepAwakeOn;applyLayoutPrefs();renderStgBody()"></button>`)}
          <div class="stg-item" id="stg-push" style="flex-direction:column;align-items:stretch;gap:8px">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap">
              <div>
                <div class="stg-lbl">Mobile Lock-Screen Push (ntfy.sh / Bark / Webhook)</div>
                <div class="stg-sub">Privacy-safe push alerts when a turn finishes or blocks on approval (code &amp; prompts stay local unless snippet opt-in is enabled).</div>
              </div>
              <label style="display:inline-flex;align-items:center;gap:6px;font-size:11.5px;color:var(--fg-dim);cursor:pointer">
                <input type="checkbox" id="wh-body" ${(stgData&&stgData.webhook&&stgData.webhook.include_body)?'checked':''}> Include tool/error snippet
              </label>
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
              <select class="stg-in" id="wh-prov" style="width:136px">
                ${[['auto','Auto-detect'],['ntfy','ntfy.sh'],['bark','Bark (iOS)'],['slack','Slack / Discord'],['generic','Generic JSON']].map(([k,l])=>`<option value="${k}" ${((stgData&&stgData.webhook&&stgData.webhook.provider)||'auto')===k?'selected':''}>${l}</option>`).join('')}
              </select>
              <div class="secret-wrap" style="flex:1;min-width:210px">
                <input class="stg-in" type="password" id="wh-url" value="${esc((stgData&&stgData.webhook&&stgData.webhook.url)||'')}" placeholder="https://ntfy.sh/my-twig-topic or https://api.day.app/KEY" style="flex:1;min-width:0;font-family:var(--font-mono)">
                <button type="button" class="secret-act" onclick="toggleSecretField('wh-url',this)" aria-pressed="false" title="Reveal secret">Show</button>
                <button type="button" class="secret-act" onclick="copySecretField('wh-url')" title="Copy webhook URL">Copy</button>
              </div>
              <button class="btn-xs" onclick="withLoadingBtn(this,()=>saveWebhookPush(true))">Test Push</button>
              <button class="btn-pri" onclick="withLoadingBtn(this,()=>saveWebhookPush(false))">Save</button>
            </div>
          </div>
        </div>
      </div>
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>Diffs &amp; External Editor</span></div>
        <div class="stg-group">
          ${stgItem('stg-editor','External IDE URI Scheme','Used when clicking file chips, diff headers, or Open in Editor.',
            `<div style="display:flex;gap:4px">${Object.entries(ED_NAMES).map(([k,v])=>`<button class="f-pill ${editor===k?'active':''}" onclick="pickEditor('${k}');renderStgBody()">${v}</button>`).join('')}</div>`)}
          ${stgItem('stg-diff-pal','Diff Color Scheme','Switch between classic green/red and colorblind-friendly blue/orange highlights.',
            `<div class="sb-seg">${[['classic','Green / Red'],['cb','Blue / Orange']].map(([k,l])=>`<button class="${diffPalette===k?'active':''}" onclick="diffPalette='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            diffPalette!=='classic'?"diffPalette='classic';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-diff-ws','Default Ignore Whitespace (-w)','Start diff review panels with whitespace-only changes hidden.',
            `<button class="sw-btn ${defDiffWs?'on':''}" onclick="defDiffWs=!defDiffWs;diffIgnoreWs=defDiffWs;applyLayoutPrefs();renderStgBody()"></button>`)}
          ${stgItem('stg-pro-diff','Proactive Diff Panel','Automatically open the Diff dock when a completed turn modifies repository files.',
            `<button class="sw-btn ${proactiveDiff?'on':''}" onclick="proactiveDiff=!proactiveDiff;applyLayoutPrefs();renderStgBody()"></button>`)}
        </div>
      </div>
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>Companion Access</span></div>
        <div class="stg-group">
          ${stgItem('stg-pair','Mobile &amp; LAN Companion URL',`<span style="font-family:var(--font-mono)">${esc(pairUrl)} - sign in with terminal token</span>`,
            `<button class="btn-xs" onclick="copyText(${esc(JSON.stringify(pairUrl))},'Copied companion URL',this)">Copy URL</button><button class="btn-xs" style="color:var(--err)" onclick="signOutWeb()">Sign out</button>`)}
        </div>
      </div>`;
    return;
  }
  if(stgTab==='appearance'){
    const pals=[
      {id:'studio',n:'Twig Studio',sub:'Midnight Sapphire & Indigo',dk:'#0c1324',lt:'#eef3fb',a:'#5b6cf2'},
      {id:'obsidian',n:'Pure Obsidian',sub:'True OLED Carbon & Platinum',dk:'#000000',lt:'#f3f3f5',a:'#fafafa'},
      {id:'claude',n:'Claude Organic',sub:'Roasted Umber, Parchment & Terracotta',dk:'#1f1713',lt:'#f4ede1',a:'#d46f4e'},
      {id:'codex',n:'Codex Mineral',sub:'Nordic Cypress, Celadon & Jade',dk:'#0a1613',lt:'#ecf4f0',a:'#0f9d78'},
    ];
    const eff=resolvedAppearance();
    box.innerHTML=`
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>Theme &amp; Surface Palette</span></div>
        <div class="stg-group">
          ${stgItem('stg-mode','Appearance Mode',`Follows OS color scheme live (currently resolved to <strong>${eff}</strong>).`,
            `<div class="sb-seg"><button class="${colorMode==='system'?'active':''}" onclick="setColorMode('system')">System</button><button class="${colorMode==='dark'?'active':''}" onclick="setColorMode('dark')">Dark</button><button class="${colorMode==='light'?'active':''}" onclick="setColorMode('light')">Light</button></div>`)}
          <div class="stg-item" style="flex-direction:column;align-items:stretch;gap:10px">
            <div class="stg-lbl">Brand Design Systems</div>
            <div class="pal-grid">${pals.map(p=>`<button class="pal-card ${!customTheme.enabled&&palette===p.id?'active':''}" onclick="customTheme.enabled=false;applyLayoutPrefs();setPalette('${p.id}')">
              <span style="display:flex;align-items:center;gap:6px">
                <span style="width:24px;height:16px;border-radius:5px;border:1px solid var(--border-hi);background:linear-gradient(135deg,${p.dk} 50%,${p.lt} 50%)"></span>
                <span style="width:10px;height:10px;border-radius:99px;border:1px solid var(--border-hi);background:${p.a}"></span>
              </span>
              <span style="font-size:12px;font-weight:600">${p.n}</span>
              <span style="font-size:10.5px;color:var(--fg-muted);line-height:1.25">${p.sub}</span>
            </button>`).join('')}</div>
          </div>
          ${stgItem('stg-custom-th','Two-Color Derived Custom Theme','Pick a Canvas background and Accent color — sidebar, cards, borders, and contrast derive automatically.',
            `<label style="display:inline-flex;align-items:center;gap:4px;font-size:11.5px;color:var(--fg-muted)">Bg <input type="color" value="${esc(customTheme.bg)}" onchange="customTheme.bg=this.value;customTheme.enabled=true;applyLayoutPrefs();renderStgBody()" style="width:26px;height:24px;border:0;background:none;cursor:pointer"></label>
             <label style="display:inline-flex;align-items:center;gap:4px;font-size:11.5px;color:var(--fg-muted)">Accent <input type="color" value="${esc(customTheme.accent)}" onchange="customTheme.accent=this.value;customTheme.enabled=true;applyLayoutPrefs();renderStgBody()" style="width:26px;height:24px;border:0;background:none;cursor:pointer"></label>
             <button class="btn-xs" onclick="exportCustomThemeJson()">Export</button>
             <button class="btn-xs" onclick="importCustomThemeJson()">Import</button>
             <button class="sw-btn ${customTheme.enabled?'on':''}" onclick="customTheme.enabled=!customTheme.enabled;applyLayoutPrefs();renderStgBody()"></button>`,
            customTheme.enabled?"customTheme.enabled=false;applyLayoutPrefs();renderStgBody()":'')}
        </div>
      </div>
      <div class="stg-sec">
        <div class="stg-sec-ttl"><span>Typography &amp; Canvas Layout</span></div>
        <div class="stg-group">
          ${stgItem('stg-chat-w','Chat Column Width','Choose between comfortable reading measure, wide code tables, or full-bleed canvas.',
            `<div class="sb-seg">${[['readable','Readable'],['wide','Wide'],['full','Full']].map(([k,l])=>`<button class="${chatWidth===k?'active':''}" onclick="chatWidth='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            chatWidth!=='readable'?"chatWidth='readable';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-html-w','Inline HTML &amp; Visual Width','Allow interactive charts and Generative UI embeds to break out wider than prose.',
            `<div class="sb-seg">${[['inline','Match chat'],['wide','Wide'],['full','Full']].map(([k,l])=>`<button class="${htmlWidth===k?'active':''}" onclick="htmlWidth='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            htmlWidth!=='inline'?"htmlWidth='inline';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-prose','Assistant Prose Style','Switch between crisp Geist/Inter Sans or warm Claude Editorial Serif for replies.',
            `<div class="sb-seg">${[['sans','Humanist Sans'],['serif','Editorial Serif']].map(([k,l])=>`<button class="${proseFont===k?'active':''}" onclick="proseFont='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            proseFont!=='sans'?"proseFont='sans';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-sizes','Interface &amp; Code Font Sizes',`UI ${uiFontSize}px / Code &amp; Diff ${codeFontSize}px.`,
            `<label style="display:inline-flex;align-items:center;gap:5px;font-size:11.5px;color:var(--fg-muted)">UI <input type="range" min="12" max="16" step="0.5" value="${uiFontSize}" oninput="uiFontSize=+this.value;applyLayoutPrefs()" onchange="renderStgBody()" style="width:76px"></label>
             <label style="display:inline-flex;align-items:center;gap:5px;font-size:11.5px;color:var(--fg-muted)">Code <input type="range" min="11" max="16" step="0.5" value="${codeFontSize}" oninput="codeFontSize=+this.value;applyLayoutPrefs()" onchange="renderStgBody()" style="width:76px"></label>`,
            (uiFontSize!==14||codeFontSize!==12.5)?"uiFontSize=14;codeFontSize=12.5;applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-wrap','Word Wrap in Code &amp; Diffs','Wrap long code lines instead of horizontal scrolling.',
            `<button class="sw-btn ${wordWrapOn?'on':''}" onclick="wordWrapOn=!wordWrapOn;applyLayoutPrefs();renderStgBody()"></button>`)}
          ${stgItem('stg-math','Render LaTeX Math','Format $...$, $$...$$, and fenced math blocks cleanly in assistant prose.',
            `<button class="sw-btn ${renderMathOn?'on':''}" onclick="renderMathOn=!renderMathOn;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>`)}
          ${stgItem('stg-contrast','Contrast &amp; Motion Physics','Boost hairline borders/text contrast or tune spring transition duration.',
            `<div class="sb-seg">${[['standard','Standard'],['high','High']].map(([k,l])=>`<button class="${contrastMode===k?'active':''}" onclick="contrastMode='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>
             <select class="stg-in" style="height:27px;font-size:11.5px" onchange="motionMs=+this.value;applyLayoutPrefs();renderStgBody()">
               ${[[0,'Instant (0ms)'],[120,'Snappy (120ms)'],[180,'Balanced (180ms)'],[300,'Smooth (300ms)']].map(([v,l])=>`<option value="${v}" ${motionMs===v?'selected':''}>${l}</option>`).join('')}
             </select>`,
            (contrastMode!=='standard'||motionMs!==180)?"contrastMode='standard';motionMs=180;applyLayoutPrefs();renderStgBody()":'')}
          <details class="stg-adv" id="stg-powertools">
            <summary><span class="adv-chev">${svgIco('chev')}</span><span>Advanced — Powertools Visuals, Beams &amp; Custom Font</span></summary>
            <div class="stg-adv-body">
              ${stgItem('stg-compact','Compact Conversation Density','Tighter 1.42 line-height, compact bubbles, and denser tool worklogs.',
                `<button class="sw-btn ${compactMode?'on':''}" onclick="compactMode=!compactMode;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>`)}
              ${stgItem('stg-beam','WebGL SDF Composer Border Beam','True rounded-rect arc-length SDF perimeter glow with Hermite fade.',
                `<button class="f-pill ${beamPreview?'active':''}" onclick="beamPreview=!beamPreview;applyLayoutPrefs();renderStgBody()">Preview</button><button class="sw-btn ${beamOn?'on':''}" onclick="beamOn=!beamOn;applyLayoutPrefs();lastHtml='';render();renderStgBody()"></button>`)}
              ${stgItem('stg-bpal','Beam Color Palette','Applies to both Composer WebGL Beam and Sidebar Running Beam.',
                `<div style="display:flex;gap:4px;flex-wrap:wrap">${['gemini','aurora','colorful','neon','accent','quota'].map(p=>`<button class="f-pill ${beamPalette===p?'active':''}" onclick="beamPalette='${p}';applyLayoutPrefs();renderStgBody()">${p}</button>`).join('')}</div>`)}
              ${stgItem('stg-bspd',`Beam Speed (${beamSpeed.toFixed(2)}x)`,'Adjust orbit and sweep velocity (0.25x to 2.00x).',
                `<input type="range" min="0.25" max="2" step="0.05" value="${beamSpeed}" oninput="beamSpeed=+this.value;applyLayoutPrefs()" onchange="renderStgBody()">`)}
              ${stgItem('stg-sb-beam','Sidebar Running Beam Mode','Auto-switches to amber when a thread awaits approval or ask_user.',
                `<div style="display:flex;gap:4px;flex-wrap:wrap">${[['off','Off'],['sweep','Sweep'],['pulse-inner','Inner Rim'],['pulse-outside','Outer Halo']].map(([k,l])=>`<button class="f-pill ${sbBeamMode===k?'active':''}" onclick="sbBeamMode='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`)}
              ${stgItem('stg-ind','Muted &amp; Icon-Only Telemetry Indicators','Dim idle rings or show compact icon-only Context, Speed, and Quota rings.',
                `<button class="f-pill ${indCompact?'active':''}" onclick="indCompact=!indCompact;applyLayoutPrefs();renderStgBody()">Icon-only</button><button class="sw-btn ${indMuted?'on':''}" onclick="indMuted=!indMuted;applyLayoutPrefs();renderStgBody()"></button>`)}
              ${stgItem('stg-quota-ind','Composer Quota Indicator','Show active model 5h / Weekly rolling budget ring or concentric dual ring beside speed.',
                `<div style="display:flex;gap:4px;flex-wrap:wrap">${[['off','Off'],['auto','Auto'],['5h','5h'],['7d','Weekly'],['dual','5h+7d Dual']].map(([k,l])=>`<button class="f-pill ${quotaMode===k?'active':''}" onclick="quotaMode='${k}';applyLayoutPrefs();syncQuotaRing();renderStgBody()">${l}</button>`).join('')}<button class="btn-xs" onclick="openQuotaBudgetPrompt()">Caps</button></div>`)}
              ${stgItem('stg-orb-tog','3D Particle Progress Orb','Render interactive 128-particle 10-mode 3D progress sphere in the Activity panel.',
                `<button class="sw-btn ${orbEnabled?'on':''}" onclick="orbEnabled=!orbEnabled;applyLayoutPrefs();if(orbEnabled)ensureOrbLoop();renderStgBody()"></button>`)}
              ${stgItem('stg-nolig','Disable Code Ligatures','Helix Mono / JetBrains Mono NL zero-ligature alignment in diffs and code.',
                `<button class="sw-btn ${noLigatures?'on':''}" onclick="noLigatures=!noLigatures;applyLayoutPrefs();renderStgBody()"></button>`)}
              ${stgItem('stg-cfont','Custom UI Font &amp; Weight','Optional local font family and weight override.',
                `<input class="stg-in" placeholder="Default Sans stack" value="${esc(customFont)}" onchange="customFont=this.value;applyLayoutPrefs()" style="width:144px"><select class="stg-in" onchange="customFw=this.value;applyLayoutPrefs()">${['300','400','450','500'].map(w=>`<option value="${w}" ${customFw===w?'selected':''}>w${w}</option>`).join('')}</select>`,
                (customFont||customFw!=='400')?"customFont='';customFw='400';applyLayoutPrefs();renderStgBody()":'')}
              ${stgItem('stg-btint','User Prompt Bubble Tint',`Strength >=60% automatically flips text contrast (${bubbleStr}%).`,
                `<div style="display:flex;gap:4px;flex-wrap:wrap;align-items:center">${[['none','Default'],['accent','Accent'],['ocean','Ocean'],['sage','Sage'],['sand','Sand'],['plum','Plum'],['custom','Custom']].map(([k,lbl])=>`<button class="f-pill ${bubbleTint===k?'active':''}" onclick="bubbleTint='${k}';applyLayoutPrefs();renderStgBody()">${lbl}</button>`).join('')}<input type="color" value="${esc(bubbleHex)}" onchange="bubbleHex=this.value;bubbleTint='custom';applyLayoutPrefs();renderStgBody()" style="width:26px;height:24px;border:0;background:none;cursor:pointer"><input type="range" min="10" max="100" step="5" value="${bubbleStr}" oninput="bubbleStr=+this.value;if(bubbleTint!=='custom')bubbleTint='custom';applyLayoutPrefs()" onchange="renderStgBody()" style="width:80px"></div>`)}
              <div class="stg-item" style="flex-direction:column;align-items:stretch;gap:8px">
                <div style="display:flex;align-items:center;justify-content:space-between;gap:8px">
                  <div><div class="stg-lbl">Custom Stylesheet (custom.css)</div><div class="stg-sub">Hot-reloaded local CSS overrides persisted across sessions.</div></div>
                  <button class="sw-btn ${customCssOn?'on':''}" onclick="customCssOn=!customCssOn;applyLayoutPrefs();renderStgBody()"></button>
                </div>
                <textarea class="stg-ta" style="min-height:68px" placeholder="/* e.g. .a-row { max-width: 78ch; } */" oninput="customCssTxt=this.value;if(customCssOn)applyLayoutPrefs()">${esc(customCssTxt)}</textarea>
              </div>
            </div>
          </details>
        </div>
      </div>`;
    return;
  }
  if(stgTab==='keybindings'){
    const used={};
    for(const k of DEF_KEYS){const sp=getKeySpec(k.id);if(sp)(used[sp]=used[sp]||[]).push(k.label);}
    const hasCustom=Object.keys(customKeys).length>0;
    box.innerHTML=`
      <div class="stg-sec" id="stg-kb">
        <div class="stg-sec-ttl"><span>Studio Keybindings</span>${hasCustom?`<button class="btn-xs" onclick="customKeys={};recordingKeyId='';applyLayoutPrefs();renderStgBody();toast('Reset all shortcuts')">Reset all</button>`:''}</div>
        <div class="stg-group">
          ${DEF_KEYS.map(k=>{
            const spec=getKeySpec(k.id),isRec=recordingKeyId===k.id,isMod=!!customKeys[k.id]&&customKeys[k.id]!==k.def;
            const clash=(used[spec]||[]).length>1?` <span class="anom-pill">Conflict</span>`:'';
            return `<div class="kb-row">
              <div><div class="stg-lbl">${esc(k.label)}${clash}</div><div class="stg-sub" style="font-family:var(--font-mono)">${esc(k.id)}</div></div>
              <div style="display:flex;align-items:center;gap:6px">
                ${isMod?`<button class="stg-reset" onclick="delete customKeys['${k.id}'];applyLayoutPrefs();renderStgBody()" title="Reset to ${esc(fmtKeySpec(k.def))}">${svgIco('reset')}</button>`:''}
                <button class="kb-cap ${isRec?'rec':''}" onclick="recordingKeyId=recordingKeyId==='${k.id}'?'':'${k.id}';renderStgBody()">${isRec?'Press keys…':esc(fmtKeySpec(spec))}</button>
              </div>
            </div>`;
          }).join('')}
        </div>
        <div class="stg-sub" style="padding:0 4px">Click any shortcut badge and press a new key combination (Esc cancels).</div>
      </div>`;
    return;
  }
  if(stgTab==='storage'){
    const d=wtListData;
    const items=(d&&Array.isArray(d.items))?d.items:[];
    const cleanEligible=items.filter(w=>!w.dirty&&(w.merged||w.unchanged)).length;
    box.innerHTML=`
      <div class="stg-sec" id="stg-wt-clean">
        <div class="stg-sec-ttl"><span>Managed Git Worktrees (${items.length})</span><div style="display:flex;gap:6px"><button class="btn-xs" onclick="loadManagedWorktrees()">Refresh</button><button class="btn-pri" style="height:27px;font-size:12px" ${cleanEligible?'':'disabled'} onclick="pruneWorktrees(true,true,null)">Prune Clean (${cleanEligible})</button></div></div>
        <div class="stg-group">
          ${d===null?'<div class="stg-item"><span class="stg-sub">Scanning git worktrees…</span></div>':
            !items.length?'<div class="stg-item"><span class="stg-sub">No secondary worktrees found for this repository.</span></div>':
            items.map(w=>{
              const badges=[
                w.dirty?'<span class="comp-pill">Uncommitted</span>':'<span class="f-pill" style="height:18px;font-size:10px;color:var(--ok)">Clean</span>',
                w.merged?'<span class="f-pill" style="height:18px;font-size:10px">Merged</span>':'',
                w.unchanged?'<span class="f-pill" style="height:18px;font-size:10px">Unchanged</span>':'',
                `<span class="stg-sub" style="font-family:var(--font-mono)">${w.age_days}d</span>`,
              ].filter(Boolean).join(' ');
              return `<div class="stg-item">
                <div class="stg-item-l">
                  <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap"><strong style="font:600 12.5px/1.3 var(--font-mono)">${esc(w.branch||w.name)}</strong><span class="stg-sub" style="font-family:var(--font-mono)">${esc(w.head)}</span>${badges}</div>
                  <div class="stg-sub" style="font-family:var(--font-mono);word-break:break-all">${esc(w.path)}</div>
                </div>
                <button class="btn-xs" style="${w.dirty?'color:var(--err)':''}" data-p="${esc(w.path)}" data-d="${w.dirty?'1':'0'}" onclick="removeSingleWorktree(this.dataset.p,this.dataset.d==='1')">Remove</button>
              </div>`;
            }).join('')}
        </div>
        <div class="stg-sub" style="padding:0 4px">Prune removes clean secondary worktrees already merged into <code>${esc((d&&d.base)||'main')}</code> or with zero commits beyond base. Dirty worktrees are always protected unless force-removed individually.</div>
      </div>`;
    return;
  }
  if(stgTab==='customize'){
    const mem=stgData.memory||{};
    const agDoc=(mem.agents_md||'').trim();
    box.innerHTML=`
      <div class="stg-card" id="stg-style-presets">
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
      <div class="stg-card" id="stg-packs">
        <div><div class="stg-lbl">Curated Workflow & Plugin Packs</div><div class="stg-sub">Zero-token-bloat capability bundles combining hooks, multi-model routing, and MCP</div></div>
        <div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
          <div style="flex:1"><strong style="font-size:12.5px;display:inline-flex;align-items:center;gap:6px">${svgIco('shield','var(--accent)')}<span>Auto Verification Gate</span></strong><div class="stg-sub">Auto-detect Cargo / npm / pytest / Go checks and bind \`.twig/project.json\` turn hooks</div></div>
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
        <div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
          <div style="flex:1"><strong style="font-size:12.5px">◫ Browser &amp; Visual Verification Pack</strong><div class="stg-sub">Wire external Playwright + Chrome DevTools MCP bridges in \`.twig/mcp.json\` with zero binary bloat</div></div>
          <button class="btn-xs" onclick="activateWorkflowPack('browser_gui')">Activate</button>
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
          <div><div class="stg-lbl">Gateway Endpoint &amp; Cloud Layering</div><div class="stg-sub" style="font-family:ui-monospace,monospace">${esc(stgData.gateway_base||'http://127.0.0.1:3425/v1')} — ${esc(provSummary)}</div></div>
          <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
            <span class="f-pill">CLI bridges: ${esc((stgData.cli_runners||[]).join(', ')||'none')}</span>
            <button class="btn-xs" onclick="probeGatewayHealth()">Probe Gateway</button>
          </div>
        </div>
        <div id="gw-probe-slot" class="stg-sub" style="display:none"></div>
        <div style="display:flex;gap:5px;flex-wrap:wrap;padding-top:2px">
          <button class="f-pill" onclick="copyText('TWIG_API_BASE=http://127.0.0.1:4000/v1 twig web','Copied LiteLLM (Bedrock / Vertex / Azure) gateway launch snippet',this)" title="Route AWS Bedrock, Google Vertex AI, or Azure OpenAI via LiteLLM proxy">Copy LiteLLM (Bedrock/Vertex)</button>
          <button class="f-pill" onclick="copyText('TWIG_API_BASE=https://openrouter.ai/api/v1 TWIG_API_KEY=$OPENROUTER_API_KEY twig web','Copied OpenRouter launch snippet',this)" title="Route 200+ cloud models via OpenRouter OpenAI-compatible gateway">Copy OpenRouter</button>
          <button class="f-pill" onclick="copyText('TWIG_API_BASE=http://127.0.0.1:11434/v1 twig web','Copied local Ollama / vLLM launch snippet',this)" title="Route local Ollama or vLLM models">Copy Ollama / vLLM</button>
        </div>
      </div>
      <div class="stg-card" id="stg-role-matrix">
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
      <div class="stg-sec" id="stg-commit-style">
        <div class="stg-sec-ttl"><span>Git Commit &amp; Worktree Conventions</span></div>
        <div class="stg-group">
          ${stgItem('stg-cstyle','Smart Commit Writing Style','Guides automatic commit messages when no custom hint is entered.',
            `<div class="sb-seg">${[['repo','Repo style'],['conventional','Conventional'],['concise','Concise']].map(([k,l])=>`<button class="${commitStyle===k?'active':''}" onclick="commitStyle='${k}';applyLayoutPrefs();renderStgBody()">${l}</button>`).join('')}</div>`,
            commitStyle!=='repo'?"commitStyle='repo';applyLayoutPrefs();renderStgBody()":'')}
          ${stgItem('stg-brpre','Worktree Branch Prefix','Prefix applied when spinning up isolated Git worktree threads.',
            `<div style="display:flex;gap:4px;align-items:center">${['twig/','feat/','fix/'].map(p=>`<button class="f-pill ${branchPrefix===p?'active':''}" onclick="branchPrefix='${p}';applyLayoutPrefs();renderStgBody()">${p}</button>`).join('')}<input class="stg-in" value="${esc(branchPrefix)}" onchange="branchPrefix=this.value.trim()||'twig/';applyLayoutPrefs();renderStgBody()" style="width:92px;font-family:var(--font-mono)"></div>`,
            branchPrefix!=='twig/'?"branchPrefix='twig/';applyLayoutPrefs();renderStgBody()":'')}
        </div>
      </div>
      <div class="stg-card" id="stg-sandbox">
        <div class="stg-lbl">OS Sandbox &amp; Network (\`~/.config/twig/harness.json\`)</div>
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
        <div class="stg-row"><span class="stg-sub">Stall guard turns (2-40)</span><input class="stg-in" type="number" id="hz-stall" min="2" max="40" value="${h.stall_turns||18}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Bash timeout seconds (1–86400)</span><input class="stg-in" type="number" id="hz-timeout" min="1" max="86400" value="${h.bash_timeout_secs||120}" style="width:96px"></div>
        <div class="stg-row"><span class="stg-sub">Parallel subagents (1–8)</span><input class="stg-in" type="number" id="hz-sub" min="1" max="8" value="${h.subagent_concurrency||3}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Max lines per read (50–2000)</span><input class="stg-in" type="number" id="hz-lines" min="50" max="2000" value="${h.read_max_lines||200}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Microcompact target % (0=off, 65=cache-safe hysteresis)</span><input class="stg-in" type="number" id="hz-mc-pct" min="0" max="95" value="${h.microcompact_target_pct??65}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Microcompact recent tools kept (1-32)</span><input class="stg-in" type="number" id="hz-mc-rec" min="1" max="32" value="${h.microcompact_recent_tools||6}" style="width:90px"></div>
        <div class="stg-row"><span class="stg-sub">Microcompact min bytes (256-65536)</span><input class="stg-in" type="number" id="hz-mc-min" min="256" max="65536" value="${h.microcompact_min_bytes||1200}" style="width:90px"></div>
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
    const allItems=sk.items||[];
    const items=allItems.filter(x=>!stgSkillQ||`${x.name} ${x.desc} ${x.scope} ${x.mood||''}`.toLowerCase().includes(stgSkillQ.toLowerCase()));
    const visualItems=items.filter(x=>(x.swatches&&x.swatches.length)||x.mood);
    const swatchHtml=visualItems.length?`
      <div class="stg-card">
        <div class="stg-row">
          <div><div class="stg-lbl">Style Swatch Gallery</div><div class="stg-sub">Cold-vault design &amp; motion specimens (0 prompt tokens until invoked via $skill or locked to this project)</div></div>
          <span class="f-pill">${visualItems.length} specimens</span>
        </div>
        <div class="swatch-grid">
          ${visualItems.map(it=>{
            const sw=(it.swatches&&it.swatches.length)?it.swatches:['var(--sidebar)','var(--bg)','var(--accent)','var(--fg)'];
            const fontFam=it.sample_font?`"${esc(it.sample_font)}",var(--font-sans)`:'var(--font-sans)';
            const isProj=it.scope==='project';
            const refs=(it.references||[]).map(r=>`<button class="swatch-ref-chip" data-sn="${esc(it.name)}" data-rf="${esc(r.file)}" onclick="invokeSkillOnce(this.dataset.sn,this.dataset.rf)" title="Use ${esc(r.title)} (${esc(r.mood||r.file)}) once in composer">
              ${(r.swatches&&r.swatches.length)?`<span class="swatch-dots">${r.swatches.slice(0,3).map(c=>`<i style="background:${esc(c)}"></i>`).join('')}</span>`:''}
              <span>${esc(r.title.split('(')[0].trim())}</span>
            </button>`).join('');
            return `<div class="swatch-card">
              <div class="swatch-bar">${sw.map(c=>`<span style="background:${esc(c)}" title="${esc(c)}"></span>`).join('')}</div>
              <div class="swatch-head">
                <span class="swatch-font" style="font-family:${fontFam}">${esc(it.mood||it.name)}</span>
                <span class="f-pill" style="height:17px;font-size:9.5px">${esc(it.scope)}</span>
              </div>
              <div class="swatch-mood">$${esc(it.name)}${it.sample_font?` / ${esc(it.sample_font)}`:''}</div>
              ${refs?`<div class="swatch-refs">${refs}</div>`:''}
              <div class="swatch-foot">
                <button class="btn-xs" data-sn="${esc(it.name)}" onclick="invokeSkillOnce(this.dataset.sn,'')">Use Once ($)</button>
                <button class="btn-xs" data-sn="${esc(it.name)}" data-sc="${esc(it.scope)}" onclick="toggleSkillItem(this.dataset.sn,this.dataset.sc,true)" title="${isProj?'Disable project lock':'Lock this style skill to the current project (.twig/skills)'}">${isProj?'✓ Project':'Lock Project'}</button>
              </div>
            </div>`;
          }).join('')}
        </div>
      </div>`:'';
    box.innerHTML=`
      ${swatchHtml}
      <div class="stg-card" id="stg-skill-vault">
        <div class="stg-row">
          <div><div class="stg-lbl">${sk.active_count||0} Active / ${sk.vault_count||0} in Cold Vault</div><div class="stg-sub">Cold vault skills cost 0 system-prompt tokens until enabled or invoked via \`$skill\`</div></div>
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
              ${locked?'<span class="stg-sub">built-in</span>':`<div style="display:inline-flex;align-items:center;gap:6px"><button class="btn-xs" data-sn="${esc(it.name)}" onclick="invokeSkillOnce(this.dataset.sn,'')" title="Insert into composer for one-shot use">$</button><button class="sw-btn ${on?'on':''}" data-sn="${esc(it.name)}" data-sc="${esc(it.scope)}" onclick="toggleSkillItem(this.dataset.sn,this.dataset.sc,false)"></button></div>`}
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
      <div class="stg-card" id="stg-mcp-srvs">
        <div class="stg-row"><div class="stg-lbl">MCP Servers &amp; Computer Use (\`.twig/mcp.json\`)</div><button class="btn-xs" onclick="mcpInitRea()">+ Scaffold REA</button></div>
        <div class="stg-sub">Multimodal MCP \`image\` screenshots stream directly to vision models and render inline in chat. One-click curated presets:</div>
        <div style="display:flex;gap:5px;flex-wrap:wrap">
          <button class="f-pill" onclick="addPresetMcp('orca','orca','mcp')" title="Orca embedded browser &amp; background native GUI bridge">+ Orca Browser &amp; GUI</button>
          <button class="f-pill" onclick="addPresetMcp('lcu','lcu','mcp --chrome')" title="Codex Computer Use decoupled via amontlabs/lcu">+ LCU Computer Use</button>
          <button class="f-pill" onclick="addPresetMcp('ego-lite','npx','-y ego-browser@latest')" title="Isolated Space agent browser preserving Chrome login (citrolabs/ego-lite)">+ ego-lite Browser</button>
          <button class="f-pill" onclick="addPresetMcp('chrome-devtools','npx','-y chrome-devtools-mcp@latest')">+ Chrome DevTools</button>
          <button class="f-pill" onclick="addPresetMcp('playwright','npx','-y @playwright/mcp@latest')">+ Playwright</button>
          <button class="f-pill" onclick="addPresetMcp('context7','npx','-y @upstash/context7-mcp@latest')">+ Context7 Docs</button>
          <button class="f-pill" onclick="addPresetMcp('maple','https://api.maple.dev/mcp','')" title="Maple OpenTelemetry traces, metrics &amp; top queries">+ Maple OTel</button>
          <button class="f-pill" onclick="addPresetMcp('dbhub','npx','-y @bytebase/dbhub@latest')">+ DBHub SQL</button>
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
          <div class="secret-wrap" style="flex:1;min-width:160px">
            <input class="stg-in" type="password" id="mcp-a" placeholder="args OR Authorization: Bearer \${TOKEN}" style="flex:1;min-width:0;font-family:var(--font-mono)">
            <button type="button" class="secret-act" onclick="toggleSecretField('mcp-a',this)" aria-pressed="false" title="Reveal token">Show</button>
          </div>
          <button class="btn-xs" onclick="withLoadingBtn(this,()=>addMcpSrv())">Add Server</button>
        </div>
      </div>
      <div class="stg-card" id="stg-mem-ledger">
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
              <span class="f-pill" style="height:17px;font-size:9.5px">${esc(e.scope)}/${esc(e.kind)}</span>${e.stale?`<span class="risk-pip high" style="margin-left:4px" title="${esc('Referenced source file changed: '+(e.source_file||''))}">STALE</span>`:''}
              <span style="font-size:12px;color:var(--fg);margin-left:6px">${esc(e.content)}</span>
            </div>
            <div style="display:inline-flex;align-items:center;gap:4px">
              ${e.kind==='papercut'?`<button class="btn-xs" style="height:21px;font-size:10.5px" data-id="${esc(e.id)}" onclick="closeSettings();sendPrompt('/evolve '+this.dataset.id)" title="Turn this papercut into a mechanical test/guard">✦ Evolve</button>`:''}
              <button class="icon-btn" data-id="${esc(e.id)}" onclick="forgetL1Memory(this.dataset.id)" title="Tombstone forget">×</button>
            </div>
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
async function saveWebhookPush(testOnly){
  const url=(document.getElementById('wh-url')?.value||'').trim();
  const provider=document.getElementById('wh-prov')?.value||'auto';
  const include_body=!!document.getElementById('wh-body')?.checked;
  if(testOnly&&!url)return toast('Enter an ntfy.sh, Bark, or Webhook URL first');
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'webhook',worktree:curWt||defaultWt,action:testOnly?'test':'save',url,provider,include_body})});
  if(r.error)return toast(r.error);
  if(testOnly)toast(`Test push delivered via ${r.provider||'webhook'} (HTTP ${r.status||200})`);
  else{toast(url?'Saved mobile push bridge':'Cleared push webhook');refreshStg();}
}
async function probeGatewayHealth(){
  const slot=document.getElementById('gw-probe-slot');
  if(slot){slot.style.display='block';slot.textContent='Probing gateway /models…';}
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'gateway_probe',worktree:curWt||defaultWt})});
  if(!slot)return;
  if(r.error||!r.ok){
    slot.style.color='var(--err)';
    slot.textContent=`Probe failed: ${r.error||('HTTP '+(r.status||'?'))}`;
  }else{
    slot.style.color='var(--ok)';
    const sample=(r.sample_models||[]).slice(0,4).join(', ');
    slot.textContent=`Healthy (${r.latency_ms||0}ms, HTTP ${r.status||200}) — ${r.model_count||0} models${sample?': '+sample:''}`;
  }
}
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
    microcompact_target_pct:+document.getElementById('hz-mc-pct').value,
    microcompact_recent_tools:+document.getElementById('hz-mc-rec').value,
    microcompact_min_bytes:+document.getElementById('hz-mc-min').value,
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
async function toggleSkillItem(name,scope,forceProject=false){
  const enable=forceProject?(scope!=='project'):(scope==='vault');
  const project=forceProject?true:(scope==='project');
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify({section:'skill',worktree:curWt||defaultWt,name,enable,project})});
  if(r.error)return toast(r.error);
  toast(enable?(project?`Locked $${name} to project`:`Enabled $${name}`):`Disabled $${name}`);refreshStg();
}
function invokeSkillOnce(name,refFile){
  closeSettings();
  const inp=document.getElementById('inp');if(!inp)return;
  const tag=refFile?`$${name} (load ${refFile}) `:`$${name} `;
  const cur=inp.value||'';
  inp.value=cur.trim()?`${tag}\n${cur}`:tag;
  autoGrow(inp);inp.focus();
  toast(refFile?`Loaded specimen ${refFile}`:`Inserted $${name} for this turn`);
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
async function addPresetMcp(server,cmdOrUrl,extra){
  const isHttp=/^https?:\/\//i.test(cmdOrUrl);
  const body=isHttp?{section:'mcp',worktree:curWt||defaultWt,action:'add',server,url:cmdOrUrl,headers:extra||''}:{section:'mcp',worktree:curWt||defaultWt,action:'add',server,command:cmdOrUrl,args:extra||''};
  const r=await api('/api/settings',{method:'POST',body:JSON.stringify(body)});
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
  const origHtml=btn?btn.innerHTML:'';
  const origTitle=btn?btn.title:'';
  if(btn){btn.disabled=true;btn.style.opacity='.45';btn.title='Sharpening draft…';}
  try{
    const r=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'sharpen',repo:curWt||defaultWt,draft})});
    if(r.error)return toast(r.error);
    if(r.sharpened){inp.value=r.sharpened;autoGrow(inp);saveCurDraft();syncActionBtn();inp.focus();toast('✦ Draft sharpened — review and press Enter');}
  }finally{if(btn){btn.disabled=false;btn.style.opacity='';if(origHtml)btn.innerHTML=origHtml;btn.title=origTitle;}}
}
async function runWalkthroughQuiz(target){
  toast(target?`✦ Generating Architecture Map + Quiz for ${target}…`:'✦ Generating interactive Walkthrough + 3-Question Quiz Artifact…');
  const r=await api('/api/workflows',{method:'POST',body:JSON.stringify({action:'walkthrough_artifact',repo:curWt||defaultWt,target:target||undefined,sid:curSid||undefined})});
  if(r.error)return toast(r.error);
  toast('✦ Walkthrough Artifact ready');
  if(r.id)await openPersistentArtifact(r.id,r.version);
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
  const m=CURRENCY_META[usgCurrency]||CURRENCY_META.USD;
  const v=Number(usd||0)*m.rate;
  const d=m.dec===0?0:Math.max(m.dec,digits);
  return `${m.sym}${v.toFixed(d)}`;
}
function syncUsageHeaderBtns(){
  const cb=document.getElementById('usg-cur-btn'),ub=document.getElementById('usg-unit-btn');
  const m=CURRENCY_META[usgCurrency]||CURRENCY_META.USD;
  if(cb){cb.textContent=`${m.sym} ${usgCurrency}`;cb.title='Click to cycle 16 world currencies';}
  if(ub)ub.textContent=usgUnit==='zh'?'万 / 亿':'K / M';
  document.querySelectorAll('#usg-tabs button').forEach(b=>b.classList.toggle('active',b.dataset.ut===usgTab));
}
function setUsageTab(tab){usgTab=tab;syncUsageHeaderBtns();renderUsageBody();}
function setUsageHmMode(m){usgHmMode=m;renderUsageBody();}
function toggleUsageCurrency(){
  const keys=Object.keys(CURRENCY_META);
  usgCurrency=keys[(keys.indexOf(usgCurrency)+1)%keys.length]||'USD';
  localStorage.setItem('twig_usg_cur',usgCurrency);
  syncUsageHeaderBtns();if(typeof syncQuotaRing==='function')syncQuotaRing();renderUsageBody();
}
function toggleUsageUnit(){
  usgUnit=usgUnit==='en'?'zh':'en';
  localStorage.setItem('twig_usg_unit',usgUnit);
  syncUsageHeaderBtns();renderUsageBody();
}
async function openQuickUsagePop(btn,ev,forceRefresh=false){
  if(ev&&ev.shiftKey)return openUsageModal('overview');
  const pop=document.getElementById('quick-usg-pop');if(!pop)return openUsageModal('overview');
  if(!forceRefresh&&pop.classList.contains('open')&&activePopBtn===btn){closeAllPops();return;}
  if(!usageData||forceRefresh){
    pop.innerHTML='<div style="font-size:12px;color:var(--fg-muted)">Loading summary…</div>';
    openPop('quick-usg-pop',btn,true);
  }
  const d=(!forceRefresh&&usageData)||await api('/api/usage');
  if(!d.error)usageData=d;
  if(!forceRefresh&&activePopBtn!==btn)return;
  const t=(d&&d.totals)||{};
  pop.innerHTML=`
    <div style="display:flex;flex-direction:column;gap:8px;font-size:12px">
      <div style="display:flex;justify-content:space-between;align-items:center">
        <strong>Usage Quick Overview</strong>
        <span style="font:600 12px/1 var(--font-mono);color:var(--ok)">${fmtUsgCost(t.usd||0,2)}</span>
      </div>
      <div class="kv-grid">
        <div class="kv-row"><span>Requests</span><strong>${fmtUsgNum(t.requests)}</strong></div>
        <div class="kv-row"><span>Cache hit</span><strong>${t.cache_hit_pct||0}%</strong></div>
        <div class="kv-row"><span>Input</span><strong>${fmtUsgNum(t.input_tokens)}</strong></div>
        <div class="kv-row"><span>Output</span><strong>${fmtUsgNum(t.output_tokens)}</strong></div>
        <div class="kv-row"><span>Thinking</span><strong>${fmtUsgNum(t.reasoning_tokens||0)}</strong></div>
        <div class="kv-row"><span>Keep-alives</span><strong>${t.keepalives||0}</strong></div>
      </div>
      <div style="display:flex;justify-content:space-between;gap:6px;padding-top:4px;border-top:1px solid var(--border)">
        <button class="btn-xs" onclick="openQuickUsagePop(document.getElementById('usage-top-btn'),null,true)">Refresh</button>
        <button class="btn-pri" style="height:26px;font-size:11.5px" onclick="closeAllPops();openUsageModal('overview',document.getElementById('usage-top-btn'))">Full 5-Tab Dashboard →</button>
      </div>
    </div>`;
  openPop('quick-usg-pop',btn,true);
}
function openUsageModal(tab,triggerEl){
  if(typeof closeAc==='function')closeAc();
  closeAllPops();
  lastUsageTrigger=triggerEl||lastTelTrig||document.activeElement||document.getElementById('usage-top-btn');
  if(tab)usgTab=tab;
  syncUsageHeaderBtns();
  const bd=document.getElementById('usage-modal');
  bd?.classList.add('open');
  if(bd&&window.TwigMotion)TwigMotion.animateModalFromTrigger(bd.querySelector('.stg-modal'),lastUsageTrigger);
  loadUsageDashboard();
}
function closeUsageModal(){
  const bd=document.getElementById('usage-modal');
  if(window.TwigMotion&&TwigMotion.closeModalAnimated)TwigMotion.closeModalAnimated(bd,bd?.querySelector('.stg-modal'),lastUsageTrigger);
  else bd?.classList.remove('open');
}
async function loadUsageDashboard(){
  const box=document.getElementById('usage-body');if(!box)return;
  if(!usageData)box.innerHTML=renderSkeletonCards(3);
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
function buildTurnWaterfallView(d){
  const allRecent=(d&&d.recent)||[];
  const activeReqs=(detail&&detail.telemetry&&Array.isArray(detail.telemetry.requests)&&detail.telemetry.requests.length)
    ?detail.telemetry.requests:null;
  let reqs=activeReqs;
  let sessLabel=detail?(detail.title||curSid||'Current session'):'';
  if(!reqs&&allRecent.length){
    const latestSid=allRecent[0].sid;
    reqs=allRecent.filter(r=>r.sid===latestSid).slice().reverse();
    sessLabel=allRecent[0].title||latestSid;
  }
  if(!reqs||!reqs.length){
    return '<div class="stg-card"><div class="stg-sub">Open a session or run a turn to inspect per-turn Prompt Cache waterfall and context footprint.</div></div>';
  }
  let totIn=0,totCac=0,totOut=0,totThink=0,totDur=0,peakCtx=0,breakCnt=0;
  const rows=[];
  for(let i=0;i<reqs.length;i++){
    const r=reqs[i],prev=i>0?reqs[i-1]:null;
    const inp=Number(r.input_tokens||0),cac=Math.min(inp,Number(r.cached_input_tokens||0));
    const fresh=Math.max(0,inp-cac),out=Number(r.output_tokens||0),think=Number(r.reasoning_tokens||0);
    const dur=Number(r.duration_ms||0),ttft=Number(r.ttft_ms||0);
    totIn+=inp;totCac+=cac;totOut+=out;totThink+=think;totDur+=dur;
    peakCtx=Math.max(peakCtx,inp+out);
    const hitPct=inp>0?Math.round((cac*100)/inp):0;
    let breakCause='';
    const prevHadCache=!!(prev&&Number(prev.cached_input_tokens||0)>0);
    if(i>0&&(r.cache_drop||(prevHadCache&&inp>=2000&&hitPct<60)||(prevHadCache&&fresh>=8000&&Number(prev.cached_input_tokens||0)>=2000))){
      if(r.after_compaction)breakCause='Compaction';
      else if(prev&&r.model&&prev.model&&r.model!==prev.model)breakCause='Model switch';
      else if(prev&&r.ts&&prev.ts&&(r.ts-prev.ts)>300000)breakCause='>5m TTL gap';
      else breakCause='Prefix / Context jump';
      breakCnt++;
    }
    rows.push({idx:i+1,model:r.model||'',inp,cac,fresh,out,think,dur,ttft,hitPct,retries:Number(r.retries||0),breakCause});
  }
  const maxTok=Math.max(1,...rows.map(r=>r.inp+r.out+r.think));
  const overallHit=totIn>0?Math.round((totCac*100)/totIn):0;
  const wfRows=rows.map(r=>{
    const wCac=(r.cac*100)/maxTok,wFresh=(r.fresh*100)/maxTok,wOut=(r.out*100)/maxTok,wThink=(r.think*100)/maxTok;
    const badge=r.breakCause
      ?`<span class="anom-pill" title="Prompt cache hit dropped on this turn">${esc(r.breakCause)}</span>`
      :(r.retries>0?`<span class="comp-pill" style="color:var(--warn)">RETRY ${r.retries}</span>`:`<span style="color:var(--ok);font-size:11px">${r.hitPct}% hit</span>`);
    const lat=r.dur?(r.ttft?`${fmtTtft(r.ttft)} / ${fmtTtft(r.dur)}`:fmtTtft(r.dur)):'—';
    return `<div class="wf-row${r.breakCause?' wf-break':''}">
      <span class="wf-turn">#${r.idx}</span>
      <span class="wf-model" title="${esc(r.model)}">${esc(r.model.split('/').pop()||r.model||'—')}</span>
      <div class="wf-bar-track" title="${esc(`Cache ${fmtUsgNum(r.cac)} | Fresh ${fmtUsgNum(r.fresh)} | Out ${fmtUsgNum(r.out)} | Think ${fmtUsgNum(r.think)}`)}">
        <span class="wf-seg wf-cac" style="width:${wCac.toFixed(2)}%"></span>
        <span class="wf-seg wf-fresh" style="width:${wFresh.toFixed(2)}%"></span>
        <span class="wf-seg wf-out" style="width:${wOut.toFixed(2)}%"></span>
        <span class="wf-seg wf-think" style="width:${wThink.toFixed(2)}%"></span>
      </div>
      <span class="wf-tok">${fmtUsgNum(r.inp)} / ${fmtUsgNum(r.out)}</span>
      <span class="wf-lat">${esc(lat)}</span>
      <span class="wf-diag">${badge}</span>
    </div>`;
  }).join('');
  // Top context-heavy tool results from currently open session messages (only when displaying active session)
  let heavyHtml='';
  if(activeReqs&&detail&&Array.isArray(detail.messages)){
    const callMeta={};
    for(const m of detail.messages){
      for(const tc of (m.tool_calls||[])){
        const fn=tc.function||tc;
        const nm=fn.name||tc.name||'tool';
        let argHint='';
        try{
          const a=typeof fn.arguments==='string'?JSON.parse(fn.arguments):(fn.arguments||tc.args||{});
          argHint=a.path||a.command||a.pattern||a.symbol||a.query||a.action||'';
        }catch(_){}
        callMeta[tc.id]={name:nm,arg:String(argHint).slice(0,56)};
      }
    }
    const heavy=[];
    for(const m of detail.messages){
      if(m.role==='tool'&&typeof m.content==='string'&&m.content.length>0){
        const meta=callMeta[m.tool_call_id]||{name:m.name||'tool',arg:''};
        heavy.push({name:meta.name,arg:meta.arg,chars:m.content.length,estTok:Math.round(m.content.length/4)});
      }
    }
    heavy.sort((a,b)=>b.chars-a.chars);
    const topH=heavy.slice(0,8);
    if(topH.length){
      const maxC=Math.max(1,topH[0].chars);
      heavyHtml=`<div class="stg-card">
        <div class="stg-row"><span class="stg-lbl">Top Context-Heavy Tool Calls</span><span class="stg-sub">Ranked by tool output footprint in active session</span></div>
        <div class="wf-list">${topH.map(h=>`<div class="wf-tool-row">
          <span class="wf-tool-nm">${esc(h.name)}</span>
          <span class="wf-tool-arg" title="${esc(h.arg)}">${esc(h.arg||'—')}</span>
          <div class="wf-bar-track"><span class="wf-seg wf-fresh" style="width:${((h.chars*100)/maxC).toFixed(1)}%"></span></div>
          <span class="wf-tok">~${fmtUsgNum(h.estTok)} tok (${fmtUsgNum(h.chars)} B)</span>
        </div>`).join('')}</div>
      </div>`;
    }
  }
  return `
    <div class="usg-kpis">
      <div class="usg-kpi"><span class="usg-kpi-v">${rows.length}</span><span class="usg-kpi-l">Model Turns</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v" style="color:var(--ok)">${overallHit}%</span><span class="usg-kpi-l">Session Cache Hit</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v" style="color:${breakCnt>0?'var(--err)':'var(--fg)'}">${breakCnt}</span><span class="usg-kpi-l">Cache-Break Turns</span></div>
      <div class="usg-kpi"><span class="usg-kpi-v">${fmtUsgNum(peakCtx)}</span><span class="usg-kpi-l">Peak Turn Tokens (${totDur?fmtTtft(totDur):'—'})</span></div>
    </div>
    <div class="stg-card">
      <div class="stg-row">
        <span class="stg-lbl">Turn Waterfall — ${esc(sessLabel)}</span>
        <span class="wf-legend"><span><i class="wf-dot wf-cac"></i>Cache Read</span><span><i class="wf-dot wf-fresh"></i>Fresh Input</span><span><i class="wf-dot wf-out"></i>Output</span><span><i class="wf-dot wf-think"></i>Thinking</span></span>
      </div>
      <div class="wf-list">${wfRows}</div>
    </div>
    ${heavyHtml}`;
}
function renderUsageBody(){
  const box=document.getElementById('usage-body');if(!box||!usageData)return;
  const d=usageData,t=d.totals||{},daily=d.daily||[],mRows=d.models||[],pRows=d.projects||[],errs=d.errors||[],pricing=d.pricing||[];
  if(usgTab==='waterfall'){box.innerHTML=buildTurnWaterfallView(d);return;}
  const recent=(d.recent||[]).filter(r=>(!usgProjFilter||r.project===usgProjFilter)&&(!usgModelFilter||r.model===usgModelFilter));
  const filterStrip=(usgProjFilter||usgModelFilter)?`<div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
    ${usgProjFilter?`<button class="f-pill active" onclick="usgProjFilter='';renderUsageBody()">Project: ${esc(usgProjFilter)} ×</button>`:''}
    ${usgModelFilter?`<button class="f-pill active" onclick="usgModelFilter='';renderUsageBody()">Model: ${esc(usgModelFilter)} ×</button>`:''}
  </div>`:'';
  if(usgTab==='requests'){
    box.innerHTML=`${filterStrip}<div class="stg-card">
      <div class="stg-row"><span class="stg-lbl">Recent Model Requests (${recent.length})</span><span class="stg-sub">Click any row to open session</span></div>
      ${recent.length?`<div style="overflow-x:auto"><table class="usg-tbl">
        <thead><tr><th>Time</th><th>Session</th><th>Model</th><th>In / Cached / Out / Think</th><th>TTFT</th><th>Cost</th><th>Flags</th></tr></thead>
        <tbody>${recent.map(r=>{
          const tm=r.ts?new Date(r.ts).toLocaleString([],{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'}):'—';
          const flags=[
            r.cache_drop?'<span class="anom-pill">CACHE DROP</span>':'',
            r.retries>0?`<span class="comp-pill" style="color:var(--warn)">RETRY ${r.retries}</span>`:'',
            r.after_compaction?'<span class="comp-pill">COMPACTED</span>':'',
          ].filter(Boolean).join(' ')||'<span style="color:var(--ok)">OK</span>';
          return `<tr style="cursor:pointer" data-sid="${esc(r.sid)}" onclick="closeUsageModal();openSid(this.dataset.sid,true)">
            <td style="color:var(--fg-muted)">${esc(tm)}</td>
            <td style="color:var(--fg);max-width:190px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(r.title||r.sid)}</td>
            <td>${esc(r.model)}</td>
            <td>${fmtUsgNum(r.input_tokens)} / ${fmtUsgNum(r.cached_input_tokens)} / ${fmtUsgNum(r.output_tokens)} / ${fmtUsgNum(r.reasoning_tokens||0)}</td>
            <td>${r.ttft_ms?fmtTtft(r.ttft_ms):'—'}</td>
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
      <div class="stg-row"><span class="stg-lbl">Tool Exits, Stream Stalls &amp; Guard Trips (${errs.length})</span><span class="stg-sub">Retries: ${t.retries||0} | Stream stalls: ${t.stream_stalls||0} | &lt;5m cache drops: ${t.cache_anomalies||0}</span></div>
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
      <div class="stg-row"><span class="stg-lbl">Per-Model Share, TTFT &amp; Cache Efficiency</span>${usgModelFilter?`<button class="f-pill active" onclick="usgModelFilter='';renderUsageBody()">Model: ${esc(usgModelFilter)} ×</button>`:'<span class="stg-sub">Click a model row to drill into Requests</span>'}</div>
      ${mRows.length?`<div style="overflow-x:auto"><table class="usg-tbl">
        <thead><tr><th>Model</th><th>Reqs</th><th>Input</th><th>Cache %</th><th>Output</th><th>Think</th><th>Avg TTFT</th><th>Drops</th><th>Spend</th></tr></thead>
        <tbody>${mRows.map(m=>{
          const ttftTip=m.avg_ttft_ms?`Avg ${fmtTtft(m.avg_ttft_ms)} | P50 ${fmtTtft(m.p50_ttft_ms)} | P90 ${fmtTtft(m.p90_ttft_ms)}`:'';
          return `<tr style="cursor:pointer;background:${usgModelFilter===m.model?'var(--active)':''}" data-mdl="${esc(m.model)}" onclick="usgModelFilter=usgModelFilter===this.dataset.mdl?'':this.dataset.mdl;if(usgModelFilter)setUsageTab('requests');else renderUsageBody()">
          <td style="color:var(--fg)">${esc(m.model)}</td>
          <td>${fmtUsgNum(m.requests)}</td>
          <td>${fmtUsgNum(m.input_tokens)}</td>
          <td style="color:${(m.cache_hit_pct||0)>=50?'var(--ok)':'var(--fg-dim)'}">${m.cache_hit_pct||0}%</td>
          <td>${fmtUsgNum(m.output_tokens)}</td>
          <td>${fmtUsgNum(m.reasoning_tokens||0)}</td>
          <td ${ttftTip?`title="${esc(ttftTip)}"`:''}>${m.avg_ttft_ms?fmtTtft(m.avg_ttft_ms):'—'}</td>
          <td>${m.cache_drops?`<span class="anom-pill">${m.cache_drops}</span>`:'0'}</td>
          <td>${fmtUsgCost(m.usd||0,3)}</td>
        </tr>`;}).join('')}</tbody>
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
const sideChatBySid=Object.create(null);
const SIDE_CHAT_PROMPTS=[
  {label:'Explain current diff',q:'Briefly explain what the uncommitted changes in this workspace do and flag any subtle risks.'},
  {label:'Summarize thread decisions',q:'Summarize the key decisions, files changed, and open items in this thread in 4 concise bullets.'},
  {label:'Spot edge cases & bugs',q:'What edge cases, race conditions, or failure modes could break what we just discussed?'},
  {label:'Draft commit message',q:'Draft a concise, conventional commit message for the current changes.'}
];
function autoSizeSideInput(el){
  if(!el)return;
  el.style.height='auto';
  el.style.height=Math.min(112,Math.max(24,el.scrollHeight))+'px';
}
function renderSideChat(){
  const box=document.getElementById('sc-body');
  const clr=document.getElementById('sc-clear-btn');
  if(!box)return;
  const key=curSid||'__draft__';
  const list=sideChatBySid[key]||[];
  if(clr)clr.style.display=list.length?'inline-flex':'none';
  if(!list.length){
    const title=((detail&&detail.title)||'Current thread').trim();
    const hasThread=!!curSid;
    box.innerHTML=`<div class="sc-empty">
      <div class="sc-empty-ico"><svg viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg></div>
      <div class="sc-empty-title">${hasThread?'Ask alongside this thread':'Open or start a thread first'}</div>
      <div class="sc-empty-sub">${hasThread?`Reads <strong>${esc(title)}</strong> and workspace context without adding anything to main history.`:'Side Chat inspects your active thread without polluting its transcript.'}</div>
      <div class="sc-sug-list">${SIDE_CHAT_PROMPTS.map((p,i)=>`<button type="button" class="sc-sug-btn" ${hasThread?'':'disabled'} onclick="askSideChat(SIDE_CHAT_PROMPTS[${i}].q)"><span>${esc(p.label)}</span><span class="sc-sug-arr">↗</span></button>`).join('')}</div>
    </div>`;
    return;
  }
  box.innerHTML=list.map((it,idx)=>{
    const body=it.pending
      ?`<div class="sc-a sc-pending"><span class="shimmer">Thinking with thread context…</span></div>`
      :`<div class="sc-a-wrap">
          <div class="sc-a${it.error?' sc-err':''}">${it.error?esc(it.error):fmtMd(it.a||'')}</div>
          ${it.error?'':`<div class="sc-a-acts">
            <button type="button" class="sc-act-btn" onclick="copySideAnswer(${idx})" title="Copy answer">Copy</button>
            <button type="button" class="sc-act-btn" onclick="sendSideAnswerToMain(${idx})" title="Insert into main composer">↳ Use in main</button>
          </div>`}
        </div>`;
    return `<div class="sc-turn"><div class="sc-q">${esc(it.q)}</div>${body}</div>`;
  }).join('');
  box.scrollTop=box.scrollHeight;
}
function clearSideChat(){
  const key=curSid||'__draft__';
  delete sideChatBySid[key];
  renderSideChat();
}
function copySideAnswer(idx){
  const list=sideChatBySid[curSid||'__draft__']||[];
  const it=list[idx];
  if(!it||!it.a)return;
  navigator.clipboard?.writeText(it.a).then(()=>toast('Copied side answer')).catch(()=>toast('Copy failed'));
}
function sendSideAnswerToMain(idx){
  const list=sideChatBySid[curSid||'__draft__']||[];
  const it=list[idx];
  const main=document.getElementById('inp');
  if(!it||!it.a||!main)return;
  const prefix=main.value.trim()?main.value.trimEnd()+'\n\n':'';
  main.value=prefix+it.a.trim();
  if(typeof autoSize==='function')autoSize();
  main.focus();
  toast('Inserted into main composer');
}
async function askSideChat(presetQ){
  if(!curSid)return toast('Open a thread first to ask contextual Side Chat');
  const inp=document.getElementById('sc-in');
  const q=String(typeof presetQ==='string'?presetQ:(inp?inp.value:'')).trim();
  if(!q)return;
  if(inp&&typeof presetQ!=='string'){inp.value='';autoSizeSideInput(inp);}
  const key=curSid;
  if(!sideChatBySid[key])sideChatBySid[key]=[];
  const entry={q,a:'',error:'',pending:true};
  sideChatBySid[key].push(entry);
  renderSideChat();
  const btn=document.getElementById('sc-send-btn');
  if(btn)btn.disabled=true;
  try{
    const r=await api('/api/rpc',{method:'POST',body:JSON.stringify({sid:key,worktree:curWt,method:'session.btw',params:{question:q}})});
    entry.pending=false;
    if(r.error)entry.error=r.error;
    else entry.a=r.answer||'';
  }catch(e){
    entry.pending=false;
    entry.error=String(e&&e.message||e||'Request failed');
  }finally{
    if(btn)btn.disabled=false;
    if(curSid===key)renderSideChat();
  }
}
/* Multi-Tab Live Background Task Output & Interactive Shell Dock */
let termTabs=[{id:'shell-1',kind:'shell',label:'Shell 1',cmd:'',status:'idle',lines:[]}];
let activeTermTabId='shell-1';
let nextShellTabSeq=2,nextPtyTabSeq=1,ptyResizeTm=null;
let termStickToBottom=true,termSearchOpen=false,termSearchQ='',termMatchIdx=0,termMatchCount=0;
const ANSI_16=['#1e232c','#f87171','#34d399','#fbbf24','#60a5fa','#c084fc','#22d3ee','#e2e8f0','#64748b','#fca5a5','#6ee7b7','#fde68a','#93c5fd','#d8b4fe','#67e8f9','#ffffff'];
function ansi256Hex(n){
  if(n<16)return ANSI_16[n]||'#dce3ee';
  if(n>=232){const g=8+(n-232)*10;return `rgb(${g},${g},${g})`;}
  const idx=n-16,r=Math.floor(idx/36),g=Math.floor((idx%36)/6),b=idx%6;
  const ch=v=>v?55+v*40:0;
  return `rgb(${ch(r)},${ch(g)},${ch(b)})`;
}
function renderAnsiPtyBuffer(raw,searchQ){
  let src=String(raw||'').replace(/\x1b\][\s\S]*?(?:\x07|\x1b\\)/g,'');
  const clrIdx=Math.max(src.lastIndexOf('\x1b[2J'),src.lastIndexOf('\x1b[3J'));
  if(clrIdx>=0)src=src.slice(clrIdx+4);
  src=src.replace(/\x1b\[\?[0-9;]*[a-zA-Z]/g,'').replace(/\r\n/g,'\n');
  const lines=[[]];
  let row=0,col=0,st={fg:'',bold:false,dim:false,ul:false};
  const cloneSt=()=>({fg:st.fg,bold:st.bold,dim:st.dim,ul:st.ul});
  for(let i=0;i<src.length;i++){
    const ch=src[i];
    if(ch==='\x1b'&&src[i+1]==='['){
      let j=i+2;
      while(j<src.length&&!/[A-Za-z]/.test(src[j]))j++;
      const params=src.slice(i+2,j),cmd=src[j]||'';
      i=j;
      if(cmd==='K'){
        if(!params||params==='0')lines[row].length=col;
        else if(params==='2'){lines[row]=[];col=0;}
      }else if(cmd==='m'){
        const codes=(params===''?[0]:params.split(';').map(x=>parseInt(x||'0',10)));
        for(let k=0;k<codes.length;k++){
          const c=codes[k];
          if(c===0)st={fg:'',bold:false,dim:false,ul:false};
          else if(c===1)st.bold=true;
          else if(c===2)st.dim=true;
          else if(c===4)st.ul=true;
          else if(c===22){st.bold=false;st.dim=false;}
          else if(c===24)st.ul=false;
          else if(c===39)st.fg='';
          else if(c>=30&&c<=37)st.fg=ANSI_16[c-30];
          else if(c>=90&&c<=97)st.fg=ANSI_16[c-82];
          else if(c===38&&codes[k+1]===5&&codes[k+2]!=null){st.fg=ansi256Hex(codes[k+2]);k+=2;}
          else if(c===38&&codes[k+1]===2&&codes[k+4]!=null){st.fg=`rgb(${codes[k+2]|0},${codes[k+3]|0},${codes[k+4]|0})`;k+=4;}
        }
      }
      continue;
    }
    if(ch==='\n'){row++;if(!lines[row])lines[row]=[];col=0;continue;}
    if(ch==='\r'){col=0;continue;}
    if(ch==='\b'){if(col>0)col--;continue;}
    if(ch<'\x20'&&ch!=='\t')continue;
    lines[row][col]={c:ch,s:cloneSt()};
    col++;
  }
  const tail=lines.slice(-600);
  const ql=(searchQ||'').trim().toLowerCase();
  let mSeen=0;
  const html=tail.map(cells=>{
    if(!cells||!cells.length)return '';
    if(ql){
      const plain=cells.map(x=>x?x.c:' ').join('');
      const low=plain.toLowerCase();
      let pos=0,buf='';
      while(true){
        const hit=low.indexOf(ql,pos);
        if(hit<0){buf+=esc(plain.slice(pos));break;}
        buf+=esc(plain.slice(pos,hit));
        buf+=`<mark class="tdk-hl${mSeen===termMatchIdx?' cur':''}">${esc(plain.slice(hit,hit+ql.length))}</mark>`;
        mSeen++;pos=hit+ql.length;
      }
      return buf;
    }
    let out='',curKey='',seg='';
    const flush=()=>{
      if(!seg)return;
      out+=curKey?`<span style="${curKey}">${esc(seg)}</span>`:esc(seg);
      seg='';
    };
    for(let k=0;k<cells.length;k++){
      const cell=cells[k];
      if(!cell){if(curKey){flush();curKey='';}seg+=' ';continue;}
      const css=(cell.s.fg?`color:${cell.s.fg};`:'')+(cell.s.bold?'font-weight:600;':'')+(cell.s.dim?'opacity:.68;':'')+(cell.s.ul?'text-decoration:underline;':'');
      if(css!==curKey){flush();curKey=css;}
      seg+=cell.c;
    }
    flush();
    return out;
  }).join('\n');
  termMatchCount=mSeen;
  const cntEl=document.getElementById('tdk-search-cnt');
  if(cntEl)cntEl.textContent=ql?(mSeen?`${Math.min(termMatchIdx+1,mSeen)}/${mSeen}`:'0/0'):'';
  return html;
}
function measurePtyDims(){
  const out=document.getElementById('td-out');
  if(!out||!out.clientWidth||!out.clientHeight)return{cols:100,rows:28};
  return{
    cols:Math.max(24,Math.min(320,Math.floor((out.clientWidth-26)/7.3))),
    rows:Math.max(8,Math.min(160,Math.floor((out.clientHeight-20)/18.2))),
  };
}
async function openWebPtyTab(initialCmd){
  const dims=measurePtyDims();
  const r=await api('/api/pty',{method:'POST',body:JSON.stringify({action:'open',worktree:curWt||defaultWt,cols:dims.cols,rows:dims.rows,command:initialCmd||undefined})});
  if(r.error)return toast(r.error);
  const tab={id:r.id,ptyId:r.id,kind:'pty',label:`PTY ${nextPtyTabSeq++}`,cwd:r.cwd||curWt||defaultWt,cmd:r.shell||'pty',status:r.running===false?'ok':'run',output:r.buffer||''};
  termTabs.push(tab);
  activeTermTabId=tab.id;
  syncTermLiveBadge();
  renderTerminalOut();
  setTimeout(()=>document.getElementById('td-out')?.focus(),30);
}
async function sendPtyRaw(data){
  const active=getActiveTermTab();
  if(!active||active.kind!=='pty'||!active.ptyId||!data)return;
  const r=await api('/api/pty',{method:'POST',body:JSON.stringify({action:'input',id:active.ptyId,data})});
  if(r.error)toast(r.error);
}
function onTermInputKey(e){
  if(e.isComposing||e.keyCode===229)return;
  const active=getActiveTermTab();
  const inp=e.target;
  if(active&&active.kind==='pty'){
    if(e.ctrlKey&&!e.metaKey&&!e.altKey){
      const k=e.key.toLowerCase();
      if(k==='c'&&inp.selectionStart===inp.selectionEnd){e.preventDefault();sendPtyRaw('\x03');return;}
      if(k==='d'){e.preventDefault();sendPtyRaw('\x04');return;}
      if(k==='l'){e.preventDefault();sendPtyRaw('\x0c');return;}
    }
    if(e.key==='Tab'){e.preventDefault();sendPtyRaw((inp.value||'')+'\t');inp.value='';return;}
    if(!inp.value&&(e.key==='ArrowUp'||e.key==='ArrowDown')){
      e.preventDefault();
      sendPtyRaw(e.key==='ArrowUp'?'\x1b[A':'\x1b[B');
      return;
    }
    if(e.key==='Enter'){
      e.preventDefault();
      sendPtyRaw((inp.value||'')+'\r');
      inp.value='';
    }
    return;
  }
  if(e.key==='Enter'){
    e.preventDefault();
    runQuickCmd(inp.value);
    inp.value='';
  }
}
function ingestLivePtyOutput(ptyId,chunk){
  if(!ptyId||!chunk)return;
  const tab=termTabs.find(t=>t.kind==='pty'&&t.ptyId===ptyId);
  if(!tab)return;
  tab.output=((tab.output||'')+chunk).slice(-96000);
  if(termOpen&&activeTermTabId===tab.id)renderTerminalOut();
}
function ingestLivePtyExit(ptyId,exitCode){
  const tab=termTabs.find(t=>t.kind==='pty'&&t.ptyId===ptyId);
  if(!tab)return;
  tab.status=(exitCode===0||exitCode==null)?'ok':'err';
  tab.exitCode=exitCode;
  tab.output=(tab.output||'')+`\n[process exited: ${exitCode??0}]\n`;
  syncTermLiveBadge();
  if(termOpen&&activeTermTabId===tab.id)renderTerminalOut();
}
async function rehydratePtyTabs(){
  const r=await api('/api/pty');
  if(!r||!Array.isArray(r.sessions))return;
  let changed=false;
  for(const s of r.sessions){
    if(!s.running)continue;
    let tab=termTabs.find(t=>t.kind==='pty'&&t.ptyId===s.id);
    const full=await api('/api/pty?id='+encodeURIComponent(s.id));
    if(!tab){
      tab={id:s.id,ptyId:s.id,kind:'pty',label:`PTY ${nextPtyTabSeq++}`,cwd:s.cwd||'',cmd:s.shell||'pty',status:'run',output:(full&&full.buffer)||''};
      termTabs.push(tab);
      changed=true;
    }else if(full&&typeof full.buffer==='string'){
      tab.output=full.buffer;
      changed=true;
    }
  }
  if(changed){syncTermLiveBadge();if(termOpen)renderTerminalOut();}
}
function syncTermFollowBtn(){
  const btn=document.getElementById('tdk-follow-btn');
  if(btn)btn.classList.toggle('show',!termStickToBottom);
}
function followTerminalLive(){
  const out=document.getElementById('td-out');
  termStickToBottom=true;
  syncTermFollowBtn();
  if(out)out.scrollTo({top:out.scrollHeight,behavior:'smooth'});
}
function toggleTermSearch(force){
  termSearchOpen=typeof force==='boolean'?force:!termSearchOpen;
  const bar=document.getElementById('tdk-search'),inp=document.getElementById('tdk-search-in');
  if(bar)bar.style.display=termSearchOpen?'flex':'none';
  document.getElementById('tdk-find-btn')?.classList.toggle('active',termSearchOpen);
  if(termSearchOpen){setTimeout(()=>{inp?.focus();inp?.select();},20);}
  else{termSearchQ='';termMatchIdx=0;termMatchCount=0;renderTerminalOut();}
}
function onTermSearchInput(val){
  termSearchQ=String(val||'');
  termMatchIdx=0;
  renderTerminalOut();
  scrollToTermMatch();
}
function stepTermSearch(delta){
  if(!termMatchCount)return;
  termMatchIdx=(termMatchIdx+delta+termMatchCount)%termMatchCount;
  renderTerminalOut();
  scrollToTermMatch();
}
function onTermSearchKey(e){
  if(e.isComposing||e.keyCode===229)return;
  if(e.key==='Escape'){e.preventDefault();toggleTermSearch(false);}
  else if(e.key==='Enter'){e.preventDefault();stepTermSearch(e.shiftKey?-1:1);}
}
function scrollToTermMatch(){
  const cur=document.querySelector('#td-out .tdk-hl.cur');
  if(cur){termStickToBottom=false;syncTermFollowBtn();cur.scrollIntoView({block:'center',behavior:'smooth'});}
}
function initTermDockPolish(){
  const out=document.getElementById('td-out');
  if(out&&!out.dataset.scrollBound){
    out.dataset.scrollBound='1';
    out.addEventListener('scroll',()=>{
      const near=(out.scrollHeight-out.scrollTop-out.clientHeight)<36;
      if(near!==termStickToBottom){termStickToBottom=near;syncTermFollowBtn();}
    },{passive:true});
    out.addEventListener('keydown',e=>{
      const active=getActiveTermTab();
      if(!active||active.kind!=='pty'||e.isComposing||e.keyCode===229)return;
      if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='c'&&String(window.getSelection?.()||'').length>0)return;
      if(e.metaKey)return;
      let seq='';
      if(e.ctrlKey&&e.key.length===1){
        const code=e.key.toUpperCase().charCodeAt(0);
        if(code>=64&&code<=95)seq=String.fromCharCode(code-64);
      }else if(e.key==='Enter')seq='\r';
      else if(e.key==='Backspace')seq='\x7f';
      else if(e.key==='Tab')seq='\t';
      else if(e.key==='Escape')seq='\x1b';
      else if(e.key==='ArrowUp')seq='\x1b[A';
      else if(e.key==='ArrowDown')seq='\x1b[B';
      else if(e.key==='ArrowRight')seq='\x1b[C';
      else if(e.key==='ArrowLeft')seq='\x1b[D';
      else if(e.key==='Delete')seq='\x1b[3~';
      else if(e.key.length===1&&!e.altKey)seq=e.key;
      if(seq){e.preventDefault();sendPtyRaw(seq);}
    });
    out.addEventListener('paste',e=>{
      const active=getActiveTermTab();
      if(!active||active.kind!=='pty')return;
      const txt=e.clipboardData?.getData('text/plain')||'';
      if(txt){e.preventDefault();sendPtyRaw(txt);}
    });
    if(typeof ResizeObserver==='function'){
      new ResizeObserver(()=>{
        const active=getActiveTermTab();
        if(!termOpen||!active||active.kind!=='pty'||active.status!=='run')return;
        clearTimeout(ptyResizeTm);
        ptyResizeTm=setTimeout(()=>{
          const d=measurePtyDims();
          api('/api/pty',{method:'POST',body:JSON.stringify({action:'resize',id:active.ptyId,cols:d.cols,rows:d.rows})}).catch(()=>{});
        },140);
      }).observe(out);
    }
  }
  const tabs=document.getElementById('tdk-tabs');
  if(tabs&&!tabs.dataset.wheelBound){
    tabs.dataset.wheelBound='1';
    tabs.addEventListener('wheel',e=>{
      if(Math.abs(e.deltaY)>Math.abs(e.deltaX)){e.preventDefault();tabs.scrollLeft+=e.deltaY;}
    },{passive:false});
  }
}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',initTermDockPolish);
else initTermDockPolish();
function fmtCmdHighlight(cmd){
  const s=String(cmd||'').trim();
  if(!s)return '';
  const idx=s.search(/\s/);
  if(idx<0)return `<span class="tdk-cmd-bin">${esc(s)}</span>`;
  return `<span class="tdk-cmd-bin">${esc(s.slice(0,idx))}</span>${esc(s.slice(idx))}`;
}
function renderNumberedLines(text,isErr=false){
  const raw=String(text||'').replace(/\r\n/g,'\n');
  termMatchCount=0;
  const cntEl=document.getElementById('tdk-search-cnt');
  if(!raw){
    if(cntEl)cntEl.textContent='';
    return '<div class="tdk-line"><span class="tdk-ln">1</span><span class="tdk-txt" style="color:#6b7488">Waiting for output…</span></div>';
  }
  const lines=raw.split('\n');
  if(lines.length>1&&lines[lines.length-1]==='')lines.pop();
  const q=termSearchOpen?termSearchQ.trim():'';
  const ql=q.toLowerCase();
  let mSeen=0;
  const tail=lines.slice(-600),baseLn=Math.max(0,lines.length-tail.length);
  const html=tail.map((ln,i)=>{
    let rendered;
    if(ql){
      const low=ln.toLowerCase();
      let pos=0,buf='';
      while(true){
        const hit=low.indexOf(ql,pos);
        if(hit<0){buf+=esc(ln.slice(pos));break;}
        buf+=esc(ln.slice(pos,hit));
        const isCur=mSeen===termMatchIdx;
        buf+=`<mark class="tdk-hl${isCur?' cur':''}">${esc(ln.slice(hit,hit+ql.length))}</mark>`;
        mSeen++;
        pos=hit+ql.length;
      }
      rendered=buf;
    }else rendered=esc(ln);
    return `<div class="tdk-line"><span class="tdk-ln">${baseLn+i+1}</span><span class="tdk-txt${isErr?' err':''}">${rendered}</span></div>`;
  }).join('');
  termMatchCount=mSeen;
  if(cntEl)cntEl.textContent=ql?(mSeen?`${Math.min(termMatchIdx+1,mSeen)}/${mSeen}`:'0/0'):'';
  return html;
}
function syncTermLiveBadge(){
  const anyRun=termTabs.some(t=>(t.kind==='task'||t.kind==='pty')&&t.status==='run');
  document.getElementById('term-btn')?.classList.toggle('has-live',anyRun);
}
function getActiveTermTab(){
  let t=termTabs.find(x=>x.id===activeTermTabId);
  if(!t){t=termTabs[0];activeTermTabId=t?t.id:'shell-1';}
  return t;
}
function selectTermTab(id){
  activeTermTabId=id;
  renderTerminalOut();
}
function closeTermTab(id,e){
  if(e)e.stopPropagation();
  if(termTabs.length<=1)return;
  const victim=termTabs.find(t=>t.id===id);
  if(victim&&victim.kind==='pty'&&victim.ptyId){
    api('/api/pty',{method:'POST',body:JSON.stringify({action:'close',id:victim.ptyId})}).catch(()=>{});
  }
  termTabs=termTabs.filter(t=>t.id!==id);
  if(activeTermTabId===id)activeTermTabId=termTabs[termTabs.length-1].id;
  syncTermLiveBadge();
  renderTerminalOut();
}
function addInteractiveTermTab(){
  const id='shell-'+(nextShellTabSeq++);
  termTabs.push({id,kind:'shell',label:`Shell ${nextShellTabSeq-1}`,cmd:'',status:'idle',lines:[]});
  activeTermTabId=id;
  renderTerminalOut();
  document.getElementById('td-in')?.focus();
}
function copyActiveTermCmd(){
  const t=getActiveTermTab();
  if(t&&t.cmd)copyText(t.cmd,'Copied command');
}
function ingestLiveToolStart(sid,id,tool,args){
  if(tool!=='bash'&&tool!=='run_command')return;
  const cmd=(args&&(args.command||args.cmd))||'';
  if(!cmd)return;
  const tid='task-'+(id||Date.now());
  const shortLbl=String((args&&args.description)||cmd).trim().replace(/\s+/g,' ').slice(0,28);
  const existing=termTabs.find(t=>t.id===tid);
  if(existing){existing.cmd=cmd;existing.status='run';}
  else{
    termTabs.push({id:tid,sid,kind:'task',label:shortLbl||'Task',cmd,status:'run',output:''});
    if(termTabs.length>12)termTabs=termTabs.slice(-12);
  }
  if(!curSid||sid===curSid)activeTermTabId=tid;
  syncTermLiveBadge();
  if(termOpen)renderTerminalOut();
}
function ingestLiveToolOutput(sid,id,chunk){
  if(!chunk)return;
  const tid=id?('task-'+id):null;
  let tab=(tid&&termTabs.find(t=>t.id===tid))||[...termTabs].reverse().find(t=>t.kind==='task'&&t.status==='run'&&(!sid||t.sid===sid));
  if(!tab){
    const fid=tid||('task-live-'+Date.now());
    tab={id:fid,sid,kind:'task',label:'Background Task',cmd:'',status:'run',output:''};
    termTabs.push(tab);
    if(!curSid||sid===curSid)activeTermTabId=fid;
  }
  tab.output=((tab.output||'')+chunk).slice(-120000);
  syncTermLiveBadge();
  if(termOpen&&activeTermTabId===tab.id)renderTerminalOut();
}
function ingestLiveToolDone(sid,id,exitCode){
  const tid=id?('task-'+id):null;
  const tab=(tid&&termTabs.find(t=>t.id===tid))||[...termTabs].reverse().find(t=>t.kind==='task'&&t.status==='run'&&(!sid||t.sid===sid));
  if(!tab)return;
  tab.status=(exitCode===0||exitCode==null)?'ok':'err';
  tab.exitCode=exitCode;
  syncTermLiveBadge();
  if(termOpen)renderTerminalOut();
}
function ingestLiveSessionSettled(sid){
  let changed=false;
  for(const t of termTabs){
    if(t.kind==='task'&&t.status==='run'&&(!sid||!t.sid||t.sid===sid)){t.status='ok';changed=true;}
  }
  if(changed){syncTermLiveBadge();if(termOpen)renderTerminalOut();}
}
function renderTerminalOut(){
  const out=document.getElementById('td-out'),cwdEl=document.getElementById('td-cwd'),fixSlot=document.getElementById('td-fix-slot');
  const tabsEl=document.getElementById('tdk-tabs'),subTtl=document.getElementById('tdk-sub-title');
  const cmdCard=document.getElementById('tdk-cmd-card'),cmdTxt=document.getElementById('tdk-cmd-txt');
  const active=getActiveTermTab();
  if(tabsEl){
    tabsEl.innerHTML=termTabs.map(t=>{
      const dotCls=t.status==='run'?'run':t.status==='ok'?'ok':t.status==='err'?'err':'';
      const canClose=termTabs.length>1;
      return `<div class="tdk-tab${t.id===active.id?' active':''}" onclick="selectTermTab('${esc(t.id)}')" title="${esc(t.cmd||t.label)}">
        <span class="tdk-dot ${dotCls}"></span>
        <span class="tdk-tab-lbl">${esc(t.label)}</span>
        ${canClose?`<button class="tdk-tab-x" onclick="closeTermTab('${esc(t.id)}',event)" title="Close tab">&times;</button>`:''}
      </div>`;
    }).join('');
  }
  if(cwdEl&&termCwd)cwdEl.textContent=baseName(termCwd)||termCwd;
  if(fixSlot){
    fixSlot.innerHTML=lastFailedCmd?`<button class="tdk-mini-btn" style="color:#fca5a5;border-color:rgba(248,113,113,.45)" onclick="fixTerminalInChat()">✦ Fix (exit ${lastFailedCmd.code})</button>`:'';
  }
  if(subTtl)subTtl.textContent=active.kind==='pty'?'Streaming PTY (openpty)':active.kind==='task'?'Background Task Output':'Interactive Shell';
  const ptyKeys=document.getElementById('td-pty-keys'),qStat=document.getElementById('td-q-stat'),qTest=document.getElementById('td-q-test'),tdIn=document.getElementById('td-in'),tdPr=document.getElementById('td-prompt');
  if(ptyKeys)ptyKeys.style.display=active.kind==='pty'?'inline-flex':'none';
  if(qStat)qStat.style.display=active.kind==='pty'?'none':'';
  if(qTest)qTest.style.display=active.kind==='pty'?'none':'';
  if(tdPr)tdPr.textContent=active.kind==='pty'?'›':'$';
  if(tdIn)tdIn.placeholder=active.kind==='pty'?'Send line to PTY (or click output pane above for direct keystrokes)…':'Run command in worktree (cd persists, @terminal attaches output)…';
  if(!out)return;
  initTermDockPolish();
  out.classList.toggle('pty-live',active.kind==='pty');
  out.tabIndex=active.kind==='pty'?0:-1;
  if(active.kind==='pty'){
    if(cmdCard)cmdCard.style.display='none';
    if(cwdEl&&active.cwd)cwdEl.textContent=baseName(active.cwd)||active.cwd;
    const prevTop=out.scrollTop;
    const q=termSearchOpen?termSearchQ:'';
    out.innerHTML=(renderAnsiPtyBuffer(active.output||'',q)||'<span style="color:#6b7488">Connected to openpty…</span>')+(active.status==='run'?'<span class="tdk-pty-cur"></span>':'');
    if(termStickToBottom)out.scrollTop=out.scrollHeight;
    else out.scrollTop=prevTop;
    syncTermFollowBtn();
    return;
  }
  if(active.kind==='task'){
    if(cmdCard&&cmdTxt){
      cmdCard.style.display=active.cmd?'flex':'none';
      if(active.cmd)cmdTxt.innerHTML=fmtCmdHighlight(active.cmd);
    }
    const prevTop=out.scrollTop;
    out.innerHTML=renderNumberedLines(active.output||'',active.status==='err');
    if(termStickToBottom)out.scrollTop=out.scrollHeight;
    else out.scrollTop=prevTop;
    syncTermFollowBtn();
    return;
  }
  const hist=active.id==='shell-1'?termHist:(active.hist||[]);
  const lastEntry=hist.length?hist[hist.length-1]:null;
  if(cmdCard&&cmdTxt){
    cmdCard.style.display=lastEntry?'flex':'none';
    if(lastEntry){active.cmd=lastEntry.cmd;cmdTxt.innerHTML=fmtCmdHighlight(lastEntry.cmd);}
  }
  if(!hist.length){
    out.innerHTML='<div class="tdk-line"><span class="tdk-ln">1</span><span class="tdk-txt" style="color:#788296">Ready. Stateful worktree shell (cd persists; mention @terminal in chat).</span></div>';
    syncTermFollowBtn();
    return;
  }
  const combined=hist.slice(-10).map(h=>{
    const body=((h.stdout||'')+(h.stderr?'\n'+h.stderr:'')).trimEnd();
    return `$ ${h.cmd}  [exit ${h.exit_code}]${body?'\n'+body:''}`;
  }).join('\n\n');
  const prevTop=out.scrollTop;
  out.innerHTML=renderNumberedLines(combined,!!(lastEntry&&lastEntry.exit_code!==0));
  if(termStickToBottom)out.scrollTop=out.scrollHeight;
  else out.scrollTop=prevTop;
  syncTermFollowBtn();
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
  rehydratePtyTabs();
}
async function clearTerminal(){
  const active=getActiveTermTab();
  if(active.kind==='pty'){
    active.output='';
    if(active.ptyId)await api('/api/pty',{method:'POST',body:JSON.stringify({action:'clear',id:active.ptyId})});
    renderTerminalOut();
    return;
  }
  if(active.kind==='task'){active.output='';renderTerminalOut();return;}
  if(active.id==='shell-1'){
    const r=await api('/api/terminal',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,action:'clear'})});
    termHist=[];lastFailedCmd=null;if(r.cwd)termCwd=r.cwd;
  }else{
    active.hist=[];active.cmd='';
  }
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
  let active=getActiveTermTab();
  if(active.kind==='task'){
    active=termTabs.find(t=>t.kind==='shell')||termTabs[0];
    activeTermTabId=active.id;
  }
  active.cmd=c;active.status='run';
  renderTerminalOut();
  const out=document.getElementById('td-out');
  if(out)out.innerHTML=renderNumberedLines(`$ ${c}\nRunning…`,false);
  const r=await api('/api/terminal',{method:'POST',body:JSON.stringify({worktree:curWt||defaultWt,command:c})});
  if(r.error){
    active.status='err';
    if(out)out.innerHTML=renderNumberedLines(`$ ${c}\n[error] ${r.error}`,true);
    return;
  }
  if(r.cwd)termCwd=r.cwd;
  if(Array.isArray(r.ports)){localPorts=r.ports;if(!activePort&&localPorts.length)activePort=localPorts[0];}
  const item={cmd:c,exit_code:r.exit_code,stdout:r.stdout||'',stderr:r.stderr||''};
  if(active.id==='shell-1')termHist.push(item);
  else{active.hist=active.hist||[];active.hist.push(item);}
  active.status=r.exit_code===0?'ok':'err';
  lastFailedCmd=r.exit_code!==0?{cmd:c,code:r.exit_code,out:((r.stdout||'')+'\n'+(r.stderr||'')).trim()}:null;
  renderTerminalOut();
  if(curSid)openSid(curSid,false,true);
}

/* Navigation Modes: Threads | Specialist Bots | Scheduled Routines */
async function setSbMode(m){
  if(m==='threads'){
    ensureThreadsMode(true);
    return;
  }
  const prev=sbMode;
  if(prev==='threads'&&curSid&&typeof savedThreadSid!=='undefined')savedThreadSid=curSid;
  sbMode=m;
  if(typeof lastListSig!=='undefined')lastListSig='';
  if((m==='auto'||m==='bots')&&sbCollapsed){sbCollapsed=false;applyLayoutPrefs();}
  if(typeof syncSidebarModeDom==='function')syncSidebarModeDom();
  if(m==='auto'){
    if(prev==='bots'){
      curBotName='';curBotDetail=null;wsTrust=null;curWt=defaultWt;
      if(typeof botCreatorOpen!=='undefined')botCreatorOpen=false;
      if(detail&&detail.bot_name){curSid='';detail={messages:[],pending:[],todos:[],children:[],usage:{},diff:defaultDiff,branch:defaultBranch,worktree:defaultWt,running:false};}
    }
    document.getElementById('conv-col')?.classList.remove('is-empty');
    document.getElementById('turn-rail')?.classList.remove('show');
    document.getElementById('pt-outline')?.classList.remove('show');
    await loadAutomations();
    return;
  }
  if(m==='bots'){
    saveCurDraft();
    await loadBots(true);
    const target=curBotName||(botsList[0]&&botsList[0].name)||'';
    if(target){await openBotHome(target,'',true);}
    else{botCreatorOpen=true;curSid='';renderBotsSidebar();renderBotsZeroStage();}
  }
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
  if(typeof lastListSig!=='undefined')lastListSig='';
  const items=(autoData&&autoData.items)||[];
  const q=sbSearchOpen?(document.getElementById('q')?.value||'').trim().toLowerCase():'';
  const filtSch=schedules.filter(s=>!q||`${s.name} ${s.prompt} ${s.worktree}`.toLowerCase().includes(q));
  const filtIt=items.filter(it=>!q||`${it.title} #${it.number} ${it.state}`.toLowerCase().includes(q));
  document.getElementById('sb-count').textContent=`${schedules.length} routine${schedules.length===1?'':'s'} / ${items.length} queued`;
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
        <div class="t-row1"><span class="proj-name">#${it.number} / ${esc(it.kind)}</span><span class="t-status" style="color:${col}">${esc(it.state)}</span></div>
        <div class="t-title">${esc(it.title)}</div>
        <div class="t-row3"><span class="t-branch">${esc(it.repository||'')}</span><span class="t-stat">${it.last_sid?'inspect →':''}</span></div>
      </div>`;
    }).join('');
  }
  const autoBox=document.getElementById('slist-auto');
  if(autoBox)autoBox.innerHTML=html||'<div style="padding:18px 12px;font-size:12.5px;color:var(--fg-muted)">No active routines or queued tasks yet. Create one on the right.</div>';
}
function prefillSchedule(name,mins,role,prompt,deltaOnly=true){
  const nEl=document.getElementById('sch-name'),mEl=document.getElementById('sch-mins'),rEl=document.getElementById('sch-role'),pEl=document.getElementById('sch-prompt'),dEl=document.getElementById('sch-delta');
  if(nEl)nEl.value=name;if(mEl)mEl.value=String(mins);if(rEl)rEl.value=role;if(dEl)dEl.checked=!!deltaOnly;if(pEl){pEl.value=prompt;pEl.focus();}
}
async function addScheduleRoutine(){
  const name=document.getElementById('sch-name')?.value.trim();
  const interval_mins=+(document.getElementById('sch-mins')?.value||60);
  const role=document.getElementById('sch-role')?.value||'plan';
  const prompt=document.getElementById('sch-prompt')?.value.trim();
  const delta_only=!!document.getElementById('sch-delta')?.checked;
  if(!name||!prompt)return toast('Routine name and prompt required');
  const r=await api('/api/schedules',{method:'POST',body:JSON.stringify({action:'add',name,interval_mins,role,prompt,delta_only,worktree:curWt||defaultWt})});
  if(r.error)return toast(r.error);
  toast(`Scheduled "${name}" every ${interval_mins}m${delta_only?' (delta-only)':''}`);loadAutomations();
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
  document.getElementById('conv-col')?.classList.remove('is-empty');
  document.querySelector('.composer-dock').style.display='none';
  document.getElementById('crumb-proj').textContent=baseName(curWt||defaultWt||'project');
  document.getElementById('stitle').textContent='Scheduled Routines & Automations';
  const d=autoData||{items:[]},cfg=d.config||{},items=d.items||[];
  const repo=cfg.repository||d.suggested_repo||'owner/repo';
  const html=`<div class="auto-wrap">
    <div class="stg-card">
      <div class="stg-row">
        <div><div class="stg-lbl">Scheduled Recurring Routines (\`~/.config/twig/schedules.json\`)</div><div class="stg-sub">Local background routines (Claude Scheduled + Codex Automations) dispatched automatically in \`${esc(baseName(curWt||defaultWt))}\`.</div></div>
        <div style="display:flex;gap:5px;flex-wrap:wrap">
          <button class="td-chip" onclick="prefillSchedule('Overnight Risk & Bug Sweep',1440,'plan','Audit high-risk auth/policy/sandbox/CI paths and recent commits for correctness bugs, security boundary leaks, or unverified edge cases.')">+ Overnight Bug Sweep</button>
          <button class="td-chip" onclick="prefillSchedule('Fight Decay: Dead Code & Bounds',1440,'code','Scan for dead helpers, duplicate implementations, and modules approaching architectural line ceilings; verify tests stay green.')">+ Fight Decay</button>
          <button class="td-chip" onclick="prefillSchedule('Stale Memory & Skill Doctor',360,'plan','Inspect L1 memories flagged STALE and run skill hygiene checks; report stale conventions or shadowing warnings.')">+ Memory &amp; Skill Doctor</button>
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
      <div style="display:flex;gap:8px;align-items:center">
        <input class="stg-in" id="sch-prompt" placeholder="Prompt or $skill instruction to run on schedule…" style="flex:1">
        <label style="display:inline-flex;align-items:center;gap:5px;font-size:11.5px;color:var(--fg-dim);white-space:nowrap;cursor:pointer" title="Skip LLM dispatch if repo HEAD and git status are unchanged since last run"><input type="checkbox" id="sch-delta" checked> Delta only</label>
        <button class="btn-pri" onclick="addScheduleRoutine()">+ Schedule</button>
      </div>
      ${schedules.length?`<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">${schedules.map(s=>`<div class="stg-row" style="padding:8px 10px;border-radius:9px;background:var(--bg);border:1px solid var(--border)">
        <div style="min-width:0;flex:1">
          <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap"><strong style="font-size:13px">${esc(s.name)}</strong><span class="f-pill" style="height:20px">every ${s.interval_mins}m / ${esc(s.role)}${s.delta_only?' / delta':''}</span>${s.last_status?`<span class="stg-sub">[${esc(s.last_status)}]</span>`:''}<span class="stg-sub">${esc(baseName(s.worktree))}</span></div>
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
          <div style="display:flex;align-items:center;gap:7px"><strong style="font-size:13px">#${it.number} - ${esc(it.title)}</strong><span class="f-pill" style="height:20px">${esc(it.state)}</span></div>
          <div class="stg-sub" style="font-family:ui-monospace,monospace">${esc(it.id)}${it.worktree?' / '+esc(it.worktree):''}</div>
        </div>
        <div style="display:flex;align-items:center;gap:6px">
          ${it.last_sid?`<button class="btn-xs" data-sid="${esc(it.last_sid)}" onclick="openSid(this.dataset.sid,true)">Inspect thread →</button>`:''}
          ${it.url&&/^https?:\/\//i.test(String(it.url))?`<a class="btn-xs" href="${esc(it.url)}" target="_blank" rel="noopener noreferrer" style="text-decoration:none">GitHub ↗</a>`:''}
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

