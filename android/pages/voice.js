/* A web view has no voices of its own. Those of the phone get what the reading mode expects from a browser. */
if(!window.speechSynthesis){
  const port=window.chrome?.webview,heard=new EventTarget;
  let voices=[],now=null,number=0,rest=null;
  class Utterance{constructor(text){this.text=text;this.rate=1}}
  const speak=u=>{now=u;u.number=++number;port?.postMessage('lys-say'+JSON.stringify({number,text:u.text,voice:u.voice?.name||'',rate:u.rate}))};
  const voice={
    paused:false,
    getVoices:()=>voices,
    speak,
    cancel(){rest=null;if(now){now=null;port?.postMessage('lys-quiet')}},
    pause(){voice.paused=true;rest=now;now=null;port?.postMessage('lys-quiet')},
    resume(){voice.paused=false;if(rest){const u=rest;rest=null;speak(u)}},
    addEventListener:(name,f,o)=>heard.addEventListener(name,f,o),
  };
  port?.addEventListener('message',e=>{
    if(typeof e.data!=='string')return;
    if(e.data.startsWith('lys-voices')){voices=JSON.parse(e.data.slice(10));heard.dispatchEvent(new Event('voiceschanged'))}
    else if(e.data.startsWith('lys-said')&&now?.number===+e.data.slice(8)){const u=now;now=null;u.onend?.()}
  });
  Object.defineProperty(window,'speechSynthesis',{value:voice,configurable:true});
  Object.defineProperty(window,'SpeechSynthesisUtterance',{value:Utterance,configurable:true});
  port?.postMessage('lys-voices');
}
