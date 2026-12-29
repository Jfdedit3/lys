/* Runs in a website when the user asks for the reading mode, or for a text to be read aloud.
   Everything stays in the page: the article is copied without its scripts, and the voices are those of Windows. */
(o=>{
  const T=o.strings,P={size:20,width:720,theme:'auto',rate:1,...o.prefs},key='__lysReader';
  const el=(name,attributes,...inside)=>{
    const e=document.createElement(name);
    for(const [k,v] of Object.entries(attributes||{})){if(k.startsWith('on'))e[k]=v;else if(v!=null&&v!==false)e.setAttribute(k,v===true?'':v)}
    e.append(...inside.flat().filter(x=>x!=null&&x!==false));
    return e;
  };
  const keep=()=>window.chrome?.webview?.postMessage('nav-reader'+JSON.stringify(P));
  const open=window[key];
  if(open){
    const same=open.mode===o.mode;
    open.close();
    if(same&&o.mode!=='selection')return 'closed';
  }

  // Article: the element whose own paragraphs hold the most text.
  const shown=e=>e.getClientRects().length>0&&getComputedStyle(e).visibility!=='hidden';
  const noise=/comment|share|social|related|promo|sponsor|newsletter|cookie|sidebar|breadcrumb|footer|\bads?\b|\bnav\b/i;
  const find=()=>{
    const points=new Map,add=(e,n)=>e&&e!==document.documentElement&&points.set(e,(points.get(e)||0)+n);
    for(const p of document.querySelectorAll('p,pre,blockquote,li,td,[data-testid*=paragraph]')){
      const text=p.innerText?.trim()||'';
      if(text.length<40||!shown(p)||p.closest('nav,footer,aside,form,header'))continue;
      const links=[...p.querySelectorAll('a')].reduce((n,a)=>n+a.innerText.length,0)/text.length;
      const n=(1+text.split(/[,、，.。]/).length+Math.min(text.length/100,4))*(1-Math.min(links,1))*(p.tagName==='P'?1:.4);
      add(p.parentElement,n);add(p.parentElement?.parentElement,n/2);add(p.parentElement?.parentElement?.parentElement,n/4);
    }
    let best=null,most=0;
    for(const [e,n] of points){
      const name=e.className+' '+e.id,value=n*(noise.test(name)?.3:1)*(/article|content|story|post|entry|main/i.test(name+e.tagName)?1.25:1);
      if(value>most){most=value;best=e}
    }
    return most>=6?best:null;
  };
  const kept={H1:'h2',H2:'h2',H3:'h3',H4:'h4',H5:'h4',H6:'h4',P:'p',PRE:'pre',CODE:'code',BLOCKQUOTE:'blockquote',UL:'ul',OL:'ol',LI:'li',A:'a',B:'b',STRONG:'b',I:'i',EM:'i',SUB:'sub',SUP:'sup',BR:'br',HR:'hr',FIGURE:'figure',FIGCAPTION:'figcaption',TABLE:'table',THEAD:'thead',TBODY:'tbody',TR:'tr',TH:'th',TD:'td',IMG:'img',VIDEO:'video',DL:'dl',DT:'dt',DD:'dd',Q:'q',MARK:'mark'};
  const copy=(from,to)=>{
    for(const n of from.childNodes){
      if(n.nodeType===3){if(n.data.trim()||to.lastChild?.nodeType===1&&n.data)to.append(n.data);continue}
      if(!(n instanceof Element)||/^(SCRIPT|STYLE|NOSCRIPT|IFRAME|FORM|BUTTON|NAV|ASIDE|FOOTER|SVG|INPUT|SELECT|TEMPLATE|OBJECT)$/i.test(n.tagName))continue;
      const name=n.tagName!=='ARTICLE'&&n.tagName!=='MAIN'&&noise.test(n.className+' '+n.id)&&(n.innerText||'').length<1500;
      if(name||!shown(n)&&!/^(BR|IMG|SOURCE|PICTURE)$/.test(n.tagName))continue;
      const tag=kept[n.tagName];
      if(tag==='img'){
        const src=n.currentSrc||n.src||n.dataset.src;
        if(src&&!(n.naturalWidth&&n.naturalWidth<80))to.append(el('img',{src,alt:n.alt||'',loading:'lazy'}));
      }else if(tag==='video'){
        if(n.currentSrc.startsWith('http'))to.append(el('video',{src:n.currentSrc,poster:n.poster||null,controls:true,preload:'none'}));
      }else if(tag){
        const e=el(tag,tag==='a'&&/^https?:/.test(n.href)?{href:n.href}:null);
        if(/^t[dh]$/.test(tag)){e.colSpan=n.colSpan;e.rowSpan=n.rowSpan}
        copy(n,e);
        if(/^(br|hr)$/.test(tag)||e.childNodes.length)to.append(e);
      }else{
        // A block of text without a paragraph of its own becomes one.
        const alone=/^(DIV|SECTION)$/.test(n.tagName)&&[...n.childNodes].some(x=>x.nodeType===3&&x.data.trim().length>20);
        if(alone){const p=el('p');copy(n,p);to.append(p)}else copy(n,to);
      }
    }
    return to;
  };
  const meta=(...names)=>names.map(n=>document.querySelector(`meta[property="${n}"],meta[name="${n}"]`)?.content?.trim()).find(Boolean);
  const reading=o.mode!=='selection',selection=getSelection().toString().trim();
  let article=null;
  if(reading){
    const from=find();
    if(!from)return 'none';
    article=copy(from,el('article'));
    const title=meta('og:title')||document.querySelector('h1')?.innerText.trim()||document.title,first=article.querySelector('h2');
    if(first&&first.textContent.trim()===title)first.remove();
    const author=meta('author','article:author'),date=meta('article:published_time','date'),day=date&&new Date(date);
    const minutes=Math.max(1,Math.round(article.innerText?.split(/\s+/).length/220||article.textContent.split(/\s+/).length/220));
    const facts=[location.hostname.replace(/^www\./,''),author&&!/^https?:/.test(author)&&author,day&&!isNaN(day)&&day.toLocaleDateString(o.language,{dateStyle:'long'}),T.minutes.replace('{0}',minutes)];
    article.prepend(el('h1',null,title),el('p',{class:'facts'},facts.filter(Boolean).join(' \u00b7 ')));
  }else if(!selection)return 'none';

  const host=el('lys-reader'),root=host.attachShadow({mode:'open'}),sheet=new CSSStyleSheet;
  sheet.replaceSync(`
:host{all:initial;position:fixed;z-index:2147483647;inset:${reading?'0':'auto 0 0 0'};color-scheme:light dark;font:15px/1.5 "Segoe UI Variable Text","Segoe UI",sans-serif}
main{--ink:oklch(.27 .02 ${o.hue});--paper:oklch(.985 .006 ${o.hue});--card:oklch(.94 .014 ${o.hue});--soft:oklch(.5 .03 ${o.hue});--accent:oklch(.5 .13 ${o.hue});color:var(--ink);accent-color:var(--accent)}
main.dark{--ink:oklch(.9 .012 ${o.hue});--paper:oklch(.2 .014 ${o.hue});--card:oklch(.28 .02 ${o.hue});--soft:oklch(.72 .03 ${o.hue});--accent:oklch(.8 .1 ${o.hue})}
main.sepia{--ink:#42352a;--paper:#f6ecd9;--card:#eadcc2;--soft:#7a6650;--accent:#8a5a2b}
main.page{height:100%;overflow-y:auto;background:var(--paper);scrollbar-color:var(--card) transparent}
article{box-sizing:border-box;width:min(100%,var(--width));margin:0 auto;padding:72px 24px 160px;font-family:Georgia,"Noto Serif",serif;font-size:var(--size);line-height:1.65;overflow-wrap:anywhere}
h1,h2,h3,h4{font-family:"Segoe UI Variable Display","Segoe UI",sans-serif;font-weight:600;line-height:1.25;margin:1.6em 0 .5em}
h1{font-size:1.8em;margin-top:0}h2{font-size:1.35em}h3{font-size:1.15em}h4{font-size:1em}
p,ul,ol,blockquote,figure,pre,table{margin:0 0 1.1em}
.facts{font-family:"Segoe UI Variable Text","Segoe UI",sans-serif;font-size:14px;color:var(--soft);margin-bottom:2.4em}
img,video{display:block;max-width:100%;height:auto;margin:1.4em auto;border-radius:12px}
figcaption{font-size:.8em;color:var(--soft);text-align:center}
blockquote{padding-left:20px;box-shadow:inset 3px 0 var(--card);color:var(--soft)}
pre,code{font-family:"Cascadia Code",Consolas,monospace;font-size:.85em}
pre{padding:16px;border-radius:12px;background:var(--card);overflow-x:auto}
table{display:block;overflow-x:auto;border-collapse:collapse;font-size:.85em}
td,th{padding:8px 12px;border:1px solid var(--card);text-align:left}
hr{border:0;border-top:1px solid var(--card);margin:2em 0}
a{color:var(--accent);text-underline-offset:3px}
.now{background:var(--card);border-radius:8px;box-shadow:0 0 0 8px var(--card)}
.bar{position:fixed;z-index:1;bottom:20px;left:50%;translate:-50%;display:flex;flex-wrap:wrap;justify-content:center;align-items:center;gap:4px;box-sizing:border-box;width:max-content;max-width:calc(100vw - 32px);padding:6px;border-radius:16px;background:var(--card);color:var(--ink);box-shadow:0 8px 28px #0004}
button,select{height:36px;min-width:36px;border:0;border-radius:10px;background:none;color:inherit;font:inherit;cursor:default}
button{padding:0 10px}select{max-width:200px;padding:0 6px;background:var(--card)}
button:hover,select:hover{background:color-mix(in oklab,var(--ink) 10%,transparent)}
button:active{scale:.96}
:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
button[aria-pressed=true]{background:color-mix(in oklab,var(--ink) 14%,transparent)}
i.g{font:16px "Segoe Fluent Icons","Segoe MDL2 Assets"}
.line{width:1px;height:20px;margin:0 4px;background:color-mix(in oklab,var(--ink) 18%,transparent)}
.note{padding:0 10px;color:var(--soft)}
@media print{.bar{display:none}main.page{height:auto;overflow:visible}}`);
  root.adoptedStyleSheets=[sheet];
  const bar=el('div',{class:'bar',role:'toolbar','aria-label':reading?T.reader:T.read_aloud}),main=el('main',{class:reading?'page':''},article,bar);
  const look=()=>{
    const dark=P.theme==='dark'||P.theme==='auto'&&o.dark;
    main.classList.toggle('dark',dark);main.classList.toggle('sepia',P.theme==='sepia');
    main.style.setProperty('--size',P.size+'px');main.style.setProperty('--width',P.width+'px');
  };
  look();root.append(main);
  const round=(glyph,name,run)=>el('button',{type:'button',title:name,'aria-label':name,onclick:run},el('i',{class:'g','aria-hidden':'true'},glyph));
  const line=()=>el('span',{class:'line'});

  // Voice
  const voice=window.speechSynthesis;
  let pieces=[],at=-1,run=0;
  const spoken=()=>at>=0;
  const language=()=>(document.documentElement.lang||o.language).toLowerCase().split(/[-_]/)[0];
  const voices=()=>voice.getVoices().filter(v=>v.localService);
  const chosen=()=>{
    const all=voices(),fits=all.filter(v=>v.lang.toLowerCase().startsWith(language()));
    return all.find(v=>v.name===P.voice&&(!fits.length||fits.includes(v)))||fits[0]||all[0];
  };
  // Long texts are cut at the end of sentences, since some voices stop after a while.
  const cut=text=>text.match(/[^.!?。！？]+[.!?。！？]*\s*/g)?.reduce((v,s)=>{if(v.length&&(v.at(-1)+s).length<220)v[v.length-1]+=s;else v.push(s);return v},[])||[text];
  const say=i=>{
    const turn=++run;
    voice.cancel();
    pieces[at]?.node?.classList.remove('now');
    if(i<0||i>=pieces.length){at=-1;draw();if(!reading)close();return}
    at=i;
    const {node,text}=pieces[i],u=new SpeechSynthesisUtterance(text),v=chosen();
    if(v){u.voice=v;u.lang=v.lang}
    u.rate=P.rate;
    u.onend=()=>turn===run&&say(i+1);
    u.onerror=e=>{if(turn===run&&!/cancel|interrupt/.test(e.error)){at=-1;draw()}};
    node?.classList.add('now');
    if(node&&(i===0||pieces[i-1].node!==node))node.scrollIntoView({block:'center',behavior:matchMedia('(prefers-reduced-motion:reduce)').matches?'auto':'smooth'});
    voice.resume();voice.speak(u);draw();
  };
  const start=()=>{
    const blocks=reading?[...article.querySelectorAll('h1,h2,h3,h4,p:not(.facts),li,blockquote,figcaption,td')].filter(e=>!e.querySelector('p,li')):[];
    pieces=(reading?blocks.map(node=>[node,node.textContent.trim()]):[[null,selection]]).filter(x=>x[1]).flatMap(([node,text])=>cut(text).map(text=>({node,text})));
    // Starts from what is on screen.
    const top=reading?pieces.findIndex(p=>p.node.getBoundingClientRect().bottom>80):0;
    say(Math.max(0,top));
  };
  const rates=[.75,1,1.25,1.5,2];
  function draw(){
    const focused=root.activeElement?.title,view=[];
    if(reading&&!spoken())view.push(
      round('\uE8E7',T.text_smaller,()=>set('size',Math.max(14,P.size-2))),round('\uE8E8',T.text_bigger,()=>set('size',Math.min(36,P.size+2))),
      round('\uE8A0',T.narrower,()=>set('width',Math.max(480,P.width-120))),round('\uE740',T.wider,()=>set('width',Math.min(1200,P.width+120))),line(),
      ...[['auto','\uE793',T.auto],['light','\uE706',T.light],['sepia','\uE82D',T.sepia],['dark','\uE708',T.dark]].map(([id,g,name])=>{const b=round(g,name,()=>set('theme',id));b.setAttribute('aria-pressed',P.theme===id);return b}),line(),
      round('\uE767',T.read_aloud,start));
    if(spoken()){
      const all=voices(),v=chosen();
      view.push(round('\uE892',T.previous,()=>say(Math.max(0,at-1))),
        round(voice.paused?'\uE768':'\uE769',voice.paused?T.resume:T.pause,()=>{voice.paused?voice.resume():voice.pause();setTimeout(draw,60)}),
        round('\uE893',T.next,()=>say(at+1)),round('\uE71A',T.stop,()=>say(-1)),line(),
        el('select',{'aria-label':T.speed,title:T.speed,onchange:e=>{P.rate=+e.target.value;keep();say(at)}},rates.map(r=>el('option',{value:r,selected:r===P.rate},r.toLocaleString(o.language)+' \u00d7'))),
        el('select',{'aria-label':T.voice,title:T.voice,onchange:e=>{P.voice=e.target.value;keep();say(at)}},all.map(x=>el('option',{value:x.name,selected:x===v},x.name.replace(/^Microsoft /,'')))));
      if(v&&!v.lang.toLowerCase().startsWith(language()))view.push(el('span',{class:'note'},T.no_voice));
    }
    view.push(line(),round('\uE711',T.close,()=>close()));
    bar.replaceChildren(...view);
    if(focused)[...bar.children].find(b=>b.title===focused)?.focus();
  }
  function set(name,value){P[name]=value;look();keep();draw()}

  const keys=e=>{
    if(e.key!=='Escape')return;
    e.preventDefault();e.stopImmediatePropagation();
    if(reading&&spoken())say(-1);else close();
  };
  const overflow=document.documentElement.style.overflow;
  function close(){
    run++;voice?.cancel();removeEventListener('keydown',keys,true);host.remove();
    if(reading)document.documentElement.style.overflow=overflow;
    delete window[key];
  }
  Object.defineProperty(window,key,{value:{mode:o.mode,close},configurable:true,enumerable:false});
  addEventListener('keydown',keys,true);addEventListener('pagehide',()=>voice?.cancel(),{once:true});
  document.documentElement.append(host);
  if(reading){document.documentElement.style.overflow='hidden';main.tabIndex=-1;main.style.outline='none';main.focus()}
  draw();
  if(o.mode!=='reader'&&voice){if(voices().length)start();else{voice.addEventListener('voiceschanged',()=>spoken()||start(),{once:true})}}
  return 'open';
})
