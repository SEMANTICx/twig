/* Twig Web Cockpit - Module 1/6: Shared State, Theme, Keybindings & Core Helpers */
try{localStorage.removeItem('twig_tok');}catch(_){}
const initialIdeSelection=(()=>{try{return new URLSearchParams(location.search||'').get('selection')||'';}catch(_){return '';}})();
if(location.search)history.replaceState(null,'',location.pathname);
const csrfTok=document.querySelector('meta[name="twig-csrf"]')?.content||'';

let curSid='',curWt='',defaultWt='',defaultBranch='main',defaultDiff='',activeModel='default',selModel=localStorage.getItem('twig_model')||'',selEffort=localStorage.getItem('twig_effort')||'',selRole='code',execMode=localStorage.getItem('twig_exec_mode')||'auto',wsTrust=null,modelPopQ='',userCommands=[];
let botsList=[],orcaBots=[],curBotName='',curBotDetail=null,autoReviewFixesLeft={},hoverTargetSid='',askMultiline=false,prevApprovalEdge={},lastListSig='';
let filter='all',sbMode='threads',allRepos=false,diffOpen=false,scOpen=false,artOpen=false,artWide=false,termOpen=false,diffMode='unified',artTab='preview',artVp='desktop',ccShut=true;
let sessions=[],projects=[],schedules=[],models=[],skills=[],repoFiles=[],filesWt='',detail=null,autoData=null,lastHtml='',lastSettledHtml='',lastTailHtml='',lastLiveSteer='',lastLiveReason='',lastLiveTxt='',lastDiffSig='',forceTail=true,stickToBottom=true,progScroll=false,draftNew=false,draftReady=false,newWt=false;
let notifOn=localStorage.getItem('twig_notif')==='1',editor=localStorage.getItem('twig_ed')||'cursor',sendKeyMode=localStorage.getItem('twig_send_key')||'enter';
if(!localStorage.getItem('twig_ui_v5')){
  ['twig_compact','twig_beam','twig_tmeta','twig_palette'].forEach(k=>localStorage.removeItem(k));
  localStorage.setItem('twig_ui_v5','1');
}
const LEGACY_TH={paper:'claude',obsidian:'obsidian',midnight:'studio',daylight:'studio'};
let palette=localStorage.getItem('twig_palette')||LEGACY_TH[localStorage.getItem('twig_theme_v2')]||'studio';
let colorMode=localStorage.getItem('twig_cmode')||'system';
const sysDarkMq=window.matchMedia('(prefers-color-scheme: dark)');
let pinned=new Set(JSON.parse(localStorage.getItem('twig_pins')||'[]'));
let drafts={};try{drafts=JSON.parse(localStorage.getItem('twig_drafts_v1')||'{}')||{};}catch(_){drafts={};}
let shutGroups={},images=[],reviewNotes=[],pastedSnippets=[],prevStates={},openLogs={},openTools={};
let acItems=[],acIdx=0,cmdkItems=[],cmdkIdx=0,recog=null,askResolve=null,askConfirmOnly=false,busyRpc=false;
let artStore=[],artMap=new Map(),curArt=null,curArtIdx=-1,artLib=[],activeArtFrame=null,presetScope='project';
let sseOk=false,liveText={},liveReasoning={},liveTool={},liveToolRaw={},liveOrbPhase={},liveSubagents={},cancelingSid='',orbPreviewMode='',liveSteer={},userTurnTexts=[],histIdx=-1,histDraft='';

function estimateStreamTokens(text){
  const s=String(text||'');if(!s)return 0;
  let cjk=0;
  for(let i=0;i<s.length;i++){const c=s.charCodeAt(i);if((c>=0x2e80&&c<=0x9fff)||(c>=0xf900&&c<=0xfaff)||(c>=0xff00&&c<=0xffef))cjk++;}
  return Math.max(0.25,cjk*1.1+(s.length-cjk)*0.26);
}
/* Single-Source-of-Truth Live Session & Orb State Controller (prevents scattered global drift) */
const TwigLive={
  _resetGenWindow(){
    streamGenStartMs=0;streamTokEvents=[];
  },
  _recordStream(sid,text){
    if(sid!==curSid||!text)return;
    const now=Date.now();
    lastStreamDeltaMs=now;
    if(!streamStartMs)streamStartMs=now;
    if(!firstTokMs)firstTokMs=Math.max(1,now-streamStartMs);
    if(!streamGenStartMs)streamGenStartMs=now;
    const est=estimateStreamTokens(text);
    streamChars+=text.length;
    streamTokEvents.push({t:now,tok:est});
    while(streamTokEvents.length>1&&now-streamTokEvents[0].t>2500)streamTokEvents.shift();
    let winTok=0;for(let i=0;i<streamTokEvents.length;i++)winTok+=streamTokEvents[i].tok;
    const spanSec=streamTokEvents.length>=2&&now-streamTokEvents[0].t>=120
      ?(now-streamTokEvents[0].t)/1000
      :Math.max(0.22,(now-streamGenStartMs)/1000);
    const inst=Math.min(999,Math.max(0.5,winTok/spanSec));
    liveSpdEma=liveSpdEma>0?+(liveSpdEma*0.62+inst*0.38).toFixed(1):+inst.toFixed(1);
    if(!speedSamples.length||now-lastSpdSampleMs>=160){
      lastSpdSampleMs=now;
      speedSamples.push(liveSpdEma);if(speedSamples.length>24)speedSamples.shift();
    }
    if(typeof syncSpeedDial==='function'&&now-lastSpdPaintMs>=90){
      lastSpdPaintMs=now;syncSpeedDial();
    }
  },
  _syncUi(sid,{renderNow=true,wakeOrb=true}={}){
    if(sid!==curSid)return;
    if(wakeOrb&&typeof ensureOrbLoop==='function')ensureOrbLoop();
    if(typeof updateLiveTaskClock==='function')updateLiveTaskClock();
    if(renderNow&&typeof scheduleLiveRender==='function')scheduleLiveRender();
  },
  beginTurn(sid,isSessionStart=false){
    if(sid){liveOrbPhase[sid]='waiting-model';liveTool[sid]=null;liveToolRaw[sid]='';}
    if(sid===curSid){
      orbPreviewMode='';cancelingSid='';lastOrbStatus='';lastRetryReason='';
      this._resetGenWindow();
      if(!streamStartMs||isSessionStart){streamStartMs=Date.now();lastStreamDeltaMs=Date.now();firstTokMs=0;streamChars=0;speedSamples=[];liveSpdEma=0;lastSpdSampleMs=0;lastSpdPaintMs=0;}
      if(detail)detail.running=true;
      this._syncUi(sid);
    }
  },
  _activate(sid,phase,{clearTool=false,renderNow=true}={}){
    if(!sid)return;
    liveOrbPhase[sid]=phase;
    if(clearTool){liveTool[sid]=null;liveToolRaw[sid]='';}
    if(sid===curSid){
      lastOrbStatus='';lastRetryReason='';
      if(!streamStartMs)streamStartMs=Date.now();
      if(detail)detail.running=true;
      this._syncUi(sid,{renderNow});
    }
  },
  reasoning(sid,text){
    if(!sid)return;
    liveReasoning[sid]=(liveReasoning[sid]||'')+(text||'');
    this._recordStream(sid,text);
    this._activate(sid,'solving',{clearTool:true});
  },
  delta(sid,text){
    if(!sid)return;
    liveText[sid]=(liveText[sid]||'')+(text||'');
    this._recordStream(sid,text);
    this._activate(sid,'streaming',{clearTool:true});
  },
  toolStart(sid,tool,args){
    if(!sid)return;
    liveToolRaw[sid]=tool||'';
    liveTool[sid]=typeof summarizeToolCall==='function'?summarizeToolCall(tool,args):[tool||'Tool',''];
    if(sid===curSid)this._resetGenWindow();
    this._activate(sid,'tool');
  },
  toolEnd(sid){
    if(!sid)return;
    liveTool[sid]=null;liveToolRaw[sid]='';
    if(sid===curSid)this._resetGenWindow();
    if(liveOrbPhase[sid]==='tool')liveOrbPhase[sid]='waiting-model';
    this._syncUi(sid);
  },
  retrying(sid,reason){
    if(!sid)return;
    liveOrbPhase[sid]='retrying';
    if(sid===curSid){
      lastRetryReason=typeof classifyRetryReason==='function'?classifyRetryReason(reason):String(reason||'');
      if(detail)detail.running=true;
      this._syncUi(sid,{renderNow:false});
    }
  },
  subagentStart(sid){
    if(!sid)return;
    liveSubagents[sid]=(liveSubagents[sid]||0)+1;
    this._activate(sid,'subagent',{renderNow:false});
  },
  subagentEnd(sid){
    if(!sid)return;
    liveSubagents[sid]=Math.max(0,(liveSubagents[sid]||1)-1);
    if(!liveSubagents[sid]&&liveOrbPhase[sid]==='subagent')liveOrbPhase[sid]='waiting-model';
    this._syncUi(sid,{renderNow:false});
  },
  taskStart(sid){
    if(!sid)return;
    this._activate(sid,'background',{renderNow:false});
  },
  taskEnd(sid){
    if(!sid)return;
    if(liveOrbPhase[sid]==='background')liveOrbPhase[sid]='waiting-model';
    this._syncUi(sid,{renderNow:false});
  },
  approvalRequested(sid){
    if(!sid)return;
    liveOrbPhase[sid]='waiting';
    this._syncUi(sid);
  },
  approvalResolved(sid,id){
    if(!sid)return;
    if(sid===curSid&&detail&&Array.isArray(detail.pending)){
      detail.pending=detail.pending.filter(p=>p.id!==id);
    }
    if(liveOrbPhase[sid]==='waiting')liveOrbPhase[sid]='waiting-model';
    if(sid===curSid){lastHtml='';if(typeof render==='function')render();this._syncUi(sid,{renderNow:false});}
  },
  settle(sid,{ev='',reason='',error=''}={}){
    if(sid){liveText[sid]='';liveReasoning[sid]='';liveTool[sid]=null;liveToolRaw[sid]='';liveOrbPhase[sid]='';liveSubagents[sid]=0;}
    const wasCanceling=cancelingSid===sid;
    if(wasCanceling)cancelingSid='';
    if(sid===curSid){
      scopedDiffKey='';
      this._resetGenWindow();
      if(detail&&ev==='session.settled'){detail.running=false;liveSpdEma=0;}
      if(reason==='cancelled'||wasCanceling)lastOrbStatus='stopped';
      else if(error){lastOrbStatus='error';lastRetryReason=typeof classifyRetryReason==='function'?classifyRetryReason(error):String(error);}
      else if(ev==='session.settled'&&(lastOrbStatus==='error'||lastOrbStatus==='stopped')){}
      else if(ev==='session.settled'||reason==='final'){lastOrbStatus='complete';lastRetryReason='';}
      this._syncUi(sid,{renderNow:false});
      if(typeof syncSpeedDial==='function')syncSpeedDial();
    }
  },
  clear(sid){
    if(!sid)return;
    liveText[sid]='';liveReasoning[sid]='';liveTool[sid]=null;liveToolRaw[sid]='';liveOrbPhase[sid]='';liveSubagents[sid]=0;
  }
};
let searchHits=[],searchQ='',searchTm=null;
let compactMode=localStorage.getItem('twig_compact')==='1',bubbleTint=localStorage.getItem('twig_btint')||'none',beamOn=localStorage.getItem('twig_beam')==='1',pasteCollapseOn=localStorage.getItem('twig_paste_chip')!=='0',turnMetaOn=localStorage.getItem('twig_tmeta')==='1';
let beamPalette=localStorage.getItem('twig_beam_pal')||'pearl',beamSpeed=parseFloat(localStorage.getItem('twig_beam_spd')||'1')||1,beamPreview=localStorage.getItem('twig_beam_prev')==='1';
let sbBeamMode=localStorage.getItem('twig_sb_beam')||'sweep',indMuted=localStorage.getItem('twig_ind_muted')==='1',indCompact=localStorage.getItem('twig_ind_compact')==='1',noLigatures=localStorage.getItem('twig_nolig')==='1';
let customFont=localStorage.getItem('twig_cfont')||'',customFw=localStorage.getItem('twig_cfw')||'400';
let bubbleHex=localStorage.getItem('twig_bhex')||'#d97757',bubbleStr=parseInt(localStorage.getItem('twig_bstr')||'24',10)||24;
let inspPinned=localStorage.getItem('twig_insp_pin')==='1',inspOpenPref=localStorage.getItem('twig_right_card')!=='0',sbCollapsed=localStorage.getItem('twig_sb_rail')==='1',sbWidth=Math.max(176,Math.min(460,parseInt(localStorage.getItem('twig_sb_w')||'256',10)||256)),sbSearchOpen=false,thrPopQ='',tpCollapsed=false;
let usgTab='overview',usgHmMode='tokens',usgCurrency=localStorage.getItem('twig_usg_cur')||'USD',usgUnit=localStorage.getItem('twig_usg_unit')||'en',usgProjFilter='',usgModelFilter='';
let quotaMode=localStorage.getItem('twig_quota_mode')||'auto',quota5hUsd=Math.max(1,parseFloat(localStorage.getItem('twig_q5h_usd')||'25')||25),quota7dUsd=Math.max(5,parseFloat(localStorage.getItem('twig_q7d_usd')||'120')||120);
let orbEnabled=localStorage.getItem('twig_orb_on')!=='0',customCssOn=localStorage.getItem('twig_ccss_on')==='1',customCssTxt=localStorage.getItem('twig_ccss_txt')||'';
let ctxExpanded={},spdModelsOpen=false,hoveredSparkIdx=-1,lastStreamDeltaMs=0;
const CURRENCY_META={
  USD:{sym:'$',dec:2,rate:1,lbl:'USD ($)'},
  CNY:{sym:'¥',dec:2,rate:7.24,lbl:'CNY (¥)'},
  HKD:{sym:'HK$',dec:2,rate:7.80,lbl:'HKD (HK$)'},
  TWD:{sym:'NT$',dec:2,rate:32.5,lbl:'TWD (NT$)'},
  EUR:{sym:'€',dec:2,rate:0.92,lbl:'EUR (€)'},
  GBP:{sym:'£',dec:2,rate:0.79,lbl:'GBP (£)'},
  JPY:{sym:'¥',dec:0,rate:152,lbl:'JPY (¥)'},
  KRW:{sym:'₩',dec:0,rate:1390,lbl:'KRW (₩)'},
  THB:{sym:'฿',dec:2,rate:34.5,lbl:'THB (฿)'},
  SGD:{sym:'S$',dec:2,rate:1.34,lbl:'SGD (S$)'},
  CAD:{sym:'C$',dec:2,rate:1.39,lbl:'CAD (C$)'},
  AUD:{sym:'A$',dec:2,rate:1.54,lbl:'AUD (A$)'},
  BRL:{sym:'R$',dec:2,rate:5.80,lbl:'BRL (R$)'},
  TRY:{sym:'₺',dec:2,rate:34.8,lbl:'TRY (₺)'},
  VND:{sym:'₫',dec:0,rate:25400,lbl:'VND (₫)'},
  RUB:{sym:'₽',dec:2,rate:96.0,lbl:'RUB (₽)'}
};
function fmtMoneyUsd(usd,extraDec=0){
  const m=CURRENCY_META[usgCurrency]||CURRENCY_META.USD;
  const v=Math.max(0,Number(usd)||0)*m.rate;
  const d=m.dec===0?0:Math.max(m.dec,extraDec);
  return `${m.sym}${v.toFixed(d)}`;
}
let unreadSids=new Set(),editingUIdx=-1,tpShowTools=false,lastKeepaliveMs={},usageData=null;
let openThinks={},translatedThinks={},askSelections={},memEntries=[],memHealth=null,memLoaded=false;
let speedSamples=[],streamStartMs=0,streamGenStartMs=0,streamTokEvents=[],liveSpdEma=0,lastSpdSampleMs=0,lastSpdPaintMs=0,firstTokMs=0,streamChars=0,lastOrbStatus='idle',lastRetryReason='';
let beamGlSt=null,appReady=false,effortInit=false,modelCatalog=[],spdMoreOpen=false,selSubSid='',lastTelTrig=null,thinkTexts={},replyTexts={};
let actMonH=Math.max(96,Math.min(420,parseInt(localStorage.getItem('twig_act_h')||'220',10)||220)),thrHoverCache={},thrHoverTm=null;
let diffScope='uncommitted',diffIgnoreWs=localStorage.getItem('twig_def_diff_ws')==='1',diffHideTests=false,scopedDiffText=null,scopedDiffKey='',scopedDiffTurns=0,viewedDiffFiles={};
let localPorts=[],activePort=0,termCwd='',termHist=[],lastFailedCmd=null,autoTitledSids=new Set(),inlineVisStore=[];
let chatWidth=localStorage.getItem('twig_chat_w')||'readable',htmlWidth=localStorage.getItem('twig_html_w')||'inline';
let proseFont=localStorage.getItem('twig_prose_font')||'sans',uiFontSize=Math.max(12,Math.min(16,parseFloat(localStorage.getItem('twig_ui_sz')||'14')||14));
let codeFontSize=Math.max(11,Math.min(16,parseFloat(localStorage.getItem('twig_code_sz')||'12.5')||12.5));
let contrastMode=localStorage.getItem('twig_contrast')||'standard',motionMs=Math.max(0,Math.min(360,parseInt(localStorage.getItem('twig_motion_ms')||'180',10)));
if(!Number.isFinite(motionMs))motionMs=180;
let wordWrapOn=localStorage.getItem('twig_wrap')==='1',renderMathOn=localStorage.getItem('twig_math')!=='0';
let toolsVis=localStorage.getItem('twig_tools_vis')||'collapsed',composerCtxMode=localStorage.getItem('twig_comp_ctx')||'always';
let defExecMode=localStorage.getItem('twig_def_mode')||'auto',defWorkspace=localStorage.getItem('twig_def_ws')||'local';
let followUpMode=localStorage.getItem('twig_followup')||'steer',soundMode=localStorage.getItem('twig_sound')||'subtle';
let keepAwakeOn=localStorage.getItem('twig_wake')==='1',diffPalette=localStorage.getItem('twig_diff_pal')||'classic';
let defDiffWs=localStorage.getItem('twig_def_diff_ws')==='1',proactiveDiff=localStorage.getItem('twig_pro_diff')==='1';
let commitStyle=localStorage.getItem('twig_commit_style')||'repo',branchPrefix=localStorage.getItem('twig_br_prefix')||'twig/';
let customTheme={enabled:false,bg:'#18181b',accent:'#7c6bf2'};
try{const ct=JSON.parse(localStorage.getItem('twig_custom_theme')||'null');if(ct&&typeof ct==='object')customTheme={...customTheme,...ct};}catch(_){}
let customKeys={};try{customKeys=JSON.parse(localStorage.getItem('twig_keys_v1')||'{}')||{};}catch(_){customKeys={};}
let queuedFollowUps={},wakeLockRef=null,recordingKeyId='',stgSearchQ='',wtListData=null;
execMode=defExecMode;selRole=execMode==='plan'?'plan':'code';newWt=defWorkspace==='worktree';

const SVG_PATHS={
  bolt:'<polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>',
  term:'<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>',
  globe:'<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>',
  plan:'<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 8h8M8 12h8M8 16h5"/>',
  doc:'<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>',
  chat:'<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
  bot:'<rect x="3" y="8" width="18" height="12" rx="2"/><path d="M12 8V4M8 4h8M9 13v2M15 13v2"/>',
  spark:'<path d="m12 3 1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3Z"/>',
  shield:'<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>',
  eye:'<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>',
  cube:'<polygon points="12 2 22 8.5 22 15.5 12 22 2 15.5 2 8.5 12 2"/>',
  fork:'<circle cx="12" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9v1a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V9M12 12v3"/>',
  reset:'<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/>',
  check:'<path d="m5 12 5 5L20 7"/>',
  chev:'<path d="m9 18 6-6-6-6"/>',
  sun:'<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/>',
  moon:'<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>',
  half:'<circle cx="12" cy="12" r="9"/><path d="M12 3v18"/>',
  pin:'<path d="M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16h14v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
  star:'<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>',
  x:'<path d="M18 6 6 18M6 6l12 12"/>',
  folder:'<path d="M3 7v11a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-6l-2-2H5a2 2 0 0 0-2 2Z"/>',
};
function svgIco(name,color=''){
  const p=SVG_PATHS[name]||SVG_PATHS.doc;
  return `<span class="ico sm"${color?` style="color:${color}"`:''}><svg viewBox="0 0 24 24">${p}</svg></span>`;
}
function playUiTone(kind='done'){
  if(soundMode==='off')return;
  try{
    const AC=window.AudioContext||window.webkitAudioContext;if(!AC)return;
    const ctx=new AC(),now=ctx.currentTime;
    const notes=kind==='attention'?(soundMode==='chime'?[587.3,784.0]:[523.25]):(soundMode==='chime'?[523.25,659.25,783.99]:[659.25,783.99]);
    notes.forEach((freq,i)=>{
      const osc=ctx.createOscillator(),g=ctx.createGain();
      osc.type='sine';osc.frequency.setValueAtTime(freq,now+i*0.075);
      g.gain.setValueAtTime(0.0001,now+i*0.075);
      g.gain.exponentialRampToValueAtTime(0.045,now+i*0.075+0.015);
      g.gain.exponentialRampToValueAtTime(0.0001,now+i*0.075+0.19);
      osc.connect(g);g.connect(ctx.destination);
      osc.start(now+i*0.075);osc.stop(now+i*0.075+0.21);
    });
    setTimeout(()=>ctx.close().catch(()=>{}),600);
  }catch(_){}
}
async function syncWakeLock(){
  const anyRunning=(sessions||[]).some(s=>s.status==='running')||!!(detail&&detail.running);
  if(!keepAwakeOn||!anyRunning||document.hidden){
    if(wakeLockRef){try{await wakeLockRef.release();}catch(_){}wakeLockRef=null;}
    return;
  }
  if(wakeLockRef||!navigator.wakeLock)return;
  try{
    wakeLockRef=await navigator.wakeLock.request('screen');
    wakeLockRef.addEventListener('release',()=>{wakeLockRef=null;});
  }catch(_){}
}
function hexToRgb(h){
  const m=String(h||'').replace('#','').trim();
  if(!/^[0-9a-f]{6}$/i.test(m))return null;
  return[parseInt(m.slice(0,2),16),parseInt(m.slice(2,4),16),parseInt(m.slice(4,6),16)];
}
function mixHex(a,b,t){
  const ca=hexToRgb(a)||[24,24,27],cb=hexToRgb(b)||[255,255,255];
  const r=Math.round(ca[0]+(cb[0]-ca[0])*t),g=Math.round(ca[1]+(cb[1]-ca[1])*t),bl=Math.round(ca[2]+(cb[2]-ca[2])*t);
  return '#'+[r,g,bl].map(v=>Math.max(0,Math.min(255,v)).toString(16).padStart(2,'0')).join('');
}
const CUSTOM_THEME_VARS=['--bg','--sidebar','--card','--card-hi','--popover','--msg','--code-bg','--hover','--active','--border','--border-hi','--fg','--fg-dim','--fg-muted','--accent','--accent-fg','--accent-soft','--action-bg','--action-fg'];
function applyCustomThemeVars(){
  const root=document.documentElement;
  if(!customTheme||!customTheme.enabled||!hexToRgb(customTheme.bg)||!hexToRgb(customTheme.accent)){
    CUSTOM_THEME_VARS.forEach(v=>root.style.removeProperty(v));
    root.style.removeProperty('color-scheme');
    return;
  }
  const bg=customTheme.bg,ac=customTheme.accent,isLight=hexLum(bg)>0.54;
  root.style.colorScheme=isLight?'light':'dark';
  const ink=isLight?'#121215':'#f3f4f7',opp=isLight?'#000000':'#ffffff';
  const acFg=hexLum(ac)>0.58?'#111216':'#ffffff';
  const acRgb=hexToRgb(ac)||[124,107,242];
  const vars={
    '--bg':bg,
    '--sidebar':isLight?mixHex(bg,opp,0.042):mixHex(bg,'#000000',0.38),
    '--card':isLight?mixHex(bg,'#ffffff',0.76):mixHex(bg,'#ffffff',0.062),
    '--card-hi':isLight?mixHex(bg,opp,0.055):mixHex(bg,'#ffffff',0.11),
    '--popover':isLight?mixHex(bg,'#ffffff',0.88):mixHex(bg,'#ffffff',0.075),
    '--msg':mixHex(bg,opp,isLight?0.058:0.105),
    '--code-bg':mixHex(bg,'#000000',isLight?0.035:0.32),
    '--hover':isLight?'rgba(15,15,20,.048)':'rgba(255,255,255,.065)',
    '--active':`rgba(${acRgb[0]},${acRgb[1]},${acRgb[2]},${isLight?0.12:0.17})`,
    '--border':isLight?'rgba(15,15,20,.09)':'rgba(255,255,255,.105)',
    '--border-hi':isLight?'rgba(15,15,20,.18)':'rgba(255,255,255,.19)',
    '--fg':ink,
    '--fg-dim':mixHex(ink,bg,0.25),
    '--fg-muted':mixHex(ink,bg,0.46),
    '--accent':ac,
    '--accent-fg':acFg,
    '--accent-soft':`rgba(${acRgb[0]},${acRgb[1]},${acRgb[2]},${isLight?0.13:0.17})`,
    '--action-bg':ac,
    '--action-fg':acFg,
  };
  for(const[k,v]of Object.entries(vars))root.style.setProperty(k,v);
}
const DEF_KEYS=[
  {id:'cmdk',label:'Global Command Palette',def:'mod+k'},
  {id:'sidebar',label:'Toggle Floating Threads Sheet',def:'mod+b'},
  {id:'inspector',label:'Toggle Workspace & Activity Sheet',def:'mod+i'},
  {id:'settings',label:'Settings & Preferences',def:'mod+,'},
  {id:'modeCycle',label:'Cycle Execution Mode (Auto / Plan / Review)',def:'shift+tab'},
  {id:'prevThread',label:'Switch Previous Thread',def:'alt+arrowup'},
  {id:'nextThread',label:'Switch Next Thread',def:'alt+arrowdown'},
  {id:'sidechat',label:'Contextual Side Chat (/btw)',def:'mod+;'},
  {id:'terminal',label:'Worktree Quick Terminal',def:'mod+`'},
  {id:'diff',label:'Diff Review Dock',def:'mod+d'},
  {id:'newThread',label:'Start New Thread',def:'mod+shift+o'},
];
function getKeySpec(id){return customKeys[id]||DEF_KEYS.find(k=>k.id===id)?.def||'';}
function fmtKeySpec(spec){
  if(!spec)return 'Unassigned';
  const mac=/mac|iphone|ipad/i.test(navigator.platform||'');
  return spec.split('+').map(p=>p==='mod'?(mac?'⌘':'Ctrl'):p==='shift'?'Shift':p==='alt'?(mac?'⌥':'Alt'):p==='arrowup'?'↑':p==='arrowdown'?'↓':p.length===1?p.toUpperCase():p[0].toUpperCase()+p.slice(1)).join('+');
}
function evToKeySpec(e){
  const raw=(e.key||'').toLowerCase();
  if(['control','meta','shift','alt'].includes(raw))return '';
  const parts=[];
  if(e.metaKey||e.ctrlKey)parts.push('mod');
  if(e.altKey)parts.push('alt');
  if(e.shiftKey)parts.push('shift');
  parts.push(raw===' '?'space':raw);
  return parts.join('+');
}
function matchKeybinding(e,id){
  const spec=getKeySpec(id);if(!spec)return false;
  return evToKeySpec(e)===spec;
}

function inForeground(){
  if(document.hidden)return false;
  return typeof document.hasFocus==='function'?document.hasFocus():true;
}
function isStreamStallMsg(raw){
  return /stream\s+idle\s+timeout|read\s+stalled|empty\s+sse\s+stream|unexpected\s+eof|stream\s+reading\s+error/i.test(String(raw||''));
}
function classifyRetryReason(raw){
  const s=String(raw||'');if(!s)return '';
  if(isStreamStallMsg(s))return 'Stream stall timeout - reconnecting';
  if(/429|rate.?limit|quota/i.test(s))return 'Rate limited (429) - retrying';
  if(/503|overload|capacity/i.test(s))return 'Model overloaded (503) - failing over';
  if(/401|403|auth|forbidden/i.test(s))return 'Auth error (403)';
  if(/timed?\s*out|deadline/i.test(s))return 'Request timed out - retrying';
  if(/eof|closed|reset|broken pipe/i.test(s))return 'Stream EOF - reconnecting';
  if(/unreachable|network|connect/i.test(s))return 'Gateway network error - retrying';
  return s.slice(0,56);
}

const BEAM_PALETTES={
  pearl:['#e4e4e7','#a1a1aa','#ffffff','#71717a'],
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
  root.setAttribute('data-chat-width',chatWidth);
  root.setAttribute('data-html-width',htmlWidth);
  root.setAttribute('data-prose-font',proseFont);
  root.setAttribute('data-contrast',contrastMode);
  root.setAttribute('data-wrap',wordWrapOn?'1':'0');
  root.setAttribute('data-tools-vis',toolsVis);
  root.setAttribute('data-composer-ctx',composerCtxMode);
  root.setAttribute('data-diff-pal',diffPalette);
  root.style.setProperty('--ui-size',`${uiFontSize}px`);
  root.style.setProperty('--code-size',`${codeFontSize}px`);
  root.style.setProperty('--motion-ms',`${motionMs}ms`);
  const stops=resolvedBeamStops();
  stops.forEach((c,i)=>root.style.setProperty(`--sb-c${i+1}`,c));
  root.style.setProperty('--sb-beam-dur',`${(2.4/Math.max(0.25,beamSpeed)).toFixed(2)}s`);
  root.style.setProperty('--bubble-hex',bubbleHex);
  root.style.setProperty('--bubble-str',`${bubbleStr}%`);
  if(bubbleStr>=60)root.style.setProperty('--bubble-fg',hexLum(bubbleHex)>0.56?'#111318':'#ffffff');
  else root.style.removeProperty('--bubble-fg');
  if(customFont.trim())root.style.setProperty('--custom-font',customFont.trim());else root.style.removeProperty('--custom-font');
  root.style.setProperty('--custom-fw',customFw||'400');
  applyCustomThemeVars();
  let ccssEl=document.getElementById('twig-custom-css');
  if(customCssOn&&customCssTxt.trim()){
    if(!ccssEl){ccssEl=document.createElement('style');ccssEl.id='twig-custom-css';document.head.appendChild(ccssEl);}
    if(ccssEl.textContent!==customCssTxt)ccssEl.textContent=customCssTxt;
  }else if(ccssEl){ccssEl.remove();}
  root.style.setProperty('--sb-w',`${sbWidth}px`);
  const sbEl=document.getElementById('sidebar');
  if(sbEl&&innerWidth>760)sbEl.classList.toggle('rail',sbCollapsed);
  const spCv=document.getElementById('tp-sphere');
  if(spCv)spCv.style.display=orbEnabled?'block':'none';
  const inspEl=document.getElementById('insp');
  if(inspEl){
    inspEl.classList.toggle('pinned-open',inspPinned);
    if(innerWidth>1080){
      const show=!!(inspPinned||inspOpenPref);
      inspEl.classList.toggle('shut',!show);
      document.getElementById('insp-btn')?.classList.toggle('on',show);
    }else{
      document.getElementById('insp-btn')?.classList.toggle('on',inspEl.classList.contains('mob-open'));
    }
  }
  document.getElementById('insp-pin-btn')?.classList.toggle('on',inspPinned);
  localStorage.setItem('twig_sb_rail',sbCollapsed?'1':'0');
  localStorage.setItem('twig_sb_w',String(sbWidth));
  localStorage.setItem('twig_quota_mode',quotaMode);
  localStorage.setItem('twig_q5h_usd',String(quota5hUsd));
  localStorage.setItem('twig_q7d_usd',String(quota7dUsd));
  localStorage.setItem('twig_orb_on',orbEnabled?'1':'0');
  localStorage.setItem('twig_ccss_on',customCssOn?'1':'0');
  localStorage.setItem('twig_ccss_txt',customCssTxt);
  localStorage.setItem('twig_right_card',inspOpenPref?'1':'0');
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
  localStorage.setItem('twig_chat_w',chatWidth);
  localStorage.setItem('twig_html_w',htmlWidth);
  localStorage.setItem('twig_prose_font',proseFont);
  localStorage.setItem('twig_ui_sz',String(uiFontSize));
  localStorage.setItem('twig_code_sz',String(codeFontSize));
  localStorage.setItem('twig_contrast',contrastMode);
  localStorage.setItem('twig_motion_ms',String(motionMs));
  localStorage.setItem('twig_wrap',wordWrapOn?'1':'0');
  localStorage.setItem('twig_math',renderMathOn?'1':'0');
  localStorage.setItem('twig_tools_vis',toolsVis);
  localStorage.setItem('twig_comp_ctx',composerCtxMode);
  localStorage.setItem('twig_def_mode',defExecMode);
  localStorage.setItem('twig_def_ws',defWorkspace);
  localStorage.setItem('twig_followup',followUpMode);
  localStorage.setItem('twig_sound',soundMode);
  localStorage.setItem('twig_wake',keepAwakeOn?'1':'0');
  localStorage.setItem('twig_diff_pal',diffPalette);
  localStorage.setItem('twig_def_diff_ws',defDiffWs?'1':'0');
  localStorage.setItem('twig_pro_diff',proactiveDiff?'1':'0');
  localStorage.setItem('twig_commit_style',commitStyle);
  localStorage.setItem('twig_br_prefix',branchPrefix);
  localStorage.setItem('twig_custom_theme',JSON.stringify(customTheme));
  localStorage.setItem('twig_keys_v1',JSON.stringify(customKeys));
  if(appReady){syncComposerBeam();syncWakeLock();}
}
applyLayoutPrefs();

const ED_NAMES={cursor:'Cursor',vscode:'VS Code',windsurf:'Windsurf',zed:'Zed'};
const FAV_PAL=[['#122b26','#34d399'],['#17213a','#818cf8'],['#2a1b38','#c084fc'],['#332214','#fb923c'],['#311824','#f472b6']];
const SLASH_CMDS=[
  {k:'/goal ',d:'Autonomous multi-wave execution + blocker-gated /review --fix'},
  {k:'/review --fix',d:'Independent read-only diff review & auto-fix blockers'},
  {k:'/review',d:'Independent read-only diff review without modifying files'},
  {k:'/plan ',d:'Explore repository in read-only Plan mode (or bare /plan to toggle)'},
  {k:'/minimal',d:'Toggle FreeHand minimal single-bash mode (/minimal [on|off|auto])'},
  {k:'/context',d:'Inspect and edit live session transcript.json context'},
  {k:'/go',d:'Switch out of Plan mode to Auto and execute the approved plan'},
  {k:'/grill ',d:'Interactive design interview (ask_user) -> executable Plan Artifact'},
  {k:'/prototype ',d:'Spawn 2 parallel isolated-worktree subagent prototypes & compare'},
  {k:'/steward',d:'Bounded PR steward: inspect CI/comments & 3-push budget'},
  {k:'/bot ',d:'Open Specialist Bots desk (/bot [name|new|takeover])'},
  {k:'/walkthrough ',d:'Interactive Diff or Module Architecture Map + Quiz (/walkthrough [path])'},
  {k:'/study ',d:'Clean-room study + citation-verified .twig/wiki/<topic>.md'},
  {k:'/compact',d:'Compact current session context window'},
  {k:'/fork',d:'Fork conversation branch from current thread'},
  {k:'/undo',d:'Undo last file edit snapshot in current session'},
  {k:'/btw ',d:'Ask a side question in Side Chat without polluting history'},
  {k:'/diff',d:'Open the Diff Review Dock for uncommitted or branch changes'},
  {k:'/pty',d:'Open a live streaming openpty terminal tab'},
  {k:'/commit',d:'Smart Commit uncommitted changes in active worktree'},
  {k:'/pr',d:'Push current branch & create Pull Request'},
  {k:'/worktree ',d:'Isolate active or new thread in a dedicated Git worktree'},
  {k:'/verify',d:'Run project acceptance check hook on active worktree'},
  {k:'/pin ',d:'Pin 1..6 focus files into session context perimeter'},
  {k:'/unpin ',d:'Unpin focus file (or `/unpin all`)'},
  {k:'/pins',d:'List pinned focus context files'},
  {k:'/evolve',d:'Synthesize guard/rule proposal from session friction & papercuts'},
];

function resolvedAppearance(){return colorMode==='system'?(sysDarkMq.matches?'dark':'light'):colorMode;}
function applyAppearance(rerenderDiagrams=false){
  if(!['claude','codex','studio','obsidian'].includes(palette))palette='studio';
  if(!['system','dark','light'].includes(colorMode))colorMode='system';
  const eff=resolvedAppearance();
  document.documentElement.setAttribute('data-theme',`${palette}-${eff}`);
  localStorage.setItem('twig_palette',palette);
  localStorage.setItem('twig_cmode',colorMode);
  document.querySelectorAll('.th-dot').forEach(d=>d.classList.toggle('active',d.dataset.p===palette));
  const cb=document.getElementById('cmode-btn');
  if(cb){
    cb.innerHTML=svgIco(colorMode==='system'?'half':colorMode==='dark'?'moon':'sun');
    cb.title=`Appearance: ${colorMode==='system'?`System (${eff})`:colorMode} — click to cycle`;
  }
  if(rerenderDiagrams){lastHtml='';if(detail)render();if(artOpen)renderArtDock();if(typeof hydrateInlineVisuals==='function')hydrateInlineVisuals(true);if(document.getElementById('stg-modal')?.classList.contains('open'))renderStgBody();}
}
function setPalette(p){customTheme.enabled=false;localStorage.setItem('twig_custom_theme',JSON.stringify(customTheme));applyCustomThemeVars();palette=p;applyAppearance(true);}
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
  try{
    const r=await fetch(p,{...o,headers:hdrs(),credentials:'same-origin'});
    if(r.status===401){location.reload();return{error:'unauthorized'};}
    const txt=await r.text();
    if(!txt)return r.ok?{}:{error:`HTTP ${r.status}`};
    try{return JSON.parse(txt);}catch(_){return{error:txt.slice(0,180)||`HTTP ${r.status}`};}
  }catch(err){return{error:err&&err.message?err.message:'Network error'};}
}
function esc(s){return String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));}
let replyVersions={},replyVerChoice={},aiSuggestedGhost={},gitFlowState=null;
function toast(m,opts){
  const t=document.getElementById('toast');if(!t)return;
  clearTimeout(t._tm);
  if(opts&&opts.actionLabel&&typeof opts.onAction==='function'){
    t.innerHTML=`<span>${esc(m)}</span><button type="button" class="toast-act-btn">${esc(opts.actionLabel)}</button>`;
    const btn=t.querySelector('.toast-act-btn');
    if(btn)btn.onclick=()=>{t.classList.remove('show');clearTimeout(t._tm);opts.onAction();};
    t.classList.add('show');
    t._tm=setTimeout(()=>t.classList.remove('show'),opts.durationMs||5000);
    return;
  }
  t.textContent=m;t.classList.add('show');
  t._tm=setTimeout(()=>t.classList.remove('show'),opts?.durationMs||2400);
}
function copyText(txt,msg='Copied',btnEl){
  navigator.clipboard?.writeText(txt||'');toast(msg);
  if(btnEl&&btnEl.tagName==='BUTTON'){
    const orig=btnEl.dataset.orig||btnEl.textContent;btnEl.dataset.orig=orig;
    btnEl.textContent='✓ Copied';btnEl.style.color='var(--ok)';
    clearTimeout(btnEl._ctm);btnEl._ctm=setTimeout(()=>{btnEl.textContent=orig;btnEl.style.color='';},1200);
  }
}
function openInputModal({title='Input',sub='',pre='',wide=false,multiline=false,placeholder='',value='',okText='Confirm',confirmOnly=false}){
  if(typeof closeAc==='function')closeAc();
  return new Promise(res=>{
    askResolve=res;askConfirmOnly=!!confirmOnly;askMultiline=!!(multiline&&!confirmOnly);
    document.getElementById('ask-ttl').textContent=title;
    const subEl=document.getElementById('ask-sub');subEl.textContent=sub;subEl.style.display=sub?'block':'none';
    const preEl=document.getElementById('ask-pre');
    if(preEl){preEl.textContent=pre||'';preEl.style.display=pre?'block':'none';}
    const dlg=document.getElementById('ask-dialog');
    if(dlg)dlg.classList.toggle('wide',!!(wide||pre||askMultiline));
    const inp=document.getElementById('ask-in'),ta=document.getElementById('ask-ta');
    inp.style.display=(confirmOnly||askMultiline)?'none':'block';
    inp.placeholder=placeholder;inp.value=askMultiline?'':(value||'');
    if(ta){
      ta.style.display=askMultiline?'block':'none';
      ta.placeholder=placeholder;ta.value=askMultiline?(value||''):'';
    }
    document.getElementById('ask-ok').textContent=okText;
    document.getElementById('ask-modal').classList.add('open');
    setTimeout(()=>{
      if(confirmOnly)document.getElementById('ask-ok').focus();
      else if(askMultiline&&ta){ta.focus();ta.selectionStart=ta.selectionEnd=ta.value.length;}
      else{inp.focus();inp.select();}
    },20);
  });
}
function resolveAskModal(val){
  document.getElementById('ask-modal').classList.remove('open');
  askMultiline=false;
  const fn=askResolve;askResolve=null;if(fn)fn(val);
}
function submitAskModal(){
  if(askConfirmOnly)return resolveAskModal(true);
  const v=askMultiline?(document.getElementById('ask-ta')?.value??''):document.getElementById('ask-in').value;
  resolveAskModal(v);
}
function onAskModalKey(e){
  if(e.isComposing||e.keyCode===229)return;
  if(e.key==='Escape'){e.preventDefault();resolveAskModal(null);}
  else if(e.key==='Enter'&&(!askMultiline||e.metaKey||e.ctrlKey)){e.preventDefault();submitAskModal();}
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
function fmtBadgeCount(n){const v=Number(n)||0;return v<=0?'':(v>99?'99+':String(v));}
function fmtExactTimestamp(ms){
  const n=Number(ms);
  if(!Number.isFinite(n)||n<=0)return '';
  try{return new Date(n>1e12?n:n*1000).toLocaleString();}catch(_){return '';}
}
async function withLoadingBtn(btn,fn){
  if(!btn)return fn();
  if(btn.dataset.loading==='1')return;
  const w=btn.offsetWidth;
  if(w>0)btn.style.minWidth=w+'px';
  btn.dataset.loading='1';
  btn.classList.add('is-loading');
  btn.disabled=true;
  try{return await fn();}
  finally{
    btn.classList.remove('is-loading');
    btn.disabled=false;
    delete btn.dataset.loading;
    btn.style.minWidth='';
  }
}
function placeFloatingEl(el,anchor,opts={}){
  if(!el||!anchor)return;
  const pad=opts.pad??8,gap=opts.gap??6;
  const r=anchor.getBoundingClientRect?anchor.getBoundingClientRect():{left:anchor.x||0,right:anchor.x||0,top:anchor.y||0,bottom:anchor.y||0,width:0,height:0};
  const vw=window.innerWidth,vh=window.innerHeight;
  const w=el.offsetWidth||220,h=el.offsetHeight||120;
  let left=opts.align==='right'?(r.right-w):r.left;
  left=Math.max(pad,Math.min(vw-w-pad,left));
  const preferTop=opts.prefer==='top';
  let top=preferTop?(r.top-h-gap):(r.bottom+gap);
  let placedAbove=preferTop;
  if(preferTop&&top<pad&&r.bottom+gap+h<=vh-pad){top=r.bottom+gap;placedAbove=false;}
  else if(!preferTop&&top+h>vh-pad&&r.top-gap-h>=pad){top=r.top-h-gap;placedAbove=true;}
  top=Math.max(pad,Math.min(vh-h-pad,top));
  el.style.left=Math.round(left)+'px';
  el.style.top=Math.round(top)+'px';
  el.style.transformOrigin=`${Math.max(8,Math.min(92,((r.left+r.width/2-left)/Math.max(1,w))*100)).toFixed(0)}% ${placedAbove?'100%':'0%'}`;
}
function toggleSecretField(inputId,btn){
  const el=document.getElementById(inputId);
  if(!el)return;
  const showing=el.type==='text';
  el.type=showing?'password':'text';
  if(btn){
    btn.setAttribute('aria-pressed',showing?'false':'true');
    btn.title=showing?'Reveal secret':'Hide secret';
    btn.textContent=showing?'Show':'Hide';
  }
}
function copySecretField(inputId){
  const el=document.getElementById(inputId);
  if(!el||!el.value.trim())return toast('Field is empty');
  navigator.clipboard?.writeText(el.value.trim()).then(()=>toast('Copied secret value')).catch(()=>toast('Copy failed'));
}
function bindScrollShadows(){
  const pairs=[
    ['pane','.topbar'],
    ['sc-body','#sidechat .sc-hdr'],
    ['stg-body','#stg-modal .stg-hdr'],
    ['usage-body','#usage-modal .stg-hdr']
  ];
  for(const[scrollId,hdrSel]of pairs){
    const sc=document.getElementById(scrollId);
    if(!sc||sc.dataset.shadowBound)continue;
    sc.dataset.shadowBound='1';
    sc.addEventListener('scroll',()=>{
      const hdr=document.querySelector(hdrSel);
      if(hdr)hdr.classList.toggle('scrolled',sc.scrollTop>4);
    },{passive:true});
  }
}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',bindScrollShadows);
else setTimeout(bindScrollShadows,0);
function shortModel(m){const s=String(m||'default');return s.includes('/')?s.split('/').pop():s;}
function ideUri(absPath,line){const clean=String(absPath||'').replace(/^file:\/\//,'');if(!clean)return '#';const p=clean.startsWith('/')?clean:'/'+clean;return line?`${editor}://file${p}:${line}:1`:`${editor}://file${p}`;}

function togglePin(sid){
  if(pinned.has(sid))pinned.delete(sid);else pinned.add(sid);
  localStorage.setItem('twig_pins',JSON.stringify([...pinned]));
  renderList();
}

