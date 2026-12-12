import type { Bracelet } from "@evd/sdk";

/** Basestations also hear bracelets that nobody has paired yet. */
export const isPaired = (bracelet: Bracelet) => bracelet.displayName !== "";
