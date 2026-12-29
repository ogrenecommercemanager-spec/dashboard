// Input belongs to the privileged registrar simulator, never a merchant session.
export type Renewal = {
  business:string; host:string; manager:string; due:number; expiry:number; renewal:number;
  synced:number|null; auto:boolean; transfer:string; debit:number|null; cutoff:number|null;
  tls:number; alerts:{key:string;assigned:string;acknowledged:boolean}[];
};
const money=(value:number)=> (value/100).toLocaleString('en-US',{style:'currency',currency:'USD'});
export function DomainQueue({rows,day}:{rows:Renewal[];day:number}) {
  const managed=rows.filter(r=>r.manager==='OEM');
  const gross=managed.reduce((n,r)=>n+r.renewal,0);
  const covered=managed.reduce((n,r)=>n+Math.min(2000,r.renewal),0);
  return <main style={{font:'15px/1.55 system-ui',color:'#173d31',maxWidth:980,margin:'40px auto'}}>
    <strong>OEM OPERATIONS &nbsp; / &nbsp; SIMULATION DAY {day}</strong>
    <h1>Domain renewals</h1>
    <p>Projected annual costs for {managed.length} managed registrations · USD</p>
    <div style={{display:'flex',gap:18,flexWrap:'wrap'}}>
      {([['Registrar total',gross],['OEM allowance used',covered],['Business contributions',gross-covered]] as const)
        .map(([label,value])=><div key={label} style={{padding:20,background:'#edf4ef',borderRadius:12,flex:1}}>
          {label}<br/><strong style={{fontSize:26}}>{money(value)}</strong></div>)}
    </div>
    <h2>Upcoming actions</h2>
    {rows.map(r=><article key={r.business+r.host} style={{borderTop:'1px solid #bdd1c6',paddingBlock:16}}>
      <div style={{display:'flex',justifyContent:'space-between',fontSize:19}}>
        <b>{r.host}</b><strong>{r.due ? 'Act by day '+r.due : 'Verify dates'}</strong>
      </div>
      <div>{r.manager} manages renewal · {money(r.renewal)} · {r.auto?'Auto-renew':'Manual review'} {r.transfer && '· Transfer '+r.transfer}</div>
      <div>Cutoff {r.cutoff ?? 'unknown'} · Debit {r.debit ?? 'unknown'} · Expires {r.expiry || 'unknown'} · TLS {r.tls || 'unverified'} · Last sync {r.synced ?? 'unknown'}</div>
      {r.alerts.length>0 && <p style={{color:'#81380e'}}>Assigned to {r.alerts[0].assigned} · {r.alerts.map(a=>a.key+(a.acknowledged?' (seen)':'')).join(' · ')}</p>}
    </article>)}
  </main>;
}
