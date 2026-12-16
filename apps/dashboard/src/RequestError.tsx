import { useState } from 'react';

export function requestRef(reason: unknown) {
  const id = (reason as { request_id?: string } | null)?.request_id;
  return id ? ' Request ID ' + id : '';
}

export function RequestError({ text }: { text: string }) {
  const [copied, setCopied] = useState('');
  const match = / Request ID ([0-9a-f-]{36})$/i.exec(text);
  const id = match?.[1];
  return (
    <>
      <p role="alert">{match ? text.slice(0, match.index) : text}</p>
      {id && (
        <div className="request-ref">
          <small>Request ID </small>
          <code>{id}</code>{' '}
          <button
            type="button"
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(id);
                setCopied(id);
              } catch {
                setCopied('manual');
              }
            }}
          >
            {copied === id
              ? 'Copied'
              : copied === 'manual'
                ? 'Select the ID to copy'
                : 'Copy request ID'}
          </button>
        </div>
      )}
    </>
  );
}
