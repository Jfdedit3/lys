/* Runs in every frame of every site while the setting is on. Nothing plays before the user has touched the page. */
(()=>{
  const media=self.HTMLMediaElement?.prototype;
  if(!media)return;
  /* navigator.userActivation is of no use here: the engine counts the scripts of Lys as clicks. */
  let touched=false;
  for(const name of ['pointerdown','keydown','touchend'])addEventListener(name,e=>{if(e.isTrusted)touched=true},true);
  const play=media.play;
  media.play=function(){return touched?play.apply(this,arguments):Promise.reject(new DOMException('play() needs a user gesture','NotAllowedError'))};
  // Covers the autoplay attribute, which does not go through play().
  const stop=e=>{if(!touched&&e.target instanceof HTMLMediaElement&&!e.target.srcObject)e.target.pause()};
  addEventListener('play',stop,true);addEventListener('playing',stop,true);
})();
