# Spotify controls

A small Spotify player below the vertical tabs, and a box over the page with what is up next. The user signs in to their own account.

## Read this for

- Controls for Spotify, or for another music player
- A mod that signs in to a website's API with OAuth, without a server: `mods/spotify-remote/main.js`
- One data mod that two views read, and asking an API again only when it is time: the same file
- A box over the page that grows open, and songs that slide: `mods/spotify-up-next-queue/main.js`

## What is here

- `mods/spotify-remote/`: the data mod. Signs in, reads what plays, and plays, pauses, skips and shuffles
- `mods/spotify-up-next-queue/`: the view mod of the box
- `add-to-vertical-tabs/`: the small player and the sign-in. Not a mod: they are files for the user's `vertical-tabs`
- `images/spotify-queue/`: the pictures of both

## Add it

For a config with the mod `vertical-tabs`. In another config, use the two classes in the mod that has the tabs.

1. Copy, from the setup folder:

   ```sh
   example=reference/example-mods/spotify-controls
   mkdir -p configs/<config>/images
   cp -R $example/mods/* configs/<config>/mods/
   cp -R $example/images/* configs/<config>/images/
   cp $example/add-to-vertical-tabs/* configs/<config>/mods/vertical-tabs/
   ```

2. In `floating` of `layout.json`, add:

   ```json
   { "mod": "spotify-up-next-queue", "position": "bottomLeft", "frameless": true }
   ```

3. In `configs/<config>/mods/vertical-tabs/main.js`:

   - With the imports:

     ```js
     import { SpotifyConnect } from "./spotify-connect.js";
     import { SpotifyMiniPlayer } from "./spotify-mini-player.js";
     ```

   - Change `init() {` to `init(_props, cx) {`, and add in it:

     ```js
     this.spotifyConnect = new SpotifyConnect();
     this.spotifyMiniPlayer = new SpotifyMiniPlayer(cx);
     ```

   - In `render()`, before `.child(this.renderBottomBar(canArrange))`:

     ```js
     .child(this.spotifyConnect.renderBox())
     .child(this.spotifyMiniPlayer.render(this.width, (cx) => this.spotifyConnect.showOrHideBox(cx)))
     ```

   - In `renderBottomBar()`, before the button for the downloads:

     ```js
     .child(this.spotifyConnect.renderButton())
     ```

4. Run `check`.

## Tell the user

- Click the note beside the downloads. It says how to make an app at developer.spotify.com/dashboard and where to paste its Client ID. That isn't a secret. The sign-in is kept in the Keychain
- Right-click the player to sign out
- What the mod may do: open web pages, keep secrets, and talk to `accounts.spotify.com` and `api.spotify.com`

## Limits

- Spotify only lets Premium accounts play, pause and skip
- It plays nothing itself: Spotify must be open in a tab, in its app or on another device
- No real covers: each song has a coloured tile. To show them, name the website of the covers in `websitesThisModMayShowImagesFrom` and read "Images from websites" in `SKILL.md`
- The order of the queue can't be changed: Spotify doesn't offer it
