// The pages that the checklist opens. They are written here, so that they need no website.

/** The links on the test page. A decision in `main.js` sends three of them elsewhere. */
export const LINKS = {
  ordinary: "https://example.com/?ordinary-link",
  background: "https://example.com/?background-link",
  blocked: "https://example.com/?blocked-link",
  redirected: "https://example.com/?redirected-link",
  broken: "https://this-website-does-not-exist.invalid/",
  emptyAnswer: "https://httpbin.org/status/500",
  expiredCertificate: "https://expired.badssl.com/",
  newTab: "https://example.com/?new-tab-link",
};

/** A decision in `main.js` chooses a folder for a file with this name. */
export const FILE_FOR_A_FOLDER = "Describe folder test.txt";

/** The mod `pretend-ad-blocker` blocks it. */
const PRETEND_AD = "https://example.com/?pretend-ad";

export const TEST_PAGE = makePage("Test page", `
  <p>The list on the right says which link to click, and what should happen.</p>
  <p><a href="${LINKS.ordinary}">Ordinary link</a></p>
  <p><a href="${LINKS.broken}">Broken link</a></p>
  <p><a href="${LINKS.emptyAnswer}">Link to an empty answer</a></p>
  <p><a href="${LINKS.expiredCertificate}">Link to an expired certificate</a></p>
  <p><a href="${LINKS.background}">Background link</a></p>
  <p><a href="${LINKS.blocked}">Blocked link</a></p>
  <p><a href="${LINKS.redirected}">Redirected link</a></p>
  <p><a href="${LINKS.newTab}" target="_blank">Link for a new tab</a></p>
  <p><a href="mod://counter-page">Link to a mod</a>,
    <a href="mod://counter-page" target="_blank">and one in a new tab</a></p>
  <p><a href="data:text/plain,It%20works." download="Describe test.txt">Download a file</a></p>
  <p><a href="data:text/plain,It%20works." download="${FILE_FOR_A_FOLDER}">Download into a folder</a></p>
  <p><label>Files: <input type="file" multiple></label></p>
  <form onsubmit="return false">
    <label>Pretend login: <input name="email" autocomplete="username" placeholder="Email"></label>
    <input name="password" type="password" autocomplete="current-password" aria-label="Password" placeholder="Password">
  </form>
  <p><button onclick="alert('This is a message.')">Show a message</button>
    <button onclick="this.textContent = confirm('Are you sure?') ? 'You agreed' : 'You canceled'">Ask me</button>
    <button onclick="const name = prompt('What is your name?', 'Ada'); this.textContent = name === null ? 'You canceled' : 'Hello, ' + name">Type a name</button>
    <button onclick="document.documentElement.requestFullscreen()">Fill the screen</button></p>
  <p>Pretend ad:</p>
  <iframe src="${PRETEND_AD}" width="480" height="160"></iframe>
  <h2>Text to find</h2>
  <p>A needle, and a <b>nee</b>dle in two parts. Carrots are a vegetable.</p>
  <p hidden>This needle can't be seen, so it doesn't count.</p>
  <iframe srcdoc="<p>A needle in a frame.</p>" width="480" height="80"></iframe>
  <p style="margin-top: 1500px">The last needle is far down. Spinach is a vegetable too.</p>`);

export const BACKGROUND_PAGE = makePage("Opened in the background",
  "<p>A mod opened this behind the test page.</p>");
export const REDIRECTED_PAGE = makePage("Sent here by a mod",
  "<p>The link led to example.com, but a mod sent you here.</p>");
export const CHOSEN_PAGE = makePage("Chosen by a mod",
  "<p>If you see this after closing “Close this tab”, the mod decided which tab came next.</p>");
export const CLOSING_PAGE = makePage("Close this tab", "<p>Press Cmd+W.</p>");

/**
 * @param {string} title
 * @param {string} body
 */
function makePage(title, body) {
  const html = `<!doctype html><meta charset="utf-8"><title>${title}</title>
<style>:root { color-scheme: light dark } body { font: 18px/1.5 system-ui; margin: 48px }</style>
<h1>${title}</h1>${body}`;
  return `data:text/html;charset=utf-8,${encodeURIComponent(html)}`;
}
