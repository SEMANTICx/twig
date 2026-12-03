/* Twig Web Cockpit - Closed-Form Analytic C1 Critically Damped GPU Spring Engine */
(function(global){
'use strict';

const reducedMotion=()=>typeof matchMedia==='function'&&matchMedia('(prefers-reduced-motion: reduce)').matches;

class Spring{
  constructor(initial=0,periodMs=180,unitless=false){
    this.x=initial;
    this.v=0;
    this.target=initial;
    this.periodMs=Math.max(40,periodMs);
    this.unitless=!!unitless;
    this.lastMs=performance.now();
    this.settled=true;
  }
  _advance(dtSec){
    if(dtSec<=0||this.settled)return;
    const omega=(2*Math.PI)/(this.periodMs/1000);
    const x0=this.x-this.target;
    const v0=this.v;
    const exp=Math.exp(-omega*dtSec);
    const a=x0+(omega*x0+v0)*dtSec;
    this.x=this.target+a*exp;
    this.v=(v0-omega*(omega*x0+v0)*dtSec)*exp;
    const posEps=this.unitless?0.0025:0.25;
    const velEps=this.unitless?0.08:8.0;
    if(Math.abs(this.x-this.target)<=posEps&&Math.abs(this.v)<=velEps){
      this.x=this.target;
      this.v=0;
      this.settled=true;
    }
  }
  step(nextTarget,nowMs=performance.now(),periodMs){
    if(periodMs)this.periodMs=Math.max(40,periodMs);
    if(reducedMotion()){
      this.x=nextTarget;this.v=0;this.target=nextTarget;this.settled=true;this.lastMs=nowMs;
      return this.x;
    }
    const dt=Math.min(0.05,Math.max(0,(nowMs-this.lastMs)/1000));
    /* C1 velocity-continuous retargeting: integrate under old target to `nowMs` first */
    this._advance(dt);
    if(nextTarget!==this.target){
      this.target=nextTarget;
      this.settled=false;
    }
    this.lastMs=nowMs;
    return this.x;
  }
}

const activeDrivers=new Set();
const elDrivers=new WeakMap();
let rafId=0;
function tickDrivers(now){
  rafId=0;
  for(const drv of [...activeDrivers]){
    if(drv(now)===false)activeDrivers.delete(drv);
  }
  if(activeDrivers.size>0)rafId=requestAnimationFrame(tickDrivers);
}
function registerDriver(fn,el,channel){
  if(el&&channel){
    let m=elDrivers.get(el);
    if(!m){m=new Map();elDrivers.set(el,m);}
    const prev=m.get(channel);
    if(prev)activeDrivers.delete(prev);
    const wrapped=ts=>{
      const keep=fn(ts);
      if(keep===false&&m.get(channel)===wrapped)m.delete(channel);
      return keep;
    };
    m.set(channel,wrapped);
    activeDrivers.add(wrapped);
  }else{
    activeDrivers.add(fn);
  }
  if(!rafId)rafId=requestAnimationFrame(tickDrivers);
}

/* Zero-Reflow GPU Curtain Entrance for Right Docks */
const dockSprings=new WeakMap();
function animateDock(el){
  if(!el||reducedMotion())return;
  let state=dockSprings.get(el);
  const now=performance.now();
  if(!state){
    state={x:new Spring(16,220,false),op:new Spring(0,170,true)};
    dockSprings.set(el,state);
  }else{
    state.x.x=Math.max(state.x.x,14);state.x.v=0;state.x.target=14;state.x.settled=false;state.x.lastMs=now;
    state.op.x=Math.min(state.op.x,0.35);state.op.v=0;state.op.target=0.35;state.op.settled=false;state.op.lastMs=now;
  }
  el.style.willChange='transform,opacity';
  const run=ts=>{
    if(!el.isConnected||!el.classList.contains('open')){
      el.style.transform='';el.style.opacity='';el.style.willChange='';
      return false;
    }
    const tx=state.x.step(0,ts,220);
    const op=state.op.step(1,ts,170);
    el.style.transform=tx>0.25?`translate3d(${tx.toFixed(2)}px,0,0)`:'';
    el.style.opacity=op<0.998?op.toFixed(3):'';
    if(state.x.settled&&state.op.settled){
      el.style.transform='';el.style.opacity='';el.style.willChange='';
      return false;
    }
    return true;
  };
  registerDriver(run,el,'dock');
  requestAnimationFrame(()=>el.querySelectorAll?.('.art-seg,.eff-seg,.sb-seg').forEach(syncSegThumb));
}

/* Raster-Bucket-Safe Origin-Aware Popover Spring + Subtle Item Stagger */
function animatePopover(el){
  if(!el)return;
  if(reducedMotion()){
    el.style.opacity='';el.style.transform='';
    return;
  }
  const now=performance.now();
  const sc=new Spring(0.945,150,true);
  const ty=new Spring(el.dataset.popDir==='up'?-4:4,155,false);
  const op=new Spring(0,120,true);
  sc.lastMs=ty.lastMs=op.lastMs=now;
  el.style.animation='none';
  el.style.willChange='transform,opacity';
  const items=[...el.querySelectorAll(':scope > .pop-opt, :scope > div > .pop-opt')].slice(0,10);
  items.forEach((it,idx)=>{
    if(typeof it.animate==='function'){
      it.animate([{opacity:0.35,transform:'translate3d(0,3px,0)'},{opacity:1,transform:'translate3d(0,0,0)'}],{duration:150,delay:Math.min(110,idx*14),easing:'cubic-bezier(0.22,1,0.36,1)',fill:'backwards'});
    }
  });
  const run=ts=>{
    if(!el.isConnected||!el.classList.contains('open')){
      el.style.transform='';el.style.opacity='';el.style.willChange='';
      return false;
    }
    const s=sc.step(1,ts,150);
    const y=ty.step(0,ts,155);
    const o=op.step(1,ts,120);
    el.style.transform=`translate3d(0,${y.toFixed(2)}px,0) scale(${s.toFixed(4)})`;
    el.style.opacity=o.toFixed(3);
    if(sc.settled&&ty.settled&&op.settled){
      el.style.transform='';el.style.opacity='';el.style.willChange='';
      return false;
    }
    return true;
  };
  registerDriver(run,el,'popover');
  requestAnimationFrame(()=>el.querySelectorAll?.('.art-seg,.eff-seg,.sb-seg,.sb-filters').forEach(syncSegThumb));
}

/* PressSink Tactile Scale with Hard <= 1.5px Per-Side Horizontal Inset Cap */
const PRESS_SEL='.hero-chip,.btn-pri,.btn-xs,.f-pill,.top-pill,.send-circle,.pill-trig,.swatch-ref-chip,.tdk-mini-btn,.plan-approve-btn';
const pressMap=new WeakMap();
function setPressTarget(el,pressed){
  if(!el||reducedMotion())return;
  const w=el.offsetWidth||48;
  const minScale=1-Math.min(0.016,3.0/Math.max(24,w));
  const target=pressed?minScale:1;
  let sp=pressMap.get(el);
  if(!sp){sp=new Spring(1,pressed?90:180,true);pressMap.set(el,sp);}
  el.style.willChange='transform';
  const run=ts=>{
    if(!el.isConnected){return false;}
    const s=sp.step(target,ts,pressed?90:180);
    el.style.transform=Math.abs(1-s)>0.0005?`scale(${s.toFixed(4)})`:'';
    if(sp.settled){
      if(target===1){el.style.transform='';el.style.willChange='';}
      return false;
    }
    return true;
  };
  registerDriver(run,el,'press');
}

let activePressedEl=null;
document.addEventListener('pointerdown',e=>{
  if(e.button!==0)return;
  const el=e.target&&e.target.closest&&e.target.closest(PRESS_SEL);
  if(!el||el.disabled)return;
  activePressedEl=el;
  setPressTarget(el,true);
},{passive:true});
const releasePress=()=>{
  if(activePressedEl){setPressTarget(activePressedEl,false);activePressedEl=null;}
};
window.addEventListener('pointerup',releasePress,{passive:true});
window.addEventListener('pointercancel',releasePress,{passive:true});

/* Zero-Reflow Elastic Stretch-Then-Settle Segmented Control Capsule (100px unit basis + GPU scaleX/scaleY) */
const segState=new WeakMap();
function syncSegThumb(seg){
  if(!seg||!seg.isConnected)return;
  const active=seg.querySelector('button.active,button.sel');
  if(!active||!active.offsetWidth){seg.classList.remove('has-seg-thumb');return;}
  let thumb=seg.querySelector(':scope > .seg-spring-thumb');
  if(!thumb){
    thumb=document.createElement('span');
    thumb.className='seg-spring-thumb';
    thumb.setAttribute('aria-hidden','true');
    seg.prepend(thumb);
  }
  const xL=active.offsetLeft,xR=xL+active.offsetWidth;
  const restW=Math.max(12,xR-xL);
  seg.classList.add('has-seg-thumb');
  let st=segState.get(seg);
  const applyTransform=(l,r,squash)=>{
    const w=Math.max(8,r-l);
    thumb.style.transform=`translate3d(${l.toFixed(2)}px,0,0) scale3d(${(w/100).toFixed(4)},${squash.toFixed(4)},1)`;
  };
  if(!st||reducedMotion()){
    st={l:new Spring(xL,170,false),r:new Spring(xR,170,false)};
    segState.set(seg,st);
    applyTransform(xL,xR,1);
    return;
  }
  const movingRight=xL>=st.l.x;
  const pLead=145,pTrail=205;
  const run=ts=>{
    if(!thumb.isConnected)return false;
    const cl=st.l.step(xL,ts,movingRight?pTrail:pLead);
    const cr=st.r.step(xR,ts,movingRight?pLead:pTrail);
    const curW=Math.max(8,cr-cl);
    const stretch=Math.max(0,(curW-restW)/Math.max(24,restW));
    const squash=1-Math.min(0.15,stretch*0.30);
    applyTransform(cl,cr,st.l.settled&&st.r.settled?1:squash);
    return !(st.l.settled&&st.r.settled);
  };
  registerDriver(run,seg,'seg');
}

/* Pure-Transform FLIP List Continuity (interruptible, bounded, resize/reduced-motion exempt) */
let resizingHoldUntil=0;
window.addEventListener('resize',()=>{resizingHoldUntil=performance.now()+240;},{passive:true});
function captureFlip(container,sel,attr){
  const map=new Map();
  if(!container||reducedMotion()||performance.now()<resizingHoldUntil)return map;
  const els=container.querySelectorAll(sel);
  if(els.length>48)return map;
  for(const el of els){
    const k=el.getAttribute(attr);
    if(k)map.set(k,el.getBoundingClientRect().top);
  }
  return map;
}
function playFlip(container,sel,attr,firstMap){
  if(!container||!firstMap||!firstMap.size||reducedMotion()||performance.now()<resizingHoldUntil)return;
  const els=container.querySelectorAll(sel);
  for(const el of els){
    const k=el.getAttribute(attr);
    if(!k||!firstMap.has(k))continue;
    const dy=firstMap.get(k)-el.getBoundingClientRect().top;
    if(Math.abs(dy)<1.5||Math.abs(dy)>360)continue;
    if(typeof el.animate==='function'){
      el.animate([{transform:`translate3d(0,${dy.toFixed(1)}px,0)`},{transform:'translate3d(0,0,0)'}],{duration:185,easing:'cubic-bezier(0.22,1,0.36,1)'});
    }
  }
}

function syncAllSegThumbs(){
  document.querySelectorAll('.art-seg,.eff-seg,.sb-seg,.sb-filters').forEach(syncSegThumb);
}
document.addEventListener('click',e=>{
  const seg=e.target&&e.target.closest&&e.target.closest('.art-seg,.eff-seg,.sb-seg,.sb-filters');
  if(seg)requestAnimationFrame(()=>syncSegThumb(seg));
});
window.addEventListener('resize',()=>requestAnimationFrame(syncAllSegThumbs),{passive:true});
if(typeof MutationObserver==='function'&&document.body){
  let moPending=false;
  const mo=new MutationObserver(muts=>{
    if(moPending)return;
    for(const m of muts){
      const t=m.target;
      if(t&&t.nodeType===1&&(t.matches?.('.art-seg,.eff-seg,.sb-seg,.sb-filters,.stg-backdrop,.pop,.art-dock,.diff-dock,.sidebar')||t.closest?.('.art-seg,.eff-seg,.sb-seg,.sb-filters'))){
        moPending=true;
        requestAnimationFrame(()=>{moPending=false;syncAllSegThumbs();});
        break;
      }
    }
  });
  mo.observe(document.body,{subtree:true,attributes:true,attributeFilter:['class']});
}
requestAnimationFrame(syncAllSegThumbs);

function animateModalFromTrigger(modalCard,triggerEl){
  if(!modalCard||reducedMotion()||typeof modalCard.animate!=='function')return;
  let dx=0,dy=12;
  if(triggerEl&&triggerEl.getBoundingClientRect){
    const tr=triggerEl.getBoundingClientRect(),mr=modalCard.getBoundingClientRect();
    if(tr.width>0&&mr.width>0){
      dx=Math.max(-48,Math.min(48,(tr.left+tr.width/2)-(mr.left+mr.width/2)));
      dy=Math.max(-44,Math.min(44,(tr.top+tr.height/2)-(mr.top+mr.height/2)));
    }
  }
  modalCard.animate(
    [{transform:`translate3d(${dx.toFixed(1)}px,${dy.toFixed(1)}px,0) scale3d(0.955,0.955,1)`,opacity:0.65},{transform:'translate3d(0,0,0) scale3d(1,1,1)',opacity:1}],
    {duration:205,easing:'cubic-bezier(0.22,1,0.36,1)'}
  );
}
function animateDockOrigin(dockEl,triggerEl){
  if(!dockEl)return;
  if(!triggerEl||reducedMotion()||typeof dockEl.animate!=='function'){animateDock(dockEl);return;}
  const tr=triggerEl.getBoundingClientRect(),dr=dockEl.getBoundingClientRect();
  const oy=dr.height>0?Math.max(8,Math.min(92,((tr.top+tr.height/2-dr.top)/dr.height)*100)):50;
  dockEl.style.transformOrigin=`0% ${oy.toFixed(1)}%`;
  dockEl.animate(
    [{transform:'translate3d(-14px,0,0) scale3d(0.975,0.985,1)',opacity:0.72},{transform:'translate3d(0,0,0) scale3d(1,1,1)',opacity:1}],
    {duration:210,easing:'cubic-bezier(0.22,1,0.36,1)'}
  );
}
function closeModalAnimated(backdrop,card,returnFocusEl){
  if(!backdrop)return;
  const finish=()=>{
    backdrop.classList.remove('open','closing');
    if(returnFocusEl&&returnFocusEl.isConnected&&typeof returnFocusEl.focus==='function'){
      try{returnFocusEl.focus({preventScroll:true});}catch(_){}
    }
  };
  if(reducedMotion()||!card||typeof card.animate!=='function'||!backdrop.classList.contains('open')){
    finish();
    return;
  }
  backdrop.classList.add('closing');
  const anim=card.animate(
    [{transform:'translate3d(0,0,0) scale3d(1,1,1)',opacity:1},{transform:'translate3d(0,6px,0) scale3d(0.972,0.972,1)',opacity:0}],
    {duration:140,easing:'cubic-bezier(0.32,0,0.67,0)',fill:'forwards'}
  );
  anim.onfinish=()=>{anim.cancel();finish();};
  anim.oncancel=()=>{if(backdrop.classList.contains('closing'))finish();};
}
function animateTabPane(paneEl,dir=1){
  if(!paneEl||reducedMotion()||typeof paneEl.animate!=='function')return;
  const dx=(dir>=0?1:-1)*8;
  paneEl.animate(
    [{transform:`translate3d(${dx}px,0,0)`,opacity:0.55},{transform:'translate3d(0,0,0)',opacity:1}],
    {duration:165,easing:'cubic-bezier(0.22,1,0.36,1)'}
  );
}
function tickNumber(el,nextText){
  if(!el)return;
  const s=String(nextText??'');
  if(el.textContent===s)return;
  el.textContent=s;
  if(reducedMotion()||typeof el.animate!=='function')return;
  el.animate(
    [{transform:'translate3d(0,3.5px,0)',opacity:0.55},{transform:'translate3d(0,0,0)',opacity:1}],
    {duration:135,easing:'cubic-bezier(0.22,1,0.36,1)'}
  );
}

global.TwigMotion={
  Spring,
  reducedMotion,
  animateDock,
  animateDockOrigin,
  animateModalFromTrigger,
  closeModalAnimated,
  animateTabPane,
  animatePopover,
  syncSegThumb,
  setPressTarget,
  captureFlip,
  playFlip,
  tickNumber
};
})(window);
