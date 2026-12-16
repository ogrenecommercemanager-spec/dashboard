import { useId, type FormEvent } from 'react';

// Keep the native form reset behavior. The amount is always rendered from
// digit strings so a keystroke never rounds through floating point dollars.
function formatPrice(event: FormEvent<HTMLInputElement>) {
  const input = event.currentTarget;
  const change = event.nativeEvent as InputEvent;
  const raw = input.value;
  input.setCustomValidity('');
  if (!raw) return;

  // A pasted dollar amount (or a browser autofill) may already have a decimal.
  const literal = change.data && change.data.length > 1 ? change.data.trim() : '';
  const dollars = literal.match(/^\$?(\d*)\.(\d{1,2})$/);
  if (dollars) {
    input.value = (dollars[1] || '0') + '.' + dollars[2].padEnd(2, '0');
    return;
  }
  if (!/^\d*\.?\d*$/.test(raw) || (literal && !/^\d+$/.test(literal))) {
    input.setCustomValidity('Enter digits or paste a price with up to two decimal places.');
    return;
  }
  const digits = raw.replace('.', '').replace(/^0+/, '');
  if (!digits && change.inputType?.startsWith('delete')) {
    input.value = '';
    return;
  }
  const padded = digits.padStart(3, '0');
  input.value = padded.slice(0, -2) + '.' + padded.slice(-2);
  input.setSelectionRange(input.value.length, input.value.length);
}

export function PriceInput({cents}: {cents?: number}) {
  const hint = useId();
  return <div>
    <label>Price (USD)
      <input name="price" inputMode="numeric" placeholder="0.00" autoComplete="off"
        required={cents != null} aria-describedby={hint}
        defaultValue={cents == null ? '' : (cents / 100).toFixed(2)}
        onInput={formatPrice} onFocus={event => event.currentTarget.select()}
        style={{textAlign:'right',fontVariantNumeric:'tabular-nums'}} />
    </label>
    <small id={hint}>Type 1250 for $12.50. Only priced products appear in draft orders.</small>
  </div>;
}
