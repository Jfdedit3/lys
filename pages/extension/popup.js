/* Runs in the window of an extension, which takes the size of its content like in other browsers. */
(()=>{
  if(self!==top||location.pathname==='/lys-open.html')return;
  let last='';
  const measure=()=>{
    const root=document.documentElement,body=document.body;
    if(!body)return;
    const {width,height}=root.style;
    root.style.width='min-content';root.style.height='auto';
    const w=Math.ceil(Math.max(root.getBoundingClientRect().width,body.offsetWidth));
    root.style.width=w+'px';
    const tall=root.scrollHeight>innerHeight?root.scrollHeight:0;
    const h=Math.ceil(Math.max(root.getBoundingClientRect().height,body.offsetHeight,tall));
    root.style.width=width;root.style.height=height;
    const size=w+'x'+h;
    if(w>1&&h>1&&size!==last)chrome.webview.postMessage('size'+(last=size));
  };
  addEventListener('DOMContentLoaded',()=>{
    measure();
    const seen=new ResizeObserver(measure);
    seen.observe(document.documentElement);seen.observe(document.body);
    new MutationObserver(measure).observe(document.body,{childList:true,subtree:true,attributes:true});
  });
  addEventListener('load',measure);
  addEventListener('keydown',e=>{if(e.key==='Escape'&&!e.defaultPrevented)chrome.webview.postMessage('close')});
})();
