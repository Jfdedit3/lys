const {execFileSync,spawn}=require('child_process');const http=require('http'),fs=require('fs');
const wait=ms=>new Promise(r=>setTimeout(r,ms));let state=null,start=Date.now();
http.createServer((q,r)=>{if(q.method==='POST'){let b='';q.on('data',d=>b+=d);q.on('end',()=>{state=JSON.parse(b);r.end()});return}
 const f='probe'+q.url.split('?')[0];if(!fs.existsSync(f)||f.endsWith('/')){r.statusCode=404;return r.end()}r.setHeader('content-type',f.endsWith('webm')?'video/webm':'text/html');r.end(fs.readFileSync(f))}).listen(8199);
const ps=(f,...a)=>execFileSync('powershell',['-ExecutionPolicy','Bypass','-File','probe/'+f,...a.map(String)],{windowsHide:true})
.toString().trim();
const keys=(...k)=>console.log('keys',...k,ps('keys.ps1',...k));
const now=async n=>{state=null;for(let i=0;i<20&&!state;i++)await wait(150);console.log(n,JSON.stringify(state));return state};
const shot=n=>ps('shot.ps1',n);
(async()=>{await wait(1000);
for(const u of ['p','f']){
 if(u==='f'){ps('mouse.ps1',83,181,1);await wait(2500);}
 shot(u+'-tab');ps('mouse.ps1',600,426,1);await wait(1200);shot(u+'-box');ps('mouse.ps1',600,426,0,'127.0.0.1:8199/'+u+'.html~');await wait(5000);
 await now('ENG loaded '+u);shot(u+'-loaded');
 ps('mouse.ps1',700,300,0);ps('mouse.ps1',710,310,0);let s=await now('ENG hover');shot(u+'-hover');
 if(s?.at){const [x,y,d]=s.at;ps('mouse.ps1',Math.round(x*d+300*d),Math.round(y*d+60*d),0);await now('ENG hover video');shot(u+'-button');
  ps('mouse.ps1',Math.round(x*d+300*d),Math.round(y*d+27*d),1);await wait(700);await now('ENG click');shot(u+'-open');
  ps('mouse.ps1',700,400,0,'{ESC}');await wait(500);await now('ENG escape');}
 ps('mouse.ps1',700,600,1,'^%p');await wait(1500);await now('ENG Ctrl+Alt+P');shot(u+'-keys');
}process.exit()})().catch(e=>{console.log('ERR',e);process.exit(1)});
