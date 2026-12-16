import { saveAgentDraft } from './catalog.generated';

// A deterministic stand-in for the later job runner. It gets one grant
// and a product label. No owner credential, tools or instruction interpreter.
export function runDescriptionAgent(
  grantToken: string,
  business: string,
  productId: string,
  name: string,
  remaining: number,
) {
  const label = Array.from(name).slice(0, 160).join('');
  const variants = [
    `Take a closer look at ${label}. Explore the details and see how it fits into your day.`,
    `Meet ${label}, a new addition to your everyday routine. Find it in our collection.`,
    `Discover ${label} in our collection. Choose it for yourself or share it as a gift.`,
  ];
  return saveAgentDraft(grantToken, business, {
    product_id: productId,
    description: variants[remaining - 1],
  });
}
