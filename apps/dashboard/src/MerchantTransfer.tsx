import {useState} from 'react';
import {sendMerchantTransfer} from './catalog.generated';

export function MerchantTransfer({business,token,onSent}:{business:string;token:string;onSent:()=>void}){
  const [amount,setAmount]=useState('');
  const [reason,setReason]=useState('');
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState(false);
  const [receipt,setReceipt]=useState('');
  async function submit(){
    const cents=Math.round(Number(amount)*100);
    if(busy || !reason.trim() || cents<1 || !Number.isSafeInteger(cents))return;
    const label=(cents/100).toLocaleString('en-US',{style:'currency',currency:'USD'});
    if(!window.confirm('Transfer '+label+' from OEM to business '+business+' in the sandbox?\n'+reason.trim()))return;
    const storage='oem-transfer-'+business;
    const request_id=sessionStorage.getItem(storage) || crypto.randomUUID();
    sessionStorage.setItem(storage,request_id);
    setBusy(true);setError(false);setReceipt('');
    try{
      const result=await sendMerchantTransfer(token,business,{cents,reason,request_id});
      sessionStorage.removeItem(storage);
      setReceipt(label+' transferred · '+result.reference);
      setAmount('');setReason('');onSent();
    }catch{setError(true)}
    finally{setBusy(false)}
  }
  return <section aria-label="Merchant transfer">
    <h2>Send money to merchant</h2>
    <p>Sandbox · OEM balance to the connected account for {business}. Buyer payments and invoices stay unchanged.</p>
    <form onSubmit={e=>{e.preventDefault();void submit()}}>
      <label>Transfer amount (USD)<input type="number" required min="0.01" max="999999.99" step="0.01" value={amount} disabled={busy} onChange={e=>setAmount(e.target.value)}/></label>
      <label>Internal reason<input required maxLength={240} value={reason} disabled={busy} onChange={e=>setReason(e.target.value)}/></label>
      <button disabled={busy || !reason.trim()}>Review transfer</button>
    </form>
    {error && <p role="alert">Transfer unconfirmed. Retry with the same amount and reason. Check the transfer record before starting another.</p>}
    {receipt && <p role="status">{receipt}</p>}
  </section>;
}
