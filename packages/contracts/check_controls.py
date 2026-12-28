"""Disposable lab only. Replace flags as one unit so a partial edit never opens payments."""
import json

def pause(store,*actions):
    path=store.with_name('pauses.json')
    flags={name:name in actions for name in ('checkout','enrollment','refunds','transfers')}
    tmp=path.with_suffix('.tmp')
    tmp.write_text(json.dumps(flags))
    tmp.replace(path)
