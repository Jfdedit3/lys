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
{const m=(x,y,c,...k)=>ps('mouse.ps1',x,y,c,...k);m(83,143,1);await wait(2500);m(600,426,1);await wait(1200);m(600,426,0,'127.0.0.1:8199/f.html~');await wait(3500);
await now('ENG loaded');m(700,700,1);await wait(3500);shot('1-question');await now('ENG asked');m(700,700,0,'{DOWN}');shot('2-down');console.log('ENG note',fs.existsSync(process.env.TEMP+'/lysnote.txt')?fs.readFileSync(process.env.TEMP+'/lysnote.txt','utf8').split('\n').filter(l=>!/^\s+at /.test(l)&&!/core::|std::|__|Rtl/.test(l)).slice(0,40).join(' // ').slice(0,280*6).replace(/.{260}/g,'$&\nENG '):'none');keys('{ENTER}');await wait(1500);await now('ENG after enter');shot('3-after');
m(600,330,1);await wait(800);await now('ENG click');m(600,330,0,'f');await wait(1800);await now('ENG f full');shot('4-full');keys('{ESC}');await wait(1800);await now('ENG escape');shot('5-back');
keys('{F5}');await wait(4000);await now('ENG reloaded');shot('6-reload');m(393,25,1);await wait(1000);shot('7-site');
}process.exit()})().catch(e=>{console.log('ERR',e);process.exit(1)});
