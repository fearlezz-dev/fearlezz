// How the page puts names and the proof model's phrases into sentences.

/** Names in a list as a sentence says them: `a`, `a and b`, `a, b and c`. */
export const list = (names: string[]) => (names.length <= 1 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

/** The first letter up, as a sentence starts. Never for text that starts with a check's id, which keeps its case. */
export const capital = (text: string) => `${text.charAt(0).toUpperCase()}${text.slice(1)}`;

/** A full stop at the end of `text`, unless it ends a sentence already. */
export const stopped = (text: string) => `${text}${/[.!?]$/.test(text) ? "" : "."}`;

/** `text` as a sentence of its own. */
export const sentence = (text: string) => stopped(capital(text));
