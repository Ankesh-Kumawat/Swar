/* Self-contained glass sphere. The fragment shader shades ripples in a curved
   volume. The volume, refracted bands and rim move with the actual input RMS. */
function makeArt() {
  const orb = document.getElementById('orb'), waves = document.getElementById('waves');
  const ctx = waves.getContext('2d');
  const gl = orb.getContext('webgl', { alpha: true, premultipliedAlpha:false, antialias:false, depth:false, preserveDrawingBuffer:true });
  const vertex = 'attribute vec2 a; varying vec2 uv; void main(){uv=a;gl_Position=vec4(a,0.,1.);}';
  const fragment = [
    'precision highp float;',
    'varying vec2 uv;',
    'uniform float tick, volume, hot;',
    'float sq(float x){return x*x;}',
    'float bell(float x,float w){return exp(-sq(x/w));}',
    'mat2 spin(float a){float c=cos(a),s=sin(a);return mat2(c,s,-s,c);}',
    'float noise(vec2 p){return fract(sin(dot(p,vec2(21.12,91.7)))*13458.6);}',
    'void main(){',
    '  float t=tick*.6, v=volume; vec2 p=uv*1.53;',
    '  float a=atan(p.y,p.x);',
    '  float ripple=(.012+.042*v)*(sin(a*3.+t*1.4)+.52*cos(a*4.-t*1.3));',
    '  p /= 1.+ripple+.032*hot+.095*v;',
    '  float r=length(p), z=sqrt(max(.0,1.-r*r));',
    '  vec3 aqua=vec3(.15,1.,.91), blue=vec3(.17,.41,1.), rose=vec3(1.,.48,.84);',
    '  vec3 edge=mix(aqua,rose,.5+.5*cos(a+1.1+.55*sin(t)));',
    '  float halo=bell(r-.99,.245)*.24+bell(r-1.,.052)*.32;',
    '  vec3 color=vec3(.027,.075,.28)+mix(blue,rose,.49+.49*p.x)*.18;',
    '  vec2 q=spin(-.42+.22*cos(t*.8))*p*(1.42-.55*z);',
    '  q += vec2(.14*sin(q.y*4.+t*1.1),.22*cos(q.x*3.9+t*1.2))*(z+.24);',
    '  float u=q.y+.32*sin(q.x*3.-t+.44*sin(q.y*4.))+v*.11*sin(t*5.+q.x*5.);',
    '  float w=q.y-.44*cos(q.x*2.45+t*.8-1.6)+.14*sin(q.y*4.+t);',
    '  float b=q.y+.31*cos(q.x*2.35-t*.8)+.24*sin(2.9*q.y+t);',
    '  color+=mix(vec3(.04,.22,.73),aqua,.62-.33*p.x)*bell(u-.2,.45);',
    '  color+=vec3(.08,.49,.52)*bell(u-.15,.155)+vec3(.26,.63,.58)*bell(u-.06,.025);',
    '  color=mix(color,vec3(.17,.12,.57),.78*bell(w+.32,.27));',
    '  color+=vec3(.27,.18,.67)*bell(w+.09,.22)+vec3(.32,.36,.85)*bell(w-.12,.018);',
    '  color+=mix(vec3(.11,.18,.9),rose,.52+.45*p.x)*bell(b+.46,.225);',
    '  color+=vec3(.85,.29,.36)*bell(b+.42,.049)*(.49+.45*p.x);',
    '  color+=.09*bell(b+.46,.23)*(.5+.5*cos(b*158.));',
    '  color+=.16*vec3(.37,.9,1.)*bell(u-.17,.13)*(.5+.5*sin(u*166.));',
    '  color=mix(color,color*.3+.21*edge,smoothstep(.78,.992,r));',
    '  color+=edge*(.38*pow(r,6.)+.65*bell(r-.968,.014));',
    '  color+=vec3(.87,.92,1.)*bell(r-.993,.006);',
    '  vec2 shine=spin(.72)*p;',
    '  color+=vec3(.8,1.,1.)*bell(shine.y-.76+.44*sq(shine.x),.072)*bell(shine.x+.13,.43);',
    '  color+=vec3(.27,.28,.38)*bell(r-.87,.049)*(.55+.43*sin(a*3.+t));',
    '  color+=vec3(.9,.73,.86)*bell(shine.y+.865-.45*sq(shine.x),.024)*bell(shine.x-.02,.36);',
    '  color+=vec3(.11,.16,.24)*bell(shine.y-.68,.26);',
    '  color+=vec3(.01,.035,.085)+.021*(noise(gl_FragCoord.xy)-.5);',
    '  float alpha=1.-smoothstep(.995,1.006,r);',
    '  gl_FragColor=vec4(mix(edge,color,alpha),max(alpha,halo));',
    '}'
  ].join('\n');
  function setup(){
    const program=gl.createProgram();
    for(const [kind,source] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]){
      const s=gl.createShader(kind);
      gl.shaderSource(s,source);gl.compileShader(s);
      if(!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s));
      gl.attachShader(program,s);
    }
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const at=gl.getAttribLocation(program,'a');
    gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,1,1]),gl.STATIC_DRAW);
    gl.enableVertexAttribArray(at);gl.vertexAttribPointer(at,2,gl.FLOAT,false,0,0);
    const [time,vol,active]=['tick','volume','hot'].map(name=>gl.getUniformLocation(program,name));
    return (tick,energy,hot)=>{
      gl.viewport(0,0,orb.width,orb.height);
      gl.uniform1f(time,tick);gl.uniform1f(vol,energy);gl.uniform1f(active,hot);
      gl.drawArrays(gl.TRIANGLE_STRIP,0,4);
    };
  }
  let shader;
  try { if(gl)shader=setup() } catch(error){ console.warn(error) }
  if(!shader){
    orb.style.cssText='height:74%;max-height:252px;border-radius:50%;background:radial-gradient(ellipse at 22% 16%,#fff,transparent 19%),radial-gradient(ellipse at 32% 38%,#69fff8,transparent 43%),radial-gradient(ellipse at 72% 80%,#ffaef2,transparent 46%),#3b59cf;box-shadow:inset 0 0 12px #bcf9ff, inset 0 0 25px #101575,0 0 45px #6595ff6b';
  }
  let tick=0,level=0,energy=0,listening=false,paused=true,reduced=false,frame,last=0,w=1,h=1,ratio=1;
  const stars=Array.from({length:88},(_,i)=>[Math.sin(i*24.6)*.46+.5,Math.cos(i*i*.137)*.39+.5,.5+(i%5)*.24]);
  function render(){
    const volume = reduced ? 0 : energy;
    if(shader)shader(tick,volume,listening?1:0);
    else orb.style.transform='translate(-50%,-50%) scale('+(1+.025*Math.sin(tick)+volume*.15)+')';
    ctx.setTransform(ratio,0,0,ratio,0,0);
    ctx.clearRect(0,0,w,h);
    const ink=ctx.createLinearGradient(0,0,w,0);
    ['#78ffe900','#78ffe9','#7cbcff','#bb9cff','#e5aaff','#edadff00'].forEach((color,i)=>ink.addColorStop(i/5,color));
    ctx.strokeStyle=ctx.fillStyle=ink;
    for(const [x,y,size] of stars){
      ctx.globalAlpha=(.42+.37*Math.sin(3*x+tick*.8+y*41))*size*.68;
      ctx.beginPath();ctx.arc(x*w,y*h+5*Math.sin(tick*.6+30*x),size*.74,0,Math.PI*2);ctx.fill();
    }
    for(let k=0;k<30;k++){
      const f=k/29;
      ctx.globalAlpha=.038+.11*Math.pow(f,2)+volume*.08;
      ctx.lineWidth=k===29?1:.72;
      ctx.beginPath();
      for(let i=0;i<=150;i++){
        const x=i/150,a=2*x-1,amp=(.09+volume*.12)*h;
        const y=h*.51+amp*(Math.sin(x*12+tick*.53+f*2.3)+.6*Math.cos(22*x-tick*.61+f*2.1)+.48*Math.sin(10*x+tick*.37+f*3))+a*(f-.5)*h*.17;
        ctx.lineTo(x*w,y);
      }
      ctx.stroke();
    }
  }
  function step(now){
    if(now-last>=(listening?24:40)){
      const dt=Math.min(.1,(now-last)/1000);last=now;
      tick+=dt*(listening?1.7:.74);
      energy+=(level-energy)*Math.min(1,dt*10);
      render();
    }
    if(!paused&&!reduced)frame=requestAnimationFrame(step);
  }
  function resize(){
    ratio=Math.min(1.5,window.devicePixelRatio);
    w=waves.clientWidth;h=waves.clientHeight;
    if(!w||!h)return;
    waves.width=w*ratio;waves.height=h*ratio;
    orb.width=orb.height=Math.round(orb.clientHeight*ratio);
    render();
  }
  new ResizeObserver(resize).observe(waves);
  return {
    level(n){level=n},
    update(on,quiet,hidden){
      paused=hidden;reduced=quiet;listening=on;
      if(!on)level=0;
      cancelAnimationFrame(frame);
      if(!paused){resize();if(!reduced)frame=requestAnimationFrame(step)}
    }
  };
}
