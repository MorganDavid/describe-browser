// The title bar, the menus, the toolbar and the address, as in Internet Explorer 4. The pictures are in
// `images/windows-98/` of this config. `main.js` draws the tabs below them.

import { div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { renderWindowDragArea } from "core/component-library";
import { readFromDataMod } from "core/data";
import {
  closeTab, getShownTab, goBackInTab, goForwardInTab, navigateTab, openTab, reloadTab,
} from "core/tabs";
import { getTheme } from "core/theme";
import { Image } from "core/ui";
import { raised, slightlyRaised, slightlySunken, sunken, titleBarColors } from "./windows-98.js";

/** What the home button opens. */
const HOME_URL = "https://duckduckgo.com/";
/** After the name of the page in the title bar. */
const NAME_OF_BROWSER = "Microsoft Internet Explorer";

/** As high as the buttons of the window, which macOS draws over its first 80 pixels. */
const HEIGHT_OF_TITLE_BAR = 44;
const HEIGHT_OF_MENU_BAR = 26;
const HEIGHT_OF_TOOLBAR = 46;
const HEIGHT_OF_ADDRESS_ROW = 30;
const WIDTH_OF_TOOLBAR_BUTTON = 56;
const WIDTH_OF_MENU = 250;
const MOST_FAVORITES_IN_MENU = 25;

const MENUS = ["File", "Edit", "View", "Go", "Favorites", "Help"];

/** @typedef {import("./context-menu.js").Choice} Choice */

/** Make one in `init()` and keep it, because it remembers what is under the mouse. */
export class BarsOfInternetExplorer {
  /**
   * @param {object} parts
   * @param {import("./context-menu.js").ContextMenu} parts.menu
   * @param {import("./address-field.js").AddressField} parts.addressField
   * @param {() => void} parts.openNewTab
   * @param {(cx: any, act: () => Promise<unknown>) => void} parts.run Runs an action, and remembers why it failed.
   */
  constructor({ menu, addressField, openNewTab, run }) {
    this.menu = menu;
    this.addressField = addressField;
    this.openNewTab = openNewTab;
    this.run = run;
    /** The name of the toolbar button under the mouse, or `null`. It has its colours. */
    this.hovered = null;
  }

  /** @param {string} problem Why something failed, or nothing. @param {string} address Nothing for a blank tab. */
  render(problem, address) {
    return v_flex().flex_none().w_full()
      .child(this.renderTitleBar())
      .child(this.renderMenuBar())
      .child(this.renderLine())
      .child(this.renderToolbar(problem))
      .child(this.renderLine())
      .child(this.renderAddressRow(address))
      .child(this.renderLine());
  }

  // The title bar.

  renderTitleBar() {
    const tab = getShownTab();
    const name = tab ? `${tab.title || tab.url} - ${NAME_OF_BROWSER}` : NAME_OF_BROWSER;
    return h_flex().relative().flex_none().h(HEIGHT_OF_TITLE_BAR).pl(84).pr(8).gap(6).items_center()
      .bg(titleBarColors()).text_color(getTheme().primary_foreground)
      .child(renderWindowDragArea().absolute().top(0).left(0).size_full())
      .child(Image.new("windows-98/icons/html-16.png").size(16))
      .child(div().flex_1().min_w_0().truncate().font_bold().child(name))
      .child(this.renderWindowButtons());
  }

  /** One picture of all three, with a place to click over each. */
  renderWindowButtons() {
    const renderPlace = (id, tooltip, left, press) =>
      div().id(id).role("button").absolute().top(0).left(left).w(16).h(15).tooltip(tooltip)
        // The title bar behind it would move the window.
        .on_mouse_down("left", (event, cx) => cx.stop_propagation())
        .active((place) => place.shadow(sunken()))
        .on_click(press);
    return div().relative().flex_none().w(50).h(15)
      .child(Image.new("windows-98/from-screenshot/window-buttons.png").w(50).h(15))
      .child(renderPlace("minimize", "Minimize", 0, () => window.minimize_window()))
      .child(renderPlace("maximize", "Maximize", 16, () => window.zoom_window()))
      .child(renderPlace("close", "Close this tab", 34, () => {
        const tab = getShownTab();
        if (tab) closeTab(tab.id);
      }));
  }

  // The menus.

  renderMenuBar() {
    return h_flex().flex_none().h(HEIGHT_OF_MENU_BAR).pl(3).pr(2).gap(2).items_center()
      .child(this.renderGrip())
      .children(MENUS.map((name) => this.renderMenu(name)))
      .child(div().flex_1())
      .child(Image.new("windows-98/from-screenshot/logo-box.png").w(42).h(22));
  }

  renderMenu(name) {
    const isOpen = this.menu.isOpenFor(name);
    const title = h_flex().id(`menu-${name}`).role("button").flex_none().h(20).px(6).items_center()
      .when(isOpen, (box) => box.shadow(slightlySunken()))
      .when(!isOpen, (box) => box.hover((hovered) => hovered.shadow(slightlyRaised())))
      .on_click((event, cx) => this.menu.open(name, cx))
      // The underlined letter of Windows. It is only for the look.
      .child(div().underline().child(name[0]))
      .child(name.slice(1));
    return this.menu.renderBelow(name, title, () => this.listChoices(name), { width: WIDTH_OF_MENU });
  }

  /** @returns {Choice[]} */
  listChoices(name) {
    const tab = getShownTab();
    const isDisabled = !tab;
    switch (name) {
      case "File": return [
        { label: "New Tab", image: "toolbar-colour/new.png", onChoose: () => this.openNewTab() },
        { label: "Reopen Closed Tab", image: "toolbar-colour/undo.png", onChoose: (cx) => this.run(cx, () => runAction("history.reopenLastClosedTab")) },
        { label: "Downloads", image: "toolbar-colour/save.png", onChoose: (cx) => this.run(cx, () => runAction("downloads-list.openFloatingPanel")) },
        { label: "Close Tab", image: "toolbar-colour/delete.png", isDisabled, startsGroup: true, onChoose: () => closeTab(tab.id) },
      ];
      case "Edit": return [
        { label: "Find (on This Page)...", image: "toolbar-colour/find.png", isDisabled, onChoose: (cx) => this.run(cx, () => runAction("find-in-page.openFloatingPanel")) },
      ];
      case "View": return [
        { label: "Larger Text", image: "toolbar-colour/font-size.png", isDisabled, onChoose: (cx) => this.run(cx, () => runAction("browser.zoomIn")) },
        { label: "Smaller Text", isDisabled, onChoose: (cx) => this.run(cx, () => runAction("browser.zoomOut")) },
        { label: "Normal Text Size", isDisabled, onChoose: (cx) => this.run(cx, () => runAction("browser.resetZoom")) },
        { label: "Refresh", image: "toolbar-colour/refresh.png", isDisabled, startsGroup: true, onChoose: () => reloadTab(tab.id) },
        { label: "Full Screen", image: "toolbar-colour/fullscreen.png", onChoose: () => window.toggle_fullscreen() },
      ];
      case "Go": return [
        { label: "Back", image: "toolbar-colour/back.png", isDisabled: !tab?.canGoBack, onChoose: () => goBackInTab(tab.id) },
        { label: "Forward", image: "toolbar-colour/forward.png", isDisabled: !tab?.canGoForward, onChoose: () => goForwardInTab(tab.id) },
        { label: "Home Page", image: "toolbar-colour/home.png", startsGroup: true, onChoose: () => this.openHomePage() },
        { label: "Search the Web", image: "toolbar-colour/search.png", onChoose: () => this.addressField.startTyping("") },
        { label: "History", image: "toolbar-colour/history.png", onChoose: (cx) => this.openHistory(cx) },
      ];
      case "Favorites": return this.listFavoriteChoices();
      default: return [
        { label: "Show All Mods", image: "toolbar-colour/help.png", onChoose: (cx) => this.run(cx, () => runAction("installed-mods-list.openFloatingPanel")) },
      ];
    }
  }

  /** For the menu, the toolbar button and Links. @returns {Choice[]} */
  listFavoriteChoices() {
    const tab = getShownTab();
    const favorites = readFromDataMod("favorites", "list").data ?? [];
    const saved = favorites.find(({ url }) => url === tab?.url);
    const change = saved
      ? { label: "Remove from Favorites", image: "toolbar-colour/delete.png", onChoose: (cx) => this.run(cx, () => runAction("favorites.remove", { id: saved.id })) }
      : { label: "Add to Favorites", image: "toolbar-colour/add-to-favorites.png", isDisabled: !tab, onChoose: (cx) => this.run(cx, () => runAction("favorites.add", { url: tab.url, title: tab.title })) };
    return [change, ...favorites.slice(0, MOST_FAVORITES_IN_MENU).map(({ url, title }, place) => ({
      label: title, image: "icons/favorites-16.png", startsGroup: place === 0, onChoose: () => this.openAddress(url),
    }))];
  }

  // The toolbar.

  renderToolbar(problem) {
    const tab = getShownTab();
    return h_flex().id("toolbar").flex_none().h(HEIGHT_OF_TOOLBAR).px(3).gap(1).items_center().overflow_hidden()
      .child(this.renderGrip())
      .child(this.renderToolbarButton("Back", "back", !tab?.canGoBack, () => goBackInTab(tab.id)))
      .child(this.renderToolbarButton("Forward", "forward", !tab?.canGoForward, () => goForwardInTab(tab.id)))
      // The browser gives mods no way to stop a page yet.
      .child(this.renderToolbarButton("Stop", "stop", true, () => {}, "The browser can't stop a page yet"))
      .child(this.renderToolbarButton("Refresh", "refresh", !tab, () => reloadTab(tab.id)))
      .child(this.renderToolbarButton("Home", "home", false, () => this.openHomePage()))
      .child(this.renderGroove())
      .child(this.renderToolbarButton("Search", "search", false, () => this.addressField.startTyping("")))
      .child(this.menu.renderBelow("toolbar-favorites",
        this.renderToolbarButton("Favorites", "favorites", false, (cx) => this.menu.open("toolbar-favorites", cx)),
        () => this.listFavoriteChoices(), { width: WIDTH_OF_MENU }))
      .child(this.renderToolbarButton("History", "history", false, (cx) => this.openHistory(cx)))
      .child(this.renderToolbarButton("Channels", "channels", false, (cx) => this.run(cx, () => runAction("installed-mods-list.openFloatingPanel")), "Your mods"))
      .child(this.renderToolbarButton("Fullscreen", "fullscreen", false, () => window.toggle_fullscreen()))
      .when(problem !== "", (bar) => bar.child(
        div().id("problem").flex_1().min_w_0().truncate().px(8).text_color(getTheme().destructive)
          .tooltip(problem).child(problem)));
  }

  /** A picture above its name. Gray, and in colour with a raised edge under the mouse. */
  renderToolbarButton(name, picture, isDisabled, press, tooltip = name) {
    const isHovered = this.hovered === name && !isDisabled;
    const button = v_flex().id(`toolbar-${picture}`).role("button").flex_none()
      .w(WIDTH_OF_TOOLBAR_BUTTON).h(HEIGHT_OF_TOOLBAR - 4).items_center().justify_center().gap(2)
      .tooltip(tooltip)
      .when(isHovered, (button) => button.shadow(slightlyRaised()))
      .when(isDisabled, (button) => button.text_color(getTheme().border))
      .when(!isDisabled, (button) => button
        .active((pressed) => pressed.shadow(slightlySunken()))
        .on_click((event, cx) => press(cx)))
      .child(this.renderToolbarPicture(picture, isDisabled, isHovered))
      .child(div().text_size(11).whitespace_nowrap().child(name));
    // Around the button, because the browser crashes if one element has a tooltip and `on_hover`.
    return div().id(`around-toolbar-${picture}`).flex_none()
      .on_hover((isOver, cx) => {
        if (isOver) this.hovered = name;
        else if (this.hovered === name) this.hovered = null;
        cx.notify();
      })
      .child(button);
  }

  renderToolbarPicture(picture, isDisabled, isHovered) {
    const hasGrayedOutPicture = picture === "back" || picture === "forward";
    if (isDisabled && hasGrayedOutPicture) {
      return Image.new(`windows-98/toolbar-disabled/${picture}.png`).size(20);
    }
    // Channels has a colour picture only in a smaller size.
    if (isHovered && picture === "channels") {
      return h_flex().size(20).items_center().justify_center()
        .child(Image.new("windows-98/from-screenshot/channels-colour-16.png").size(16));
    }
    const image = Image.new(`windows-98/toolbar-${isHovered ? "colour" : "grey"}/${picture}.png`).size(20);
    return isDisabled ? div().opacity(0.5).child(image) : image;
  }

  // The address.

  renderAddressRow(address) {
    return h_flex().flex_none().h(HEIGHT_OF_ADDRESS_ROW).px(3).gap(4).items_center()
      .child(this.renderGrip())
      .child(div().flex_none().child("Address"))
      .child(this.renderAddressBox(address))
      .child(this.renderGrip())
      .child(this.renderLinks());
  }

  /** Click it to type. The suggestions are below it then, and the arrow opens them too. */
  renderAddressBox(address) {
    const theme = getTheme();
    const { isTyping } = this.addressField;
    return h_flex().id("address-box").relative().flex_1().min_w_0().h(24).pl(5).pr(2).gap(5).items_center()
      .bg(theme.background).shadow(sunken()).cursor_text()
      .on_click(() => {
        if (!this.addressField.isTyping) this.addressField.startTyping(address);
      })
      .child(Image.new("windows-98/icons/html-16.png").size(16))
      .child(this.addressField.render(address))
      .child(h_flex().id("open-suggestions").role("button").flex_none().w(17).h(20)
        .items_center().justify_center().bg(theme.surface).shadow(isTyping ? sunken() : raised())
        .child(div().text_size(8).child("▼")))
      .when(isTyping, (box) => box.child(this.addressField.renderSuggestions()));
  }

  /** Your favorites, at the right of the address. */
  renderLinks() {
    const button = h_flex().id("links").role("button").flex_none().h(22).px(6).items_center()
      .hover((hovered) => hovered.shadow(slightlyRaised()))
      .active((pressed) => pressed.shadow(slightlySunken()))
      .tooltip("Your favorites")
      .on_click((event, cx) => this.menu.open("links", cx))
      .child("Links");
    return this.menu.renderBelow("links", button, () => this.listFavoriteChoices(),
      { width: WIDTH_OF_MENU, left: 40 - WIDTH_OF_MENU });
  }

  // Small parts.

  /** The raised bar at the left of each row, which moved the row in Windows. Here it does nothing. */
  renderGrip() {
    return div().flex_none().w(3).h(18).mr(3).shadow(slightlyRaised());
  }

  /** Between two groups of buttons. */
  renderGroove() {
    const { background, border } = getTheme();
    return h_flex().flex_none().h(HEIGHT_OF_TOOLBAR - 10).mx(4)
      .child(div().w(1).h_full().bg(border))
      .child(div().w(1).h_full().bg(background));
  }

  /** Between two rows. */
  renderLine() {
    const { background, border } = getTheme();
    return v_flex().flex_none().w_full()
      .child(div().h(1).w_full().bg(border))
      .child(div().h(1).w_full().bg(background));
  }

  // What the buttons do.

  openHomePage() {
    this.openAddress(HOME_URL);
  }

  /** In the tab on screen, or in a new one if none is open. */
  openAddress(url) {
    const tab = getShownTab();
    if (tab && !url.startsWith("mod://")) navigateTab(tab.id, url);
    else openTab(url);
  }

  openHistory(cx) {
    this.run(cx, () => runAction("tab-opener.openTypedText", { text: "mod://history" }));
  }
}
