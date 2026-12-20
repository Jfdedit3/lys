// Covers the themes of the Chrome Web Store, which Lys cannot use. `inject.js` removes it when the store moves on.
(o=>{
  if(document.querySelector('lys-themes'))return;
  const el=(tag,props,...children)=>{const e=Object.assign(document.createElement(tag),props);e.append(...children);return e};
  const svg=(tag,props,...children)=>{
    const e=document.createElementNS('http://www.w3.org/2000/svg',tag);
    for(const [k,v] of Object.entries(props))e.setAttribute(k,v);
    e.append(...children);
    return e;
  };
  // The store does not allow markup in strings.
  const petals=[...o.logo.matchAll(/<path([^>]*)>/g)].map(([,a])=>svg('path',Object.fromEntries([...a.matchAll(/(\w+)="([^"]*)"/g)].map(m=>[m[1],m[2]]))));
  const host=el('lys-themes'),root=host.attachShadow({mode:'open'}),sheet=new CSSStyleSheet;
  sheet.replaceSync(`
:host{all:initial;position:fixed;z-index:2147483647;inset:0;color-scheme:${o.dark?'dark':'light'};--h:${+o.hue};--c:${o.intensity/100};
--base:light-dark(oklch(.985 calc(.008*var(--c)) var(--h)),oklch(.225 calc(.045*var(--c)) var(--h)));
--ink:light-dark(oklch(.25 calc(.05*var(--c)) var(--h)),oklch(.95 calc(.015*var(--c)) var(--h)));
--muted:light-dark(oklch(.47 calc(.055*var(--c)) var(--h)),oklch(.75 calc(.035*var(--c)) var(--h)));
--accent:light-dark(oklch(.56 calc(.2*min(1,5*var(--c))) var(--h)),oklch(.74 calc(.15*min(1,5*var(--c))) var(--h)))}
main{box-sizing:border-box;min-height:100%;padding:48px 24px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:24px;text-align:center;background:var(--base);color:var(--ink);font:15px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;user-select:none;cursor:default}
svg{width:84px;height:84px;fill:var(--accent)}
h1{margin:0;font-size:32px;line-height:1.2;font-weight:600;text-wrap:balance}
p{margin:0;max-width:52ch;color:var(--muted);text-wrap:pretty}
button{min-height:36px;padding:0 18px;border:0;border-radius:10px;background:var(--ink);color:var(--base);font:inherit;cursor:pointer;box-shadow:inset 0 -2px #0003;transition:background-color .16s,scale .12s}
button:hover{background:color-mix(in oklch,var(--ink) 88%,var(--base))}
button:active{scale:.97}
:focus-visible{outline:2px solid var(--ink);outline-offset:2px}`);
  root.adoptedStyleSheets=[sheet];
  const back=el('button',{type:'button',onclick:()=>location.assign('/category/extensions')},o.back);
  root.append(el('main',{lang:o.language},svg('svg',{viewBox:'0 0 512 512','aria-hidden':'true'},...petals),el('h1',{},o.title),el('p',{},o.text),back));
  document.documentElement.append(host);
  document.body.inert=true;
  document.documentElement.style.overflow='hidden';
  back.focus({focusVisible:false});
})
