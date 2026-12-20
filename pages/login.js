(origin,user,password)=>{
  if(location.origin!==origin)return;
  const free=e=>e&&!e.value&&!e.disabled&&!e.readOnly&&e.getClientRects().length;
  const put=(e,v)=>{
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);
    for(const t of ['input','change'])e.dispatchEvent(new Event(t,{bubbles:true}));
  };
  const secret=[...document.querySelectorAll('input[type=password]')].find(e=>free(e)&&e.autocomplete!=='new-password');
  const names=[...(secret?.form||document).querySelectorAll('input')].filter(e=>/^(text|email|tel)$/.test(e.type));
  const name=names.find(e=>/username|email/.test(e.autocomplete))||(secret&&names.filter(e=>e.compareDocumentPosition(secret)&4).pop());
  if(name?.value&&name.value!==user)return;
  if(user&&free(name))put(name,user);
  if(secret)put(secret,password);
}
