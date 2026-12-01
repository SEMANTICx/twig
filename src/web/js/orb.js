/* Twig Web Cockpit - Module 4/6: 128-Particle 10-Mode 3D ProgressOrb, WebGL Beam & Telemetry Popovers */
/* 1:1 Agy Powertools 128-Particle 10-Mode 3D Morphing ProgressOrb + WebGL SDF Beam + Dual Popovers */
const ORB_N=128;
const ORB_SEARCH_RE=/search|read|view|grep|find|list|glob|browse|inspect|resource|fetch|web|doc|wiki|drive|outline|symbol|lookup|query|memory|skill/i;
const ORB_CONNECT_RE=/subagent|swarm|agent|message|mcp|connect|sync|remote|ssh|quota|account|auth|login|delegate|spawn|task_start|task_wait/i;
const ORB_MODES=['solving','searching','working','composing','connecting','breathing','complete','stopped','error','idle'];
const ORB_MODE_LABELS={
  solving:'Solving - 思考推演',
  searching:'Searching - 检索查阅',
  working:'Working - 工具执行',
  composing:'Composing - 生成回复',
  connecting:'Connecting - 协作连接',
  breathing:'Waiting - 等待确认',
  complete:'Complete - 已完成',
  stopped:'Stopped - 已停止',
  error:'Error - 执行异常',
  idle:'Idle - 空闲待命'
};
const ORB_SEEDS=(()=>{
  const out=[],ga=Math.PI*(3-Math.sqrt(5)),rings=8,perRing=16;
  for(let i=0;i<ORB_N;i++){
    const fy=1-((i+0.5)/ORB_N)*2,fr=Math.sqrt(Math.max(0,1-fy*fy)),fth=ga*i;
    const row=Math.floor(i/perRing),col=i%perRing;
    const latPhi=((row+0.8)/(rings+0.6))*Math.PI,latTh=(col/perRing)*Math.PI*2;
    const h1=((i*37+13)%97)/97,h2=((i*53+29)%89)/89,h3=((i*71+7)%83)/83;
    out.push({
      i,fx:Math.cos(fth)*fr,fy,fz:Math.sin(fth)*fr,fth,
      row,col,latPhi,latTh,h1,h2,h3,
      nodePhi:Math.acos(1-2*((i%26)+0.5)/26),nodeTh:Math.PI*(1+Math.sqrt(5))*(i%26)
    });
  }
  return out;
})();
const orbRot3=(x,y,z,ax,ay)=>{
  const ca=Math.cos(ay),sa=Math.sin(ay),x1=x*ca+z*sa,z1=-x*sa+z*ca;
  const cb=Math.cos(ax),sb=Math.sin(ax),y2=y*cb-z1*sb,z2=y*sb+z1*cb;
  return[x1,y2,z2];
};
function orbParticleTarget(mode,i,t){
  const s=ORB_SEEDS[i];
  if(mode==='complete'||mode==='stopped'||mode==='error'){
    const ang=(i/ORB_N)*Math.PI*2-Math.PI/2;
    const jitter=mode==='error'?(((i*3)%5)-2)*0.045:0;
    const visible=i%3===0;
    const rad=1.02+jitter;
    const[x,y,z]=orbRot3(Math.cos(ang)*rad,Math.sin(ang)*rad,0,0.12,-0.08);
    return{x,y,z,a:visible?(mode==='stopped'?0.52:0.78):0,r:visible?0.78:0.4};
  }
  if(mode==='idle'){
    const ang=(i/ORB_N)*Math.PI*2;
    const visible=i%4===0;
    return{x:Math.cos(ang)*0.94,y:Math.sin(ang)*0.94,z:0,a:visible?0.42:0,r:0.72};
  }
  if(mode==='breathing'){
    const b=Math.sin(t*1.9),outer=i<84;
    const idx=outer?i:(i-84),cnt=outer?84:44;
    const ang=(idx/cnt)*Math.PI*2+(outer?t*0.22:-t*0.3);
    const rad=outer?(0.98+b*0.07):(0.66-b*0.05);
    const visible=idx%2===0;
    const[x,y,z]=orbRot3(Math.cos(ang)*rad,Math.sin(ang)*rad,Math.sin(ang*2)*0.06,0.12,Math.sin(t*0.5)*0.12);
    return{x,y,z,a:visible?(outer?0.82:0.42):0,r:outer?0.74:0.6};
  }
  if(mode==='solving'){
    const lock=Math.sin(t*0.85),rowDir=s.row%2===0?1:-1;
    const twist=Math.max(0,lock)*0.55*rowDir;
    const th=s.latTh+t*0.42*rowDir+twist;
    const sp=Math.sin(s.latPhi),cp=Math.cos(s.latPhi);
    const[x,y,z]=orbRot3(sp*Math.cos(th),cp,sp*Math.sin(th),0.32,t*0.38);
    return{x,y,z,a:0.84,r:0.72};
  }
  if(mode==='searching'){
    const[x,y,z]=orbRot3(s.fx,s.fy,s.fz,0.26,t*0.52);
    const scan=(t*2.1)%(Math.PI*2);
    const ang=(Math.atan2(x,z)+Math.PI*2)%(Math.PI*2);
    let diff=Math.abs(ang-scan);if(diff>Math.PI)diff=Math.PI*2-diff;
    const beam=Math.max(0,1-diff/0.52);
    return{x,y,z,a:0.36+beam*0.64,r:0.62+beam*0.44};
  }
  if(mode==='composing'){
    const u=(s.col/16)*Math.PI*2+t*0.42,v=((s.row+0.6)/8.2)*Math.PI;
    const sp=Math.sin(v),cp=Math.cos(v);
    const ripple=Math.sin(u*2-t*2.8+s.row*0.65)*0.11*sp;
    const rad=0.98+ripple;
    const[x,y,z]=orbRot3(sp*Math.cos(u)*rad,cp*rad,sp*Math.sin(u)*rad,0.26,t*0.32);
    const crest=0.5+0.5*Math.sin(u*2-t*2.8+s.row*0.65);
    return{x,y,z,a:0.32+crest*0.66,r:0.62+crest*0.3};
  }
  if(mode==='working'){
    // Energetic twin-vortex gyro rings + pulsing core so tool execution reads unmistakably at 38px
    if(i<96){
      const band=i%2===0?1:-1;
      const u=(i/96)*Math.PI*2+t*2.1*band;
      const tilt=band>0?0.68:-0.68;
      const rad=0.98+0.08*Math.sin(u*3-t*4.2);
      const[x,y,z]=orbRot3(Math.cos(u)*rad,Math.sin(u)*rad*0.24,Math.sin(u)*rad,tilt+Math.sin(t*1.1)*0.22,t*0.85*band);
      const pulse=0.5+0.5*Math.sin(u*2-t*3.8);
      return{x,y,z,a:0.42+pulse*0.56,r:0.66+pulse*0.36};
    }
    const[x,y,z]=orbRot3(s.fx*0.44,s.fy*0.44,s.fz*0.44,t*1.2,t*1.6);
    return{x,y,z,a:0.86,r:0.78};
  }
  if(i<26){
    const phi=s.nodePhi+Math.sin(t*(0.24+s.h1*0.3)+s.h2*6.283)*0.22;
    const th=s.nodeTh+t*(0.28+s.h3*0.26);
    const[x,y,z]=orbRot3(Math.sin(phi)*Math.cos(th),Math.cos(phi),Math.sin(phi)*Math.sin(th),0.22,t*0.22);
    return{x,y,z,a:0.94,r:0.86};
  }
  const[x,y,z]=orbRot3(s.fx*0.96,s.fy*0.96,s.fz*0.96,0.22,t*0.26);
  return{x,y,z,a:0.2,r:0.52};
}
function orbHeroAmbientTarget(i,t){
  const s=ORB_SEEDS[i];
  const br=0.95+0.045*Math.sin(t*1.35+s.h1*6.283);
  const[x,y,z]=orbRot3(s.fx*br,s.fy*br,s.fz*br,0.22+Math.sin(t*0.45)*0.12,t*0.34);
  return{x,y,z,a:0.36+0.52*s.h2,r:0.62+0.26*s.h3};
}
const orbSt={
  pts:Array.from({length:ORB_N},(_,i)=>orbParticleTarget('idle',i,1.2)),
  heroPts:Array.from({length:ORB_N},(_,i)=>orbHeroAmbientTarget(i,1.2)),
  ch:{edge:0,check:0,stop:0,err:0},
  t:1.2,lastMs:0,raf:0,tx:0,ty:0,ttx:0,tty:0,
  themeKey:'',ok:'#4ade80',er:'#f87171',wn:'#f59e0b',isDark:true
};
function wakeOrbIdle(){ensureOrbLoop();}
function countRunningSubagents(){
  const liveN=(curSid&&liveSubagents[curSid])||0;
  if(liveN>0)return liveN;
  const kids=(detail&&Array.isArray(detail.children))?detail.children:[];
  if(!kids.length)return 0;
  let n=0;
  for(const k of kids){
    const s=sessions.find(x=>x.sid===k.sid);
    if((s&&s.status==='running')||k.running)n++;
  }
  return n;
}
function refreshOrbThemeCache(){
  const customOn=!!(typeof customTheme!=='undefined'&&customTheme&&customTheme.enabled&&hexToRgb(customTheme.bg));
  const key=`${resolvedAppearance()}|${customOn?customTheme.bg:''}|${contrastMode}`;
  if(orbSt.themeKey===key)return;
  orbSt.themeKey=key;
  const cs=getComputedStyle(document.documentElement);
  orbSt.ok=cs.getPropertyValue('--ok').trim()||'#4ade80';
  orbSt.er=cs.getPropertyValue('--err').trim()||'#f87171';
  orbSt.wn=cs.getPropertyValue('--warn').trim()||'#f59e0b';
  orbSt.isDark=customOn?(hexLum(customTheme.bg)<=0.54):(resolvedAppearance()==='dark');
}
function cycleOrbPreviewMode(ev){
  if(ev)ev.stopPropagation();
  if(!orbPreviewMode)orbPreviewMode=ORB_MODES[0];
  else{
    const idx=ORB_MODES.indexOf(orbPreviewMode);
    orbPreviewMode=(idx>=0&&idx<ORB_MODES.length-1)?ORB_MODES[idx+1]:'';
  }
  ensureOrbLoop();
  updateLiveTaskClock();
  toast(orbPreviewMode?`Orb mode preview: ${ORB_MODE_LABELS[orbPreviewMode]}`:'Orb mode: Auto (live session state)');
}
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
  if(orbPreviewMode)return orbPreviewMode;
  if(cancelingSid&&cancelingSid===curSid&&detail&&detail.running)return 'working';
  const pend=(detail&&detail.pending)||[];
  if(pend.length)return 'breathing';
  if(detail&&detail.running){
    const ph=(curSid&&liveOrbPhase[curSid])||'';
    if(ph==='waiting')return 'breathing';
    if(ph==='retrying'||ph==='subagent'||ph==='background')return 'connecting';
    if(ph==='streaming')return 'composing';
    if(ph==='tool'){
      const tl=curSid&&liveTool[curSid];
      const hint=`${(curSid&&liveToolRaw[curSid])||''} ${tl?`${tl[0]||''} ${tl[1]||''}`:''}`;
      if(ORB_CONNECT_RE.test(hint))return 'connecting';
      if(ORB_SEARCH_RE.test(hint))return 'searching';
      return 'working';
    }
    if(ph==='solving')return 'solving';
    if(countRunningSubagents()>0)return 'connecting';
    if(ph==='waiting-model')return 'connecting';
    const tl=curSid&&liveTool[curSid];
    if(tl){
      const hint=`${(curSid&&liveToolRaw[curSid])||''} ${tl[0]||''} ${tl[1]||''}`;
      if(ORB_CONNECT_RE.test(hint))return 'connecting';
      if(ORB_SEARCH_RE.test(hint))return 'searching';
      return 'working';
    }
    if(curSid&&liveText[curSid])return 'composing';
    return 'solving';
  }
  if(lastOrbStatus==='error')return 'error';
  if(lastOrbStatus==='stopped')return 'stopped';
  if(lastOrbStatus==='complete'||(detail&&Array.isArray(detail.messages)&&detail.messages.some(m=>m.role==='assistant')))return 'complete';
  return 'idle';
}
function paintOrbCanvas(cv,size,particles,channels,t,isDark,ok,wn,er,mode,allowGlyph=true){
  const ctx=cv.getContext('2d');if(!ctx)return;
  const dpr=Math.min(3,Math.max(2,window.devicePixelRatio||2));
  const px=Math.round(size*dpr);
  if(cv.width!==px||cv.height!==px){cv.width=px;cv.height=px;}
  const tipKey=`${mode}:${orbPreviewMode?'1':'0'}`;
  if(cv.dataset.orbTipKey!==tipKey){
    cv.dataset.orbTipKey=tipKey;
    cv.dataset.orbMode=mode;
    cv.title=`${ORB_MODE_LABELS[mode]||mode}${orbPreviewMode?' (Preview - click to cycle)':' (Click to preview 10 modes)'}`;
  }
  ctx.save();
  ctx.setTransform(dpr,0,0,dpr,0,0);
  const cx=size/2,cy=size/2,R=size*0.39,fov=3.4,unit=size/44;
  const mono=isDark?[244,244,246]:[24,24,27];
  const rgba=a=>`rgba(${mono[0]},${mono[1]},${mono[2]},${Math.max(0,Math.min(1,a)).toFixed(3)})`;
  ctx.clearRect(0,0,size,size);
  const projected=new Array(particles.length);
  for(let i=0;i<particles.length;i++){
    const p=particles[i];
    const[rx,ry,rz]=(orbSt.tx||orbSt.ty)?orbRot3(p.x,p.y,p.z,orbSt.tx,orbSt.ty):[p.x,p.y,p.z];
    const s=fov/(fov-rz);
    projected[i]={sx:cx+rx*R*s,sy:cy+ry*R*s,z:rz,s,d:(rz+1)*0.5,a:p.a,r:p.r,i};
  }
  if(channels.edge>0.01){
    ctx.lineWidth=Math.max(0.55,unit*0.6);
    const nodeCount=Math.min(26,particles.length),activeEdges=[];
    for(let i=0;i<nodeCount;i++){
      const a0=particles[i],pa=projected[i];
      for(let j=i+1;j<nodeCount;j++){
        const b0=particles[j];
        const dist=Math.hypot(a0.x-b0.x,a0.y-b0.y,a0.z-b0.z);
        if(dist<0.95){
          const pb=projected[j];
          const fade=(1-dist/0.95)*(0.2+0.8*((pa.d+pb.d)*0.5))*channels.edge;
          ctx.strokeStyle=rgba(fade*(isDark?0.46:0.36));
          ctx.beginPath();ctx.moveTo(pa.sx,pa.sy);ctx.lineTo(pb.sx,pb.sy);ctx.stroke();
          if(activeEdges.length<4&&fade>0.22)activeEdges.push([pa,pb]);
        }
      }
    }
    for(let k=0;k<activeEdges.length;k++){
      const[pa,pb]=activeEdges[k],u=(t*0.85+k*0.33)%1;
      ctx.fillStyle=rgba(0.9*channels.edge);
      ctx.beginPath();ctx.arc(pa.sx+(pb.sx-pa.sx)*u,pa.sy+(pb.sy-pa.sy)*u,Math.max(0.75,unit*0.95),0,Math.PI*2);ctx.fill();
    }
  }
  projected.sort((a,b)=>a.z-b.z);
  for(const p of projected){
    if(p.a<0.015)continue;
    const depthAlpha=p.a*(0.16+0.84*Math.pow(Math.max(0,Math.min(1,p.d)),1.15));
    ctx.fillStyle=rgba(depthAlpha*(isDark?0.96:0.88));
    ctx.beginPath();
    ctx.arc(p.sx,p.sy,Math.max(0.45,p.r*unit*p.s),0,Math.PI*2);
    ctx.fill();
  }
  if(allowGlyph&&(channels.check>0.02||channels.stop>0.02||channels.err>0.02)){
    ctx.lineCap='round';ctx.lineJoin='round';
    ctx.lineWidth=Math.max(1.65,size*0.042);
    if(channels.check>0.02){
      ctx.strokeStyle=ok;ctx.globalAlpha=0.92*channels.check;
      ctx.beginPath();ctx.moveTo(cx-size*0.12,cy+size*0.01);ctx.lineTo(cx-size*0.03,cy+size*0.1);ctx.lineTo(cx+size*0.13,cy-size*0.09);ctx.stroke();
    }
    if(channels.stop>0.02){
      ctx.fillStyle=wn;ctx.globalAlpha=0.82*channels.stop;
      const sq=size*0.15;
      ctx.beginPath();
      if(ctx.roundRect)ctx.roundRect(cx-sq/2,cy-sq/2,sq,sq,size*0.032);
      else ctx.rect(cx-sq/2,cy-sq/2,sq,sq);
      ctx.fill();
    }
    if(channels.err>0.02){
      ctx.strokeStyle=er;ctx.fillStyle=er;ctx.globalAlpha=0.92*channels.err;
      ctx.beginPath();ctx.moveTo(cx,cy-size*0.12);ctx.lineTo(cx,cy+size*0.03);ctx.stroke();
      ctx.beginPath();ctx.arc(cx,cy+size*0.11,Math.max(1.1,size*0.026),0,Math.PI*2);ctx.fill();
    }
  }
  ctx.restore();
}
function canAnimateOrb(){
  return !document.hidden;
}
function ensureOrbLoop(){
  if(orbSt.raf)return;
  orbSt.lastMs=performance.now();
  const frame=now=>{
    if(!canAnimateOrb()){orbSt.raf=0;return;}
    const insp=document.getElementById('insp');
    const inspCv=(!tpCollapsed&&insp&&(!insp.classList.contains('shut')||insp.classList.contains('mob-open')))?document.getElementById('tp-sphere'):null;
    const inlineCv=document.getElementById('inline-orb-cv');
    const heroCv=document.getElementById('hero-orb-cv');
    if(!inspCv&&!inlineCv&&!heroCv){orbSt.raf=0;return;}
    const mode=orbPreviewMode||(heroCv&&!(detail&&detail.running)&&!((detail&&detail.pending)||[]).length?'idle':resolveProgressOrbMode());
    const isModeAnimated=mode==='solving'||mode==='searching'||mode==='working'||mode==='composing'||mode==='connecting'||mode==='breathing';
    const dt=orbSt.lastMs?Math.min(0.05,Math.max(0.001,(now-orbSt.lastMs)/1000)):0.016;
    orbSt.lastMs=now;
    if(isModeAnimated||heroCv)orbSt.t+=dt;
    const k=1-Math.exp(-dt*6.2),t=orbSt.t;
    const pill=document.getElementById('tp-mode-pill');if(pill&&pill.textContent!==mode)pill.textContent=mode;
    const wantCh={edge:mode==='connecting'?1:0,check:mode==='complete'?1:0,stop:mode==='stopped'?1:0,err:mode==='error'?1:0};
    let maxDelta=0;
    for(const ck of['edge','check','stop','err']){
      const diff=wantCh[ck]-orbSt.ch[ck];
      orbSt.ch[ck]+=diff*k;
      if(Math.abs(diff)>maxDelta)maxDelta=Math.abs(diff);
    }
    orbSt.tx+=(orbSt.ttx-orbSt.tx)*Math.min(1,dt*10);
    orbSt.ty+=(orbSt.tty-orbSt.ty)*Math.min(1,dt*10);
    for(let i=0;i<ORB_N;i++){
      const tg=orbParticleTarget(mode,i,t),p=orbSt.pts[i];
      const dx=tg.x-p.x,dy=tg.y-p.y,dz=tg.z-p.z,da=tg.a-p.a,dr=tg.r-p.r;
      p.x+=dx*k;p.y+=dy*k;p.z+=dz*k;p.a+=da*k;p.r+=dr*k;
      const d=Math.abs(dx)+Math.abs(dy)+Math.abs(dz)+Math.abs(da);
      if(d>maxDelta)maxDelta=d;
      if(heroCv){
        const htg=orbPreviewMode?tg:orbHeroAmbientTarget(i,t),hp=orbSt.heroPts[i];
        hp.x+=(htg.x-hp.x)*k;hp.y+=(htg.y-hp.y)*k;hp.z+=(htg.z-hp.z)*k;hp.a+=(htg.a-hp.a)*k;hp.r+=(htg.r-hp.r)*k;
      }
    }
    refreshOrbThemeCache();
    if(inspCv)paintOrbCanvas(inspCv,38,orbSt.pts,orbSt.ch,t,orbSt.isDark,orbSt.ok,orbSt.wn,orbSt.er,mode,true);
    if(inlineCv)paintOrbCanvas(inlineCv,38,orbSt.pts,orbSt.ch,t,orbSt.isDark,orbSt.ok,orbSt.wn,orbSt.er,mode,true);
    if(heroCv)paintOrbCanvas(heroCv,52,orbSt.heroPts,orbPreviewMode?orbSt.ch:{edge:0,check:0,stop:0,err:0},t,orbSt.isDark,orbSt.ok,orbSt.wn,orbSt.er,orbPreviewMode||'idle',!!orbPreviewMode);
    if(detail&&detail.running)updateLiveTaskClock();
    if(!orbSt.lastLinTick||now-orbSt.lastLinTick>950){
      orbSt.lastLinTick=now;
      document.querySelectorAll('.lin-live-sec[data-start]').forEach(el=>{
        el.textContent=`${Math.max(1,Math.floor((Date.now()-(+el.dataset.start||Date.now()))/1000))}s`;
      });
    }
    if(!isModeAnimated&&!heroCv&&maxDelta<0.004&&Math.abs(orbSt.tx)<0.002&&Math.abs(orbSt.ty)<0.002&&Math.abs(orbSt.ttx)<0.002&&Math.abs(orbSt.tty)<0.002){
      orbSt.raf=0;return;
    }
    orbSt.raf=requestAnimationFrame(frame);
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
  const inTxt=document.getElementById('inline-orb-txt'),inClk=document.getElementById('inline-orb-clock'),inSub=document.getElementById('inline-orb-sub');
  const tel=(detail&&detail.telemetry)||{};
  const ts=tel.turn_stats||[],lastTurn=ts.length?ts[ts.length-1]:null;
  if(orbPreviewMode&&!(detail&&detail.running)){
    if(stTxt)stTxt.textContent=ORB_MODE_LABELS[orbPreviewMode]||orbPreviewMode;
    if(stSub)stSub.textContent='Previewing mode - click orb to cycle';
    return;
  }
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
  const ph=(curSid&&liveOrbPhase[curSid])||'';
  const actTl=curSid&&liveTool[curSid];
  const sec=Math.max(0,Math.floor(elMs/1000));
  const runningSubs=countRunningSubagents();
  const phase=(cancelingSid&&cancelingSid===curSid)?'Stopping turn'
    :ph==='retrying'?'Retrying request'
    :ph==='background'?'Background task running'
    :ph==='subagent'||runningSubs>0?`Subagents running (${Math.max(1,runningSubs)})`
    :ph==='streaming'?'Composing response'
    :ph==='tool'&&actTl?actTl[0]
    :ph==='solving'?'Reasoning deeply'
    :actTl?actTl[0]
    :curSid&&liveText[curSid]&&!ph?'Composing response'
    :curSid&&liveReasoning[curSid]&&!ph?'Reasoning deeply'
    :'Waiting for model';
  const subTxt=lastRetryReason||(actTl&&actTl[1]?String(actTl[1]).slice(0,68):'');
  if(stTxt)stTxt.textContent=`${phase} (${sec}s)`;
  if(stSub)stSub.textContent=subTxt;
  if(inTxt)inTxt.textContent=phase;
  if(inClk)inClk.textContent=`${sec}s`;
  if(inSub&&subTxt)inSub.textContent=subTxt;
  const fr=document.getElementById('tp-foot-r');
  if(fr)fr.textContent=`Elapsed ${fmtClock(elMs)}`;
}
function computeOrbMeta(activeTl,pending){
  const tel=(detail&&detail.telemetry)||{};
  const todos=(detail&&detail.todos)||[];
  const doneCnt=todos.filter(t=>t.status==='completed').length;
  const stMs=tel.active_start_ms||streamStartMs||Date.now();
  const sec=Math.max(0,Math.floor((Date.now()-stMs)/1000));
  const ph=(curSid&&liveOrbPhase[curSid])||'';
  const runningSubs=countRunningSubagents();
  let head='Waiting for model',sub='';
  if(cancelingSid&&cancelingSid===curSid){head='Stopping turn';sub='Finishing clean cancellation';}
  else if(pending&&pending.length){
    head=pending[0].name==='ask_user'?'Waiting for your decision':`Awaiting approval (${pending[0].name})`;
    sub='Paused safely until you respond below';
  }else if(ph==='retrying'){head='Retrying request';}
  else if(ph==='background'){head='Background task running';}
  else if(ph==='subagent'||runningSubs>0){head=`Subagents running (${Math.max(1,runningSubs)})`;}
  else if(ph==='streaming'){head='Composing response';}
  else if(ph==='tool'&&activeTl){head=activeTl[0]||'Working';sub=String(activeTl[1]||'').slice(0,68);}
  else if(ph==='solving'){head='Reasoning deeply';}
  else if(activeTl){head=activeTl[0]||'Working';sub=String(activeTl[1]||'').slice(0,68);}
  else if(curSid&&liveText[curSid]){head='Composing response';}
  else if(curSid&&liveReasoning[curSid]){head='Reasoning deeply';}
  if(lastRetryReason)sub=lastRetryReason;
  const fallbackSub=todos.length?(todos.find(t=>t.status==='in_progress')?.content||`${doneCnt} of ${todos.length} steps completed`):'Live agent turn in progress';
  return{head,sec,sub:sub||fallbackSub,stepTxt:todos.length?`${doneCnt}/${todos.length} steps`:''};
}
function renderInlineOrbPod(activeTl,pending){
  const m=computeOrbMeta(activeTl,pending);
  const stepPill=`<span class="f-pill" id="inline-orb-steps" style="height:19px;font:500 10.5px/1 var(--font-mono);display:${m.stepTxt?'inline-flex':'none'}">${esc(m.stepTxt)}</span>`;
  return `<div class="live-orb-pod">
    <canvas class="inline-orb-cv" id="inline-orb-cv" width="76" height="76" onclick="cycleOrbPreviewMode(event)" onmousemove="onOrbPointerMove(event)" onmouseleave="onOrbPointerLeave()"></canvas>
    <div class="lop-main">
      <div class="lop-title"><span id="inline-orb-txt">${esc(m.head)}</span><span class="lop-clock" id="inline-orb-clock" style="display:${detail&&detail.running?'inline':'none'}">${m.sec}s</span>${stepPill}</div>
      <div class="lop-sub" id="inline-orb-sub">${esc(m.sub)}</div>
    </div>
    <button class="meta-lnk" onclick="toggleInspector()" title="Open Workspace & Activity sheet (Ctrl+I)">Details</button>
  </div>`;
}
function renderStepBar(todos,running,mode){
  if(!todos.length)return '';
  if(todos.length>10){
    const done=todos.filter(t=>t.status==='completed').length;
    const pct=Math.min(100,Math.round((done*100)/todos.length));
    return `<div class="tp-seg-bar"><span class="tp-seg"><span style="display:block;height:100%;width:${pct}%;background:var(--ok);border-radius:99px"></span></span></div>`;
  }
  return `<div class="tp-seg-bar">${todos.map(t=>{
    const paused=!running&&mode==='stopped'&&t.status!=='completed';
    const cls=t.status==='completed'?'done':paused?'wait':t.status==='in_progress'?'cur':'';
    return `<span class="tp-seg ${cls}"></span>`;
  }).join('')}</div>`;
}
function todoGlyphSvg(st,paused){
  if(st==='completed')return '<svg class="todo-svg done" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2" fill="var(--ok-bg)" stroke="var(--ok)" stroke-width="1.35"/><path d="m5.3 8.1 1.8 1.8 3.6-3.7" fill="none" stroke="var(--ok)" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  if(paused)return '<svg class="todo-svg wait" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2" fill="none" stroke="var(--warn)" stroke-width="1.35"/><path d="M6.6 5.6v4.8M9.4 5.6v4.8" stroke="var(--warn)" stroke-width="1.4" stroke-linecap="round"/></svg>';
  if(st==='in_progress')return '<svg class="todo-svg cur" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2" fill="none" stroke="var(--accent)" stroke-width="1.4"/><circle cx="8" cy="8" r="2.5" fill="var(--accent)"/></svg>';
  return '<svg class="todo-svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.8" fill="none" stroke="var(--border-hi)" stroke-width="1.35"/></svg>';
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
  document.getElementById('todo-ttl').textContent=todos.length?'Progress':'Activity';
  document.getElementById('tp-cnt').textContent=String(todos.length||totalCalls||turnStats.length||0);
  const pctEl=document.getElementById('tp-pct');
  if(pctEl)pctEl.textContent=todos.length?`${doneCnt}/${todos.length}`:'';
  const foldBtn=document.getElementById('tp-fold-btn');
  foldBtn.style.display=(todos.length&&recent.length&&!tpCollapsed)?'inline-flex':'none';
  foldBtn.textContent=tpShowTools?'Hide':`Tools ${recent.length}`;
  foldBtn.classList.toggle('on',tpShowTools);
  document.getElementById('tp-chev')?.classList.toggle('shut',tpCollapsed);
  const bodyWrap=document.getElementById('tp-body-wrap');
  if(bodyWrap)bodyWrap.style.display=tpCollapsed?'none':'block';
  updateLiveTaskClock();
  ensureOrbLoop();

  const dotsSlot=document.getElementById('tp-dots-slot');
  const todoBox=document.getElementById('todo-list');
  if(todos.length){
    dotsSlot.innerHTML=renderStepBar(todos,running,mode);
    todoBox.innerHTML=todos.map(t=>{
      const paused=!running&&mode==='stopped'&&t.status!=='completed';
      const cls=t.status==='completed'?'done':t.status==='in_progress'?'cur':'';
      return `<div class="todo-it ${cls}">${todoGlyphSvg(t.status,paused)}<span class="todo-txt">${esc(t.content)}</span></div>`;
    }).join('');
  }else{dotsSlot.innerHTML='';todoBox.innerHTML='';}

  const tlBox=document.getElementById('tp-tl');
  const showTl=!todos.length||tpShowTools;
  if(showTl&&recent.length){
    tlBox.innerHTML=recent.slice(-6).map(r=>{
      const dotCls=r.running?'run':(r.ok===false?'err':'ok');
      const dur=r.running?'live':fmtDurShort(r.elapsed_ms||0);
      return `<div class="tp-step"><span class="tp-dot ${dotCls}"></span><span class="tp-lbl" title="${esc(r.label)}">${esc(r.label)}</span><span class="tp-dur">${esc(dur)}</span></div>`;
    }).join('');
  }else tlBox.innerHTML='';

  const foot=document.getElementById('tp-foot');
  const elMs=running?Math.max(0,Date.now()-(tel.active_start_ms||Date.now())):(lastTurn?lastTurn.elapsed_ms:0);
  if(foot){
    const showFoot=running||(turnStats.length>0&&!todos.length);
    foot.style.display=showFoot?'flex':'none';
    document.getElementById('tp-foot-l').textContent=running?`${totalCalls} tool${totalCalls===1?'':'s'}`:`${turnStats.length} turn${turnStats.length===1?'':'s'} / ${totalCalls} tools`;
    document.getElementById('tp-foot-r').textContent=running?`Elapsed ${fmtClock(elMs)}`:fmtDurShort(elMs);
  }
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
  const lastCallIn=tel.last_call_input_tokens||0;
  const lastCallOut=tel.last_call_output_tokens||0;
  let msgTok=rawMsgTok;
  if(lastCallIn>overhead){
    msgTok=Math.max(rawMsgTok,lastCallIn+lastCallOut-overhead);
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
  const pts=ts.filter(t=>Math.max(t.output_tokens||0,t.reasoning_tokens||0)>0&&(t.model_ms||0)>80).map((t,idx)=>{
    const tok=Math.max(t.output_tokens||0,t.reasoning_tokens||0);
    return {
      spd:+((tok*1000)/t.model_ms).toFixed(1),
      model:shortModel(t.model||(detail&&detail.model)||activeModel),
      ts:t.ts||0,
      turn:idx+1,
    };
  });
  if(detail&&detail.running){
    if(speedSamples.length){
      speedSamples.slice(-6).forEach(s=>pts.push({spd:s,model:shortModel(selModel||activeModel),ts:Date.now(),turn:pts.length+1}));
    }
    if(liveSpdEma>0&&(!pts.length||pts[pts.length-1].spd!==liveSpdEma)){
      pts.push({spd:liveSpdEma,model:shortModel(selModel||activeModel),ts:Date.now(),turn:pts.length+1});
    }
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
  const stroke=val>=85?'var(--err)':val>65?'var(--warn)':'currentColor';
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
  if(btn){btn.classList.toggle('live',curSpd>0);btn.classList.toggle('idle-hide',curSpd<=0);}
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
      <div style="display:flex;align-items:center;gap:6px;color:var(--fg-muted);font-size:12px"><span style="display:inline-flex;align-items:center;gap:5px">${svgIco('bot')}<span>Subagents</span></span><span class="tp-badge">${m.kids.length}</span></div>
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
            <div style="display:flex;align-items:center;gap:6px;color:var(--fg-muted);font-size:12px;margin-bottom:2px"><span style="display:inline-flex;align-items:center;gap:5px">${svgIco('bot')}<span>Subagents</span></span><span class="tp-badge">${kids.length}</span></div>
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

