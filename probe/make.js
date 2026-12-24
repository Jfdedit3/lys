const fs=require('fs'),c=require('crypto'),path=require('path');const [mode,dir]=process.argv.slice(2);
const k=c.generateKeyPairSync('rsa',{modulusLength:2048}).publicKey.export({type:'spki',format:'der'});
const id=[...c.createHash('sha256').update(k).digest('hex').slice(0,32)].map(x=>String.fromCharCode(97+parseInt(x,16))).join('');
const e=path.join(dir,'extensions',id);fs.mkdirSync(e,{recursive:true});
fs.writeFileSync(path.join(e,'manifest.json'),JSON.stringify({manifest_version:3,name:'Essai',version:'1.0',key:k.toString('base64'),background:{service_worker:'w.js'},permissions:mode==='without'?['storage']:['storage','background']}));
fs.writeFileSync(path.join(e,'w.js'),'console.log(1)');
fs.writeFileSync(path.join(dir,'extensions.json'),JSON.stringify([{id,name:'Essai',enabled:true,pinned:true},...Array.from({length:30},(_,i)=>({id:String.fromCharCode(97+i%16).repeat(31)+String.fromCharCode(97+(i>>4)),name:'Extension '+(i+1),enabled:true,pinned:false}))]));
if(mode==='pref'){const d=path.join(dir,'engine/EBWebView');fs.mkdirSync(d,{recursive:true});fs.writeFileSync(path.join(d,'Local State'),JSON.stringify({background_mode:{enabled:false}}))}
