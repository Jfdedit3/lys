const fs=require('fs'),c=require('crypto'),path=require('path');const [mode,dir]=process.argv.slice(2);
const list=[];
for(let i=0;i<31;i++){
  const k=c.generateKeyPairSync('rsa',{modulusLength:2048}).publicKey.export({type:'spki',format:'der'});
  const id=[...c.createHash('sha256').update(k).digest('hex').slice(0,32)].map(x=>String.fromCharCode(97+parseInt(x,16))).join('');
  const e=path.join(dir,'extensions',id),name=i?'Extension '+i:'Essai';fs.mkdirSync(e,{recursive:true});
  fs.writeFileSync(path.join(e,'manifest.json'),JSON.stringify({manifest_version:3,name,version:'1.0',key:k.toString('base64'),...i?{}:{background:{service_worker:'w.js'}},permissions:i?['storage']:['storage','background']}));
  fs.writeFileSync(path.join(e,'w.js'),'console.log(1)');list.push({id,name,enabled:true,pinned:false});
}
fs.writeFileSync(path.join(dir,'extensions.json'),JSON.stringify(list));
