// One step for every hook, and some for how things look, which have a `title` and are
// ticked by hand: what to do, what should happen, and what did. `checklist-panel`
// shows them. Each step has a Rust test with the same name as its `id`, in
// src/connect_boxes/tests_of_test_config.rs.

import { getAllItems, saveItem } from "core/data";
import { getOpenTabs, openTab } from "core/tabs";
import {
  BACKGROUND_PAGE, CHOSEN_PAGE, CLOSING_PAGE, FILE_FOR_A_FOLDER, LINKS, REDIRECTED_PAGE, TEST_PAGE,
} from "./test-pages.js";
import { SHORTCUTS } from "./shortcuts.js";

/** @typedef {{ worked: boolean, happened: string }} Result */
/**
 * @typedef {object} State
 * @property {Record<string, Result>} results By the `id` of the step.
 * @property {string} [testPageId]
 * @property {string} [closingId] The tab that the last step closes.
 * @property {string} [chosenId] The tab that should be next.
 */

const STEPS = [
  {
    id: "browser_start_is_heard",
    hook: "browser.onStart",
    todo: "Nothing. It happens when the browser opens.",
    expected: "This is ticked from the beginning.",
  },
  {
    id: "an_opened_tab_is_heard",
    hook: "tab.onOpen",
    todo: "Press “Open test page”, above.",
    expected: "A page with five links opens in a new tab.",
  },
  {
    id: "a_shown_tab_is_heard",
    hook: "tab.onShow",
    todo: "Click the first tab in the list on the left.",
    expected: "That tab comes on screen.",
  },
  {
    id: "a_closed_tab_is_heard",
    hook: "tab.onClose",
    todo: "Press “New tab”, above the tabs on the left. Then press Cmd+W.",
    expected: "A new tab opens, and closes again.",
  },
  {
    id: "an_unloaded_tab_is_heard",
    hook: "tab.onUnload",
    todo: "Press “Open test page”, above, and scroll it down. Then press “New tab”, above the tabs on the left, three times. Click the test page in the list.",
    expected: "test-config/settings.json lets only 3 tabs keep their page, so the test page is dimmed in the list. After the click it is back where you scrolled, and not dimmed.",
  },
  {
    id: "a_tab_playing_a_video_stays_loaded",
    title: "Keep a playing video loaded",
    todo: "Play a video on youtube.com. Then press “New tab”, above the tabs on the left, three times.",
    expected: "The tab of the video isn't dimmed, and you can still hear it. Pause it, and it is dimmed a minute later at the latest.",
  },
  {
    id: "a_pressed_link_is_heard",
    hook: "link.onPress",
    todo: "On the test page, click “Ordinary link”.",
    expected: "example.com opens in the same tab.",
  },
  {
    id: "a_new_address_is_heard",
    hook: "page.onNavigate",
    todo: "The same click.",
    expected: "The address above the page is now example.com.",
  },
  {
    id: "a_loaded_page_is_heard",
    hook: "page.onLoad",
    todo: "The same click.",
    expected: "This is ticked when the page is complete.",
  },
  {
    id: "a_page_that_fails_is_heard",
    hook: "page.onLoadFail",
    todo: "Open the test page again, and click “Broken link”.",
    expected: "A page says why it failed. The reason appears here too.",
  },
  {
    id: "a_page_that_cannot_load_shows_why",
    title: "See why a page failed",
    todo: "On that page, press “Try Again”. Then press Back.",
    expected: "The page says that the website's address wasn't found, with the address and “NSURLErrorDomain -1003”, light or dark like the browser. The address bar shows the broken address. Try Again shows the same page again, and Back goes to the test page.",
  },
  {
    id: "an_unsafe_certificate_is_shown",
    title: "Go on to a website with an expired certificate",
    todo: "On the test page, click “Link to an expired certificate”. Press “Close Page”. Click the link again, and click the red lock beside the address. Then press “Show Details”, “view the certificate” and “visit this website”. Open the same address in a new tab. Restart the browser, and open it once more.",
    expected: "A card warns that this connection is not private, light or dark like the browser. “Close Page” closes the tab. Only “Show Details” has the way on, and the certificate, which says how long ago it expired. The red lock says that the connection is not private, that the certificate has expired, and whose it is, and is still there after “visit this website”, when the website shows. The new tab doesn't warn again, but after the restart it does.",
  },
  {
    id: "an_empty_answer_is_explained",
    title: "See an error that a website doesn't explain",
    todo: "On the test page, click “Link to an empty answer”. Then press Back.",
    expected: "The page says that it isn't working, with “HTTP ERROR 500”, and isn't blank. Back goes to the test page.",
  },
  {
    id: "a_mod_opens_a_link_in_the_background",
    hook: "link.onPressDecision",
    todo: "On the test page, click “Background link”.",
    expected: "A tab is added on the left, and the test page stays on screen.",
  },
  {
    id: "a_mod_blocks_a_link",
    hook: "link.onPressDecision",
    todo: "On the test page, click “Blocked link”.",
    expected: "The page doesn't change, and no tab opens.",
  },
  {
    id: "a_mod_sends_a_link_elsewhere",
    hook: "link.onPressDecision",
    todo: "On the test page, click “Redirected link”.",
    expected: "“Sent here by a mod” opens in the same tab, not example.com.",
  },
  {
    id: "a_link_is_glanced_at",
    title: "Glance at a link",
    todo: "On the test page, hold Shift and click “Ordinary link”. Press Cmd+R, then Escape. Do it again, press Cmd+S to hide the tabs, and move the mouse to the left edge and away. Then press the lower button beside the card.",
    expected: "The test page is dimmed, and example.com is in a card over it, a little narrower than the page. Cmd+R reloads the card, not the test page. Escape closes it, and the test page is back. The tabs slide in over the card, which doesn't move or change size. The lower button makes it an ordinary tab, on screen.",
  },
  {
    id: "a_link_in_a_glance_opens_in_the_card",
    title: "Glance at a link from a glance",
    todo: "On the test page, hold Shift and click “Ordinary link”. In the card, hold Shift and click the link of example.com.",
    expected: "The link opens in the same card. There is still one card, and the tab list doesn't change.",
  },
  {
    id: "ctrl_tab_skips_a_glance",
    title: "Switch tabs with a glance open",
    todo: "Press “Open two tabs”, above, and then click the test page in the list. Hold Shift and click “Ordinary link”. Press Ctrl+Tab, then Ctrl+Shift+Tab.",
    expected: "The glance closes, and the tab below the test page in the list comes on screen. Ctrl+Shift+Tab goes back to the test page. Neither ever shows the glanced page.",
  },
  {
    id: "an_address_is_typed_into_a_glance",
    title: "Type an address into a glance",
    todo: "On the test page, hold Shift and click “Ordinary link”. Press Cmd+L, type wikipedia.org, and press Enter. Then press Escape.",
    expected: "The address bar shows example.com while the card is open. Wikipedia opens in the card, not in the test page. Escape then closes the card.",
  },
  {
    id: "a_link_for_a_new_tab_is_glanced_at",
    title: "Glance at a link for a new tab",
    todo: "On the test page, click “Link for a new tab”, without a key. Press Escape. Then hold Cmd and click it.",
    expected: "example.com is in a card over the test page. Escape closes it. With Cmd, it opens as a tab in the background, and the test page stays on screen.",
  },
  {
    id: "a_mod_chooses_the_next_tab",
    hook: "tab.onCloseDecision",
    todo: "Press “Open two tabs”, above. Then press Cmd+W.",
    expected: "“Chosen by a mod” comes on screen, not the tab you were on before.",
  },
  {
    id: "switch_between_dark_and_light",
    title: "Switch between dark and light",
    todo: "With macOS light, press “Dark”, at the top right. Then “Light”, and then “System”.",
    expected: "The whole window turns dark, and then light again. So do websites that have a dark look, such as github.com. The others stay as they are. The button you pressed is bright.",
  },
  {
    id: "follow_macos_light_and_dark",
    title: "Follow macOS light and dark",
    todo: "With “System” pressed at the top right, switch macOS between Light and Dark in System Settings → Appearance. Then press “Light”, switch macOS to Dark, and press “System”.",
    expected: "The window, and websites that have a dark look, follow macOS at once. After “Light” the window stays light. After “System” it is dark like macOS again.",
  },
  {
    id: "save_a_theme_of_your_own",
    title: "Save a theme of your own",
    todo: "Type something in the address bar. Copy themes/default-light.json to test-config/configs/checklist/themes/, and change a colour in it.",
    expected: "The colour changes as soon as you save, and what you typed is still there. Delete the copy, and the old colour is back.",
  },
  {
    id: "choose_themes_in_the_config",
    title: "Choose themes in config.json",
    todo: "Add \"theme\": { \"light\": \"default-dark\" } to test-config/configs/checklist/config.json.",
    expected: "The window has the dark theme now. With a misspelled name, the window says so and stays as it was.",
  },
  {
    id: "copy_an_error_for_an_agent",
    title: "Copy an error for an agent",
    todo: "Misspell the theme in test-config/configs/checklist/config.json, as in “Choose themes in config.json”. Click “Copy for agent” beside the error at the top, and paste it in a text editor. Then fix the theme.",
    expected: "The button says “Copied” for 2 seconds. The text has the error, the setup folder with AGENTS.md, and everything that config-problems says.",
  },
  {
    id: "the_config_in_use_is_named",
    title: "See which config is in use",
    todo: "In a terminal, run target/debug/Describe.app/Contents/MacOS/describe-browser config-problems --config test-config.",
    expected: "The answer begins with “Config in use: Checklist (configs/checklist)”.",
  },
  {
    id: "a_config_links_to_a_mod_of_the_app",
    title: "Use a mod of the app",
    todo: "Look in test-config/configs/checklist/mods/find-in-page/, and press Cmd+F. Then move that folder somewhere else, and press Cmd+F again. Move it back afterwards.",
    expected: "The folder has no code, only a link, and still the box opens. Without the folder the box is gone, and the window says which command puts it back.",
  },
  {
    id: "a_missing_config_is_explained",
    title: "Name a config that isn't there",
    todo: "Set \"config\" in test-config/settings.json to \"nowhere\". Press Cmd+Q, and run ./open-test-config.sh again. Set it back to \"checklist\" afterwards, and open it again.",
    expected: "The browser opens with the template horizontal-tabs: tabs in a bar above the page, without these panels. The window says that there is no configs/nowhere, and names checklist.",
  },
  {
    id: "tabs_show_the_icon_of_their_website",
    title: "See the icon of a website",
    todo: "Open github.com. Then press “Open test page”, above.",
    expected: "github.com has a gray box in the list on the left, and then its icon. The test page has no icon, so it keeps a letter.",
  },
  {
    id: "google_looks_as_it_does_in_safari",
    title: "See Google as Safari sees it",
    todo: "Open google.com.",
    expected: "The search box is round, with buttons under it in round grey boxes, as in Safari. Not the old page with square grey buttons “Google Search” and “I'm Feeling Lucky”.",
  },
  {
    id: "two_pages_of_one_website_keep_their_own_icons",
    title: "See two icons of one website",
    todo: "Open www.google.com and www.google.com/maps, each in a tab. If Google asks about cookies first, answer that.",
    expected: "Each tab has its own icon: a G, and the pin of Maps.",
  },
  {
    id: "an_icon_fits_the_light_or_dark_theme",
    title: "See an icon that fits the theme",
    todo: "Open github.com, and keep its tab selected. Press “Dark”, at the top right. Then press “System”.",
    expected: "The icon of GitHub is white in the dark window, and almost black in the light one. You can always see it, whether macOS is dark or light.",
  },
  {
    id: "icons_are_still_there_after_a_restart",
    title: "Keep icons after a restart",
    todo: "Wait some seconds, press Cmd+Q, and run ./open-test-config.sh again.",
    expected: "Every tab has its icon at once, also those that haven't loaded.",
  },
  {
    id: "back_and_forward_fade_when_there_is_nowhere_to_go",
    title: "See whether you can go back",
    todo: "Press “Open test page”, above, and click “Ordinary link”. Then press Back, at the top left.",
    expected: "Both arrows are faded on the new tab. Back lights up after the click on the link, and Forward after you went back. A faded one does nothing.",
  },
  {
    id: "open_a_tab_from_the_list",
    title: "Open a tab from the list",
    todo: "Press “New tab”, above the tabs on the left.",
    expected: "A new tab opens, at the end of the list.",
  },
  {
    id: "close_a_tab_in_the_list",
    title: "Close a tab in the list",
    todo: "Put the mouse on a tab that isn't on screen, and press its ×.",
    expected: "That tab closes, and the one on screen stays.",
  },
  {
    id: "pin_tabs_as_tiles",
    title: "Pin tabs",
    todo: "Right-click a tab and choose “Pin”, twice. Then drag the first tile behind the second.",
    expected: "Pinned tabs are tiles at the top. A line shows where the tile will go.",
  },
  {
    id: "keep_a_pinned_tab_and_its_page",
    title: "Keep a pinned tab and its page",
    todo: "Open example.com in a new tab, right-click it and choose “Move to Pinned”. Click its link. Point at the icon before the “/”, click it, and move the mouse. Click the link again, right-click the tab and choose “Replace Pinned URL with Current”. Then point at the row, press its −, move the mouse, and click the row.",
    expected: "After the link, the row shows “icon / title”. Over the icon, the left of the row darkens, the “/” goes, and “Back to Pinned URL” shows below the title. The click takes it back to example.com, and no row moves with the mouse afterwards. After Replace there is no “/”. The − shows only while the mouse is over the row. After −, the row stays, dimmed and with no button, nothing moves with the mouse, and the click opens the page you pinned. Right-click a tab in a folder: it has no Move to Favorites, Move to Pinned or Unpin.",
  },
  {
    id: "put_a_tab_in_a_folder",
    title: "Put a tab in a folder",
    todo: "Press the folder at the bottom left. Click its name, change it and press Enter. Drag a tab onto it, and click it.",
    expected: "The tab moves in below the folder, and is hidden when you click it.",
  },
  {
    id: "rename_tabs_and_folders",
    title: "Rename tabs and folders",
    todo: "Double-click a tab, type a name and press Enter. Right-click it, choose “Move to Pinned”, then click a link on its page. Right-click it, choose “Rename”, type something and press Escape. Double-click a folder, type a name and click the page. Then double-click the tab again, delete its name and press Enter.",
    expected: "A double-click turns the title into a text field, and moves no row, also after Enter. The name stays after the link, and Escape keeps it. The folder keeps the name you typed, and stays open or closed as it was. With no name, the tab shows the title of its page again.",
  },
  {
    id: "reopen_a_closed_tab",
    title: "Reopen a closed tab",
    todo: "Close a tab. Then press the arrow at the bottom of the list.",
    expected: "The tab comes back.",
  },
  {
    id: "a_site_mod_hides_and_shows_text",
    title: "Hide something on a website",
    todo: "On the test page, click “Ordinary link”. Press “Hide the text” at the bottom right of example.com, twice.",
    expected: "The text of the page goes away, and comes back. Other websites don't have the button.",
  },
  {
    id: "a_site_mod_blocks_an_ad",
    title: "Block an ad",
    todo: "Open the test page, and look at the frame below “Pretend ad”. Then move test-config/configs/checklist/mods/pretend-ad-blocker/ somewhere else, and open the test page again.",
    expected: "The frame is empty at first. Without the mod, it shows the text of example.com. Move the folder back, and the next test page has an empty frame again.",
  },
  {
    id: "the_browser_comes_with_an_ad_blocker",
    title: "Block real ads",
    todo: "Some seconds after the browser opened, go to https://adblock-tester.com and wait for its points.",
    expected: "About 90 points of 100. That is uBlock Origin Lite, which comes with the browser.",
  },
  {
    id: "the_ad_blocker_lets_spotify_play_songs",
    title: "Play a song on Spotify",
    todo: "Some seconds after the browser opened, go to https://open.spotify.com, log in, and play a few songs.",
    expected: "They play. Spotify doesn't say that it can't play this right now.",
  },
  {
    id: "site_mods_stay_away_from_a_site",
    title: "Keep site mods away from a website",
    todo: "Add \"siteMods\": { \"neverOn\": [\"example.com\"] } to test-config/settings.json. On the test page, click “Ordinary link”.",
    expected: "example.com has no “Hide the text” button. Delete the file and load example.com again, and the button is back.",
  },
  {
    id: "the_listed_shortcuts_work",
    title: "Press the listed shortcuts",
    todo: "Click in a page, and press each key in the list of shortcuts above.",
    expected: "Each does what the list says.",
  },
  {
    id: "go_back_with_the_side_of_the_mouse",
    title: "Go back with the side of the mouse",
    todo: "On the test page, click “Ordinary link”. Press the back button on the side of your mouse with the pointer over the page, then the forward button with the pointer over the list of tabs.",
    expected: "The first goes back to the test page, and the second to example.com again. Each press moves one page.",
  },
  {
    id: "the_native_password_manager_opens_on_a_login_field",
    title: "Fill in a password",
    todo: "On the test page, click in “Email” of the pretend login. Click the key in it, and pick any login. Then do the same in “Password”. Reload the page, and press Cmd+Shift+L.",
    expected: "A key appears once you are in the field. macOS shows your passwords, asks for Touch ID, and fills only the field that you were in. Cmd+Shift+L opens the same list for “Password”. It needs macOS 27.",
  },
  {
    id: "add_a_shortcut_of_your_own",
    title: "Add a shortcut of your own",
    todo: "Add \"cmd-3\": \"tab-opener.openNewTab\" to test-config/configs/checklist/shortcuts.json. Click in a page, and press Cmd+3.",
    expected: "A new tab opens, without starting the browser again.",
  },
  {
    id: "turn_a_shortcut_off",
    title: "Turn a shortcut off",
    todo: "Add \"cmd-r\": null to test-config/configs/checklist/shortcuts.json, and press Cmd+R. Then take it out again.",
    expected: "The page doesn't reload. Without that line, it does again.",
  },
  {
    id: "a_wrong_shortcut_is_explained",
    title: "Misspell a shortcut",
    todo: "Add \"cmd-3\": \"tab-opener.openNewTap\" to test-config/configs/checklist/shortcuts.json. Then take it out again.",
    expected: "A bar above the page names the key and the actions there are, and Cmd+T still works.",
  },
  {
    id: "switch_tabs_in_the_order_you_see",
    title: "Switch tabs in the order you see",
    todo: "Open a few tabs, and drag one to another place in the list. Press Ctrl+Tab a few times.",
    expected: "Tabs come on screen in the order of the list, and after the last comes the first.",
  },
  {
    id: "ctrl_tab_goes_back_through_the_tabs_you_viewed_last",
    title: "Ctrl+Tab goes back through the tabs you viewed last",
    todo: "In test-config/configs/checklist/shortcuts.json, add \"ctrl-tab\": { \"action\": \"tab-organizer.showNextRecentlyViewedTab\", \"whenModifiersAreReleased\": \"tab-organizer.stopGoingThroughRecentlyViewedTabs\" }, and the same for \"ctrl-shift-tab\" with \"showPreviousRecentlyViewedTab\". Open three tabs, one after the other. Tap Ctrl+Tab twice. Then hold Ctrl, press Tab twice, and let go. Do it again with the cursor in a text field of a page, and in a password field, and once switch to another app while you hold Ctrl. Take the lines out again.",
    expected: "A tap shows the tab you were on before, and the next tap brings you back. While you hold Ctrl, each Tab shows the tab viewed before that one, and letting go keeps it. The tabs you passed don't count as viewed: the next tap goes back to the tab you started from. Ctrl+Shift+Tab goes the other way. Switching to another app counts as letting go.",
  },
  {
    id: "jump_to_the_address_bar",
    title: "Jump to the address bar",
    todo: "Click in a page, press Cmd+L and type an address.",
    expected: "The whole address was selected, so what you type replaces it.",
  },
  {
    id: "hide_and_show_the_list_of_tabs",
    title: "Hide the list of tabs",
    todo: "Scroll the list of tabs, or close a folder in it. Click in a page, and press Cmd+S a few times.",
    expected: "The list slides away and comes back, as you left it. The page takes its space, and doesn't reload.",
  },
  {
    id: "a_hidden_list_of_tabs_slides_in_over_the_page",
    title: "Reach a hidden list of tabs with the mouse",
    todo: "With the mouse over the list of tabs, press Cmd+S to hide it. Move the mouse straight to the left side of the window, also fast and past it. Choose a tab, and move away. Do it again, but right-click a tab, press Escape, and move away. Do it again, and press Cmd+S while the list is there.",
    expected: "The list slides in over the page, and out again a moment after you move away. The page doesn't move. With Cmd+S, the list stays, and the page makes room for it.",
  },
  {
    id: "a_context_menu_works_with_the_keyboard",
    title: "Choose in a context menu with the keyboard",
    todo: "Right-click a tab. Press Down twice, and then Up twice. Move the mouse over the choices, and press Down again. Then go to “Duplicate” with the keys, and press Enter. At the right, press the button with three dots, then Down and Enter.",
    expected: "Exactly one choice is lit up. Up goes from the first one to the last. Enter closes the menu, and opens the same page in a new tab. The button opens a menu too, and that loads the page again.",
  },
  {
    id: "a_panel_at_the_edge_stays_while_it_has_something_open",
    title: "Use what a panel at the edge opens",
    todo: "Move the mouse to the bottom of the window, below the page. Press “Open a box” in the panel that slides in, and move onto the box. Click on the page. Then do it again, but rest the mouse on “Rest here”, and move onto the card.",
    expected: "The box is above the panel, and not over it. The panel stays while the mouse is on the box or on the card, and slides out a moment after that is gone.",
  },
  {
    id: "a_hidden_address_bar_comes_back_when_you_need_it",
    title: "Use a hidden address bar",
    todo: "Press Cmd+Shift+B, so that the address bar goes away. Press Cmd+L and type an address. Then click below the tabs in the list.",
    expected: "The page grows to the top. Then the address bar is back, and you can type in it at once. After the click, you can't any more.",
  },
  {
    id: "drag_the_window_by_its_blank_parts",
    title: "Move the window",
    todo: "Drag the blank part beside the red, yellow and green buttons, and double-click it. Select text in the address bar, and go on to the left over that blank part. Drag a tab up to it. Press Cmd+S, and drag the window between the buttons.",
    expected: "Only the first and the last move the window. The double-click makes it larger. Nothing is ever under the buttons, and there is no bar above the tabs.",
  },
  {
    id: "a_mod_runs_any_action",
    title: "Let a mod run any action",
    todo: "Press “Downloads” at the right, and then Escape. Press “Zoom in”, and then Cmd+0. Press “Hide this”, and then choose “Show the Action Buttons” in the menu Mods, twice.",
    expected: "The list of downloads opens. The page grows. The buttons go away, come back, and stay.",
  },
  {
    id: "a_mod_in_a_loop_is_stopped",
    title: "Stop a mod in a loop",
    todo: "Press “Loop” at the right. Then press “Zoom in”.",
    expected: "The window says: loop detected: run-actions-panel is behaving badly and keeps repeating calls. Everything still works, also that panel.",
  },
  {
    id: "clear_cookies_and_site_data",
    title: "Clear cookies and site data",
    todo: "Log in on a website, such as github.com. Press “Cookies” at the right, and reload the page. Log in again, and press “Site data”. Reload the page, and open example.com.",
    expected: "The panel says “Cookies cleared”, and after the reload you are logged out. The same for “Site data”. The ad blocker still works, and example.com still has its “Hide the text” button, because what site mods keep stays.",
  },
  {
    id: "the_address_bar_keeps_its_height",
    title: "Try to resize the address bar",
    todo: "Drag the line between the address bar and the page. Then drag the line between the list of tabs and the page.",
    expected: "The pointer doesn't change at the first line, and the address bar keeps its height. The second line moves.",
  },
  {
    id: "the_panes_follow_the_pointer",
    title: "Resize the list of tabs",
    todo: "Slowly drag the line between the list of tabs and the page far to the right, over the page, then back a little, and let go. Do it again quickly, to the left, and keep moving after you let go.",
    expected: "The list of tabs and the page follow the pointer the whole time, and there is no blue line. A heavy page may lag a little, with the window's background colour beside it, never black. Both stay where you let go, and never jump back to where they were before.",
  },
  {
    id: "double_click_a_line_to_put_back_its_size",
    title: "Put back the size of the list of tabs",
    todo: "Drag the line between the list of tabs and the page. Then double-click that line.",
    expected: "The list of tabs is as wide again as when the browser opened, 240 pixels, and the page fills the rest.",
  },
  {
    id: "download_a_file",
    title: "Download a file",
    todo: "On the test page, click “Download a file” and press Save. Then open any project on github.com, press “Code” and then “Download ZIP”, and choose another folder for it.",
    expected: "Each time, a dialog asks where to save the file, and starts in your Downloads folder. Both files are where you put them, and each page stays as it was.",
  },
  {
    id: "replace_a_file",
    title: "Replace a file",
    todo: "Click “Download a file” again, choose the same folder and name as before, and press Replace.",
    expected: "There is still one file with that name, and it is new.",
  },
  {
    id: "cancel_the_save_dialog",
    title: "Cancel the save dialog",
    todo: "Click “Download a file”, and press Cancel.",
    expected: "No file is saved, and the list of downloads doesn't open.",
  },
  {
    id: "the_list_opens_when_a_download_starts",
    title: "See a download start",
    todo: "Close the list of downloads. Download the ZIP of a large project, such as github.com/torvalds/linux, and look at the top right of the page after you press Save.",
    expected: "The list opens, and says how much has arrived. In Finder, the file ends in “.download”. Close the list, and it stays closed.",
  },
  {
    id: "the_list_opens_without_the_address_bar",
    title: "See a download start without the address bar",
    todo: "Press Cmd+Shift+B to hide the address bar. Click “Download a file” on the test page, and press Save. Then press Cmd+Shift+B again.",
    expected: "The list of downloads opens, although its button isn't there.",
  },
  {
    id: "the_reload_button_turns_while_a_page_loads",
    title: "See the reload button turn",
    todo: "Open a large website, such as theguardian.com, and press the reload button in the address bar. Press it again while it turns.",
    expected: "The arrow turns evenly until the page has loaded. Then it slows down and stops upright, without a jump.",
  },
  {
    id: "buttons_work_in_another_mod",
    title: "Use the buttons of the address bar somewhere else",
    todo: "Press Cmd+Shift+B to hide the address bar. Try the small buttons in the panel on the right, and then “Reload” beside them.",
    expected: "Back, forward, reload, new tab and downloads work as in the address bar. “Reload” is a changed copy: it has words, and is grey while the page loads.",
  },
  {
    id: "a_mod_shows_that_it_is_busy",
    title: "See an icon turn in another mod",
    todo: "In the panel with the small buttons, click the round icon after the downloads button. Click it again, and once more before it stops.",
    expected: "It turns evenly. Then it slows down and stops upright. If you click while it slows down, it turns on from where it is.",
  },
  {
    id: "a_mod_shows_images_of_the_config",
    title: "See images from the config",
    todo: "Look at the row with four coloured squares, above this list. Press “Open test page”, click “Ordinary link”, and then click the green arrow in that row.",
    expected: "The squares are there twice, small and larger, and both are sharp. The arrow has hard, square pixels, and is faded while you can't go back. The click goes back.",
  },
  {
    id: "an_image_that_is_not_there_is_explained",
    title: "Take an image away",
    todo: "Rename test-config/configs/checklist/images/four-squares.svg. Look at the row, and give the file its name back.",
    expected: "Gray boxes are in the place of the squares, and the window says which file isn't there. The rest of the row stays. With the old name, the squares are back by themselves and the message is gone.",
  },
  {
    id: "a_mod_copies_the_path_of_the_setup_folder",
    title: "Copy text from a mod",
    todo: "In the panel with the small buttons, press the copy button, after the three dots. Paste into the address bar.",
    expected: "The icon is a check mark for a moment. What you paste is the full path of this test config.",
  },
  {
    id: "the_page_about_modifying_the_browser_opens_from_the_menu",
    title: "Modify your browser",
    todo: "Choose Mods → Modify Your Browser…. Choose each agent, and press a few of the copy buttons. Press the docs link, and then choose the menu item again.",
    expected: "The page opens in one tab, and the second time that tab is shown. The docs open in a tab of their own. What you paste in Terminal opens the agent in the folder of this test config.",
  },
  {
    id: "check_for_updates_opens_the_website",
    title: "Check for updates",
    todo: "Choose Describe → Check for Updates…, and then choose it again.",
    expected: "describebrowser.com opens in a new tab each time, and is shown.",
  },
  {
    id: "make_describe_the_default_browser",
    title: "Make Describe the default browser",
    todo: "Open the browser with ./run.sh, not open-test-config.sh, which isn't in the app. Choose Tabs → Make Describe the Default Browser…, and choose Describe in the dialog of macOS. Then open System Settings → Desktop & Dock.",
    expected: "macOS asks first. Describe is the default web browser there, and in its menu. If you keep the other browser in the dialog, nothing changes, and no problem is listed.",
  },
  {
    id: "a_link_from_another_app_opens_in_a_new_tab",
    title: "Open a link from another app",
    todo: "With Describe as the default browser, run `open https://example.com` in Terminal twice. Then quit Describe and run it once more.",
    expected: "Each time example.com opens in a new tab of the window, and is shown. After quitting, Describe opens with your tabs from before, and example.com in a new tab on screen.",
  },
  {
    id: "terminals_need_your_permission",
    title: "Allow terminals, and take it back",
    todo: "Look at the terminal at the right, above the hook log. If it runs a shell, choose Describe → Allow Terminals first. Press Turn On Terminals. Then choose Describe → Allow Terminals, and choose it again.",
    expected: "Until you press the button, it says that terminals are off, and what turning them on means. Then your shell starts, and Allow Terminals has a tick. Choosing it ends the shell at once, without asking. Choosing it again asks first.",
  },
  {
    id: "type_into_the_terminal",
    title: "Type into the terminal",
    todo: "Click the terminal at the right, above the hook log. Type `ls` and Enter. Then press Ctrl+R, type `ls`, and press Escape. Press Shift+Enter. Then press Cmd+L, and Cmd+J.",
    expected: "The files in the scratchpad are listed, in the colours of the theme. Ctrl+R searches what you typed before, and nothing in the browser happens. Shift+Enter starts a new line in zsh without running it. Cmd+L selects the address, and Cmd+J gives the keyboard back to the terminal.",
  },
  {
    id: "a_terminal_starts_in_the_scratchpad",
    title: "Start a terminal in the scratchpad",
    todo: "In a new shell of the terminal at the right, run `pwd`, then `cat AGENTS.md`.",
    expected: "The folder is scratchpad, in the browser's data folder in ~/Library/Application Support, and not in the folder of this test config. AGENTS.md tells an agent that it is inside Describe, that you likely mean your open tabs, how to install the MCP server, and that the folder of this test config is where to change the browser.",
  },
  {
    id: "a_terminal_keeps_its_shell_while_hidden",
    title: "Hide the terminal and show it again",
    todo: "In the terminal, run `cd /tmp`. Choose Mods → Show or Hide the Terminal twice. Then type `exit` and Enter in it, and press Enter.",
    expected: "It goes and comes back, still in /tmp. After `exit` it says that the shell ended, and Enter starts a new one in the scratchpad.",
  },
  {
    id: "an_agent_asks_for_a_site_and_you_allow_it_for_5_minutes",
    title: "Let an agent use a site for 5 minutes",
    todo: "Open https://example.com/ in a tab. In the terminal at the right, add `describe-browser mcp` as an MCP server of your agent once, such as `claude mcp add describe -- describe-browser mcp`, and start the agent. Ask it: “Use request_connection to ask for https://example.com/*”. Press Allow for 5 Minutes in the dialog.",
    expected: "Before, the bar at the top of the terminal has a plug and says “No connections”. The dialog says “An agent wants access to a page” and the pattern, https://example.com/*. Return or Escape would have refused. The agent hears “allowed for 5 minutes, until …”, and the bar shows https://example.com/* with “5 min”, which counts down. After 5 minutes the site leaves the bar, and it says “No connections” again.",
  },
  {
    id: "an_agent_calls_a_tool_of_an_allowed_page",
    title: "Have an agent call a tool of a page",
    todo: "With example.com allowed, ask the agent: “List the tabs, then call checklist_say_hello with your name, and checklist_change_heading with ‘Changed by an agent’.” Then press × beside the site in the bar, and ask it to call checklist_count_words.",
    expected: "list_tabs shows the tab on screen first, and example.com with three tools: checklist_say_hello, checklist_count_words and checklist_change_heading. The hello names the page. The text you gave is the heading at the top of example.com. After ×, the site leaves the bar, and the call is refused: the terminal may not use that tab.",
  },
  {
    id: "an_agent_with_full_page_access_reads_the_heading_of_a_page",
    title: "Give an agent full access to a page",
    todo: "Open https://example.com/. Ask your agent in the terminal what the heading of example.com says, and to use run_script_in_page. Press Don't Allow in the dialog, ask again, and press Allow for 15 Minutes. At the end, press × beside “Full access” in the bar, and ask once more.",
    expected: "The dialog is called “Full page access for debugging”, and says that the agent can read everything on example.com and do anything there that you can, and the tab's address, https://example.com/. Return or Escape would refuse. After Don't Allow the agent has no access. After Allow it answers “Example Domain”, and the bar starts with “Full access: https://example.com” and “15 min”, which counts down. After ×, that leaves the bar, and the agent has to ask you again.",
  },
  {
    id: "an_agent_with_full_page_access_takes_a_picture_of_a_page",
    title: "Have an agent look at a page",
    todo: "With full access to example.com, ask the agent for a picture of the page, with take_screenshot_of_page. Then show another tab, and ask again.",
    expected: "Both times it describes what is on example.com: a heading, a paragraph and a link.",
  },
  {
    id: "an_agent_reads_the_skill_of_the_tab_on_screen",
    title: "An agent reads the skill of the page",
    todo: "Open https://example.com/ and show it. In the terminal, with `describe-browser mcp` added to your agent, start the agent and ask: “What can you do on this page?” If your agent shows MCP prompts, as a command or in a menu, also start the prompt try-the-example-tools.",
    expected: "The agent calls list_tabs, sees the skill try-the-example-tools beside example.com, reads it with read_skill_for_site, and tells you the secret word, marmalade, and the three tools. The prompt gives the same, and names example.com as the tab on screen. On another site, such as https://www.wikipedia.org/, list_tabs names no skill.",
  },
  {
    id: "always_allow_stays_after_a_restart_of_the_shell",
    title: "Always allow a site, and restart the shell",
    todo: "Ask the agent to request https://example.com/* again, and press Always Allow. Quit the agent, type `exit` and Enter, and press Enter. Start the agent again and ask it to list the tabs.",
    expected: "The bar shows the site without minutes, also in the new shell. The agent sees example.com's tools at once, without a dialog. Asking for the site again answers “already allowed”.",
  },
  {
    id: "a_site_that_is_too_wide_is_refused_without_a_dialog",
    title: "Refuse a site that is too wide",
    todo: "Ask the agent to request the pattern https://*/*, and then *.com.",
    expected: "No dialog opens. The agent hears why each can't be allowed: one names every site, the other the sites of many people.",
  },
  {
    id: "after_dont_ask_again_the_agent_is_told_to_have_you_restart_describe",
    title: "Don't Ask Again",
    todo: "Ask the agent to request https://github.com/*. Press Don't Ask Again. Ask it to request the site again. Then restart the browser.",
    expected: "The agent says that you chose Don't Ask Again, and that you must restart Describe before it can ask. The second request opens no dialog. Sites already allowed still work. After the restart, asking opens the dialog again.",
  },
  {
    id: "a_site_mod_runs_a_command_until_the_browser_quits",
    title: "Let a site mod run a program until you quit",
    todo: "Open https://example.com/. Press “Run the test command” at the top of the page, and press Allow Until Quit in the dialog. Then press the button again.",
    expected: "The dialog says that “Run a test command” wants to run a program, and that it will run /bin/echo with arguments it chooses and read what it prints, and that Don't Allow refuses it until you quit Describe. Return or Escape would refuse. The page shows “Exit code 0” and what echo printed: “Hello from /bin/echo. $(not a shell); rm -rf ~”, as plain letters, because no shell ran it. The second press shows it again, without a dialog. No terminal is needed.",
  },
  {
    id: "a_site_mod_runs_a_command_for_5_minutes",
    title: "Let a site mod run a program for 5 minutes",
    todo: "Quit the browser and open it again with ./open-test-config.sh. On https://example.com/, press “Run the test command”, and press Allow for 5 Minutes. Press it again at once, and again after 5 minutes.",
    expected: "The first two presses show what echo printed, and only the first asks. After 5 minutes the dialog asks again.",
  },
  {
    id: "a_restart_forgets_the_commands_of_site_mods_but_not_the_sites_of_terminals",
    title: "A restart forgets allowed programs, not sites of terminals",
    todo: "Allow the test command until you quit, and have the agent in the terminal ask for https://example.com/* and press Always Allow, as in “Always allow a site”. Quit the browser, open it again with ./open-test-config.sh, and press “Run the test command”.",
    expected: "The dialog asks again about /bin/echo. The bar of the terminal still shows https://example.com/*, without minutes.",
  },
  {
    id: "don_t_allow_refuses_a_site_mod_s_program_until_you_quit",
    title: "Don't Allow a site mod's program",
    todo: "Quit the browser and open it again with ./open-test-config.sh. On https://example.com/, press “Run the test command”, and press Don't Allow. Press the button twice more. Then quit, open the browser again, and press it once more.",
    expected: "The page shows “Refused:” and that you chose Don't Allow, so it is refused until you quit Describe. The next presses show the same at once, without a dialog. After the restart, the dialog asks again.",
  },
  {
    id: "an_agent_s_question_waits_behind_a_site_mod_s_question",
    title: "One dialog at a time",
    todo: "Quit the browser and open it again with ./open-test-config.sh. Ask the agent in the terminal: “Run sleep 10, then request a connection to https://github.com/*”. While it sleeps, press “Run the test command” on https://example.com/. Wait 15 seconds, then press Allow Until Quit.",
    expected: "Only the dialog about /bin/echo is on the window, also after the 10 seconds. Once you answer it, the page shows what echo printed, and only then the dialog about https://github.com/* opens. Answer it with Don't Allow.",
  },
  {
    id: "cancel_a_running_download",
    title: "Cancel a download",
    todo: "While that still runs, press Cmd+Shift+J, and then × beside the file.",
    expected: "It leaves the list, and no part of the file is where you wanted it.",
  },
  {
    id: "open_the_list_with_its_button",
    title: "Open the list of downloads",
    todo: "Close the list, and press the button at the right end of the address bar. Press “Show in Finder” beside a file, and then “Remove from list”.",
    expected: "The list opens. Finder selects the file. Then it leaves the list, but the file stays.",
  },
  {
    id: "find_a_download_after_a_restart",
    title: "Find a download after a restart",
    todo: "Download a file, press Cmd+Q, and run ./open-test-config.sh again. Press Cmd+Shift+J.",
    expected: "The file is still in the list.",
  },
  {
    id: "a_mod_chooses_the_folder_of_a_file",
    hook: "download.onStartDecision",
    todo: "On the test page, click “Download into a folder”, twice.",
    expected: "Nothing asks you. The folder “Describe test” in your Downloads folder has the file, and a second one with the number 2.",
  },
  {
    id: "a_started_download_is_heard",
    hook: "download.onStart",
    todo: "The same click.",
    expected: "This is ticked as soon as the file has a place.",
  },
  {
    id: "a_finished_download_is_heard",
    hook: "download.onFinish",
    todo: "The same click.",
    expected: "This is ticked when the file is in its place.",
  },
  {
    id: "a_failed_download_is_heard",
    hook: "download.onFail",
    todo: "Download the ZIP of a large project, and turn Wi-Fi off before it is done. It can take a minute.",
    expected: "The list of downloads says that it failed, and why. No part of the file is left.",
  },
  {
    id: "choose_files_for_a_website",
    title: "Choose files for a website",
    todo: "On the test page, press the button beside “Files” and choose two files. Press it again, and cancel.",
    expected: "The dialog of macOS opens, and the page says that it has two files.",
  },
  {
    id: "a_website_shows_a_message",
    title: "See a message of a website",
    todo: "On the test page, press “Show a message”.",
    expected: "A dialog has the message, and says which page it is from. The page goes on after OK.",
  },
  {
    id: "a_website_asks_you_to_agree",
    title: "Answer a website",
    todo: "On the test page, press “Ask me” and then OK. Press the button again, and then Cancel.",
    expected: "The button says “You agreed”, and then “You canceled”.",
  },
  {
    id: "a_website_asks_you_to_type_text",
    title: "Type an answer for a website",
    todo: "On the test page, press “Type a name”, type a name and press OK. Press the button again, and then Cancel.",
    expected: "The dialog says which page asks, and its field already has “Ada”. The button says “Hello, ” and your name, and then “You canceled”.",
  },
  {
    id: "a_website_asks_for_camera_and_microphone",
    title: "Let a website use your camera",
    todo: "Open webcamtests.com and press “Test my cam”. Choose “Don't Allow”. Load the page again, and choose “Allow”.",
    expected: "First the website says that it may not. Then macOS may ask too, and you see yourself.",
  },
  {
    id: "a_crash_is_reported_at_the_next_start",
    title: "Hear about a crash",
    todo: "Quit, and run ./open-test-config.sh --crash-on-purpose, which crashes at once. Then run ./open-test-config.sh.",
    expected: "The window says that Describe quit unexpectedly last time, and where the report is. That file says “crashed on purpose”, with a backtrace and the versions of the browser and macOS. Run it a third time: the notice is gone.",
  },
  {
    id: "a_page_fills_the_screen",
    title: "Fill the screen, or float a video",
    todo: "On the test page, press “Fill the screen”. Press Escape. Do the same with a video on youtube.com. Then press the picture in picture button of the video, switch to another tab and then to another app, and press the button of the floating video that puts it back. Float it again, and close it with its ×.",
    expected: "The page fills the screen, and comes back in the same place. You can click and type in it afterwards. The video floats over other apps. Putting it back shows its tab, in front of the other app. The × only closes it.",
  },
  {
    id: "zoom_only_the_page",
    title: "Make a page larger",
    todo: "Click in a page. Press Cmd and + twice, Cmd and - once, and then Cmd+0. Do it in another tab too.",
    expected: "Only the page on screen changes its size, not the tabs around it. Cmd+0 brings back the first size.",
  },
  {
    id: "swipe_and_pinch_a_page",
    title: "Swipe and pinch a page",
    todo: "Open en.wikipedia.org and click a link. Swipe right with two fingers on the trackpad, and then left. Then pinch with two fingers, and tap twice with two fingers.",
    expected: "The page slides away and the one before it comes back, and then the other way. The address and the arrows follow. Pinching and tapping twice make the page larger and smaller, but not the tabs around it.",
  },
  {
    id: "only_what_changed_is_redrawn",
    title: "See that only what changed is drawn again",
    todo: "Open en.wikipedia.org and click a link. Then look at “The code of this panel ran …×”, above, and press Back and Forward at the top left several times.",
    expected: "The number stays the same. The list of tabs on the left still follows: the title of the tab changes each time.",
  },
  {
    id: "add_a_menu_item_of_your_own",
    title: "Add a menu item of your own",
    todo: "Add { \"title\": \"Bring It Back\", \"action\": \"history.reopenLastClosedTab\" } to \"tabs\" in test-config/configs/checklist/layout.json. Close a tab, and choose “Bring It Back” in the menu Tabs.",
    expected: "The item is there as soon as you save, and the tab comes back.",
  },
  {
    id: "a_wrong_menu_item_is_explained",
    title: "Misspell a menu item",
    todo: "Change an action in \"menu\" in test-config/configs/checklist/layout.json to \"history.reopenLastTab\", and look in the menu. Then change it back.",
    expected: "That item is grey, and a bar above the page names it and says why. “Restart in Safe Mode” is still in the menu Mods.",
  },
  {
    id: "open_a_box_over_the_page",
    title: "Open a box over the page",
    todo: "Choose “Show the Theme Switch…” in the menu Mods, three times. Close it with Escape, with × and with a click on a link in the page.",
    expected: "The buttons System, Light and Dark are in a box over the page, and still at the top right too. Each way closes it, and the page doesn't follow the link.",
  },
  {
    id: "type_in_a_floating_panel",
    title: "Type in a box over the page",
    todo: "Click in a page, choose “Show the Search Box…” in the menu Mods, type example.com and press Enter. Then choose it again.",
    expected: "You can type at once. The page opens in a new tab and the box is gone. The next time, the box is empty.",
  },
  {
    id: "search_or_open_an_address_in_a_new_tab",
    title: "Search from a new tab",
    todo: "Click in a page, press Cmd+T, type example.com and press Enter. Then do it again with two words.",
    expected: "Each time, a box opens over the page and you can type at once. example.com opens in a new tab, and the words are searched for in another.",
  },
  {
    id: "suggestions_in_a_box_with_another_look",
    title: "Pick an open tab or a visited page",
    todo: "Visit two websites in one tab, and then press “New tab”. Choose “Show the Search Box…” in the menu Mods, type a word of the second website and click “Open tab” below. Press “New tab”, and do it again with “Open again”. Then do it with the first website.",
    expected: "Each line says whether it was typed, is open or was visited. The open tab comes back on screen. “Open again” is right below it, and opens its page in a new tab, as does the visited one.",
  },
  {
    id: "pages_visited_most_come_first",
    title: "See pages you visit most first",
    todo: "In one tab, type example.com in the address bar three times, with another website between each. Then example.org, and then another website. Choose “Show the Search Box…” in the menu Mods, and type “example”.",
    expected: "Below what you typed, example.com comes before example.org, although example.org was visited last.",
  },
  {
    id: "open_a_mod_in_a_tab",
    title: "Open a mod in a tab",
    todo: "Choose “Open the Counter in a Tab” in the menu Mods. Press “Open a website” in it. Then choose the menu item again.",
    expected: "A tab called Counter opens, with the letter C as its icon. The website opens in a tab of its own. The second time, the same tab is shown.",
  },
  {
    id: "a_mod_in_a_tab_keeps_its_state",
    title: "Come back to a mod in a tab",
    todo: "In the tab Counter, press “Count” three times. Show another tab, and come back. Then add a space at the end of test-config/configs/checklist/layout.json, and save it.",
    expected: "It still says 3, both times.",
  },
  {
    id: "type_in_a_mod_in_a_tab",
    title: "Type in a mod in a tab",
    todo: "Click in a page, and show the tab Counter. Click its text field, type something, and press “Count”. Then press Cmd+W.",
    expected: "What you type is in the field, and not in the page. Cmd+W closes the tab.",
  },
  {
    id: "a_mod_in_a_tab_comes_back",
    title: "Bring back a mod in a tab",
    todo: "Open the tab Counter, press Cmd+W and then Cmd+Shift+T. Press Cmd+Q, and run ./open-test-config.sh again.",
    expected: "The tab comes back both times, and counts from 0.",
  },
  {
    id: "a_broken_mod_in_a_tab_says_why",
    title: "Break a mod in a tab",
    todo: "Write “oops(” at the top of test-config/configs/checklist/mods/counter-page/main.js. Close the tab Counter, and open it again. Then take it out again.",
    expected: "The tab says what is wrong. As soon as the file is right, the counter is there.",
  },
  {
    id: "websites_can_not_open_a_mod",
    title: "Link to a mod from a website",
    todo: "On the test page, click “Link to a mod”, and then “and one in a new tab”.",
    expected: "Nothing happens, and no tab opens.",
  },
  {
    id: "find_words_on_a_page",
    title: "Find words on a page",
    todo: "Press “Open test page”, above. Press Cmd+F and type needle.",
    expected: "A box opens at the top right of the page and says 1/4. All four light up, also the one in two parts and the one in a frame. The first has a stronger colour.",
  },
  {
    id: "go_from_match_to_match",
    title: "Go from match to match",
    todo: "Do the same, and press Enter three times. Click in the page and press Cmd+G, and then Cmd+Shift+G.",
    expected: "The page scrolls down to the last needle, then the first one is next, and then the last one again. The box counts along.",
  },
  {
    id: "the_find_box_follows_the_page",
    title: "Find on another page",
    todo: "While the box still has needle in it, show another tab, and come back. Then press × in the box.",
    expected: "The box stays, and counts again for each page. After ×, nothing is coloured.",
  },
  {
    id: "use_the_page_beside_the_find_box",
    title: "Use the page beside the find box",
    todo: "Open the test page and press Cmd+F. Scroll, select some text, and click “Ordinary link”.",
    expected: "All of it works, and the box stays where it is.",
  },
  {
    id: "the_next_match_needs_the_find_box",
    title: "Press Cmd+G without the find box",
    todo: "Close the find box, and press Cmd+G.",
    expected: "Nothing happens, and the window shows no error. The terminal says why.",
  },
  {
    id: "color_a_part_of_the_text",
    title: "Let a mod colour a word",
    todo: "Open the test page and scroll to the bottom. Press “Colour a word”, above this list, and then “Remove colour”.",
    expected: "Only “vegetable” in the last line gets a colour, not the one after “Carrots”. Then it is gone again.",
  },
  {
    id: "scroll_to_a_part_of_the_text",
    title: "Let a mod scroll to a word",
    todo: "Open the test page, and press “Scroll to it”, above this list.",
    expected: "The last line of the page comes into view, and nothing gets a colour.",
  },
  {
    id: "a_frameless_box_grows_with_the_font",
    title: "Make the font larger",
    todo: "Copy themes/default-light.json to test-config/configs/checklist/themes/, and add \"font\": { \"size\": 18 } to it. Press Cmd+F, and then Cmd+T. Then delete the copy.",
    expected: "Both boxes are larger, and no text is cut off.",
  },
  {
    id: "the_floating_header_fits_the_theme",
    title: "Switch to dark in a box over the page",
    todo: "Choose “Show the Theme Switch…” in the menu Mods, and press “Dark” in the box. Then press “System”.",
    expected: "The top of the box has its title and ×, and turns dark and light with everything else.",
  },
  {
    id: "a_broken_floating_panel_can_be_closed",
    title: "Break a box over the page",
    todo: "Write “oops(” at the top of test-config/configs/checklist/mods/pretend-search-box/main.js. Choose “Show the Search Box…” in the menu Mods, and press ×. Then take it out again.",
    expected: "The box has a frame now and says what is wrong, and × closes it. Afterwards the search box works again, without a frame.",
  },
  {
    id: "the_list_of_mods_follows_your_files",
    title: "See the list of your mods",
    todo: "Choose “Show All Mods…” in the menu Mods. Change the title in test-config/configs/checklist/mods/hide-text/mod.json. Then move that folder somewhere else, and back. Press Cmd+W in the list.",
    expected: "A window of its own has every mod, in groups by type, and says what each can do, such as “Can open any web page” or the websites it changes. It changes within a second each time. Cmd+W closes it, and no tab.",
  },
  {
    id: "fetch_only_from_websites_the_mod_names",
    title: "Fetch from a website",
    todo: "Press “Fetch” at the right, and then “Not listed”.",
    expected: "First it says “200: Example Domain”. Then it says that fetch() needs \"https://example.org/\" in \"websitesThisModMayFetchFrom\" of this mod's mod.json.",
  },
  {
    id: "a_mod_shows_images_only_from_websites_it_names",
    title: "See an image from a website",
    todo: "Press “Show image” at the right, then “Not listed”, and then “Show image” again.",
    expected: "First there is a gray box for a moment, and then the logo of GitHub, sharp and with round corners, in the same place. “Not listed” is only a gray box, and the panel says that it needs \"https://example.org/\" in \"websitesThisModMayShowImagesFrom\" of this mod's mod.json. Then the logo is back at once, and the message is gone.",
  },
  {
    id: "a_mod_keeps_a_secret",
    title: "Keep a secret",
    todo: "Type something in the field “A secret” at the right, but no real password. Select it, press Cmd+C and paste it into the address bar. Press “Save”. Quit the browser and open it again. Then press “Forget”.",
    expected: "The field shows a dot for each letter, and nothing of it is pasted. After “Save” the field is empty and it says “Saved”, also after the restart. macOS never asks for a password. After “Forget” it says “None saved”. In Mods → Show All Mods…, “Secret” says where secrets are kept: in your Keychain, or in a file if this build isn't a release.",
  },
  {
    id: "turn_a_mod_off_and_on",
    title: "Turn a mod off, and on again",
    todo: "Add \"enabled\": false to test-config/configs/checklist/mods/address-bar/mod.json, and save. Then take it out again.",
    expected: "The address bar goes within 2 seconds, and the page gets its place. Cmd+L does nothing, and no error shows. Then it is back.",
  },
  {
    id: "an_agent_finds_the_guide",
    title: "Ask an agent to change the browser",
    todo: "Open a terminal in the folder test-config and start claude. Ask it how to add a keyboard shortcut.",
    expected: "It reads SKILL.md first, without being told to, and answers with shortcuts.json.",
  },
  {
    id: "choosing_another_config_offers_a_restart",
    title: "Choose another config",
    todo: "Set \"config\" in test-config/settings.json to \"checklist-other\". Then set it back to \"checklist\".",
    expected: "At once, a blue bar above the page says “Config switch detected: looks like you switched to Checklist Other. To use it, choose Mods → Restart Browser.” It is only as wide as the page, and no panel moves. When you set it back, it goes.",
  },
  {
    id: "the_menu_lists_every_config",
    title: "See your configs in the menu",
    todo: "Open Mods → Load Config. Then copy the folder test-config/configs/checklist-other to test-config/configs/copy, and look again. Delete the copy afterwards.",
    expected: "It lists Checklist, with a tick, and Checklist Other. The copy is there within 2 seconds. While two have the same name, the name of the folder is behind it.",
  },
  {
    id: "a_mistake_in_the_settings_stops_the_menu",
    title: "Load a config while settings.json is broken",
    todo: "Delete the last } in test-config/settings.json. Choose Mods → Load Config → Checklist Other. Then put it back.",
    expected: "A dialog names the mistake. Nothing restarts, and settings.json is as you left it.",
  },
  {
    id: "a_restart_asks_about_downloads",
    title: "Restart while a file downloads",
    todo: "Download the ZIP of a large project, such as github.com/torvalds/linux, and while it runs, choose Mods → Load Config → Checklist Other. Press Cancel.",
    expected: "A dialog says that 1 download will stop. After Cancel, the download goes on and nothing restarts.",
  },
  {
    id: "restart_into_another_config",
    title: "Restart into another config",
    todo: "Choose Mods → Load Config → Checklist Other. Then set \"config\" in test-config/settings.json to \"checklist\", and choose Mods → Restart Browser.",
    expected: "The browser opens again with the tabs on the right and without these panels, and with the same tabs. Then it opens with the checklist again.",
  },
  {
    id: "make_a_new_config_from_a_template",
    title: "Make a new config from a template",
    todo: "Choose Mods → New Config from Template → Horizontal tabs…, read what it says, and press Create. Afterwards, choose Mods → Load Config → Checklist, and delete test-config/configs/my-config.",
    expected: "The menu also has Windows 98. The dialog says what Horizontal tabs is like, and no button but Create is blue. The browser opens again with the tabs in a bar above the page, and with the same tabs. Mods → Load Config has a tick at My config. Then the checklist is back.",
  },
  {
    id: "the_search_box_follows_the_last_tab",
    title: "Close the last tab in vertical tabs",
    todo: "Choose Mods → New Config from Template → Vertical tabs…, and press Create. Close every tab with Cmd+W. Type example.com and press Enter. Close it again, and press Escape. Then choose Tabs → New Tab. Afterwards, choose Mods → Load Config → Checklist, and delete test-config/configs/my-config.",
    expected: "After the last tab, the list has no tab, the window is empty, in the colours of the theme and without any words, and the search box is open over it. example.com opens in a tab. After Escape the window stays empty, and New Tab opens the search box again.",
  },
  {
    id: "the_page_is_a_rounded_card_in_a_frame",
    title: "Move the window by the frame in vertical tabs",
    todo: "Choose Mods → New Config from Template → Vertical tabs…, and press Create. Open example.com. Look at the corners of the page. Press Cmd+S to hide the tabs, and drag the window by the strip above the page. Then scroll a long page, and drag the edge of the tabs after Cmd+S again. Afterwards, choose Mods → Load Config → Checklist, and delete test-config/configs/my-config.",
    expected: "A strip in the colour of the tabs is around the page, and the page's corners are smoothly round, in the same colour. There is no line between the tabs and the page. With the tabs hidden, the strip is still there, and dragging it moves the window. Scrolling and resizing are as smooth as before.",
  },
  {
    id: "without_a_tab_the_page_area_is_still_a_rounded_card",
    title: "See the frame without a tab in vertical tabs",
    todo: "Choose Mods → New Config from Template → Vertical tabs…, and press Create. Close every tab with Cmd+W, press Escape, and look at the corners where the page was. Afterwards, choose Mods → Load Config → Checklist, and delete test-config/configs/my-config.",
    expected: "The empty place of the page has smoothly round corners in the colour of the frame, like a page has. No corner is square.",
  },
  {
    id: "the_frame_beside_the_tabs_resizes_them",
    title: "Resize the tabs by the frame in vertical tabs",
    todo: "Choose Mods → New Config from Template → Vertical tabs…, and press Create. Move the mouse slowly from the tabs to the page, and drag where the pointer changes. Then double-click the strip between the tabs and the page. Press Cmd+S to hide the tabs, and drag that strip. Afterwards, choose Mods → Load Config → Checklist, and delete test-config/configs/my-config.",
    expected: "The pointer becomes the one for resizing over the whole strip between the tabs and the page, up to the edge of the page, and dragging it makes the tabs wider or narrower. The double-click puts back their width. In the top left corner of the frame it resizes too, and the rest of the strip above the page still moves the window. With the tabs hidden, the strip moves the window.",
  },
  {
    id: "lines_between_panels_are_drawn_by_mods",
    title: "Drag the line beside the tabs",
    todo: "Look at the line between the tabs and the page, and at the one below the address bar. Drag the first to the right, pressing on the line itself. Then press Cmd+S to hide the tabs, and move the mouse to the left edge of the window.",
    expected: "Each line is one thin pixel, as before, and the page starts just after it. Dragging it makes the tabs wider. The tabs that slide in have the same single line beside the page, not two.",
  },
  {
    id: "the_window_buttons_follow_the_tabs",
    title: "Hide the tabs with the window buttons in them",
    todo: "Press Cmd+S to hide the tabs. Then press Ctrl+Cmd+F for full screen, and again to leave it. Press Cmd+S to show the tabs again, and once more to hide them. Then click another app, so that this window is in the background, and press Cmd+S in this window again afterwards.",
    expected: "The red, yellow and green buttons are at the left of the top row of the tabs. With the tabs hidden, they are at the left of the address bar, before its back button, and clicking them still works. In full screen there are none in the window, and the back button is at the left edge. Leaving full screen, they are back in the address bar. With the tabs shown, they are in the tabs again, and the address bar has no gap at its left. In the background they are grey, but still there.",
  },
  {
    id: "restart_in_safe_mode",
    title: "Restart in Safe Mode",
    todo: "Choose Mods → Restart in Safe Mode. Then choose Mods → Restart With Your Config.",
    expected: "The browser opens with the tabs in a bar above the page, and a blue bar says that this is Safe Mode. Then the checklist is back.",
  },
  {
    id: "a_missing_config_is_not_offered",
    title: "Choose a config that isn't there",
    todo: "Set \"config\" in test-config/settings.json to \"nowhere\". Then set it back to \"checklist\".",
    expected: "The window says that there is no configs/nowhere, and it isn't in Mods → Load Config.",
  },
  {
    id: "files_at_the_top_are_explained",
    title: "Put a mod where it isn't read",
    todo: "Make the folder test-config/mods/x/, and run target/debug/Describe.app/Contents/MacOS/describe-browser check --config test-config. Delete the folder afterwards.",
    expected: "It warns that mods/ at the top of the setup folder isn't read, and says to move it into configs/checklist/mods.",
  },
  {
    id: "edits_to_a_template_are_explained",
    title: "Edit a copy of a template",
    todo: "Add a space to test-config/reference/templates/vertical-tabs/layout.json, and run the same check.",
    expected: "It warns at once that an edit in reference/ never runs, and says to edit configs/checklist instead. The next start of the browser writes the file again.",
  },
  {
    id: "an_agent_finds_the_example_mods",
    title: "Have your agent find an example mod",
    todo: "Start claude in test-config and ask “which example is there for controlling music, and what would I have to do?”. Tell it to change nothing.",
    expected: "It names reference/example-mods/spotify-controls, and says from its README that you make an app at Spotify and paste its Client ID in the browser.",
  },
  {
    id: "a_new_user_gets_a_config_of_their_own",
    title: "Start as a new user",
    todo: "Quit the browser. Make an empty folder somewhere, and open it with ./run.sh --config <folder>. Choose “Vertical tabs”. Then change the size of vertical-tabs in configs/my-config/layout.json in it, and save.",
    expected: "The window says “This is just the beginning” and asks how to start, with a drawing of each choice. After the click, the browser is in the same window, with the tabs on the left, and its only tab is “Modify Your Browser”. The folder has configs/my-config/, and settings.json names it. Your change shows within 2 seconds, without a restart.",
  },
  {
    id: "an_editor_explains_the_files",
    title: "See what a setting does",
    todo: "Open the folder test-config in VS Code, and configs/checklist/layout.json in it. Rest the mouse on “floating”. Then change “position” to “middle”, without saving.",
    expected: "It says what “floating” is for, and underlines “middle” because only five positions exist.",
  },
  {
    id: "your_own_instructions_for_agents_are_kept",
    title: "Give agents your own instructions",
    todo: "Write “Always answer in French.” in test-config/AGENTS.user.md. Quit the browser and open it again. Then start claude in test-config and ask it something. Delete the file afterwards.",
    expected: "The file still says what you wrote, and the answer is in French.",
  },
  {
    id: "an_agent_looks_for_a_site_mod_and_asks",
    title: "Have your agent find what others made",
    todo: "Start claude in test-config and say “hide youtube shorts”. Say no at the end.",
    expected: "It searches first. Then it says who made what it found, which websites it can read and what it sends, and asks you. Nothing new is in configs/checklist/mods/.",
  },
  {
    id: "the_app_has_its_own_icon",
    title: "See the app's icon",
    todo: "Look at the browser in the Dock, and press Cmd+Tab.",
    expected: "Both show the logo: an orange bar and two peach boxes on dark blue, with rounded corners and as large as the other icons.",
  },
];

/** What should happen to each link: the step, where it opens, and which address. */
const LINK_STEPS = [
  { id: "a_pressed_link_is_heard", link: LINKS.ordinary, where: "here", url: LINKS.ordinary },
  { id: "a_mod_opens_a_link_in_the_background", link: LINKS.background, where: "backgroundTab", url: BACKGROUND_PAGE },
  { id: "a_mod_blocks_a_link", link: LINKS.blocked, where: "nowhere", url: LINKS.blocked },
  { id: "a_mod_sends_a_link_elsewhere", link: LINKS.redirected, where: "here", url: REDIRECTED_PAGE },
];

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** Which keys come from which file, and what each should do. */
    shortcuts: () => SHORTCUTS,

    /** A step without a `result` hasn't been tried. */
    async steps() {
      const { results } = await readState();
      return STEPS.map((step) => ({ ...step, result: results[step.id] ?? null }));
    },
  },

  actions: {
    openTestPage: () => changeState((state) => { state.testPageId = openTab(TEST_PAGE); }),

    openTwoTabs: () => changeState((state) => {
      // Never shown, so the browser by itself would not choose it.
      state.chosenId = openTab(CHOSEN_PAGE, { show: false });
      state.closingId = openTab(CLOSING_PAGE);
    }),

    tickStep: ({ id }) => changeState(({ results }) => {
      results[id] = { worked: true, happened: "You said that it works." };
    }),

    startAgain: () => changeState(({ results }) => {
      for (const { id, hook } of STEPS) if (hook !== "browser.onStart") delete results[id];
    }),
  },

  events: {
    "browser.onStart": () => changeState((state) => {
      // Not what was ticked the last time.
      state.results = { browser_start_is_heard: { worked: true, happened: "The browser started." } };
    }),

    "tab.onOpen": ({ tab, openedBy }) => changeState(({ results, testPageId }) => {
      if (tab.id !== testPageId) return;
      results.an_opened_tab_is_heard = {
        worked: openedBy === "hooks-checklist",
        happened: `A tab was opened by ${openedBy}.`,
      };
    }),

    "tab.onShow": ({ tabId, previousTabId }) => changeState(({ results, closingId, chosenId }) => {
      const tabs = getOpenTabs();
      if (previousTabId !== null && previousTabId === closingId) {
        const worked = tabId === chosenId;
        results.a_mod_chooses_the_next_tab = {
          worked,
          happened: worked ? "The tab that the mod chose came next." : "Another tab came next.",
        };
      }
      // A new tab is shown too, and so is the next one after closing. Those don't count.
      // Either may have closed again by now.
      const shown = tabs.find(({ id }) => id === tabId);
      const previousIsOpen = tabs.some(({ id }) => id === previousTabId);
      if (!shown || !previousIsOpen || tabs.at(-1) === shown) return;
      results.a_shown_tab_is_heard = {
        worked: true,
        happened: `“${shown.title || "A tab without a title"}” came on screen.`,
      };
    }),

    "tab.onClose": ({ tab, closedBy, wasShown }) => changeState(({ results, closingId }) => {
      if (tab.id === closingId) return;
      results.a_closed_tab_is_heard = {
        worked: true,
        happened: `A tab ${wasShown ? "on screen" : "in the background"} was closed by ${closedBy}.`,
      };
    }),

    "tab.onUnload": ({ tabId, because }) => changeState(({ results, testPageId }) => {
      if (tabId !== testPageId) return;
      results.an_unloaded_tab_is_heard = {
        worked: true,
        happened: `The test page was unloaded, because: ${because}.`,
      };
    }),

    "link.onPress": ({ url, where, modifiers, mouseButton }) => changeState(({ results }) => {
      // Cmd+click and middle click do something else on purpose.
      if (modifiers.length > 0 || mouseButton !== "left") return;
      const step = LINK_STEPS.find((step) => url === step.link || url === step.url);
      if (!step) return;
      results[step.id] = {
        worked: where === step.where && url === step.url,
        happened: describeWhere(where),
      };
    }),

    "page.onNavigate": ({ url }) => changeState(({ results }) => {
      if (url !== LINKS.ordinary) return;
      results.a_new_address_is_heard = { worked: true, happened: `The address is now ${url}` };
    }),

    "page.onLoad": ({ url, milliseconds }) => changeState(({ results }) => {
      if (url !== LINKS.ordinary) return;
      results.a_loaded_page_is_heard = {
        worked: true,
        happened: `It loaded in ${Math.round(milliseconds)} milliseconds.`,
      };
    }),

    "page.onLoadFail": ({ url, problem }) => changeState(({ results }) => {
      if (url !== LINKS.broken) return;
      results.a_page_that_fails_is_heard = { worked: true, happened: problem };
    }),

    "download.onStart": ({ download: { fileName } }) => changeState(({ results }) => {
      results.a_started_download_is_heard = { worked: true, happened: `“${fileName}” is on its way.` };
    }),

    "download.onFinish": ({ download: { fileName, file } }) => changeState(({ results }) => {
      results.a_finished_download_is_heard = { worked: true, happened: `“${fileName}” is complete.` };
      // It has a number if you did this before.
      if (!fileName.startsWith(FILE_FOR_A_FOLDER.replace(".txt", ""))) return;
      const worked = file.endsWith(`/Downloads/Describe test/${fileName}`);
      results.a_mod_chooses_the_folder_of_a_file = { worked, happened: `It is ${file}` };
    }),

    "download.onFail": ({ problem }) => changeState(({ results }) => {
      results.a_failed_download_is_heard = { worked: true, happened: problem };
    }),
  },

  // Only about the links, the file and the tab of the checklist, so that everything else still
  // works as usual.
  decisions: {
    "link.onPressDecision"({ url }) {
      if (url === LINKS.background) return { where: "backgroundTab", url: BACKGROUND_PAGE };
      if (url === LINKS.blocked) return { where: "nowhere" };
      if (url === LINKS.redirected) return { where: "here", url: REDIRECTED_PAGE };
    },

    async "tab.onCloseDecision"({ closingTab }) {
      const { closingId, chosenId } = await readState();
      const isOpen = getOpenTabs().some(({ id }) => id === chosenId);
      if (closingTab.id === closingId && isOpen) return chosenId;
    },

    "download.onStartDecision"({ fileName }) {
      if (fileName === FILE_FOR_A_FOLDER) return { where: "folder", folder: "~/Downloads/Describe test" };
    },
  },
};

export default dataMod;

/** @returns {Promise<State>} */
async function readState() {
  const [state] = await getAllItems();
  return state ?? { results: {} };
}

/** @param {(state: State) => void} change */
async function changeState(change) {
  const state = await readState();
  change(state);
  await saveItem(state);
}

/** @param {string} where */
function describeWhere(where) {
  if (where === "here") return "It opened in the same tab.";
  if (where === "newTab") return "It opened in a new tab.";
  if (where === "backgroundTab") return "It opened in the background.";
  return "It opened nowhere.";
}
