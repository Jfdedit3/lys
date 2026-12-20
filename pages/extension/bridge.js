/* Added by Lys to the pages and to the worker of an extension. In the engine every tab is a window of its own,
   so the usual ways to find the current tab need an answer from Lys. */
(()=>{
  const {tabs,runtime,action,extension}=globalThis.chrome||{};
  if(!tabs||!runtime||globalThis.lysBridge)return;
  globalThis.lysBridge=true;
  const find=tabs.query.bind(tabs),own=runtime.getURL('');
  // Set by Lys in the window of an extension: the tab that was on screen when it opened.
  const shown=globalThis.lysTab;
  // Extensions ask which of their pages is the window of their button, often to choose its width.
  if(shown&&extension?.getViews){
    const views=extension.getViews.bind(extension);
    extension.getViews=(filter={})=>{
      const others=views(filter).filter(v=>v!==self);
      return !filter.type||filter.type==='popup'?[self,...others]:others;
    };
  }
  const current=async()=>{
    if(shown){
      // The pages of Lys are not tabs of the engine. They look like an empty tab.
      if(!shown.window)return {id:-1,index:0,windowId:-1,active:true,highlighted:true,pinned:false,incognito:false,url:'chrome://newtab/',title:shown.title};
      const [tab]=await find({windowId:shown.window});
      // Pressing the button of an extension lets it know the address of the tab.
      return tab&&{...tab,url:tab.url||shown.url,title:tab.title||shown.title};
    }
    const open=(await find({active:true})).filter(t=>!t.url?.startsWith(own));
    return open.sort((a,b)=>b.lastAccessed-a.lastAccessed)[0];
  };
  const query=async(filter={})=>{
    const {currentWindow,lastFocusedWindow,highlighted,active,...rest}=filter;
    if(!currentWindow&&!lastFocusedWindow&&!(active&&!rest.windowId))return find(filter);
    const front=active||highlighted?await current():null,all=await find(rest);
    if(!active&&!highlighted)return all;
    return front&&(!Object.keys(rest).length||all.some(t=>t.id===front.id))?[front]:[];
  };
  tabs.query=(filter,done)=>{
    const found=query(filter||{});
    if(typeof done!=='function')return found;
    found.then(done,()=>done([]));
  };
  // The engine cannot bring a tab of Lys to the front, so Lys gets its address.
  const update=tabs.update.bind(tabs);
  let front='';
  tabs.update=(...given)=>{
    const changes=given.find(x=>x&&typeof x==='object');
    if(changes?.active&&typeof given[0]==='number')tabs.get(given[0]).then(({url})=>{
      front=url||'';
      if(shown&&front)chrome.webview.postMessage('show'+front);
    },()=>{});
    return update(...given);
  };
  // Sent by `lys-open.html` when the extension has no window to show.
  if(!globalThis.document)runtime.onMessage.addListener((message,sender,answer)=>{
    if(!message?.lysClicked||sender.url!==own+'lys-open.html')return;
    front='';
    action?.onClicked.dispatch(message.lysClicked);
    setTimeout(()=>answer(front),600);
    return true;
  });
})();
