/* Sites recognize a computer by small differences in how it draws, sounds and describes itself.
   This changes them a little, in the same way for a whole session on one site, and otherwise leaves pages alone. */
(seed=>{
  // A frame can keep its window from one page to the next.
  const done=Symbol.for('lys.window');
  if(self[done])return;
  Object.defineProperty(self,done,{value:true});
  let n=seed;
  for(const c of location.hostname)n=Math.imul(n^c.charCodeAt(0),0x01000193)>>>0;
  // The same numbers come back for the same place in a picture, so reading it twice gives the same answer.
  const noise=i=>{let x=(n^Math.imul(i+1,0x9e3779b1))>>>0;x=Math.imul(x^x>>>15,0x85ebca6b)>>>0;return(x^x>>>13)>>>0};
  const apply=Reflect.apply,fakes=new WeakMap,source=Function.prototype.toString;
  const replace=(o,name,make)=>{const f=o?.[name];if(typeof f!=='function')return;const g=new Proxy(f,{apply:make(f)});fakes.set(g,f);o[name]=g};
  const text=new Proxy(source,{apply:(f,me,a)=>apply(f,fakes.get(me)||me,a)});
  fakes.set(text,source);Function.prototype.toString=text;
  const value=(proto,name,v)=>{const d=proto&&Object.getOwnPropertyDescriptor(proto,name);if(d?.get){const get={[name](){return v}}[name];fakes.set(get,d.get);Object.defineProperty(proto,name,{...d,get})}};

  // Pictures: a few values change by one, which nobody can see.
  const blur=data=>{
    for(let i=0;i<data.length;i+=4){
      if(!data[i+3])continue;
      const r=noise(i>>2);
      if(r%11)continue;
      const c=i+(r>>8)%3,v=data[c];
      // Plain colors stay plain: sites use them to lay out their own drawings.
      if(v>0&&v<255)data[c]=v+(r>>12&1?1:-1);
    }
  };
  const read=CanvasRenderingContext2D.prototype.getImageData,draw=CanvasRenderingContext2D.prototype.drawImage;
  const copy=canvas=>{
    if(!canvas.width||!canvas.height||canvas.width*canvas.height>4e6)return canvas;
    try{
      const e=document.createElement('canvas');e.width=canvas.width;e.height=canvas.height;
      const y=e.getContext('2d');apply(draw,y,[canvas,0,0]);
      const d=apply(read,y,[0,0,e.width,e.height]);blur(d.data);y.putImageData(d,0,0);
      return e;
    }catch{return canvas}
  };
  replace(CanvasRenderingContext2D.prototype,'getImageData',f=>(_,me,a)=>{const d=apply(f,me,a);if(d.width*d.height<4e6)blur(d.data);return d});
  for(const name of ['toDataURL','toBlob'])replace(HTMLCanvasElement.prototype,name,f=>(_,me,a)=>apply(f,copy(me),a));

  // The graphics card gets the name of a very common one.
  for(const proto of [self.WebGLRenderingContext?.prototype,self.WebGL2RenderingContext?.prototype])if(proto)replace(proto,'getParameter',f=>(_,me,a)=>{
    if(a[0]===37445)return 'Google Inc. (Intel)';
    if(a[0]===37446)return 'ANGLE (Intel, Intel(R) UHD Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)';
    return apply(f,me,a);
  });

  // Sounds made to be measured: far too little to be heard.
  const touched=new WeakSet;
  replace(self.AudioBuffer?.prototype,'getChannelData',f=>(_,me,a)=>{
    const d=apply(f,me,a);
    if(!touched.has(d)&&d.length<200000){touched.add(d);for(let i=noise(1)%97;i<d.length;i+=97)if(d[i])d[i]+=(noise(i)%200-100)*1e-9}
    return d;
  });
  replace(self.AnalyserNode?.prototype,'getFloatFrequencyData',f=>(_,me,a)=>{apply(f,me,a);const d=a[0];for(let i=noise(2)%53;i<d?.length;i+=53)d[i]+=(noise(i)%200-100)*1e-4});

  // Most computers have about this.
  value(Navigator.prototype,'hardwareConcurrency',8);
  value(Navigator.prototype,'deviceMemory',8);
  value(self.NetworkInformation?.prototype,'rtt',50);
  value(self.NetworkInformation?.prototype,'downlink',10);
})
