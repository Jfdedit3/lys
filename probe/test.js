const {chromium}=require('playwright-core');const {execFileSync}=require('child_process');
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const keys=k=>console.log('keys',k,execFileSync('powershell',['-File','probe/keys.ps1',k]).toString().trim());
(async()=>{let b;for(let i=0;i<30&&!b;i++){b=await chromium.connectOverCDP('http://127.0.0.1:9222').catch(()=>null);if(!b)await wait(1000)}
const all=()=>b.contexts().flatMap(c=>c.pages());
const find=async u=>{for(let i=0;i<20;i++){const p=all().find(p=>p.url().includes(u));if(p)return p;await wait(500)}console.log('pages',all().map(p=>p.url().slice(0,80)))};
const frame=(p,i)=>p.frames()[i];const st=f=>f.evaluate(()=>({script:!!document[Symbol.for('lys-player')],button:document.querySelectorAll('lys-player').length,open:v.hasAttribute('data-lys-player'),playing:!v.paused}));
const shot=n=>execFileSync('powershell',['-File','probe/shot.ps1',n]);
await wait(3000);
for(const [u,i] of [['127.0.0.1:8199/p.html',0],['127.0.0.1:8199/f.html',1]]){
 keys('^t');await wait(2500);keys(u.replace(/[+^%~(){}]/g,'{$&}')+'~');await wait(4000);
 const p=await find(u);if(!p){shot('lost'+i);continue}
 console.log(u,'loaded',await st(frame(p,i)));
 await p.mouse.move(300,300);await wait(200);await p.mouse.move(310,310);await wait(400);console.log('hover',await st(frame(p,i)));shot('hover'+i);
 await p.mouse.click(427,27);await wait(800);console.log('click',await st(frame(p,i)));shot('open'+i);
 await p.keyboard.press('Escape');await wait(400);console.log('escape',await st(frame(p,i)));
 keys('^%p');await wait(1800);console.log('Ctrl+Alt+P',await st(frame(p,i)));shot('keys'+i);
}process.exit()})().catch(e=>{console.log('ERR',e);process.exit(1)});
