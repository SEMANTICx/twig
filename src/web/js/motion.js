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

/* Raster-Bucket-Safe Popover Spring (scale >= 0.94 avoids glyph re-rasterization jank) */
function animatePopover(el){
  if(!el||reducedMotion())return;
  const now=performance.now();
  const sc=new Spring(0.945,155,true);
  const ty=new Spring(5,165,false);
  const op=new Spring(0,130,true);
  sc.lastMs=ty.lastMs=op.lastMs=now;
  el.style.animation='none';
  el.style.willChange='transform,opacity';
  const run=ts=>{
    if(!el.isConnected||!el.classList.contains('open')){
      el.style.transform='';el.style.opacity='';el.style.willChange='';
      return false;
    }
    const s=sc.step(1,ts,155);
    const y=ty.step(0,ts,165);
    const o=op.step(1,ts,130);
    el.style.transform=`translate3d(0,${y.toFixed(2)}px,0) scale(${s.toFixed(4)})`;
    el.style.opacity=o.toFixed(3);
    if(sc.settled&&ty.settled&&op.settled){
      el.style.transform='';el.style.opacity='';el.style.willChange='';
      return false;
    }
    return true;
  };
  registerDriver(run,el,'popover');
  requestAnimationFrame(()=>el.querySelectorAll?.('.art-seg,.eff-seg,.sb-seg').forEach(syncSegThumb));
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

/* C1 Sliding Segmented Control Indicator */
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
  const x=active.offsetLeft,w=active.offsetWidth;
  seg.classList.add('has-seg-thumb');
  let st=segState.get(seg);
  if(!st||reducedMotion()){
    st={x:new Spring(x,185,false),w:new Spring(w,185,false)};
    segState.set(seg,st);
    thumb.style.transform=`translate3d(${x.toFixed(1)}px,0,0)`;
    thumb.style.width=`${w.toFixed(1)}px`;
    return;
  }
  const run=ts=>{
    if(!thumb.isConnected)return false;
    const cx=st.x.step(x,ts,185);
    const cw=st.w.step(w,ts,185);
    thumb.style.transform=`translate3d(${cx.toFixed(2)}px,0,0)`;
    thumb.style.width=`${cw.toFixed(2)}px`;
    return !(st.x.settled&&st.w.settled);
  };
  registerDriver(run,seg,'seg');
}

function syncAllSegThumbs(){
  document.querySelectorAll('.art-seg,.eff-seg,.sb-seg').forEach(syncSegThumb);
}
document.addEventListener('click',e=>{
  const seg=e.target&&e.target.closest&&e.target.closest('.art-seg,.eff-seg,.sb-seg');
  if(seg)requestAnimationFrame(()=>syncSegThumb(seg));
});
window.addEventListener('resize',()=>requestAnimationFrame(syncAllSegThumbs),{passive:true});
if(typeof MutationObserver==='function'&&document.body){
  let moPending=false;
  const mo=new MutationObserver(muts=>{
    if(moPending)return;
    for(const m of muts){
      const t=m.target;
      if(t&&t.nodeType===1&&(t.matches?.('.art-seg,.eff-seg,.sb-seg,.stg-backdrop,.pop,.art-dock,.diff-dock')||t.closest?.('.art-seg,.eff-seg,.sb-seg'))){
        moPending=true;
        requestAnimationFrame(()=>{moPending=false;syncAllSegThumbs();});
        break;
      }
    }
  });
  mo.observe(document.body,{subtree:true,attributes:true,attributeFilter:['class']});
}
requestAnimationFrame(syncAllSegThumbs);

global.TwigMotion={
  Spring,
  animateDock,
  animatePopover,
  syncSegThumb,
  setPressTarget
};
})(window);
