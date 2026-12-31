/** Letter tile for a tab: works offline and asks no server for a favicon. */
export function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export function siteLetter(url: string): string {
  // "en.wikipedia.org" gives W, "bbc.co.uk" gives B.
  const parts = hostOf(url).split(".");
  let at = Math.max(0, parts.length - 2);
  if (at > 0 && parts[at].length <= 3 && parts.length > 2) at -= 1;
  return (parts[at][0] ?? "•").toUpperCase();
}

export function siteHue(url: string): number {
  let h = 7;
  for (const c of hostOf(url)) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}
