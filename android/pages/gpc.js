
/* Asks the site not to sell or share data. */
try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true})}catch{}
