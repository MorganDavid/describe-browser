declare module "core/theme" {
  type Color = import("gpui-kit").Color;

  // For view mods only, because data mods draw nothing.

  /** The colours of the theme. Every theme has them all. */
  export interface Theme {
    /** Text fields, menus, popovers and the selected row. */
    readonly background: Color;
    /** Normal text. Inherited, so you rarely need it. */
    readonly foreground: Color;
    /** Panels. The browser draws it, so you rarely need it. */
    readonly surface: Color;
    /** Text on `surface`. */
    readonly surface_foreground: Color;
    /** The one main button in a view. The bright colour. */
    readonly primary: Color;
    /** Text on `primary`. */
    readonly primary_foreground: Color;
    /** Ordinary buttons. */
    readonly secondary: Color;
    /** Text on `secondary`. */
    readonly secondary_foreground: Color;
    /** A quiet area, such as a group or a code block. */
    readonly muted: Color;
    /** Less important text: addresses, dates, hints, icons. */
    readonly muted_foreground: Color;
    /** A row or button under the mouse. Quiet: the bright colour is `primary`. */
    readonly accent: Color;
    /** Text on `accent`. */
    readonly accent_foreground: Color;
    /** Error text, and buttons that delete. */
    readonly destructive: Color;
    /** Text on `destructive`. */
    readonly destructive_foreground: Color;
    /** Lines between things, and around menus. */
    readonly border: Color;
    /** The edge of a text field. */
    readonly input: Color;
    /** Keyboard focus, and the line where something will be dropped. */
    readonly ring: Color;
    /** Behind selected text. Text fields use it by themselves. */
    readonly selection: Color;
    /** Behind text that `highlightRanges()` of `core/page` colours in a page. */
    readonly highlight: Color;
    /** The same, for the one that should stand out. */
    readonly highlight_strong: Color;
    /**
     * What shows where the page isn't: in its rounded corners, when `layout.json` gives it a
     * `cornerRadius`, and for a moment beside it while it resizes. Nothing that mods draw can be
     * there, because the page is a web view of macOS that is over everything behind it. So draw a
     * frame around a rounded page in this colour, and it seems to go around the corners.
     * Without one in the theme, it is `surface`.
     */
    readonly behind_page_web_view: Color;
    /**
     * Over what goes back behind something in front, such as the page behind a glance. It is
     * solid: say how much it covers with `.opacity()`, such as `0.55`. Without one in the theme,
     * it is black, in dark themes too.
     */
    readonly dimmed: Color;
    /** Colour 0 of programs in a terminal, black. Without one in the theme, it fits dark or light themes. */
    readonly terminal_black: Color;
    /** Colour 1 of programs in a terminal, red. Without one in the theme, it fits dark or light themes. */
    readonly terminal_red: Color;
    /** Colour 2 of programs in a terminal, green. Without one in the theme, it fits dark or light themes. */
    readonly terminal_green: Color;
    /** Colour 3 of programs in a terminal, yellow. Without one in the theme, it fits dark or light themes. */
    readonly terminal_yellow: Color;
    /** Colour 4 of programs in a terminal, blue. Without one in the theme, it fits dark or light themes. */
    readonly terminal_blue: Color;
    /** Colour 5 of programs in a terminal, magenta. Without one in the theme, it fits dark or light themes. */
    readonly terminal_magenta: Color;
    /** Colour 6 of programs in a terminal, cyan. Without one in the theme, it fits dark or light themes. */
    readonly terminal_cyan: Color;
    /** Colour 7 of programs in a terminal, white. Without one in the theme, it fits dark or light themes. */
    readonly terminal_white: Color;
    /** Colour 8 of programs in a terminal, bright black. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_black: Color;
    /** Colour 9 of programs in a terminal, bright red. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_red: Color;
    /** Colour 10 of programs in a terminal, bright green. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_green: Color;
    /** Colour 11 of programs in a terminal, bright yellow. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_yellow: Color;
    /** Colour 12 of programs in a terminal, bright blue. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_blue: Color;
    /** Colour 13 of programs in a terminal, bright magenta. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_magenta: Color;
    /** Colour 14 of programs in a terminal, bright cyan. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_cyan: Color;
    /** Colour 15 of programs in a terminal, bright white. Without one in the theme, it fits dark or light themes. */
    readonly terminal_bright_white: Color;
  }

  /** Call it in `render()`, so that the colours follow the theme. */
  export function getTheme(): Theme;
  /** Which of the two themes in `config.json` is shown now: the one for light, or the one for dark. */
  export function getAppearance(): "light" | "dark";
  /** What was chosen with `setAppearance()`. It starts at `"system"` each time the browser opens. */
  export function getAppearanceChoice(): "system" | "light" | "dark";
  /**
   * `"system"` shows the theme for light or for dark as macOS does, and switches when macOS does.
   * `"light"` and `"dark"` keep that one, whatever macOS says. Not kept after the browser closes.
   * Works in clicks and other events, but not while drawing. The change happens just after the event.
   * Websites that have a dark look follow the theme that is shown.
   */
  export function setAppearance(appearance: "system" | "light" | "dark"): void;
}
