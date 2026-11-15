precision highp float;
in vec2 uv;
out vec4 color;
uniform vec2 u_size;
uniform vec2 u_pointer;
uniform float u_time;
uniform float u_strength;
uniform float u_immersive;
uniform vec3 u_accent;
uniform vec3 u_secondary;
uniform vec4 u_panels[5];
float sdRound(vec2 p,vec2 halfSize,float r){vec2 q=abs(p)-halfSize+r;return min(max(q.x,q.y),0.0)+length(max(q,0.0))-r;}
vec3 scene(vec2 q){
 float t=u_time*.08;
 vec2 a=q*vec2(u_size.x/u_size.y,1.0);
 float glow=exp(-length((q-vec2(.35+sin(t)*.07,.14))*vec2(1.1,1.8))*2.0);
 float wave=.5+.5*sin(a.x*2.6+a.y*2.0+t+sin(a.y*3.0-t)*.6);
 vec3 ink=vec3(.028,.031,.038);
 vec3 base=mix(u_accent,u_secondary,smoothstep(.0,1.0,q.y)*.65);
 float bloom=exp(-length((q-vec2(.48,.02))*vec2(1.15,2.8))*3.2);
 base*=.20*bloom+.025+.012*wave;
 vec3 calm=ink+base+u_secondary*exp(-length(q-vec2(.85,.8))*5.)*.035;
 // Full-screen lyrics use broad, slowly drifting artwork-coloured light.
 vec2 drift=vec2(sin(t*.8)*.10,cos(t*.65)*.09);
 float warm=exp(-length((q-vec2(.22,.42)-drift)*vec2(1.2,1.0))*2.2);
 float cool=exp(-length((q-vec2(.85,.72)+drift)*vec2(1.0,1.2))*2.5);
 vec3 ambient=ink+u_accent*warm*.55+u_secondary*cool*.42;
 return mix(calm,ambient,u_immersive);
}
void main(){
 vec2 q=vec2(uv.x,1.0-uv.y);vec2 p=q*u_size;
 vec2 lo=u_panels[0].xy;vec2 hi=lo+u_panels[0].zw;
 for(int i=1;i<5;i++){if(u_panels[i].z>1.0){lo=min(lo,u_panels[i].xy);hi=max(hi,u_panels[i].xy+u_panels[i].zw);}}
 vec2 halfSize=(hi-lo)*.5;vec2 c=(hi+lo)*.5;
 float d=sdRound(p-c,halfSize,0.0);
 vec3 bg=scene(q);
 // Broad artwork-coloured light surrounds the single, floating app surface.
 bg*=.79+.15*(1.0-q.y);
 bg*=1.0-exp(-max(d,0.0)*.025)*.18;
 if(d<0.0){
  float edge=exp(d/14.0);
  vec2 grad=normalize(vec2(sdRound(p-c+vec2(.75,0),halfSize,0.0)-d,sdRound(p-c+vec2(0,.75),halfSize,0.0)-d)+vec2(.00001));
  float bulge=sqrt(max(0.,1.-pow(clamp(-d/25.,0.,1.),2.)));
  vec3 normal=normalize(vec3(grad*bulge*.75,1.));
  vec3 ray=refract(vec3(0,0,-1),normal,1./1.46);
  vec2 offset=ray.xy*(14.+16.*edge)*u_strength/u_size;
  vec3 refracted=vec3(scene(q+offset*1.04).r,scene(q+offset).g,scene(q+offset*.96).b);
  vec3 pane=refracted*.84+vec3(.012,.013,.016);
  float topFade=1.-clamp((p.y-lo.y)/(hi.y-lo.y),0.,1.);
  pane+=u_accent*topFade*.018;
  if(p.x<u_panels[0].x+u_panels[0].z)pane=pane*.62+vec3(.008);
  if(u_panels[2].z>1. && p.x>u_panels[2].x)pane=pane*.66+vec3(.008);
  float line=exp(-abs(p.x-(u_panels[0].x+u_panels[0].z))*1.8);
  if(u_panels[2].z>1.)line+=exp(-abs(p.x-u_panels[2].x)*1.8);
  pane+=vec3(.012)*line;
  vec2 light=normalize(u_pointer-c+vec2(.01));float highlight=pow(max(dot(grad,light),0.),8.);
  pane+=exp(-abs(d+1.0)*1.5)*(.025+.07*highlight)*u_strength;
  bg=pane;
 }
 // Separate liquid lenses for the floating transport and navigation bars.
 // Refraction displaces ambient artwork light; text stays crisp above the shader.
 for(int i=3;i<5;i++){
  vec4 bar=u_panels[i];vec2 bc=bar.xy+bar.zw*.5;vec2 bh=bar.zw*.5;
  float radius=min(28.,bh.y);float bd=sdRound(p-bc,bh,radius);
  float shadow=exp(-max(bd,0.)/13.)*.22;
  if(bd>0.)bg*=1.-shadow;
  if(bd<1.){
   float rim=exp(-max(-bd,0.)/8.);
   vec2 n=normalize(vec2(sdRound(p-bc+vec2(.65,0.),bh,radius)-bd,sdRound(p-bc+vec2(0.,.65),bh,radius)-bd)+vec2(.00001));
   float bend=sqrt(max(0.,1.-pow(clamp(-bd/20.,0.,1.),2.)));
   vec2 micro=vec2(sin(p.x*.014+u_time*.5),cos(p.y*.02-u_time*.4))*.035;
   vec3 normal=normalize(vec3((n+micro)*bend*.92,1.));
   vec3 ray=refract(vec3(0.,0.,-1.),normal,1./1.46);
   vec2 offset=ray.xy*(22.+12.*rim)*u_strength/u_size;
   vec3 lens=vec3(scene(q+offset*1.06).r,scene(q+offset).g,scene(q+offset*.94).b);
   lens=lens*.58+bg*.24+vec3(.018,.019,.023);
   // The top reflection and secondary bottom reflection follow the curved rim.
   float key=pow(max(dot(n,normalize(vec2(-.35,-1.))),0.),5.);
   vec2 pointerLight=normalize(u_pointer-bc+vec2(.01));
   float spec=pow(max(dot(n,pointerLight),0.),14.);
   lens+=vec3(.95,.97,1.)*exp(-abs(bd+1.2)*1.3)*(.035+.065*key+.035*spec)*min(u_strength,1.5);
   lens+=u_accent*rim*.035;
   lens*=1.-exp(-abs(bd+4.)*.32)*.12;
   float crest=pow(max(0.,1.-abs((p.y-bar.y)/bar.w-.18)*5.),3.);
   lens+=vec3(.025)*crest;
   bg=mix(bg,lens,1.-smoothstep(-.7,.7,bd));
  }
 }
 float grain=fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453)-.5;
 color=vec4(bg+grain*.003,1.0);
}
