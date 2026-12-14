// Tells the browser which icons this page names. It changes nothing in the page, and runs
// in a world of its own, so the page can't see or change it. See src/web/icon_links.rs.
(() => {
  const MOST_LINKS = 50;
  // An icon may be in its own address. The browser refuses files of more than 1 MB.
  const LONGEST_ADDRESS = 1_500_000;
  // So that several changes at once are told once.
  const MILLISECONDS_BEFORE_TELLING = 100;

  const findLinks = () => [...(document.head?.querySelectorAll("link[rel][href]") ?? [])]
    .filter(({ rel, media, href }) =>
      /icon/i.test(rel) && href.length <= LONGEST_ADDRESS && (!media || matchMedia(media).matches))
    .slice(0, MOST_LINKS)
    .map(({ href, rel, type, sizes }) => ({ address: href, rel, type, sizes: String(sizes) }));

  // Changes only when the page hears of it too. Until then, its links are for the mode before.
  const darkMode = matchMedia("(prefers-color-scheme: dark)");
  let isDark = darkMode.matches;

  const describe = () => ({ isDark, links: findLinks() });

  let told = "";
  const tell = () => {
    const now = describe();
    told = JSON.stringify(now);
    window.webkit.messageHandlers.iconLinks.postMessage(JSON.stringify({ url: location.href, ...now }));
  };

  let waiting;
  const tellIfChanged = () => {
    clearTimeout(waiting);
    waiting = setTimeout(() => {
      if (JSON.stringify(describe()) !== told) tell();
    }, MILLISECONDS_BEFORE_TELLING);
  };

  // The browser calls this when the address changed without loading a page.
  globalThis.tellIconLinks = tell;
  tell();
  if (document.head) {
    new MutationObserver(tellIfChanged).observe(document.head, {
      childList: true,
      subtree: true,
      attributeFilter: ["href", "rel", "type", "sizes", "media"],
    });
  }
  // Some pages choose another icon then, with `media` or a script of their own.
  darkMode.addEventListener("change", ({ matches }) => {
    isDark = matches;
    tellIfChanged();
  });
  // A page that you went back to wasn't loaded again.
  addEventListener("pageshow", ({ persisted }) => {
    if (persisted) tell();
  });
})();
