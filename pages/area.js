/* Lets the user draw the part of the page to capture. Answers with a rectangle of the window, in CSS pixels. */
(o=>{
  if(document.querySelector('lys-area'))return;
  const host=document.createElement('lys-area'),root=host.attachShadow({mode:'closed'}),sheet=new CSSStyleSheet;
  sheet.replaceSync(`:host{all:initial;position:fixed;inset:0;z-index:2147483647;cursor:crosshair;user-select:none;outline:none}
#v{position:absolute;inset:0;background:#0007}#b{position:absolute;display:none;box-shadow:0 0 0 100vmax #0007,0 0 0 2px #fff;border-radius:2px}
#t{position:absolute;top:24px;left:50%;translate:-50%;padding:10px 18px;border-radius:12px;background:#1c1b22;color:#fff;font:14px "Segoe UI Variable Text","Segoe UI",sans-serif}`);
  root.adoptedStyleSheets=[sheet];
  const part=id=>{const e=document.createElement('div');e.id=id;root.append(e);return e},veil=part('v'),box=part('b'),text=part('t');
  text.textContent=o.text;host.tabIndex=-1;
  let from=null,area=null;
  const end=area=>{
    host.remove();removeEventListener('keydown',keys,true);
    // The capture must not show this veil.
    if(area)requestAnimationFrame(()=>requestAnimationFrame(()=>window.chrome.webview.postMessage('nav-area'+JSON.stringify(area))));
  };
  const keys=e=>{if(e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();end()}};
  host.onpointerdown=e=>{if(e.button)return end();host.setPointerCapture(e.pointerId);from=[e.clientX,e.clientY];veil.style.display=text.style.display='none'};
  host.onpointermove=e=>{
    if(!from)return;
    const x=Math.max(0,Math.min(from[0],e.clientX)),y=Math.max(0,Math.min(from[1],e.clientY));
    area=[x,y,Math.min(innerWidth,Math.max(from[0],e.clientX))-x,Math.min(innerHeight,Math.max(from[1],e.clientY))-y];
    Object.assign(box.style,{display:'block',left:x+'px',top:y+'px',width:area[2]+'px',height:area[3]+'px'});
  };
  host.onpointerup=()=>from&&end(area&&area[2]>4&&area[3]>4?area:null);
  host.oncontextmenu=e=>{e.preventDefault();end()};
  addEventListener('keydown',keys,true);
  document.documentElement.append(host);host.focus();
})
