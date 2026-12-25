// Words the host says without a capital or a full stop, such as why it refused, as a page shows
// them.

/** A full stop at the end of `text`, unless it ends a sentence already. */
export const stopped = (text: string) => `${text}${/[.!?]$/.test(text) ? "" : "."}`;

/** The first letter up, as a sentence starts, and a full stop at its end. */
export const sentence = (text: string) => stopped(`${text.charAt(0).toUpperCase()}${text.slice(1)}`);
