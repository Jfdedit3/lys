/* Loaded when the button of an extension is pressed: shows its window, or tells its worker about the click. */
(async()=>{
  const [tab]=await chrome.tabs.query({active:true,currentWindow:true});
  const popup=await chrome.action.getPopup(tab?{tabId:tab.id}:{});
  if(popup)return location.replace(popup);
  const front=await chrome.runtime.sendMessage({lysClicked:tab}).catch(()=>'');
  chrome.webview.postMessage(front?'show'+front:'close');
})();
