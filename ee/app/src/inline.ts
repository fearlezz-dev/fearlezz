// What the host put in the page for its first paint (`pages::app_with` in ee/host): JSON in a
// block of its own, read once, so the page draws without asking the host again.

/** The page's inline data, taken out of the page so it is read once; none when the host put
 * none in, or it does not read as JSON. */
export function inlined<T>(): T | undefined {
  const block = document.getElementById("data");
  if (!block || block.getAttribute("type") !== "application/json") return undefined;
  block.remove();
  try {
    return JSON.parse(block.textContent ?? "") as T;
  } catch {
    return undefined;
  }
}
