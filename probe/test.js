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
{const u='f';ps('mouse.ps1',83,143,1);await wait(2500);ps('mouse.ps1',600,426,1);await wait(1200);ps('mouse.ps1',600,426,0,'127.0.0.1:8199/f.html~');await wait(3500);
 await now('ENG loaded');shot('1-auto');await wait(5000);shot('2-later');
 ps('mouse.ps1',+(process.env.BX||725),25,1);await wait(1500);await now('ENG address bar button');ps('mouse.ps1',600,650,0);shot('3-open');
 ps('mouse.ps1',600,400,1);await wait(700);await now('ENG click pauses');ps('mouse.ps1',600,420,0,'f');await wait(1500);shot('4-full');await now('ENG full');ps('mouse.ps1',600,420,0,'f');await wait(1200);await now('ENG not full');shot('5-after');

 ps('mouse.ps1',600,400,0,'{ESC}');await wait(700);await now('ENG escape');
 ps('mouse.ps1',+(process.env.BX||725),25,1);await wait(1500);await now('ENG button again');ps('mouse.ps1',+(process.env.BX||725),25,1);await wait(1200);await now('ENG button closes');
}process.exit()})().catch(e=>{console.log('ERR',e);process.exit(1)});
