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
function isReducedOrbMotion(){
  return !!(window.TwigMotion&&TwigMotion.reducedMotion&&TwigMotion.reducedMotion());
}
function canAnimateOrb(){
  return orbEnabled&&!document.hidden;
}
function ensureOrbLoop(){
  if(orbSt.raf)return;
  if(isReducedOrbMotion()){
    // Render one clean static frame in reduced-motion mode and stop RAF completely.
    const insp=document.getElementById('insp');
    const inspCv=(!tpCollapsed&&insp&&(!insp.classList.contains('shut')||insp.classList.contains('mob-open')))?document.getElementById('tp-sphere'):null;
    const inlineCv=document.getElementById('inline-orb-cv');
    const heroCv=document.getElementById('hero-orb-cv');
    if(!inspCv&&!inlineCv&&!heroCv)return;
    const mode=orbPreviewMode||(heroCv&&!(detail&&detail.running)&&!((detail&&detail.pending)||[]).length?'idle':resolveProgressOrbMode());
    const wantCh={edge:mode==='connecting'?1:0,check:mode==='complete'?1:0,stop:mode==='stopped'?1:0,err:mode==='error'?1:0};
    const pts=Array.from({length:ORB_N},(_,i)=>orbParticleTarget(mode,i,1.2));
    refreshOrbThemeCache();
    if(inspCv)paintOrbCanvas(inspCv,38,pts,wantCh,1.2,orbSt.isDark,orbSt.ok,orbSt.wn,orbSt.er,mode,true);
    if(inlineCv)paintOrbCanvas(inlineCv,38,pts,wantCh,1.2,orbSt.isDark,orbSt.ok,orbSt.wn,orbSt.er,mode,true);
    if(heroCv)paintOrbCanvas(heroCv,52,orbSt.heroPts,orbPreviewMode?wantCh:{edge:0,check:0,stop:0,err:0},1.2,orbSt.isDark,orbSt.ok,orbSt.wn,orbSt.er,orbPreviewMode||'idle',!!orbPreviewMode);
    return;
  }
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
  st.lastDrawMs=0;
  const step=now=>{
    const visible=!document.hidden;
    const active=!!(beamOn&&((detail&&detail.running)||beamPreview)&&visible);
    if(visible&&!inForeground()&&st.fade>0.98&&now-(st.lastDrawMs||0)<48){
      st.raf=requestAnimationFrame(step);return;
    }
    st.lastDrawMs=now;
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
  const silentMs=(!actTl&&(ph==='streaming'||ph==='solving'||ph==='waiting-model'||!ph))
    ?Math.max(0,Date.now()-Math.max(lastStreamDeltaMs||0,stMs))
    :0;
  const stallHint=silentMs>=90000?`Stream silent ${Math.floor(silentMs/1000)}s - monitoring for stall`:'';
  const subTxt=lastRetryReason||stallHint||(actTl&&actTl[1]?String(actTl[1]).slice(0,68):'');
  if(stTxt)stTxt.textContent=`${phase} (${sec}s)`;
  if(stSub){
    stSub.textContent=subTxt;
    stSub.style.color=(stallHint&&!lastRetryReason)?'var(--warn)':'';
  }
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
function fmtTtft(ms){
  const v=Number(ms);
  if(!Number.isFinite(v)||v<=0)return '—';
  if(v<1000)return `${Math.round(v)}ms`;
  if(v<10000)return `${(v/1000).toFixed(1)}s`;
  return fmtDurLong(v);
}
function fmtPctCell(tok,pct){
  if(pct==null||!Number.isFinite(pct))return '—';
  if((tok||0)>0&&pct<0.1)return '<0.1%';
  return `${pct.toFixed(1)}%`;
}
function apportionTokens(weights,targetTotal){
  const totW=weights.reduce((s,w)=>s+Math.max(0,w||0),0);
  if(!(totW>0)||!(targetTotal>0))return weights.map(()=>0);
  const exact=weights.map(w=>(targetTotal*Math.max(0,w||0))/totW);
  const counts=exact.map(Math.floor);
  let rem=targetTotal-counts.reduce((a,b)=>a+b,0);
  const order=exact.map((v,i)=>({i,f:v-counts[i]})).sort((a,b)=>b.f-a.f);
  for(let k=0;k<order.length&&rem>0;k++){counts[order[k].i]++;rem--;}
  return counts;
}
function estCacheSavingsUsd(u,meta){
  const p=(meta&&meta.pricing)||{};
  const inR=typeof p.input_per_mtok==='number'?p.input_per_mtok:2.5;
  const caR=typeof p.cache_read_per_mtok==='number'?p.cache_read_per_mtok:(inR*0.1);
  const cac=Math.min(u?.input_tokens||0,u?.cached_input_tokens||0);
  return Math.max(0,(cac*Math.max(0,inR-caR))/1e6);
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
  const pinBytes=(Array.isArray(bd.pin_items)?bd.pin_items:[]).reduce((s,x)=>s+(x.bytes||0),0);
  const overhead=sysPromptTok+sysToolsTok+skillsTok+subTok+pluginsTok+mcpTok+rulesTok;
  const rawMsgTok=Math.round(((tel.user_bytes||0)+(tel.assistant_bytes||0)+(tel.tool_bytes||0)+pinBytes)/4);
  const lastCallIn=tel.last_call_input_tokens||0;
  const lastCallOut=tel.last_call_output_tokens||0;
  let msgTok=rawMsgTok;
  if(lastCallIn>overhead){
    msgTok=Math.max(rawMsgTok,lastCallIn+lastCallOut-overhead);
  }
  const hasSession=!!(curSid&&(rawMsgTok>0||ts.length>0));
  const rawUsedTok=hasSession?(msgTok+overhead):overhead;
  const overCapacity=rawUsedTok>winTok;
  const usedTok=rawUsedTok;
  const otherTok=Math.max(0,lastCallIn>0&&hasSession?Math.max(0,lastCallIn-(msgTok+overhead)):0);
  const freeTok=Math.max(0,winTok-usedTok);
  const usedPct=(usedTok*100)/winTok;
  const compactedPending=!!((tel.compactions||0)>0&&(!lastTurn||tel.compacted_after_reply));
  return{meta,winTok,usedTok,usedPct,overCapacity,compactedPending,msgTok:hasSession?msgTok:0,sysPromptTok,sysToolsTok,skillsTok,subTok,pluginsTok,mcpTok,rulesTok,otherTok,freeTok,lastTurn,kids,tel,bd};
}
function largestRemainderPcts(toks,total){
  if(total<=0)return toks.map(()=>0);
  const exact=toks.map(t=>(Math.max(0,t)*1000)/total);
  const floors=exact.map(x=>Math.floor(x));
  let rem=Math.max(0,1000-floors.reduce((a,b)=>a+b,0));
  const order=exact.map((x,i)=>({i,f:x-floors[i]})).sort((a,b)=>b.f-a.f);
  for(let k=0;k<order.length&&rem>0;k++){floors[order[k].i]++;rem--;}
  return floors.map(x=>x/10);
}
function getSessionSpeedPoints(){
  const tel=(detail&&detail.telemetry)||{};
  const reqs=Array.isArray(tel.requests)?tel.requests:[];
  let pts=[];
  if(reqs.length){
    pts=reqs.map((r,idx)=>{
      const outTok=Number(r.output_tokens)||0;
      const thinkTok=Number(r.reasoning_tokens)||0;
      const effOut=Math.max(outTok,thinkTok);
      const durMs=Number(r.duration_ms)||0;
      const spd=(effOut>0&&durMs>40)?+((effOut*1000)/durMs).toFixed(1):0;
      return{
        spd,outTok:effOut,thinkTok,durMs,
        ttftMs:(r.ttft_ms!=null&&r.ttft_ms>0)?Number(r.ttft_ms):null,
        mode:r.streamed===true?'stream':(r.streamed===false?'whole':null),
        retries:Number(r.retries)||0,
        aux:!!r.after_compaction&&outTok===0,
        model:shortModel(r.model||(detail&&detail.model)||activeModel),
        rawModel:r.model||(detail&&detail.model)||activeModel,
        ts:r.ts||0,
        turn:idx+1,
      };
    }).filter(p=>!p.aux&&p.spd>0&&p.outTok>0);
  }else{
    const ts=tel.turn_stats||[];
    pts=ts.filter(t=>Math.max(t.output_tokens||0,t.reasoning_tokens||0)>0&&(t.model_ms||0)>80).map((t,idx)=>{
      const tok=Math.max(t.output_tokens||0,t.reasoning_tokens||0);
      return{
        spd:+((tok*1000)/t.model_ms).toFixed(1),
        outTok:tok,thinkTok:t.reasoning_tokens||0,durMs:t.model_ms||0,
        ttftMs:null,mode:null,retries:0,aux:false,
        model:shortModel(t.model||(detail&&detail.model)||activeModel),
        rawModel:t.model||(detail&&detail.model)||activeModel,
        ts:t.ts||0,turn:idx+1,
      };
    });
  }
  if(detail&&detail.running&&liveSpdEma>0){
    const estOut=Math.max(1,Math.round(estimateStreamTokens((curSid&&liveText[curSid])||'')+estimateStreamTokens((curSid&&liveReasoning[curSid])||'')));
    pts.push({
      spd:liveSpdEma,outTok:estOut,thinkTok:0,
      durMs:Math.max(100,Date.now()-(streamGenStartMs||streamStartMs||Date.now())),
      ttftMs:firstTokMs||null,mode:'stream',retries:0,aux:false,
      model:shortModel(selModel||activeModel),rawModel:selModel||activeModel,
      ts:Date.now(),turn:pts.length+1,
    });
  }
  return pts.slice(-14);
}
function getSessionSpeedSeries(){
  return getSessionSpeedPoints().map(p=>p.spd);
}
function computeWeightedAvgSpd(pts){
  if(!pts.length)return 0;
  const w=pts.filter(x=>x.outTok>0&&x.durMs>40);
  if(w.length===pts.length){
    const sOut=w.reduce((a,x)=>a+x.outTok,0),sDur=w.reduce((a,x)=>a+x.durMs,0);
    if(sDur>0)return +((sOut*1000)/sDur).toFixed(1);
  }
  return +(pts.reduce((a,x)=>a+x.spd,0)/pts.length).toFixed(1);
}
let quotaFetchBusy=false;
function ensureUsageForQuota(force=false){
  if((usageData&&!force)||quotaFetchBusy)return;
  quotaFetchBusy=true;
  api('/api/usage').then(d=>{
    if(d&&!d.error){usageData=d;syncQuotaRing();}
  }).finally(()=>{quotaFetchBusy=false;});
}
function resolveActivePoolKey(mdl){
  const m=String(mdl||'').toLowerCase();
  if(/gemini|hydrogen|argon|neon|carbon|orchestrator/.test(m))return 'gemini';
  if(/^cli:|codex/.test(m))return 'codex';
  return 'claude';
}
function fmtResetCountdown(resetMs){
  const now=Date.now();
  if(!Number.isFinite(resetMs)||resetMs<=now)return '';
  const mins=Math.max(1,Math.ceil((resetMs-now)/60000));
  const d=Math.floor(mins/1440),h=Math.floor((mins%1440)/60),m=mins%60;
  if(d>0)return h>0?`${d}d ${h}h`:`${d}d`;
  if(h>0)return m>0?`${h}h ${m}m`:`${h}h`;
  return `${m}m`;
}
function computePoolRemPct(pool){
  const p5=Math.max(0,Math.min(100,Math.round((1-(Number(pool?.usd_5h)||0)/Math.max(0.5,quota5hUsd))*100)));
  const p7=Math.max(0,Math.min(100,Math.round((1-(Number(pool?.usd_7d)||0)/Math.max(1,quota7dUsd))*100)));
  return{p5,p7};
}
function syncQuotaRing(){
  const btn=document.getElementById('quota-ring-btn'),ico=document.getElementById('quota-ring-ico'),lbl=document.getElementById('quota-ring-lbl');
  if(!btn||!ico||!lbl)return;
  if(quotaMode==='off'){btn.classList.add('idle-hide');return;}
  btn.classList.remove('idle-hide');
  if(!usageData)ensureUsageForQuota(false);
  const wins=(usageData&&usageData.windows)||{};
  const pools=Array.isArray(wins.pools)?wins.pools:[];
  const actKey=resolveActivePoolKey((detail&&detail.model)||selModel||activeModel);
  const targetPool=pools.find(p=>p.key===actKey)||wins.overall||{usd_5h:0,usd_7d:0};
  const{p5,p7}=computePoolRemPct(targetPool);
  const effPct=quotaMode==='5h'?p5:quotaMode==='7d'?p7:Math.min(p5,p7);
  btn.classList.toggle('crit',effPct<10);
  btn.classList.toggle('warn',effPct>=10&&effPct<25);
  if(quotaMode==='dual'){
    const c5=p5<10?'var(--err)':p5<25?'var(--warn)':'var(--ok)';
    const c7=p7<10?'var(--err)':p7<25?'var(--warn)':'var(--accent)';
    ico.innerHTML=`<svg class="quota-svg" viewBox="0 0 18 18"><circle cx="9" cy="9" r="7.4" fill="none" stroke="${c5}" stroke-opacity="0.22" stroke-width="2"/><circle cx="9" cy="9" r="7.4" fill="none" stroke="${c5}" stroke-width="2" stroke-linecap="round" stroke-dasharray="46.5" stroke-dashoffset="${(46.5*(1-p5/100)).toFixed(2)}" transform="rotate(-90 9 9)"/><circle cx="9" cy="9" r="4.1" fill="none" stroke="${c7}" stroke-opacity="0.22" stroke-width="2"/><circle cx="9" cy="9" r="4.1" fill="none" stroke="${c7}" stroke-width="2" stroke-linecap="round" stroke-dasharray="25.76" stroke-dashoffset="${(25.76*(1-p7/100)).toFixed(2)}" transform="rotate(-90 9 9)"/></svg>`;
    const qDual=`${p5}%/${p7}%`;
    if(window.TwigMotion&&TwigMotion.tickNumber)TwigMotion.tickNumber(lbl,qDual);else lbl.textContent=qDual;
  }else{
    ico.innerHTML=`<svg class="quota-svg" viewBox="0 0 18 18"><circle cx="9" cy="9" r="6.5" fill="none" stroke="currentColor" stroke-opacity="0.22" stroke-width="1.9"/><circle cx="9" cy="9" r="6.5" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-dasharray="40.84" stroke-dashoffset="${(40.84*(1-effPct/100)).toFixed(2)}" transform="rotate(-90 9 9)"/><circle cx="9" cy="9" r="2.1" fill="currentColor"/></svg>`;
    const qOne=`${effPct}%`;
    if(window.TwigMotion&&TwigMotion.tickNumber)TwigMotion.tickNumber(lbl,qOne);else lbl.textContent=qOne;
  }
  btn.title=`Quota remaining: 5h ${p5}% (${fmtMoneyUsd(targetPool.usd_5h||0)}/${fmtMoneyUsd(quota5hUsd)}) | Weekly ${p7}% (${fmtMoneyUsd(targetPool.usd_7d||0)}/${fmtMoneyUsd(quota7dUsd)})`;
}
async function openQuotaBudgetPrompt(){
  const raw=await openInputModal({
    title:'Rolling Quota Window Budgets (USD)',
    sub:'Set 5-hour and 7-day rolling spend caps as "5h, 7d" in USD (e.g. 25, 120).',
    value:`${quota5hUsd}, ${quota7dUsd}`,
    placeholder:'25, 120',
    okText:'Save Budgets'
  });
  if(!raw)return;
  const parts=raw.split(/[,/\s]+/).map(x=>parseFloat(x)).filter(x=>Number.isFinite(x)&&x>0);
  if(parts.length>=1)quota5hUsd=Math.max(0.5,parts[0]);
  if(parts.length>=2)quota7dUsd=Math.max(quota5hUsd,parts[1]);
  applyLayoutPrefs();syncQuotaRing();
  if(document.getElementById('quota-pop')?.classList.contains('open'))renderQuotaPopBody(false);
  toast(`Saved quota windows: 5h $${quota5hUsd} / 7d $${quota7dUsd}`);
}
function renderQuotaPopBody(spinning=false){
  const pop=document.getElementById('quota-pop');if(!pop)return;
  const wins=(usageData&&usageData.windows)||{};
  const rawPools=Array.isArray(wins.pools)&&wins.pools.length?wins.pools:[
    {key:'gemini',label:'Gemini',usd_5h:0,usd_7d:0,reset_5h_ms:null,reset_7d_ms:null},
    {key:'claude',label:'Claude/GPT',usd_5h:0,usd_7d:0,reset_5h_ms:null,reset_7d_ms:null},
  ];
  const actKey=resolveActivePoolKey((detail&&detail.model)||selModel||activeModel);
  const groupsHtml=rawPools.map(g=>{
    const isCur=g.key===actKey;
    const{p5,p7}=computePoolRemPct(g);
    const rows=[
      {lbl:'5h',pct:p5,rst:fmtResetCountdown(g.reset_5h_ms),used:g.usd_5h||0,cap:quota5hUsd},
      {lbl:'Weekly',pct:p7,rst:fmtResetCountdown(g.reset_7d_ms),used:g.usd_7d||0,cap:quota7dUsd},
    ];
    return `<div class="quota-grp">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:6px">
        <span style="display:inline-flex;align-items:center;gap:6px;min-width:0">
          <i style="width:6px;height:6px;border-radius:99px;background:${isCur?'var(--accent)':'var(--fg-muted)'};opacity:${isCur?'1':'.55'};display:inline-block"></i>
          <strong style="font-size:13px;color:${isCur?'var(--fg)':'var(--fg-dim)'}">${esc(g.label)}</strong>
        </span>
        <span style="font:10.5px/1 var(--font-mono);color:var(--fg-muted)">${fmtMoneyUsd(g.usd_7d||0)} / 7d</span>
      </div>
      ${rows.map(b=>{
        const col=b.pct<10?'var(--err)':b.pct<25?'var(--warn)':(isCur?'var(--accent)':'color-mix(in srgb,var(--accent) 62%,var(--fg-muted))');
        const pCol=b.pct<10?'var(--err)':b.pct<25?'var(--warn)':'var(--fg)';
        return `<div style="display:flex;flex-direction:column;gap:4px" title="Used ${esc(fmtMoneyUsd(b.used))} of ${esc(fmtMoneyUsd(b.cap))}">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;font-variant-numeric:tabular-nums">
            <span style="font-size:11.5px;font-weight:500;color:var(--fg-muted)">${b.lbl}</span>
            <span style="display:inline-flex;align-items:center;gap:8px">
              ${b.rst?`<span style="font:11px/1 var(--font-mono);color:var(--fg-muted)">${esc(b.rst)}</span>`:''}
              <strong style="font:600 12px/1 var(--font-mono);color:${pCol};min-width:34px;text-align:right">${b.pct}%</strong>
            </span>
          </div>
          <div class="quota-bar"><span style="width:${b.pct}%;background:${col}"></span></div>
        </div>`;
      }).join('')}
    </div>`;
  }).join('');
  pop.innerHTML=`
    <div style="display:flex;flex-direction:column">
      <div style="padding:10px 13px 8px;display:flex;align-items:center;justify-content:space-between;gap:8px">
        <span style="font-size:12px;font-weight:500;color:var(--fg-muted)">Account &amp; Quota</span>
        <span style="display:inline-flex;align-items:center;gap:4px">
          <button class="meta-lnk" style="font-size:11px;padding:2px 5px" onclick="event.stopPropagation();openQuotaBudgetPrompt()" title="Configure 5h / 7d rolling budgets">Cap</button>
          <button class="icon-btn sm" style="width:22px;height:22px" onclick="event.stopPropagation();refreshQuotaPop()" title="Refresh rolling quota windows"><span class="ico xs ${spinning?'spin-ico':''}"><svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><polyline points="21 3 21 9 15 9"/></svg></span></button>
        </span>
      </div>
      ${groupsHtml}
      <div style="border-top:1px solid var(--border);padding:8px 13px;display:flex;align-items:center;justify-content:space-between">
        <button class="meta-lnk" style="width:100%;justify-content:space-between;padding:2px 0;font-size:12px;color:var(--fg-dim)" onclick="closeAllPops();openUsageModal('overview')">
          <span>View Usage &amp; Quota</span>
          <span class="ico xs"><svg viewBox="0 0 24 24"><path d="m9 6 6 6-6 6"/></svg></span>
        </button>
      </div>
    </div>`;
}
async function refreshQuotaPop(){
  renderQuotaPopBody(true);
  const d=await api('/api/usage');
  if(d&&!d.error)usageData=d;
  syncQuotaRing();
  renderQuotaPopBody(false);
}
function openQuotaPop(btn){
  if(btn)lastTelTrig=btn;
  renderQuotaPopBody(!usageData);
  openPop('quota-pop',btn);
  if(!usageData)refreshQuotaPop();
}
function syncCtxRing(ctxPct){
  const cm=computeCtxMetrics();
  const val=typeof ctxPct==='number'?ctxPct:cm.usedPct;
  const over=cm.overCapacity||val>100;
  const btn=document.getElementById('ctx-ring-btn'),arc=document.getElementById('ctx-ring-arc'),lbl=document.getElementById('ctx-ring-lbl');
  if(btn){
    btn.classList.toggle('crit',over||val>=90);
    btn.classList.toggle('warn',!over&&val>=75&&val<90);
  }
  const ringPct=over?100:Math.min(100,Math.max(0,val));
  const circ=47.1,off=String((circ*(1-ringPct/100)).toFixed(1));
  const stroke=(over||val>=90)?'var(--err)':val>=75?'var(--warn)':'currentColor';
  const pfx=cm.compactedPending?'~':'';
  const txt=(cm.usedTok>0&&val<0.1)?`${pfx}<0.1%`:`${pfx}${val.toFixed(1)}%`;
  if(arc&&lbl){
    arc.style.strokeDashoffset=off;arc.style.stroke=stroke;
    const ttl=getCacheTtlRemSec();
    if(ttl>0)lbl.innerHTML=`<span class="cache-dot" title="Claude 5m cache warm"></span><span>${esc(txt)}</span>`;
    else if(window.TwigMotion&&TwigMotion.tickNumber)TwigMotion.tickNumber(lbl,txt);
    else lbl.textContent=txt;
  }
  syncSpeedDial();
  syncQuotaRing();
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
  const btn=document.getElementById('spd-dial-btn'),nd=document.getElementById('spd-needle-g'),lbl=document.getElementById('spd-dial-lbl');
  if(!nd||!lbl)return;
  const pts=getSessionSpeedPoints();
  const curSpd=pts.length?pts[pts.length-1].spd:0;
  const tel=(detail&&detail.telemetry)||{};
  const hasAny=curSpd>0||((tel.turn_stats||[]).length>0)||((tel.requests||[]).length>0);
  if(btn){
    btn.classList.toggle('idle-hide',!hasAny);
    btn.classList.toggle('live',curSpd>=60);
    btn.classList.toggle('slow',curSpd>0&&curSpd<25);
    btn.classList.toggle('has-hist',hasAny&&curSpd>0&&curSpd>=25&&curSpd<60);
  }
  const deg=curSpd>0
    ?Math.round(Math.max(-105,Math.min(105,-105+(Math.log1p(Math.max(0,curSpd)/15)/Math.log1p(240/15))*210)))
    :-80;
  nd.setAttribute('transform',`rotate(${deg} 12 12.2)`);
  const spdTxt=curSpd>0?`${curSpd.toFixed(1)} tok/s`:'';
  if(spdTxt&&window.TwigMotion&&TwigMotion.tickNumber)TwigMotion.tickNumber(lbl,spdTxt);
  else lbl.textContent=spdTxt;
  lbl.style.display=curSpd>0?'inline':'none';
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
function toggleCtxCat(key){
  ctxExpanded[key]=!ctxExpanded[key];
  renderCtxPopBody();
}
function buildCtxCategoryChildren(key,m){
  const bd=m.bd||{},tel=m.tel||{};
  const toKids=(items,totalTok)=>{
    const clean=(Array.isArray(items)?items:[]).filter(x=>x&&x.label&&(x.bytes||x.tok)>0);
    if(!clean.length||totalTok<=0)return[];
    const weights=clean.map(x=>x.tok||x.bytes||0);
    const toks=apportionTokens(weights,totalTok);
    const zipped=clean.map((x,i)=>({label:String(x.label),tok:toks[i],pct:(toks[i]*100)/m.winTok})).filter(x=>x.tok>0).sort((a,b)=>b.tok-a.tok);
    if(zipped.length>10){
      const top=zipped.slice(0,9);
      const restTok=zipped.slice(9).reduce((s,x)=>s+x.tok,0);
      top.push({label:`+${zipped.length-9} more`,tok:restTok,pct:(restTok*100)/m.winTok});
      return top;
    }
    return zipped;
  };
  if(key==='messages'){
    const items=[
      {label:'User prompts',bytes:tel.user_bytes||0},
      {label:'Assistant replies',bytes:tel.assistant_bytes||0},
      {label:'Tool outputs',bytes:tel.tool_bytes||0},
      ...(Array.isArray(bd.pin_items)?bd.pin_items:[]),
    ];
    return toKids(items,m.msgTok);
  }
  if(key==='sys_prompt')return toKids(bd.system_prompt_items,m.sysPromptTok);
  if(key==='sys_tools')return toKids(bd.system_tools_items,m.sysToolsTok);
  if(key==='skills')return toKids(bd.skill_items,m.skillsTok);
  if(key==='subagents'){
    return toKids(m.kids.map(k=>({label:k.task||k.role||k.sid,bytes:Math.max(64,Math.round((k.context_bytes||0)/4))})),m.subTok);
  }
  if(key==='plugins')return toKids(bd.plugin_items,m.pluginsTok);
  if(key==='mcp')return toKids(bd.mcp_items,m.mcpTok);
  if(key==='rules')return toKids(bd.rule_items,m.rulesTok);
  return[];
}
function renderCtxPopBody(){
  const pop=document.getElementById('ctx-pop');if(!pop)return;
  const m=computeCtxMetrics();
  const u=(detail&&detail.usage)||{};
  const ts=(m.tel&&m.tel.turn_stats)||[];
  const compactedPending=m.compactedPending;
  const segs=[
    {k:'messages',n:'Messages',tok:m.msgTok,c:'#3b82f6'},
    {k:'sys_prompt',n:'System prompt',tok:m.sysPromptTok,c:'#ea580c'},
    {k:'sys_tools',n:'System tools',tok:m.sysToolsTok,c:'#10b981'},
    {k:'skills',n:'Skills',tok:m.skillsTok,c:'#78716c'},
    {k:'subagents',n:'Subagents',tok:m.subTok,c:'#6366f1'},
    {k:'plugins',n:'Plugins',tok:m.pluginsTok,c:'#a855f7'},
    {k:'other',n:'Other',tok:m.otherTok,c:'#64748b'},
    {k:'mcp',n:'MCP Tools',tok:m.mcpTok,c:'#94a3b8'},
    {k:'rules',n:'Rules',tok:m.rulesTok,c:'#94a3b8'},
    {k:'free',n:'Free space',tok:m.freeTok,c:'',free:true},
  ].filter(s=>s.free||s.tok>0||['messages','sys_prompt','sys_tools','skills','rules'].includes(s.k));
  const segPcts=m.overCapacity
    ?segs.map(s=>(s.tok*100)/m.winTok)
    :largestRemainderPcts(segs.map(s=>s.tok),m.winTok);
  const lastIn=compactedPending?0:((m.lastTurn&&m.lastTurn.input_tokens)||u.input_tokens||0);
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
          const dotCol=k.status==='running'?'var(--accent)':k.status==='error'?'var(--err)':'#22c55e';
          const barCol=spct>=95?'var(--err)':spct>=80?'var(--warn)':'var(--accent)';
          return`<div class="pt-sub-card ${selSubSid===k.sid?'sel':''}" data-sid="${esc(k.sid)}" onclick="selSubSid=this.dataset.sid;closeAllPops();openSid(this.dataset.sid)">
            <div style="display:flex;align-items:center;gap:6px;font-size:12px">
              <span style="width:7px;height:7px;border-radius:99px;background:${dotCol};flex-shrink:0"></span>
              <strong style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(k.task||k.role||k.sid)}</strong>
              <span class="f-pill" style="height:17px;padding:0 5px;font-size:10px">${esc(sm.display_name||shortModel(k.model))}</span>
              ${(k.compactions||0)>0?`<span class="tp-badge" style="height:16px;font-size:9.5px" title="Compacted ${k.compactions}x">C${k.compactions}</span>`:''}
              <span class="tp-badge" style="min-width:16px;height:16px;font-size:10px">${k.turns||1}</span>
              <strong style="font-family:var(--font-mono);font-size:11.5px">${fmtPctCell(sctx,spct)}</strong>
            </div>
            <div style="display:flex;align-items:center;gap:8px">
              <div class="pt-sub-bar" style="flex:1"><span style="width:${spct.toFixed(1)}%;background:${barCol}"></span></div>
              <span style="font:11px/1 var(--font-mono);color:var(--fg-muted)">${fmtTok1(sctx)} / ${fmtTok1(swin)}</span>
            </div>
            <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;font:11px/1.2 var(--font-mono);color:var(--fg-muted)">
              <span>Total ${fmtTok1(stot)}</span>
              <span>Cache ${scac.toFixed(1)}%</span>
              ${k.tps?`<span>${Number(k.tps).toFixed(1)} tok/s</span>`:''}
              <span>${fmtMoneyUsd(scost)}</span>
            </div>
          </div>`;
        }).join('')}
      </div>
    </div>`:'';
  const compBadge=compactedPending?'Compacted (est.)':`Compacted ${m.tel.compactions||0}x`;
  const prePct=(compactedPending&&m.tel.pre_compact_input_tokens>0)?` (was ${((m.tel.pre_compact_input_tokens*100)/m.winTok).toFixed(1)}%)`:'';
  const usedHeadline=m.usedTok>0&&m.usedPct<0.1?`${compactedPending?'~':''}<0.1% used`:`${compactedPending?'~':''}${m.usedPct.toFixed(1)}% used`;
  pop.innerHTML=`
    <div class="ctx-pop-wrap" id="ctx-pop-wrap" style="display:flex;flex-direction:column;gap:9px;font-size:12.5px">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
        <div class="sb-seg" style="flex:1;display:grid;grid-template-columns:1fr 1fr">
          <button class="active" onclick="event.stopPropagation();switchTelPop('ctx')">Context</button>
          <button onclick="event.stopPropagation();switchTelPop('spd')">Session stats</button>
        </div>
        ${(m.tel.compactions||0)>0||compactedPending?`<span class="f-pill" style="height:22px;font-size:11px;cursor:default" title="Context compactions${esc(prePct)}">${esc(compBadge)}</span>`:''}
      </div>
      <div style="display:flex;justify-content:space-between;align-items:baseline">
        <strong style="font-size:13.5px;color:${m.overCapacity?'var(--err)':'var(--fg)'}">${esc(usedHeadline)}</strong>
        <span style="font:12px/1.2 var(--font-mono);color:var(--fg-muted)">${compactedPending?'~':''}${fmtTok1(m.usedTok)} / ${fmtTok1(m.winTok)}</span>
      </div>
      <div class="ctx-seg-bar" onmouseleave="clearCtxHl()">
        ${segs.map((s,i)=>!s.free&&s.tok>0?`<span data-si="${i}" onmouseenter="hlCtxSeg(${i})" style="width:${Math.max(0.4,segPcts[i]).toFixed(2)}%;background:${m.overCapacity?'var(--err)':s.c}"></span>`:'').join('')}
      </div>
      <div style="display:flex;flex-direction:column;gap:1.5px" onmouseleave="clearCtxHl()">
        ${segs.map((s,i)=>{
          const kids=s.free?[]:buildCtxCategoryChildren(s.k,m);
          const canExp=kids.length>0;
          const isExp=canExp&&!!ctxExpanded[s.k];
          const rowAttr=`data-si="${i}" onmouseenter="hlCtxSeg(${i})"`;
          const inner=`<span style="display:inline-flex;align-items:center;gap:8px;color:var(--fg-dim);min-width:0"><i class="pt-ctx-sw ${s.free?'free':''}" ${s.free?'':`style="background:${s.c}"`}></i><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${s.n}</span>${canExp?'<span class="ctx-leg-chev">›</span>':''}</span>
            <span style="display:inline-flex;align-items:center;gap:10px;font:12px/1.2 var(--font-mono);flex-shrink:0"><span style="color:var(--fg-muted)">${fmtTok1(s.tok)}</span><strong style="min-width:44px;text-align:right;color:var(--fg)">${fmtPctCell(s.tok,segPcts[i])}</strong></span>`;
          const rowHtml=canExp
            ?`<button type="button" class="ctx-leg-row ${isExp?'exp':''}" ${rowAttr} onclick="event.stopPropagation();toggleCtxCat('${s.k}')">${inner}</button>`
            :`<div class="ctx-leg-row" style="cursor:default" ${rowAttr}>${inner}</div>`;
          const kidsHtml=isExp?`<div class="ctx-child-list">${kids.map(ch=>`<div class="ctx-child-row"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0;flex:1" title="${esc(ch.label)}">${esc(ch.label)}</span><span style="font:11px/1.2 var(--font-mono);display:inline-flex;gap:8px;flex-shrink:0"><span>${fmtTok1(ch.tok)}</span><span style="min-width:40px;text-align:right">${fmtPctCell(ch.tok,ch.pct)}</span></span></div>`).join('')}</div>`:'';
          return rowHtml+kidsHtml;
        }).join('')}
      </div>
      ${!compactedPending&&lastIn>0?`
      <div style="border-top:1px solid var(--border);padding-top:7px;display:flex;flex-direction:column;gap:5px">
        <div class="ctx-seg-bar">
          <span style="width:${caPct.toFixed(1)}%;background:#2563eb"></span>
          <span style="width:${nwPct.toFixed(1)}%;background:#eab308"></span>
        </div>
        <div class="ctx-leg-row" style="cursor:default">
          <span style="display:inline-flex;align-items:center;gap:8px;color:var(--fg-dim)"><i style="width:8px;height:8px;border-radius:99px;background:#2563eb;display:inline-block"></i><span>Cached context</span></span>
          <span style="display:inline-flex;align-items:center;gap:10px;font:12px/1.2 var(--font-mono)"><span style="color:var(--fg-muted)">${fmtTok1(lastCac)}</span><strong style="min-width:44px;text-align:right">${caPct.toFixed(1)}%</strong></span>
        </div>
        <div class="ctx-leg-row" style="cursor:default">
          <span style="display:inline-flex;align-items:center;gap:8px;color:var(--fg-dim)"><i style="width:8px;height:8px;border-radius:99px;background:#eab308;display:inline-block"></i><span>New input</span></span>
          <span style="display:inline-flex;align-items:center;gap:10px;font:12px/1.2 var(--font-mono)"><span style="color:var(--fg-muted)">${fmtTok1(newIn)}</span><strong style="min-width:44px;text-align:right">${nwPct.toFixed(1)}%</strong></span>
        </div>
      </div>`:''}
      ${orchHtml}
      ${subHtml}
      <div style="display:flex;justify-content:space-between;gap:6px;padding-top:4px;border-top:1px solid var(--border)">
        <button class="btn-xs" onclick="closeAllPops();compactCurrent()">Compact</button>
        <button class="btn-pri" style="height:26px;font-size:11.5px" onclick="closeAllPops();openUsageModal('overview')">Dashboard</button>
      </div>
    </div>`;
}
function openCtxPop(btn,keepOpen=false){
  if(btn)lastTelTrig=btn;
  renderCtxPopBody();
  openPop('ctx-pop',btn,keepOpen);
}
function fmtSparkFoot(pt){
  if(!pt)return{left:'No request details yet',right:''};
  const leftParts=[];
  if(pt.outTok>0)leftParts.push(`Out ${fmtTok1(pt.outTok)}`);
  if(pt.ttftMs!=null&&pt.ttftMs>0)leftParts.push(`TTFT ${fmtTtft(pt.ttftMs)}`);
  const tags=[];
  if(pt.retries>0)tags.push(`<span class="pt-spark-tag warn">Retry ${pt.retries}</span>`);
  if(pt.mode==='stream')tags.push('<span class="pt-spark-tag">Stream</span>');
  else if(pt.mode==='whole')tags.push('<span class="pt-spark-tag">Batch</span>');
  return{left:leftParts.join('   ')||`#${pt.turn} ${pt.spd} tok/s`,right:tags.join(' ')};
}
function buildSmoothTpSvg(pts,avgSpd){
  if(pts.length<2)return`<div style="font-size:11.5px;color:var(--fg-muted);padding:8px 0">Stream or complete 2+ requests to plot throughput</div>`;
  const W=276,H=52,padX=5,padT=7,padB=5;
  const vals=pts.map(p=>p.spd);
  const maxVal=Math.max(...vals,avgSpd||0,1)*1.08;
  const minVal=Math.max(0,Math.min(...vals,avgSpd||vals[0])*0.72);
  const span=Math.max(1,maxVal-minVal);
  const toY=v=>H-padB-((v-minVal)/span)*(H-padT-padB);
  const coords=pts.map((p,i)=>({x:padX+(i/Math.max(1,pts.length-1))*(W-padX*2),y:toY(p.spd)}));
  let d=`M ${coords[0].x.toFixed(1)} ${coords[0].y.toFixed(1)}`;
  for(let i=0;i<coords.length-1;i++){
    const p0=coords[i],p1=coords[i+1],cx=(p0.x+p1.x)/2;
    d+=` C ${cx.toFixed(1)} ${p0.y.toFixed(1)}, ${cx.toFixed(1)} ${p1.y.toFixed(1)}, ${p1.x.toFixed(1)} ${p1.y.toFixed(1)}`;
  }
  const last=coords[coords.length-1];
  const area=`${d} L ${last.x.toFixed(1)} ${H-2} L ${coords[0].x.toFixed(1)} ${H-2} Z`;
  const avgY=toY(avgSpd).toFixed(1);
  const foot=fmtSparkFoot(pts[pts.length-1]);
  return`<svg viewBox="0 0 ${W} ${H}" style="width:100%;height:${H}px;overflow:visible;cursor:crosshair;display:block" onmousemove="onSpdSparkHover(event)" onmouseleave="onSpdSparkLeave(${pts.length},${avgSpd})">
    <defs><linearGradient id="pt-tp-grad" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#3b82f6" stop-opacity="0.30"/><stop offset="100%" stop-color="#3b82f6" stop-opacity="0.0"/></linearGradient></defs>
    <path d="${area}" fill="url(#pt-tp-grad)"/>
    <line x1="${padX}" y1="${avgY}" x2="${W-padX}" y2="${avgY}" stroke="var(--fg-muted)" stroke-opacity="0.45" stroke-width="1" stroke-dasharray="3 3"/>
    <path d="${d}" fill="none" stroke="#3b82f6" stroke-width="1.8" stroke-linecap="round"/>
    <line id="spd-xhair" x1="${last.x.toFixed(1)}" y1="2" x2="${last.x.toFixed(1)}" y2="${H-2}" stroke="var(--fg)" stroke-width="1" stroke-dasharray="2 2" style="opacity:0"/>
    <circle id="spd-xdot" cx="${last.x.toFixed(1)}" cy="${last.y.toFixed(1)}" r="3.5" fill="var(--card)" stroke="#3b82f6" stroke-width="2" style="opacity:0"/>
    <circle id="spd-last-halo" cx="${last.x.toFixed(1)}" cy="${last.y.toFixed(1)}" r="4.8" fill="#3b82f6" fill-opacity="0.24"/>
    <circle id="spd-last-dot" cx="${last.x.toFixed(1)}" cy="${last.y.toFixed(1)}" r="2.5" fill="#3b82f6"/>
  </svg>
  <div class="pt-spark-foot">
    <span id="spd-foot-l">${esc(foot.left)}</span>
    <span id="spd-foot-r" style="display:inline-flex;align-items:center;gap:4px">${foot.right}</span>
  </div>`;
}
function onSpdSparkHover(ev){
  const pts=getSessionSpeedPoints();if(pts.length<2)return;
  const r=ev.currentTarget.getBoundingClientRect();
  const W=276,H=52,padX=5,padT=7,padB=5;
  const sc=r.height>0?Math.min(r.width/W,r.height/H):(r.width/W);
  const rw=W*sc,offX=(r.width-rw)/2;
  const relX=rw>0?((ev.clientX-r.left-offX)/rw)*W:0;
  const idx=Math.min(pts.length-1,Math.max(0,Math.round(((relX-padX)/Math.max(1,W-padX*2))*(pts.length-1))));
  const p=pts[idx],avgSpd=computeWeightedAvgSpd(pts);
  const vals=pts.map(x=>x.spd),maxVal=Math.max(...vals,avgSpd||0,1)*1.08,minVal=Math.max(0,Math.min(...vals,avgSpd||vals[0])*0.72),span=Math.max(1,maxVal-minVal);
  const cx=padX+(idx/Math.max(1,pts.length-1))*(W-padX*2);
  const cy=H-padB-((p.spd-minVal)/span)*(H-padT-padB);
  const xh=document.getElementById('spd-xhair'),xd=document.getElementById('spd-xdot');
  if(xh){xh.setAttribute('x1',cx.toFixed(1));xh.setAttribute('x2',cx.toFixed(1));xh.style.opacity='0.45';}
  if(xd){xd.setAttribute('cx',cx.toFixed(1));xd.setAttribute('cy',cy.toFixed(1));xd.style.opacity='1';}
  const tl=document.getElementById('spd-spark-ttl'),ro=document.getElementById('spd-hover-ro');
  const tm=p.ts?new Date(p.ts).toLocaleTimeString([],{hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false}):'';
  if(tl){tl.textContent=`#${p.turn} ${p.spd} tok/s`;tl.style.color='var(--fg)';tl.style.fontWeight='600';}
  if(ro)ro.textContent=[p.model,tm].filter(Boolean).join(' ');
  const foot=fmtSparkFoot(p),fl=document.getElementById('spd-foot-l'),fr=document.getElementById('spd-foot-r');
  if(fl)fl.textContent=foot.left;
  if(fr)fr.innerHTML=foot.right;
}
function onSpdSparkLeave(n,avg){
  const pts=getSessionSpeedPoints();
  const xh=document.getElementById('spd-xhair'),xd=document.getElementById('spd-xdot'),tl=document.getElementById('spd-spark-ttl'),ro=document.getElementById('spd-hover-ro');
  if(xh)xh.style.opacity='0';if(xd)xd.style.opacity='0';
  if(tl){tl.textContent='Recent throughput';tl.style.color='';tl.style.fontWeight='';}
  if(ro)ro.textContent=n?`Last ${n} avg ${avg} tok/s`:'No samples yet';
  if(pts.length){
    const foot=fmtSparkFoot(pts[pts.length-1]),fl=document.getElementById('spd-foot-l'),fr=document.getElementById('spd-foot-r');
    if(fl)fl.textContent=foot.left;
    if(fr)fr.innerHTML=foot.right;
  }
}
function renderSpdPopBody(){
  const pop=document.getElementById('spd-pop');if(!pop)return;
  const tel=(detail&&detail.telemetry)||{};
  const u=(detail&&detail.usage)||{};
  const ts=tel.turn_stats||[];
  const reqs=Array.isArray(tel.requests)?tel.requests:[];
  const kids=(detail&&detail.children)||[];
  const mdl=(detail&&detail.model)||selModel||activeModel;
  const meta=getModelMeta(mdl);
  const totTools=ts.reduce((s,t)=>s+(t.tools||0),0);
  const totSteps=ts.reduce((s,t)=>s+Math.max(1,(t.tools||0)+1),0);
  const totErrs=typeof tel.error_count==='number'?tel.error_count:(tel.recent_tools||[]).filter(r=>r.ok===false).length;
  const totRetries=Number(tel.retry_count)||0;
  const stallCnt=Number(tel.stream_stalls)||0;
  const retrySamples=Array.isArray(tel.retry_samples)?tel.retry_samples:[];
  const retryTip=[stallCnt>0?`Stream stall timeouts: ${stallCnt}`:'',...retrySamples.slice(-3)].filter(Boolean).join('\n')||'Automatic retries before request completion';
  const totIn=u.input_tokens||0,totCac=Math.min(totIn,u.cached_input_tokens||0),uncachedIn=Math.max(0,totIn-totCac),totOut=u.output_tokens||0,totThink=u.reasoning_tokens||ts.reduce((s,t)=>s+(t.reasoning_tokens||0),0);
  const totTok=totIn+totOut;
  const mainCost=estCostUsd(u,meta);
  const cacheSaved=estCacheSavingsUsd(u,meta);
  const cacheSaveTip=cacheSaved>0?`Est. prompt cache savings: ${fmtMoneyUsd(cacheSaved)}`:'';
  const pts=getSessionSpeedPoints();
  const arr=pts.map(p=>p.spd);
  const avgSpd=computeWeightedAvgSpd(pts);
  const peakSpd=arr.length?Math.max(...arr):0;
  const latestSpd=arr.length?arr[arr.length-1]:0;
  const cacheHit=totIn>0?(totCac*100)/totIn:0;
  const totModelMs=ts.reduce((s,t)=>s+(t.model_ms||0),0);
  const totToolMs=ts.reduce((s,t)=>s+(t.tool_ms||0),0);
  const ttfts=reqs.map(r=>Number(r.ttft_ms)).filter(v=>Number.isFinite(v)&&v>0&&v<=180000);
  if(!ttfts.length&&firstTokMs>0)ttfts.push(firstTokMs);
  const sortedTtft=[...ttfts].sort((a,b)=>a-b);
  const avgTtft=sortedTtft.length?Math.round(sortedTtft.reduce((a,b)=>a+b,0)/sortedTtft.length):(ts.length&&totModelMs>0?Math.min(18000,Math.round(totModelMs/Math.max(1,ts.length*3))):0);
  const p50Ttft=sortedTtft.length?sortedTtft[Math.floor(sortedTtft.length/2)]:0;
  const p90Ttft=sortedTtft.length?sortedTtft[Math.min(sortedTtft.length-1,Math.floor(sortedTtft.length*0.9))]:0;
  const lastTtft=ttfts.length?ttfts[ttfts.length-1]:0;
  const ttftTip=sortedTtft.length?`Latest ${fmtTtft(lastTtft)} | P50 ${fmtTtft(p50Ttft)} | P90 ${fmtTtft(p90Ttft)} | Avg ${fmtTtft(avgTtft)}`:'';

  const mdlGroups=new Map();
  for(const r of (reqs.length?reqs:ts)){
    const rm=String(r.model||'').trim();if(!rm)continue;
    const g=mdlGroups.get(rm)||{model:rm,reqs:0,inTok:0,cacTok:0,outTok:0,durMs:0};
    g.reqs+=1;
    g.inTok+=Number(r.input_tokens)||0;
    g.cacTok+=Number(r.cached_input_tokens)||0;
    g.outTok+=Number(r.output_tokens)||0;
    g.durMs+=Number(r.duration_ms||r.model_ms)||0;
    mdlGroups.set(rm,g);
  }
  const mdlBreakdown=mdlGroups.size>1?[...mdlGroups.values()].map(g=>{
    const gm=getModelMeta(g.model);
    const gCost=estCostUsd({input_tokens:g.inTok,cached_input_tokens:g.cacTok,output_tokens:g.outTok},gm);
    const gTps=g.durMs>40&&g.outTok>0?((g.outTok*1000)/g.durMs).toFixed(1):null;
    return{...g,short:gm.display_name||shortModel(g.model),totTok:g.inTok+g.outTok,cost:gCost,tps:gTps};
  }).sort((a,b)=>b.totTok-a.totTok):[];

  const thinkShare=(totOut>0&&totThink>0)?` (${Math.min(100,Math.round((totThink*100)/totOut))}%)`:'';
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
      <div class="pt-stat-row" ${cacheSaveTip?`title="${esc(cacheSaveTip)}"`:''}><span class="k">API reference cost</span><span class="v">${fmtMoneyUsd(mainCost)}</span></div>
      <div class="pt-stat-row"><span class="k">Average speed</span><span class="v">${avgSpd?`${avgSpd} tok/s`:'—'}</span></div>
      <div class="pt-stat-row" title="Highest single-request average speed"><span class="k">Peak speed</span><span class="v">${peakSpd?`${peakSpd.toFixed(1)} tok/s`:'—'}</span></div>
      <div class="pt-stat-row"><span class="k">Latest speed</span><span class="v">${latestSpd?`${latestSpd.toFixed(1)} tok/s`:'—'}</span></div>
      <div class="pt-tp-card" style="margin:3px 0">
        <div style="display:flex;justify-content:space-between;align-items:center;font-size:11.5px;color:var(--fg-muted);gap:6px">
          <span id="spd-spark-ttl">Recent throughput</span>
          <span id="spd-hover-ro" style="font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${pts.length?`Last ${pts.length} avg ${avgSpd} tok/s`:'No samples yet'}</span>
        </div>
        ${buildSmoothTpSvg(pts,avgSpd)}
      </div>
      <div class="pt-stat-row" ${cacheSaveTip?`title="${esc(cacheSaveTip)}"`:''}><span class="k">Cache hit</span><span class="v">${cacheHit.toFixed(1)}%</span></div>
      <button class="pt-more-btn" onclick="event.stopPropagation();spdMoreOpen=!spdMoreOpen;renderSpdPopBody()">
        <span>More statistics</span><span style="color:var(--fg-muted)">${spdMoreOpen?'▾':'›'}</span>
      </button>
      ${spdMoreOpen?`
        <div style="border-top:1px solid var(--border);padding-top:6px;display:flex;flex-direction:column;gap:4px">
          <div class="pt-stat-row"><span class="k">Input (uncached)</span><span class="v">${fmtTok1(uncachedIn)}</span></div>
          <div class="pt-stat-row"><span class="k">Cache read</span><span class="v">${fmtTok1(totCac)}</span></div>
          <div class="pt-stat-row"><span class="k">Output</span><span class="v">${fmtTok1(totOut)}</span></div>
          <div class="pt-stat-row" style="padding-left:12px" title="Thinking tokens are already included in Output above"><span class="k">Thinking tokens</span><span class="v">${fmtTok1(totThink)}${thinkShare}</span></div>
          <div class="pt-stat-row"><span class="k">Request count</span><span class="v">${reqs.length||u.calls||ts.length}</span></div>
          <div class="pt-stat-row"><span class="k">Error count</span><span class="v">${totErrs}</span></div>
          <div class="pt-stat-row" title="${esc(retryTip)}"><span class="k">Auto retries</span><span class="v">${totRetries}</span></div>
          <div class="pt-stat-row"><span class="k">Tool calls</span><span class="v">${totTools}</span></div>
          ${mdlBreakdown.length>1?`
            <button type="button" class="pt-mdl-toggle" onclick="event.stopPropagation();spdModelsOpen=!spdModelsOpen;renderSpdPopBody()">
              <span style="display:inline-flex;align-items:center;gap:5px"><span>${spdModelsOpen?'▾':'›'}</span><span>By model</span></span>
              <span style="font-family:var(--font-mono);font-size:11px;color:var(--fg-muted)">${mdlBreakdown.length}</span>
            </button>
            ${spdModelsOpen?`<div style="display:flex;flex-direction:column;gap:3px;padding:3px 4px 2px 12px;border-left:1px solid var(--border);margin-left:5px">
              ${mdlBreakdown.map(m=>`<div class="pt-stat-row" style="font-size:11.5px" title="${esc(`${m.model} | ${m.reqs} reqs | ${fmtTok1(m.totTok)} tok${m.tps?` | ${m.tps} tok/s`:''}`)}">
                <span class="k" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(m.short)}</span>
                <span class="v" style="font-size:11.5px">${fmtMoneyUsd(m.cost)}</span>
              </div>`).join('')}
            </div>`:''}
          `:''}
        </div>`:''}
      <div style="border-top:1px solid var(--border);padding-top:6px;display:flex;flex-direction:column;gap:4px">
        <div class="pt-stat-row"><span class="k">Model time</span><span class="v">${fmtDurLong(totModelMs)}</span></div>
        <div class="pt-stat-row"><span class="k">Tool time</span><span class="v">${fmtDurLong(totToolMs)}</span></div>
        <div class="pt-stat-row" ${ttftTip?`title="${esc(ttftTip)}"`:''}><span class="k">First token latency</span><span class="v">${avgTtft?fmtTtft(avgTtft):'—'}</span></div>
      </div>
      ${kids.length?`
        <div style="border-top:1px solid var(--border);padding-top:6px;display:flex;flex-direction:column;gap:4px">
          <div style="display:flex;align-items:center;gap:6px;color:var(--fg-muted);font-size:12px;margin-bottom:2px"><span style="display:inline-flex;align-items:center;gap:5px">${svgIco('bot')}<span>Subagents</span></span><span class="tp-badge">${kids.length}</span></div>
          <div class="pt-stat-row"><span class="k">Subagent tokens</span><span class="v">${fmtTok1(subTok)}</span></div>
          <div class="pt-stat-row"><span class="k">Combined total</span><span class="v">${fmtTok1(totTok+subTok)}</span></div>
          <div class="pt-stat-row"><span class="k">Requests / tools</span><span class="v">${subReqs} / ${subTools}</span></div>
          <div class="pt-stat-row"><span class="k">Subagent cache</span><span class="v">${subCachePct.toFixed(1)}%</span></div>
          <div class="pt-stat-row"><span class="k">Subagent est. cost</span><span class="v">${fmtMoneyUsd(subCost)}</span></div>
          <div class="pt-stat-row"><span class="k">Combined est. cost</span><span class="v">${fmtMoneyUsd(mainCost+subCost)}</span></div>
        </div>`:''}
    </div>`;
}
function openSpdPop(btn,keepOpen=false){
  if(btn)lastTelTrig=btn;
  renderSpdPopBody();
  openPop('spd-pop',btn,keepOpen);
}

