/* The engine does not tell the name that a page gives to a file that it has made. */
{
  const port=window.chrome?.webview,click=HTMLElement.prototype.click;
  const tell=a=>{if(a?.download&&/^blob:/.test(a.href))port?.postMessage('lys-name'+JSON.stringify([a.href,a.download]))};
  HTMLElement.prototype.click=function(){if(!this.isConnected)tell(this);return click.call(this)};
  addEventListener('click',e=>tell(e.target.closest?.('a')),true);
}
