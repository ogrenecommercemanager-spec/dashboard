import {useState} from 'react';
import {monthlyStatement,type MonthlyStatementResult} from './catalog.generated';

function usd(value:string){
  if(!value)return 'Awaiting costs';
  const digits=value.replace(/^-/,'').padStart(3,'0');
  return (value.startsWith('-')?'−':'')+'$'+BigInt(digits.slice(0,-2)).toLocaleString('en-US')+'.'+digits.slice(-2);
}

export function Statement({business,token}:{business:string;token:string}){
  const [period,setPeriod]=useState(new Date().toISOString().slice(0,7));
  const [report,setReport]=useState<MonthlyStatementResult>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState(false);
  async function load(){
    setBusy(true);
    setReport(undefined);
    setError(false);
    const [year,month]=period.split('-').map(Number);
    try{setReport(await monthlyStatement(token,business,{year,month}))}
    catch{setError(true)}
    finally{setBusy(false)}
  }
  function row(label:string,value:string){
    return <div className="offer-line"><dt>{label}</dt><dd>{usd(value)}</dd></div>;
  }
  return <section aria-label="Monthly statement" className="statement">
    <h2>Monthly statement</h2>
    <p>USD · Activity recorded during the selected UTC month</p>
    <form onSubmit={e=>{e.preventDefault();void load()}}>
      <label>Statement month<input type="month" required min="2000-01" max="9998-12" disabled={busy}
        value={period} onChange={e=>{setPeriod(e.target.value);setReport(undefined)}}/></label>
      <button disabled={busy}>{busy?'Loading…':'View statement'}</button>
    </form>
    {error && <p role="alert">Couldn’t load this statement. Check your access and try again.</p>}
    {report && <>
      {report.needs_review && <p className="sandbox-note">Provisional amounts. Check external refunds and pending fee credits before closing this month.</p>}
      <dl>
        {row('Buyer payments',report.sales)}
        {row('Buyer refunds',report.refunds)}
        {row('Lost disputes',report.losses)}
        {row('OEM application fees',report.fees)}
        {row('Fee credits to merchant',report.credits)}
        {row('OEM subscription payments',report.subscriptions)}
        {row('Direct transfers from OEM',report.transfers)}
        {row('Merchant costs',report.merchant_cost)}
        {row('Merchant proceeds after fees and costs',report.proceeds)}
        {report.side==='operator' && <>
          {row('OEM costs',report.oem_cost)}
          {row('OEM earnings after costs',report.earnings)}
        </>}
      </dl>
      <small>Proceeds include subscription deductions. Bank payouts may settle in a different month.</small>
    </>}
  </section>;
}
