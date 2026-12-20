/* Runs in a website when the user asks for its translation. The texts go to the engine of Lys and come back here.
   Elements stay the ones of the site, so that its links and buttons keep working. */
(o=>{
  const key='__lysTranslation',open=window[key];
  if(o.receive){open?.receive(o.receive);return}
  if(o.stop){open?.stop();return 'ok'}

  /* Language of the page. Sites often announce the wrong one, so the words count first. */
  const scripts=[['ja',/[\u3040-\u30ff]/g],['ko',/[\uac00-\ud7af]/g],['zh',/[\u4e00-\u9fff]/g],['ru',/[\u0400-\u04ff]/g],['ar',/[\u0600-\u06ff]/g],['he',/[\u0590-\u05ff]/g],['el',/[\u0370-\u03ff]/g],['hi',/[\u0900-\u097f]/g],['th',/[\u0e00-\u0e7f]/g],['bn',/[\u0980-\u09ff]/g],['ta',/[\u0b80-\u0bff]/g]];
  const words={
    en:'the and of to is in that for it with you this are was not have from your be on',
    fr:'le la les des et est une dans que pour pas vous sur avec qui du au nous ce sont',
    de:'der die und das ist nicht mit ein eine den von zu auf für sich dem auch wir werden im',
    es:'el los las que una por con para está del se como más pero su es al muy lo y',
    it:'il che di per una non con sono gli della è del più le nel anche alla si questo ha',
    pt:'que não uma para com os mais por dos das como você são é da foi ao seu na em',
    nl:'de het een van en is dat niet op te zijn voor met er aan ook wordt bij naar deze',
    pl:'się nie na jest że do to jak po czy dla od oraz przez tylko był są tym ale przy',
    sv:'och att det som en är på för av med den till inte har ett om kan från men vi',
    da:'og at det er en til på for af med den ikke der har som de kan fra vi et',
    nb:'og det er på for av med til ikke som har den en å om jeg fra kan men vi',
    fi:'ja on ei että se oli hän mutta kun ovat myös joka tai niin kuin voi olla sen ole tämä',
    cs:'a se na je že v s z do to jako by pro ale jsou byl které nebo tak není',
    sk:'a sa na je že v s z do to ako by pre ale sú bol ktoré alebo tak nie',
    hu:'a az és hogy nem is egy meg ez de ha van volt vagy csak már még mint lehet azt',
    ro:'și în de la nu pe cu care este din o mai un pentru să ce au sunt fi sau',
    tr:'ve bir bu için ile da de çok olarak daha gibi olan ne değil var kadar sonra en ama o',
    id:'yang dan di untuk dengan ini dari pada tidak dalam itu akan adalah ke ada atau juga bisa oleh kami',
    vi:'và của là có không được cho một trong với người các để này những khi đã từ như về',
    ca:'que els les per una amb no és del més com però ha al seva aquest són dels es i',
    hr:'i u je da se na za su od koji a ne s što biti kao bi to iz ili',
  };
  const language=()=>{
    const said=(document.documentElement.lang||document.querySelector('meta[http-equiv=content-language i]')?.content||'').trim();
    const text=(document.body?.innerText||'').slice(0,20000),letters=text.match(/\p{L}/gu)?.length||0;
    if(letters<20)return said;
    for(const [code,shape] of scripts)if((text.match(shape)?.length||0)>letters*(code==='ja'?.1:.4)){
      // Other languages use the same letters, such as Ukrainian or Persian.
      const near={zh:/^zh/,ru:/^(uk|bg|sr|be|mk|kk)/,ar:/^(fa|ur)/,hi:/^(mr|ne)/}[code];
      if(near?.test(said))return said;
      return code==='ru'&&/[іїєґ]/i.test(text)?'uk':code;
    }
    const counts={},all=text.toLowerCase().match(/\p{L}+/gu)||[];
    for(const w of all)counts[w]=(counts[w]||0)+1;
    const points=Object.entries(words).map(([c,l])=>[c,l.split(' ').reduce((n,w)=>n+(counts[w]||0),0)/all.length]).sort((a,b)=>b[1]-a[1]);
    const said2=said.toLowerCase().split('-')[0],own=points.find(p=>p[0]===said2);
    if(points[0][1]<.08)return said;
    // Close languages share many words: the one of the page wins when it is nearly as good.
    return own&&own[1]>points[0][1]*.75?said:points[0][0];
  };
  if(o.detect)return language();
  open?.stop();

  const send=x=>window.chrome.webview.postMessage('nav-translate'+JSON.stringify(x));
  const skipped=/^(script|style|noscript|textarea|code|pre|kbd|samp|svg|math|canvas|iframe|object|embed|select|template|video|audio|input|img|picture|br|hr|wbr)$/i;
  const isFixed=e=>skipped.test(e.localName)||e.translate===false||e.classList.contains('notranslate')||e.isContentEditable;
  const letters=/\p{L}{2}|[\u3040-\u30ff\u4e00-\u9fff\uac00-\ud7af]/u;
  const flat=new WeakMap;
  const isInline=e=>{
    let v=flat.get(e);
    if(v===undefined){
      v=/^(br|wbr|img)$/.test(e.localName)||/^(inline|inline-block|contents|ruby.*)$/.test(getComputedStyle(e).display)&&!e.shadowRoot&&[...e.children].every(isInline);
      flat.set(e,v);
    }
    return v;
  };

  /* A unit is a sentence or a paragraph: a run of texts and inline elements with the same parent. */
  const waiting=new Map,jobs=new Map,applied=[],ours=new WeakMap,known=new Map,visits=new WeakMap;
  let queue=[],number=0,timer=0,stopped=false;
  const walk=parent=>{
    if(isFixed(parent))return;
    if(parent.shadowRoot)enter(parent.shadowRoot);
    walkInside(parent);
  };
  const walkInside=parent=>{
    let run=[];
    const end=()=>{
      const v=run;run=[];
      if(!v.some(n=>n.nodeType===3&&letters.test(n.data))){for(const n of v)if(n.nodeType===1)walk(n);return}
      while(v[0].nodeType===8||v[0].nodeType===3&&!v[0].data.trim())v.shift();
      add({parent,nodes:v});
    };
    for(const n of [...parent.childNodes]){
      if(n.nodeType===3||n.nodeType===8||n.nodeType===1&&isInline(n))run.push(n);
      else{end();if(n.nodeType===1)walk(n)}
    }
    end();
  };
  const textsOf=n=>n.nodeType===3?[n]:n.nodeType!==1||isFixed(n)?[]:[...n.childNodes].flatMap(textsOf);
  const add=u=>{
    u.texts=u.nodes.flatMap(textsOf);
    if(u.texts.every(t=>!t.data.trim()||ours.get(t)===t.data))return;
    // A site that writes its own text again and again keeps it.
    const n=(visits.get(u.parent)||0)+1;visits.set(u.parent,n);if(n>25)return;
    let box=u.parent instanceof ShadowRoot?u.parent.host:u.parent;
    while(box.parentElement&&getComputedStyle(box).display==='contents')box=box.parentElement;
    if(!waiting.has(box)){waiting.set(box,[]);seen.observe(box)}
    waiting.get(box).push(u);
  };
  /* What the user is about to read goes first, the rest when it comes near the screen. */
  const seen=new IntersectionObserver(v=>{
    for(const x of v)if(x.isIntersecting){seen.unobserve(x.target);queue.push(...waiting.get(x.target)||[]);waiting.delete(x.target)}
    if(queue.length&&!timer)timer=setTimeout(flush,30);
  },{rootMargin:'900px'});

  const escape=s=>s.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
  const write=(u,n)=>{
    if(n.nodeType===3)return escape(n.data.replace(/\s+/g,' '));
    if(n.nodeType!==1)return '';
    const i=u.elements.push(n)-1;
    if(isFixed(n)||!letters.test(n.textContent))return `<img i="${i}">`;
    return `<b i="${i}">${[...n.childNodes].map(c=>write(u,c)).join('')}</b>`;
  };
  const isWhole=u=>u.nodes.every(n=>n.parentNode===u.parent)&&u.texts.every((t,i)=>t.data===u.before[i]);
  const flush=()=>{
    timer=0;
    const units=queue;queue=[];
    const ask=[];
    for(const u of units){
      u.elements=[];u.before=u.texts.map(t=>t.data);
      if(!u.nodes.every(n=>n.parentNode===u.parent))continue;
      u.html=u.nodes.map(n=>write(u,n)).join('').trim();
      if(u.html.length>20000)continue;
      const v=known.get(u.html);
      if(v!=null)apply(u,v);else ask.push(u);
    }
    for(let i=0,size=0,part=[];i<ask.length;i++){
      part.push(ask[i]);size+=ask[i].html.length;
      if(part.length===12||size>1500||i===ask.length-1){jobs.set(++number,part);send({job:number,texts:part.map(u=>u.html)});part=[];size=0}
    }
  };

  const names={amp:'&',lt:'<',gt:'>',quot:'"',apos:"'",nbsp:'\u00a0'};
  const plain=s=>s.replace(/&(#x?[\da-f]+|\w+);/gi,(m,n)=>n[0]==='#'?String.fromCodePoint(n[1].toLowerCase()==='x'?parseInt(n.slice(2),16):+n.slice(1)):names[n]??m);
  /* The answer only has the tags written above, so it needs no parser of HTML, which some sites forbid. */
  const parse=html=>{
    const root={inside:[]},stack=[root];
    for(const m of html.matchAll(/<(\/?)(b|img)\b(?:[^>]*?\bi="?(\d+)"?)?[^>]*>|([^<]+)|</g)){
      const top=stack.at(-1);
      if(m[4]!=null)top.inside.push(plain(m[4]));
      else if(m[1]){if(stack.length>1)stack.pop()}
      else if(m[2]){const x={i:+m[3],inside:[]};top.inside.push(x);if(m[2]==='b')stack.push(x)}
    }
    return root.inside;
  };
  const place=(parent,nodes,at)=>{for(const n of nodes){if(n===at)at=at.nextSibling;else parent.insertBefore(n,at)}};
  const apply=(u,html)=>{
    if(stopped||!isWhole(u)){if(!stopped&&u.parent.isConnected!==false)again(u.parent);return}
    watch(false);
    const used=new Set,undo={texts:u.texts.map((t,i)=>[t,u.before[i]]),lists:[],added:[]};
    const build=(parent,nodes,inside)=>{
      undo.lists.push([parent,nodes]);
      const texts=nodes.filter(n=>n.nodeType===3),wanted=[],first=nodes[0]??null,last=nodes.at(-1)?.nextSibling??null;
      for(const x of inside){
        if(typeof x==='string'){
          let t=texts.shift();
          if(!t){t=document.createTextNode('');undo.added.push(t)}
          if(t.data!==x)t.data=x;
          ours.set(t,x);wanted.push(t);
          continue;
        }
        let e=u.elements[x.i];
        if(!e)continue;
        const isNew=!used.has(e);
        // The engine sometimes repeats a picture or a note.
        if(!isNew&&!x.inside.length)continue;
        if(!isNew){e=e.cloneNode(false);e.removeAttribute('id');undo.added.push(e)}
        used.add(e);wanted.push(e);
        if(!isFixed(e)&&(x.inside.length||isNew&&letters.test(e.textContent)))build(e,isNew?[...e.childNodes]:[],x.inside);
      }
      for(const t of texts){t.data='';ours.set(t,'');wanted.push(t)}
      // What the translation lost stays in its place, after the rest.
      for(const n of nodes)if(n.nodeType!==3&&!wanted.includes(n)&&!(n.nodeType===1&&u.elements.includes(n)&&used.has(n)))wanted.push(n);
      place(parent,wanted,nodes.length?first:last);
    };
    try{
      const start=/^\s/.test(u.before[0]||'')?' ':'',end=/\s$/.test(u.before.at(-1)||'')?' ':'';
      // The engine moves the space that follows a note such as [1] in front of it.
      html=html.replace(/ ((?:<img i="\d+">)+)(?=[^\s<]|<b)/g,(m,run)=>{
        const at=u.html.indexOf(run);
        return at>0&&/\S/.test(u.html[at-1])&&u.html[at+run.length]===' '?run+' ':m;
      });
      const inside=parse(html);
      if(start)inside.unshift(start);if(end)inside.push(end);
      // Neighbouring texts share a node.
      for(let i=inside.length;--i>0;)if(typeof inside[i]==='string'&&typeof inside[i-1]==='string')inside.splice(i-1,2,inside[i-1]+inside[i]);
      build(u.parent,u.nodes,inside);
    }finally{applied.push(undo);watch(true)}
  };

  /* Sites add texts all the time: comments, results, the next article. */
  const dirty=new Set;let pause=0;
  const again=p=>{dirty.add(p);pause||=setTimeout(()=>{
    pause=0;const v=[...dirty];dirty.clear();
    for(const p of v){
      if(p.isConnected===false||v.some(x=>x!==p&&x.contains(p)))continue;
      for(let e=p;e;e=e.parentElement)flat.delete(e);
      // An inline element belongs to the sentence around it.
      let top=p;while(top.nodeType===1&&top.parentElement&&top!==document.body&&isInline(top))top=top.parentElement;
      if(top.nodeType===1&&top.closest?.('.notranslate,[translate=no]'))continue;
      top.nodeType===1?walk(top):walkInside(top);
    }
  },250)};
  const changed=v=>{for(const r of v){
    if(r.type==='characterData'){if(ours.get(r.target)!==r.target.data&&r.target.parentNode)again(r.target.parentNode)}
    else if([...r.addedNodes].some(n=>n.nodeType===1||n.nodeType===3&&ours.get(n)!==n.data))again(r.target);
  }};
  const observer=new MutationObserver(changed),roots=new Set;
  const watch=on=>{if(on)observer.takeRecords();else changed(observer.takeRecords())};
  const enter=root=>{if(roots.has(root))return;roots.add(root);observer.observe(root,{childList:true,characterData:true,subtree:true});if(root!==document.body)walkInside(root)};

  /* Short texts that are not in the page itself. */
  const extras=new Map,title=document.title;
  const labels=()=>{
    const v=[];
    if(letters.test(title))v.push([title,x=>document.title=x,()=>document.title=title]);
    for(const e of document.querySelectorAll('input[placeholder],textarea[placeholder]')){const p=e.placeholder;if(letters.test(p))v.push([p,x=>e.placeholder=x,()=>e.placeholder=p])}
    for(let i=0;i<v.length;i+=12){const part=v.slice(i,i+12);extras.set(++number,part);send({job:number,texts:part.map(x=>escape(x[0]))})}
  };
  const undoLabels=[];

  window[key]={
    receive({job,texts}){
      const part=extras.get(job);
      if(part){extras.delete(job);part.forEach((x,i)=>{if(texts?.[i]){undoLabels.push(x[2]);x[1](plain(texts[i]))}});return}
      const units=jobs.get(job);jobs.delete(job);
      units?.forEach((u,i)=>{const v=texts?.[i];if(v){known.set(u.html,v);apply(u,v)}});
    },
    stop(){
      stopped=true;delete window[key];
      clearTimeout(timer);clearTimeout(pause);observer.disconnect();seen.disconnect();
      for(const u of applied.reverse()){
        for(const [t,x] of u.texts)if(ours.get(t)===t.data)t.data=x;
        for(const [parent,nodes] of u.lists){
          const v=nodes.filter(n=>n.parentNode);
          if(parent.isConnected&&v.length)place(parent,v,[...parent.childNodes].find(n=>v.includes(n)||u.added.includes(n))??null);
        }
        u.added.forEach(n=>n.remove());
      }
      undoLabels.forEach(f=>f());
    },
  };
  enter(document.body);walk(document.body);labels();
  return 'ok';
})
