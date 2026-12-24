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
const note=()=>{const f=process.env.TEMP+'/lysnote.txt';console.log('ENG note',Date.now()%1000000,fs.existsSync(f)?fs.readFileSync(f,'utf8').split('\n').slice(-12).join(' // '):'none')};
await wait(5000);await now('ENG loaded');note();shot('1-question');m(700,700,0,'{DOWN}');shot('2-down');m(700,700,0,'{ENTER}');await wait(1500);await now('ENG after enter');note();shot('3-after');
m(600,330,1);await wait(800);await now('ENG click');m(600,330,0,'f');await wait(1800);await now('ENG f full');shot('4-full');m(600,330,0,'{ESC}');await wait(1800);await now('ENG escape');shot('5-back');
m(600,330,0,'a');await wait(700);shot('5a-menu');m(600,330,0,'{TAB}{ENTER}');await wait(2500);await now('ENG anime');shot('5b-anime');
m(600,330,0,'{F5}');await wait(6000);await now('ENG reloaded');shot('6-reload');m(393,25,1);await wait(1000);shot('7-site');note();
}process.exit()})().catch(e=>{console.log('ERR',e);process.exit(1)});
