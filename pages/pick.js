/* Lets the user point at the part of the page to hide. Answers with a selector, or with null when they give up. */
(o=>{
  if(document.querySelector('lys-pick'))return;
  const host=document.createElement('lys-pick'),root=host.attachShadow({mode:'closed'}),sheet=new CSSStyleSheet;
  sheet.replaceSync(`:host{all:initial;position:fixed;inset:0;z-index:2147483647;cursor:crosshair;user-select:none;outline:none;font:14px "Segoe UI Variable Text","Segoe UI",sans-serif}
#b{position:absolute;display:none;background:#a8688a55;box-shadow:0 0 0 2px #a8688a,0 0 0 4px #fff;border-radius:4px;pointer-events:none}
#t{position:absolute;top:24px;left:50%;translate:-50%;display:flex;gap:8px;align-items:center;padding:10px 18px;border-radius:12px;background:#1c1b22;color:#fff;cursor:default;max-width:90vw;box-sizing:border-box}
#t.down{top:auto;bottom:24px}
button{all:unset;padding:6px 12px;border-radius:8px;background:#34323c;cursor:pointer;white-space:nowrap}
button:hover{background:#45424f}button:focus-visible{outline:2px solid #fff}button.main{background:#f3edf1;color:#1c1b22}button.main:hover{background:#fff}button[hidden],span:empty{display:none}`);
  root.adoptedStyleSheets=[sheet];
  const part=(name,id)=>{const e=document.createElement(name);if(id)e.id=id;return e},box=part('div','b'),bar=part('div','t'),text=part('span');
  root.append(box,bar);host.tabIndex=-1;
  let under=null,chosen=null,inside=[];

  // Short, and only for this element: an id, classes, or its place among the others.
  const sure=s=>{try{return document.querySelectorAll(s).length===1}catch{return false}};
  const steady=n=>!/\d{3}|^[\w-]{24,}$|--|^(css|sc|jsx)-/.test(n);
  const name=e=>{
    const tag=CSS.escape(e.localName),id=e.id&&steady(e.id)&&'#'+CSS.escape(e.id);
    if(id&&sure(id))return id;
    const classes=[...e.classList].filter(steady).slice(0,3).map(c=>'.'+CSS.escape(c)).join('');
    return classes?tag+classes:tag;
  };
  const selector=e=>{
    let s=name(e);
    if(sure(s))return s;
    const at=x=>{const same=[...x.parentElement?.children||[]].filter(y=>y.localName===x.localName);return same.length>1?`${name(x)}:nth-of-type(${same.indexOf(x)+1})`:name(x)};
    s=at(e);
    for(let p=e.parentElement;p&&!sure(s)&&p!==document.documentElement;p=p.parentElement)s=at(p)+'>'+s;
    return s;
  };
  const frame=e=>{
    if(!e){box.style.display='none';return}
    const r=e.getBoundingClientRect();
    Object.assign(box.style,{display:'block',left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'});
  };
  const at=(x,y)=>{host.style.pointerEvents='none';const e=document.elementFromPoint(x,y);host.style.pointerEvents='';return e&&e!==document.documentElement&&e!==document.body?e:null};
  const end=answer=>{
    host.remove();removeEventListener('keydown',keys,true);removeEventListener('scroll',follow,true);
    window.chrome.webview.postMessage('nav-hide'+JSON.stringify(answer));
  };
  const follow=()=>frame(chosen||under);
  const button=(label,act,main)=>{const b=part('button');b.textContent=label;b.onclick=e=>{e.stopPropagation();act()};if(main)b.className='main';return b};
  const larger=()=>{const p=chosen?.parentElement;if(p&&p!==document.body&&p!==document.documentElement){inside.push(chosen);choose(p)}};
  const smaller=()=>{const e=inside.pop();if(e)choose(e)};
  const hide=button(o.hide,()=>chosen&&end(selector(chosen)),true),more=button(o.larger,larger),less=button(o.smaller,smaller);
  const choose=e=>{chosen=e;frame(e);text.textContent=e?'':o.text;for(const b of [hide,more,less])b.hidden=!e;less.hidden||=!inside.length;bar.classList.toggle('down',!!e&&e.getBoundingClientRect().top<90)};
  bar.append(text,hide,more,less,button(o.cancel,()=>end(null)));
  const keys=e=>{
    const act={Escape:()=>chosen?(inside=[],choose(null)):end(null),Enter:()=>chosen&&root.activeElement?.localName!=='button'?end(selector(chosen)):0,ArrowUp:larger,ArrowDown:smaller}[e.key];
    if(act){if(e.key!=='Enter'||root.activeElement?.localName!=='button')e.preventDefault();e.stopImmediatePropagation();if(e.key!=='Enter'||root.activeElement?.localName!=='button')act()}
  };
  host.onpointermove=e=>{if(chosen||e.composedPath().includes(bar))return;under=at(e.clientX,e.clientY);frame(under)};
  host.onclick=e=>{if(e.composedPath().includes(bar))return;inside=[];choose(at(e.clientX,e.clientY))};
  host.oncontextmenu=e=>{e.preventDefault();end(null)};
  addEventListener('keydown',keys,true);addEventListener('scroll',follow,true);
  host.onwheel=e=>scrollBy(0,e.deltaY);
  document.documentElement.append(host);choose(null);host.focus();
})
