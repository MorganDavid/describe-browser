// Before the start code of every mod. When gpui-shell refuses a `fetch`, its error names settings
// that mods don't have, so this says what to write in `mod.json` instead. All mods share `fetch`,
// so only the first one changes it. The mod's author never sees this.

if (!globalThis.fetch.saysWhatIsMissing) {
  const fetchOfGpuiShell = globalThis.fetch;
  const fetchThatSaysWhatIsMissing = async (...given) => {
    try {
      return await fetchOfGpuiShell(...given);
    } catch (error) {
      throw explainRefusedFetch(error);
    }
  };
  fetchThatSaysWhatIsMissing.saysWhatIsMissing = true;
  globalThis.fetch = fetchThatSaysWhatIsMissing;
}

function explainRefusedFetch(error) {
  const message = String(error?.message ?? error);
  const [, address] = /HTTP request \S+ (\S+) is not granted/.exec(message) ?? [];
  if (address === undefined) return error;
  const [, scheme, website] = /^(\w+):\/\/([^/?#]*)/.exec(address) ?? [];
  const redirected = message.includes("redirect target refused") ? ", where a redirect led," : "";
  const reason = scheme === "https"
    ? `needs "https://${website}/" in "websitesThisModMayFetchFrom" of this mod's mod.json`
    : "can't work, because only https addresses can be fetched";
  return new TypeError(`fetch() of ${address}${redirected} ${reason}`);
}

