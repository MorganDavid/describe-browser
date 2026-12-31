// What plays on Spotify and what is up next, and play, pause, skip and shuffle, with its Web API.
// Two views read it, so that they always agree: the small player at the bottom of `vertical-tabs`,
// and the queue of `spotify-up-next-queue` over the page.
//
// Spotify never tells of a change, so the small player asks for a look when `lookAgainAt` has
// come. Spotify limits how often, and doesn't say how much is too much, so looks are rare.
//
// Signing in is OAuth with PKCE, so there is no client secret. Spotify sends the tab to
// REDIRECT_URI, where nothing answers: this mod only reads the code from that address, and then
// closes the tab. The refresh token is in the Keychain. The access token is only in memory.

import { createHash, randomBytes } from "crypto";
import { getAllItems, saveItem, wait } from "core/data";
import { deleteSecret, getSecret, saveSecret } from "core/secrets";
import { closeTab, openTab } from "core/tabs";

/** The user registers exactly this at Spotify. `spotify-connect.js` gets it from the query. */
const REDIRECT_URI = "http://127.0.0.1:43827/spotify";
const SCOPES = "user-read-playback-state user-modify-playback-state";
const TOKEN_ADDRESS = "https://accounts.spotify.com/api/token";
const PLAYER_ADDRESS = "https://api.spotify.com/v1/me/player";
/** An action or event is stopped after 10 seconds. */
const MILLISECONDS_FOR_EVERYTHING = 8500;
const MILLISECONDS_TO_SIGN_IN = 10 * 60 * 1000;

const REFRESH_TOKEN = "refreshToken";
/** The state and verifier of the sign-in that is going on. */
const SIGN_IN = "signIn";

/** @type {{ token: string, validUntil: number } | null} */
let access = null;

const LOOK_WHILE_PLAYING = 15_000;
const LOOK_WHILE_NOT_PLAYING = 30_000;
/** Spotify needs a moment until its answers show what a click did. */
const LOOK_AFTER_CLICK = 1500;
/** For so long after a skip, the song from before is taken for an old answer. */
const OLD_ANSWERS_FOR = 5000;
const SHORTEST_WAIT = 1000;
const FIRST_WAIT_AFTER_PROBLEM = 30_000;
const LONGEST_WAIT_AFTER_PROBLEM = 15 * 60_000;
const WAIT_AFTER_QUOTA = 60 * 60_000;
/** Less than this is only the time that an answer takes, so the bar needn't jump. */
const SMALL_DIFFERENCE = 1500;
/** As in Spotify: early in a song, Previous goes to the song before. Later, it starts it again. */
const PREVIOUS_STARTS_AGAIN_AFTER = 3000;
const SHOW_PROBLEM_FOR = 10_000;

/**
 * @typedef {{ id: string, uri: string, title: string, artist: string, seconds: number }} Song
 * `id` is one of a kind, also if a song is in the queue twice.
 */

/**
 * @typedef {object} Player
 * @property {Song | null} songThatPlays Also the last one, while nothing plays.
 * @property {Song[]} queuedSongs In the order they will play. Spotify only tells the first ones.
 * @property {boolean} isPlaying
 * @property {boolean} isShuffled
 * @property {string} device Its name, or empty if none is active.
 * @property {number} millisecondsPlayedBefore How much of the song had played at `playingSince`.
 * @property {number} playingSince As `Date.now()`.
 * @property {number} countOfSongStarts One more each time a song starts from its beginning.
 * @property {Song | null} songThatPlayedBefore
 * @property {number} lookAgainAt As `Date.now()`.
 * @property {string} problem Why the last click did nothing, for people.
 */

/** @returns {Player} */
const makeEmptyPlayer = () => ({
  songThatPlays: null,
  queuedSongs: [],
  isPlaying: false,
  isShuffled: false,
  device: "",
  millisecondsPlayedBefore: 0,
  playingSince: Date.now(),
  countOfSongStarts: 0,
  songThatPlayedBefore: null,
  lookAgainAt: 0,
  problem: "",
});

/** Only in memory, because Spotify knows it. */
let player = makeEmptyPlayer();
let problemSince = 0;
let waitAfterProblem = FIRST_WAIT_AFTER_PROBLEM;
/** When to ask for the queue again, which is a request of its own. */
let lookAtQueueAt = 0;
/** What played when the user skipped. @type {{ uri: string, until: number } | null} */
let skipped = null;
/** The album or playlist, because another one has another queue. */
let context = "";

const NEW_ACCOUNT = {
  type: "account",
  clientId: "",
  isSignedIn: false,
  /** Why signing in failed or ended, for people. */
  signInProblem: "",
};

const readAccount = async () => {
  const saved = (await getAllItems()).find(({ type }) => type === "account");
  return { ...NEW_ACCOUNT, ...saved };
};

/** Saves only if something is different. */
const changeAccount = async (changes) => {
  const account = await readAccount();
  if (Object.keys(changes).every((key) => account[key] === changes[key])) return;
  await saveItem({ ...account, ...changes });
};

const toBase64Url = (bytes) =>
  bytes.toString("base64").replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");

const toForm = (fields) => Object.entries(fields)
  .map(([name, value]) => `${encodeURIComponent(name)}=${encodeURIComponent(value)}`).join("&");

const readParameters = (url) => {
  const query = url.split("#")[0].split("?")[1] ?? "";
  return Object.fromEntries(query.split("&").filter(Boolean).map((part) => {
    const [name, ...value] = part.split("=");
    return [decodeURIComponent(name), decodeURIComponent(value.join("=").replaceAll("+", " "))];
  }));
};

const startDeadline = () => Date.now() + MILLISECONDS_FOR_EVERYTHING;

const fetchBefore = async (deadline, url, options) => {
  const answer = await Promise.race([
    fetch(url, options),
    wait(Math.max(1, deadline - Date.now())).then(() => undefined),
  ]);
  if (!answer) throw new Error("Spotify took too long to answer. Try again.");
  return answer;
};

/** An answer without readable JSON is fine: several have no body. */
const readJson = async (answer) => {
  try {
    return await answer.json();
  } catch {
    return null;
  }
};

/** Asks for tokens, and keeps them. Returns Spotify's error code, or `null` if it worked. */
const getTokens = async (deadline, fields) => {
  const answer = await fetchBefore(deadline, TOKEN_ADDRESS, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: toForm(fields),
  });
  const body = await readJson(answer);
  if (!answer.ok || !body?.access_token) return String(body?.error ?? answer.status);
  // Spotify may give a new one, and then the old one stops working.
  if (body.refresh_token) await saveSecret(REFRESH_TOKEN, body.refresh_token);
  access = { token: body.access_token, validUntil: Date.now() + (body.expires_in - 60) * 1000 };
  return null;
};

const forgetSignIn = async (signInProblem) => {
  access = null;
  await deleteSecret(REFRESH_TOKEN);
  player = makeEmptyPlayer();
  await changeAccount({ isSignedIn: false, signInProblem });
};

const getAccessToken = async (deadline) => {
  if (access && access.validUntil > Date.now()) return access.token;
  const refreshToken = await getSecret(REFRESH_TOKEN);
  const { clientId } = await readAccount();
  if (!refreshToken) {
    await forgetSignIn("Sign in to Spotify again.");
    throw new Error("Sign in to Spotify again.");
  }
  const problem = await getTokens(deadline, {
    grant_type: "refresh_token", refresh_token: refreshToken, client_id: clientId,
  });
  if (problem === "invalid_grant") {
    await forgetSignIn("Your Spotify sign-in has ended. Sign in again.");
    throw new Error("Your Spotify sign-in has ended. Sign in again.");
  }
  if (problem !== null) throw new Error(`Spotify didn't renew the sign-in (${problem}).`);
  return access.token;
};

/** Spotify wants fewer requests. Nothing says for how long, so each time is longer. */
const waitLonger = (milliseconds) => {
  player.lookAgainAt = Date.now() + (milliseconds ?? waitAfterProblem);
  waitAfterProblem = Math.min(waitAfterProblem * 2, LONGEST_WAIT_AFTER_PROBLEM);
};

/** Calls the player. `path` is what comes after its address. */
const callPlayer = async (deadline, method, path = "") => {
  const send = async () => fetchBefore(deadline, PLAYER_ADDRESS + path, {
    method,
    headers: { Authorization: `Bearer ${await getAccessToken(deadline)}` },
  });
  let answer = await send();
  if (answer.status === 401) {
    access = null;
    answer = await send();
  }
  return answer;
};

const failIfRefused = async (answer) => {
  if (answer.ok) return;
  if (answer.status === 404) throw new Error("Nothing is playing. Press play first.");
  const body = await readJson(answer);
  const error = body?.error;
  if (answer.status === 429) {
    const isQuota = (error?.reason ?? body?.reason) === "QUOTA_EXCEEDED";
    waitLonger(isQuota ? WAIT_AFTER_QUOTA : undefined);
    throw new Error("Spotify wants fewer requests for a while. Try again later.");
  }
  if (error?.reason === "PREMIUM_REQUIRED") throw new Error("Spotify only allows this with Premium.");
  throw new Error(`Spotify refused: ${error?.message ?? answer.status}`);
};

const findMillisecondsPlayed = () =>
  player.millisecondsPlayedBefore + (player.isPlaying ? Date.now() - player.playingSince : 0);

/** A song or an episode of a podcast, as Spotify describes it. */
const readSong = (item) => ({
  id: "",
  uri: String(item.uri),
  title: String(item.name ?? ""),
  artist: (item.artists ?? []).map(({ name }) => name).join(", ") || String(item.show?.name ?? ""),
  seconds: (item.duration_ms ?? 0) / 1000,
});

/** Gives each an `id`. A short playlist that repeats has the same song several times. */
const nameSongs = () => {
  const counts = new Map();
  const name = (song) => {
    const count = counts.get(song.uri) ?? 0;
    counts.set(song.uri, count + 1);
    return { ...song, id: `${song.uri}#${count}` };
  };
  if (player.songThatPlays) player.songThatPlays = name(player.songThatPlays);
  player.queuedSongs = player.queuedSongs.map(name);
};

const setMillisecondsPlayed = (milliseconds) => {
  player.millisecondsPlayedBefore = milliseconds;
  player.playingSince = Date.now();
};

const setIsPlaying = (isPlaying) => {
  setMillisecondsPlayed(findMillisecondsPlayed());
  player.isPlaying = isPlaying;
};

const startSong = (song) => {
  player.songThatPlayedBefore = player.songThatPlays;
  player.songThatPlays = song;
  if (player.queuedSongs[0]?.uri === song.uri) player.queuedSongs = player.queuedSongs.slice(1);
  player.countOfSongStarts += 1;
  setMillisecondsPlayed(0);
  nameSongs();
};

const planNextLook = () => {
  const now = Date.now();
  const song = player.songThatPlays;
  const usual = now + (player.isPlaying ? LOOK_WHILE_PLAYING : LOOK_WHILE_NOT_PLAYING);
  const afterSong = player.isPlaying && song
    ? now + song.seconds * 1000 - findMillisecondsPlayed() + 800 : Infinity;
  player.lookAgainAt = Math.max(now + SHORTEST_WAIT, Math.min(usual, afterSong, lookAtQueueAt));
};

const lookAtQueue = async (deadline, isNewSong) => {
  const answer = await callPlayer(deadline, "GET", "/queue");
  await failIfRefused(answer);
  const songs = ((await readJson(answer))?.queue ?? []).filter(Boolean).map(readSong);
  // Right after a song starts, Spotify may still have it in the queue. Then it is asked once more.
  if (isNewSong && songs[0]?.uri === player.songThatPlays?.uri) songs.shift();
  player.queuedSongs = songs;
  nameSongs();
  lookAtQueueAt = isNewSong ? Date.now() + 4000 : Infinity;
};

/** Asks Spotify what plays, and for the queue if that may have changed. */
const look = async (deadline) => {
  const answer = await callPlayer(deadline, "GET", "?additional_types=track,episode");
  await failIfRefused(answer);
  waitAfterProblem = FIRST_WAIT_AFTER_PROBLEM;
  if (player.problem && Date.now() - problemSince > SHOW_PROBLEM_FOR) player.problem = "";
  // 204, without a body, if no device is active. The last song stays, as in Spotify itself.
  const state = answer.status === 204 ? null : await readJson(answer);
  if (!state?.item) {
    setIsPlaying(false);
    player.device = state?.device?.name ?? "";
    return planNextLook();
  }
  const song = readSong(state.item);
  if (skipped && song.uri === skipped.uri && Date.now() < skipped.until) {
    player.lookAgainAt = Date.now() + LOOK_AFTER_CLICK;
    return;
  }
  skipped = null;
  const isNewSong = song.uri !== player.songThatPlays?.uri;
  const newContext = state.context?.uri ?? "";
  if (isNewSong || newContext !== context || Boolean(state.shuffle_state) !== player.isShuffled) lookAtQueueAt = 0;
  context = newContext;
  if (isNewSong) startSong(song);
  const progress = state.progress_ms ?? 0;
  const difference = progress - findMillisecondsPlayed();
  if (player.isPlaying !== state.is_playing) setIsPlaying(state.is_playing);
  if (Math.abs(difference) > SMALL_DIFFERENCE) {
    // A new bar doesn't run back.
    if (difference < 0) player.countOfSongStarts += 1;
    setMillisecondsPlayed(progress);
  }
  player.isShuffled = Boolean(state.shuffle_state);
  player.device = state.device?.name ?? "";
  if (Date.now() >= lookAtQueueAt) await lookAtQueue(deadline, isNewSong);
  planNextLook();
};

/** For each click: does it, and keeps why it failed for both views to show. */
const click = async (act) => {
  try {
    await act(startDeadline());
    player.problem = "";
    player.lookAgainAt = Date.now() + LOOK_AFTER_CLICK;
  } catch (error) {
    player.problem = error.message;
    problemSince = Date.now();
  }
};

const noteSkip = () => {
  const song = player.songThatPlays;
  skipped = song ? { uri: song.uri, until: Date.now() + OLD_ANSWERS_FOR } : null;
};

/**
 * If no device is active, it plays on a computer, such as the web player in a tab. Never on
 * another kind of device, so that no speaker in another room starts by surprise.
 */
const play = async (deadline) => {
  const answer = await callPlayer(deadline, "PUT", "/play");
  if (answer.status !== 404) return failIfRefused(answer);
  const list = await callPlayer(deadline, "GET", "/devices");
  await failIfRefused(list);
  const computers = ((await readJson(list))?.devices ?? [])
    .filter(({ id, type, is_restricted }) => id && !is_restricted && type?.toLowerCase() === "computer");
  const device = computers.find(({ name }) => name?.startsWith("Web Player")) ?? computers[0];
  if (!device) throw new Error("Open Spotify in a tab first, then press play.");
  await failIfRefused(
    await callPlayer(deadline, "PUT", `/play?device_id=${encodeURIComponent(device.id)}`));
};

/** Ends the sign-in if this is the address that Spotify sends the tab to. */
const finishSignIn = async ({ tabId, url }) => {
  if (url.split(/[?#]/)[0] !== REDIRECT_URI) return;
  const saved = await getSecret(SIGN_IN);
  if (!saved) return;
  const { state, verifier, startedAt } = JSON.parse(saved);
  const parameters = readParameters(url);
  // Any website can lead to this address, but only Spotify knows the state.
  if (parameters.state !== state) return;
  // Before anything else, because a page that fails to load is heard of twice.
  await deleteSecret(SIGN_IN);
  closeTab(tabId);
  if (Date.now() - startedAt > MILLISECONDS_TO_SIGN_IN) {
    return changeAccount({ signInProblem: "Signing in took too long. Try again." });
  }
  if (!parameters.code) {
    return changeAccount({ signInProblem: parameters.error === "access_denied"
      ? "You didn't allow it at Spotify." : "Spotify didn't sign you in. Try again." });
  }
  try {
    const { clientId } = await readAccount();
    const problem = await getTokens(startDeadline(), {
      grant_type: "authorization_code",
      code: parameters.code,
      redirect_uri: REDIRECT_URI,
      client_id: clientId,
      code_verifier: verifier,
    });
    await changeAccount(problem === null
      ? { isSignedIn: true, signInProblem: "" }
      : { signInProblem: `Spotify didn't sign you in (${problem}). Try again.` });
  } catch (error) {
    await changeAccount({ signInProblem: `Could not sign in: ${error.message}` });
  }
};

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** @returns {Promise<{ clientId: string, isSignedIn: boolean, signInProblem: string, redirectUri: string }>} */
    async account() {
      const { clientId, isSignedIn, signInProblem } = await readAccount();
      return { clientId, isSignedIn, signInProblem, redirectUri: REDIRECT_URI };
    },
    /** @returns {Player} */
    player: () => ({ ...player, queuedSongs: [...player.queuedSongs] }),
  },
  actions: {
    /** @param {{ clientId: string }} options */
    async startSignIn({ clientId }) {
      const id = String(clientId ?? "").trim();
      if (!/^[0-9a-f]{32}$/i.test(id)) {
        throw new Error("That isn't a Client ID. It has 32 letters and digits.");
      }
      const verifier = toBase64Url(randomBytes(48));
      const state = toBase64Url(randomBytes(24));
      await saveSecret(SIGN_IN, JSON.stringify({ state, verifier, startedAt: Date.now() }));
      await changeAccount({ clientId: id, signInProblem: "" });
      const challenge = toBase64Url(createHash("sha256").update(verifier).digest());
      openTab(`https://accounts.spotify.com/authorize?${toForm({
        client_id: id,
        response_type: "code",
        redirect_uri: REDIRECT_URI,
        scope: SCOPES,
        state,
        code_challenge_method: "S256",
        code_challenge: challenge,
      })}`);
    },
    async signOut() {
      await deleteSecret(SIGN_IN);
      await forgetSignIn("");
    },
    /**
     * Does what the button showed, also if it was paused somewhere else since.
     * @param {{ shouldPlay: boolean }} options
     */
    playOrPause: ({ shouldPlay }) => click(async (deadline) => {
      if (shouldPlay) {
        await play(deadline);
      } else {
        const answer = await callPlayer(deadline, "PUT", "/pause");
        // Refused if it is paused already, which the next look shows.
        if (answer.status !== 403) await failIfRefused(answer);
      }
      setIsPlaying(shouldPlay);
    }),
    skipToNextSong: () => click(async (deadline) => {
      await failIfRefused(await callPlayer(deadline, "POST", "/next"));
      noteSkip();
      const [next] = player.queuedSongs;
      if (next) startSong(next);
      player.isPlaying = true;
      lookAtQueueAt = 0;
    }),
    startSongAgainOrSkipToPrevious: () => click(async (deadline) => {
      if (findMillisecondsPlayed() > PREVIOUS_STARTS_AGAIN_AFTER) {
        await failIfRefused(await callPlayer(deadline, "PUT", "/seek?position_ms=0"));
        player.countOfSongStarts += 1;
        setMillisecondsPlayed(0);
        return;
      }
      await failIfRefused(await callPlayer(deadline, "POST", "/previous"));
      noteSkip();
    }),
    shuffleOrNot: () => click(async (deadline) => {
      await failIfRefused(await callPlayer(deadline, "PUT", `/shuffle?state=${!player.isShuffled}`));
      player.isShuffled = !player.isShuffled;
      lookAtQueueAt = 0;
    }),
    /** @param {{ withQueue?: boolean }} [options] */
    async lookWhatPlays({ withQueue = false } = {}) {
      if (!(await readAccount()).isSignedIn) {
        player.lookAgainAt = Date.now() + SHORTEST_WAIT;
        return;
      }
      if (withQueue) lookAtQueueAt = 0;
      try {
        await look(startDeadline());
      } catch {
        // Such as while offline. Not worth a message: a click says what is wrong.
        if (player.lookAgainAt <= Date.now()) waitLonger();
      }
    },
  },
  events: {
    // Nothing answers at the address, so the browser may only tell of the failure.
    "page.onNavigate": finishSignIn,
    "page.onLoadFail": finishSignIn,
  },
};

export default dataMod;
