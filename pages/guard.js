/* Hides what the filter lists name in this page. Lys adds it before the scripts of the site. */
(o=>{
  const host=window.chrome?.webview,doc=document,sheets=[];
  // Some sites replace the whole list of sheets with their own.
  // A frame starts empty, and its first page can take over the window of the empty one.
  const show=()=>{if(doc!==document)return;const now=document.adoptedStyleSheets,left=sheets.filter(s=>!now.includes(s));if(left.length)document.adoptedStyleSheets=[...now,...left]};
  const add=css=>{const s=new CSSStyleSheet;s.replaceSync(css);sheets.push(s);show()};
  if(o.css)add(o.css);
  const later=f=>{let due=false;return()=>{if(due)return;due=true;(self.requestIdleCallback||setTimeout)(()=>{due=false;f()},{timeout:300})}};
  const started=f=>document.documentElement?f():new MutationObserver((_,w)=>{if(document.documentElement){w.disconnect();f()}}).observe(document,{childList:true});

  // Rules about a class or an id are too many to send. Lys gets the names of the page, and answers with what to hide.
  if(o.generic&&host){
    const seen=new Set;let names=[];
    const send=later(()=>{if(names.length)host.postMessage('nav-names'+JSON.stringify(names.splice(0,2000)));if(names.length)send()});
    const note=n=>{if(!seen.has(n)&&n.length<100){seen.add(n);names.push(n)}};
    const look=e=>{for(const c of e.classList)note('.'+c);if(e.id)note('#'+e.id)};
    const all=e=>{look(e);for(const x of e.querySelectorAll('[class],[id]'))look(x);send()};
    host.addEventListener('message',e=>{if(typeof e.data==='string'&&e.data.startsWith('lys-hide'))add(e.data.slice(8))});
    started(()=>{
      all(document.documentElement);
      new MutationObserver(v=>{for(const m of v){if(m.type==='attributes'){look(m.target);send()}else for(const n of m.addedNodes)if(n.nodeType===1)all(n)}})
        .observe(document,{childList:true,subtree:true,attributes:true,attributeFilter:['class','id']});
    });
  }

  // Rules that a style sheet cannot express: steps that find elements, then what to do with them.
  const text=s=>{const m=/^\/(.+)\/([a-z]*)$/s.exec(s);if(m){const r=new RegExp(m[1],m[2].replace(/[gy]/g,''));return v=>r.test(v)}return v=>v.includes(s)};
  const bare=s=>s.trim().replace(/^(["'])(.*)\1$/,'$2');
  const pair=(s,sign)=>{const i=s.indexOf(sign);return i<0?[s,'']:[s.slice(0,i),s.slice(i+1)]};
  const keep=f=>v=>v.filter(f);
  const style=(s,part)=>{const [k,v]=pair(s,':'),want=v.trim(),test=/^\/.+\/[a-z]*$/.test(want)?text(want):x=>x===want;return keep(e=>test(getComputedStyle(e,part).getPropertyValue(k.trim())))};
  const find={
    'css-selector':s=>(v,first)=>first?[...document.querySelectorAll(s)]:v.flatMap(e=>{
      if(/^\s*[+~]/.test(s)){const p=e.parentElement;return p?[...p.querySelectorAll(`:scope>:nth-child(${[...p.children].indexOf(e)+1})${s}`)]:[]}
      return /^[\s>]/.test(s)?[...e.querySelectorAll(':scope'+s)]:e.matches(s)?[e]:[]}),
    'has-text':s=>{const t=text(s);return keep(e=>t(e.textContent))},
    'matches-attr':s=>{
      const [k,v]=pair(s,'=').map(bare),is=x=>x.startsWith('/')?text(x):y=>y===x,name=is(k),value=v?is(v):()=>true;
      return keep(e=>[...e.attributes].some(a=>name(a.name)&&value(a.value)))},
    'matches-css':s=>style(s),'matches-css-before':s=>style(s,'::before'),'matches-css-after':s=>style(s,'::after'),
    'matches-path':s=>{const t=text(s);return v=>t(location.pathname+location.search)?v:[]},
    'min-text-length':s=>keep(e=>e.textContent.length>=+s),
    'upward':s=>v=>v.map(e=>{if(!/^\d+$/.test(s))return e.parentElement?.closest(s);for(let n=+s;n-->0&&e;)e=e.parentElement;return e}).filter(Boolean),
    'xpath':s=>(v,first)=>(first?[document]:v).flatMap(e=>{const r=document.evaluate(s,e,null,7,null);return Array.from({length:r.snapshotLength},(_,i)=>r.snapshotItem(i)).filter(x=>x.nodeType===1)}),
  };
  const act=a=>{
    const v=a?.arg??'';
    if(a?.type==='remove')return e=>e.remove();
    if(a?.type==='remove-attr')return e=>e.removeAttribute(v);
    if(a?.type==='remove-class')return e=>e.classList.remove(v);
    const css=new CSSStyleSheet;css.replaceSync(`a{${a?.type==='style'?v:'display:none!important'}}`);
    const d=css.cssRules[0].style,all=[...d].map(k=>[k,d.getPropertyValue(k),d.getPropertyPriority(k)]);
    return e=>{for(const x of all)if(e.style.getPropertyValue(x[0])!==x[1])e.style.setProperty(...x)};
  };
  const rules=[];
  for(const r of o.rules||[])try{rules.push([r.selector.map(x=>find[x.type](x.arg)),act(r.action)])}catch{}
  addEventListener('DOMContentLoaded',show,{once:true});
  if(!rules.length)return;
  const run=()=>{for(const [steps,change] of rules)try{let v=[];steps.forEach((f,i)=>v=f(v,!i));new Set(v).forEach(change)}catch{}};
  const soon=later(run);
  started(()=>{run();new MutationObserver(soon).observe(document,{childList:true,subtree:true,attributes:true,attributeFilter:['class','id','style']})});
})
