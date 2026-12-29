import {Launch} from './Launch';
import {useEffect, useState, type FormEvent} from 'react';
import {provisionStorefront, latestDraft, reviewDraft, type CatalogDraft, type DraftCommand} from './catalog.generated';
import type {User} from 'firebase/auth';

export function DraftReview({user,business,step}:{user:User;business:string;step:string}) {
  const [draft,setDraft]=useState<CatalogDraft>();
  const [busy,setBusy]=useState(true);
  const [error,setError]=useState('');
  const [preview,setPreview]=useState<{status:string;access?:string}>();
  async function provision(){
    setPreview({status:'pending'});setBusy(true);
    try{setPreview(await provisionStorefront(await user.getIdToken(), business));}
    catch{setPreview({status:'failed'});}
    finally{setBusy(false);}
  }
  const [id,setId]=useState(()=>crypto.randomUUID());
  useEffect(()=>{
    let current=true;
    user.getIdToken().then(token=>latestDraft(token,business))
      .then(d=>{if(current)setDraft(d);})
      .catch(e=>{if(current && e.code!=='NOT_FOUND')setError('Could not load drafts. Reload to retry.');})
      .finally(()=>{if(current)setBusy(false);});
    return ()=>{current=false;};
  },[business,user]);
  async function submit(event:FormEvent<HTMLFormElement>){
    event.preventDefault();
    const data=new FormData(event.currentTarget);
    const action=((event.nativeEvent as SubmitEvent).submitter as HTMLButtonElement).value;
    const input:DraftCommand={action,id:draft?.status==='draft'?draft.id:id,brief:String(data.get('brief')??''),
      name:String(data.get('name')??''),description:String(data.get('description')??''),
      price:Number(data.get('price')),stock:Number(data.get('stock')),image:'',mime:''};
    setBusy(true);setError('');
    try{
      if(action==='generate'||action==='manual'){
        const file=data.get('photo') as File;
        if(file.size>262144 || file.type!=='image/png')throw {code:'INVALID_INPUT'};
        input.mime=file.type;
        input.image=await new Promise<string>((resolve,reject)=>{
          const reader=new FileReader();
          reader.onload=()=>resolve(String(reader.result).split(',')[1]);
          reader.onerror=reject;
          reader.readAsDataURL(file);
        });
      }
      setDraft(await reviewDraft(await user.getIdToken(),business,input));
      setId(crypto.randomUUID());
    }catch(e){
      const code=(e as {code?:string}).code;
      setError(code==='RATE_LIMITED'?'Generation limit reached. Write the listing manually.':
        code==='INVALID_INPUT'?'Check listing details and use the approved local candle PNG.':'Could not confirm the draft. Retry or reload.');
    }finally{setBusy(false);}
  }
  return <section><h3>First product</h3>
    {error && <p role="alert">{error}</p>}
    {draft && <p>{2-draft.used} of 2 store suggestions left. Account limits also apply.</p>}
    {draft?.status==='published'?<><h4>{draft.approved_name}</h4><p>{draft.description}</p>
      <p>Published to the local listing. Checkout is off.</p>
      <button disabled={busy} onClick={provision}>{preview?'Refresh private preview':'Create private preview'}</button>
      {preview && <p role="status">Preview {preview.status}</p>}
      {preview?.access && <a href={preview.access} target="_blank" rel="noreferrer">Open private preview</a>}
      {(preview?.status==='ready'||step==='launch'||step==='pilot'||step==='rehearsed') && <Launch units={draft.used} user={user} business={business}/>}
    </>:
    draft?.status==='draft'?<form onSubmit={submit}>
      <p>{draft.generator==='manual'?'Manual entry':'Mock suggestion · review before publishing'}</p>
      <label>Product name<input name="name" required defaultValue={draft.generator==='manual'?'':'Glass candle'}/></label>
      <label>Description<input name="description" required defaultValue={draft.suggestion}/></label>
      <label>Price in USD cents<input type="number" name="price" required min="1"/></label>
      <label>Stock<input type="number" name="stock" required min="0"/></label>
      <button disabled={busy} value="publish">Approve and publish</button>
      <button disabled={busy} formNoValidate value="reject">Reject draft</button>
    </form>:<form onSubmit={submit}>
      <p>Local test only. Choose api/local/candle.png. Other images are blocked.</p>
      <label>Product photo<input type="file" accept="image/png" name="photo" required/></label>
      <label>Product notes<input name="brief" maxLength={500}/></label>
      <button disabled={busy || draft?.used===2} value="generate">Generate draft</button>
      <button disabled={busy} value="manual">Write manually</button>
    </form>}
  </section>;
}
