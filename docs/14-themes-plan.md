# 14. Themes, icons and styled components: plan

Written on 13 December 2026. **Nothing is built.** [What we tested](#what-we-tested) says what was tried. The open [decisions](#decisions) at the end are yours.

It covers those three things, a [redesign of `vertical-tabs`](#the-redesign-of-vertical-tabs), and [a little spacing](#spacing-in-the-main-window-optional). No other mod is redesigned, and split view and pane headers aren't part of it.

## Progress

| Step | Size | Status |
|---|---|---|
| 1. [One theme, buttons and icons](#step-1-one-theme-buttons-and-icons-m) | M | Not started |
| 2. [The other components, and new vertical tabs](#step-2-the-other-components-and-new-vertical-tabs-l) | L | Not started |
| 3. [Your own themes](#step-3-your-own-themes-m) | M | Not started |
| Later: [more components](#later) | | Not planned in detail |

## The idea

**A mod looks good and fits in without trying.** Three things do that:

- **A theme** is a JSON file with colours and a font. Mods normally ask for a colour by its job, not by its value.
- **[Icons](#icons)** are one set, Lucide, that mods use by name.
- **[Styled components](#styled-components)**, such as buttons and rows, have our sizes, corners and colours built in.

A mod can overrule any of them. **When the theme changes, everything follows at once**, without a restart.

Three things make the colours work without the agent having to think about it:

1. **Defaults.** A panel has the right background, text colour and font before the mod does anything.
2. **Types.** Each colour's type says what it is for, so the agent reads that beside the name.
3. **Fixed names.** Every theme has the same 18 colours, so a mod works with all of them, and `check` finds a misspelled one.

A mod may still use a colour of its own, such as `"#ff0000"`. Nothing complains.

A theme doesn't set corners, spacing or shadows. Those belong to the styled components. To change those, change the mod.

## Icons

**Lucide's 1,830 icons ship with the app**, through `gpui-kit-assets`. A mod uses one by name, `svg("icons/rotate-cw.svg")`, or gives the name to `IconButton`.

- **Lines are 1.75 thick**, as in [the design](#sizes). Lucide's are 2, so we thin them as they load.
- **An icon Lucide doesn't have**, such as the design's "Ask your agent", can ship beside them.
- **The app includes their licence.** They add about 1 MB.

## Styled components

```js
import { Button, IconButton } from "core/ui";

Button.new("save").primary().label("Save").on_click(() => saveBookmark())
IconButton.new("reload", "rotate-cw").on_click(() => reloadShownTab())
```

A mod that writes only this gets the right size, colours, font and corners, and how it looks under the mouse, pressed and disabled.

**They are made in Rust**, around the finished components of `gpui-component`. The theme reaches their colours and corners, but their height and text size are fixed in their code. Wrapping them lets us set those.

| Step 1 | Step 2 | Later, when a mod needs it |
|---|---|---|
| `Button`, `IconButton` | `ListRow`, `TextField`, `Switch` | Menu, dialog, tooltip, select, tabs and others |

- **Mods import them only from `core/ui`.** gpui-shell takes one set of finished components under one name. Ours takes that place, so there is one `Button`, and it is the right one. The price is that each other component needs a small wrapper before mods can use it.
- **Dialogs and tooltips** also need `gpui_component::Root` as the root of the window, which ours isn't today.
- **Every component must have a description**, or gpui-shell refuses it. It goes into the types, so agents read it.

### Sizes

They follow the ["changr" design](https://claude.ai/artifact/VRBY2E5jYuMHFMvHVYN4WX), which isn't final. Each number lives in one place in Rust, so a change to the design reaches every mod.

| Component | Size |
|---|---|
| `IconButton` | 36 × 36, icon of 18, corners of 8 |
| `Button` | 32 high, corners of 8. **Ours: the design has none** |
| `ListRow` | 36 high, corners of 10. Selected, it is `background` with a small shadow |

The text is the theme's font. Inter ships with the app, with its licence.

**The design's "accent" is our `primary`.** `accent` is the quiet colour under the mouse, as in gpui-base and gpui-component.

### Restyling one

A mod can still change any of them, with the normal style methods:

| A mod writes | When the theme changes |
|---|---|
| `Button.new("save").primary()` | Follows |
| `.rounded(16).h(44)` | The colours follow, and the shape stays |
| `.bg(theme.accent)` | Follows |
| `.bg("#E2574C")` | Stays red, because the mod asked for that |

One limit: after `.bg(...)`, the colour under the mouse still comes from the theme. And a button made by hand from a `div` gets none of this, so the guide and our own mods must lead to ours.

## When the theme changes

**The theme is kept once, in Rust, and everything looks it up while drawing.** Nothing keeps a copy.

1. You save a theme, choose another, or macOS goes from light to dark.
2. Theme checks it. If it is broken, the old one stays.
3. Theme works out all colours and replaces the theme of gpui-component in one go. That passes it on to gpui-base.
4. Every window is drawn again: the styled components, what Layout draws, and `render()` of every mod.

Mods aren't started again, so tabs, scroll positions and half-typed text stay.

**A restart is acceptable only if something can't work without it.** Nothing we know of needs one. If a font turns out to, only a change of font asks for it, never a change of colours.

## A theme file

`themes/<name>.json`, in your setup folder or shipped with the app:

```json
{
  "colors": {
    "background": "#17191d",
    "foreground": "#eeeeef",
    "primary": "#96b2d7"
  },
  "extra_colors": { "recording": "#ff4d4d" },
  "font": { "family": "Inter", "size": 13 }
}
```

- **Those three colours are required.** The browser works out the rest from them.
- **Any other colour in [the table](#which-colour-for-what) can be added**, and then replaces the worked-out one.
- **`extra_colors` is optional**, and takes any names. See [extra colours](#extra-colours).
- **`font` is optional**, and so are both its parts. Without it, Inter at 13 is used. The size can be 11 to 18, because rows with a fixed height would cut off larger text.
- **Colours are solid**, `#rrggbb`. gpui-shell drops transparency when a mod reads a colour.
- **An unknown name in `colors` is an error**, because it is probably misspelled. So is a colour that isn't one.
- **Whether a theme is dark** follows from its background.
- **Hard-to-read text is a warning**, not an error: contrast under 4.5 between a text colour and what it is meant to be on.

### Choosing one

In `settings.json`, in your setup folder:

```json
{ "theme": { "light": "default-light", "dark": "default-dark" } }
```

It follows macOS. Without the setting, it is the pair above. To look the same always, give the same name twice.

**Themes are only files.** There is no way to choose or change one in the window.

### Switching between light and dark

A mod can do it, with two functions in `core/theme`:

```ts
  /** Is the window light or dark now? */
  export function getAppearance(): "light" | "dark";
  /** Makes the window light or dark. "system" follows macOS. */
  export function setAppearance(appearance: "light" | "dark" | "system"): void;
```

It chooses between the two themes of the pair. The browser remembers the choice itself, so a mod never edits your `settings.json`.

### Changing a standard theme

It works like changing a shipped mod: copy `default-dark.json` into your own `themes/` and edit it. Yours is used instead. So there is one way to change a theme, and no separate list of changed colours in the settings.

### The two standard themes

`default-light` is light, and has the colours of the design: `background` `#ffffff`, `surface` `#ece9e4`, `foreground` `#1f1d1a`, `muted_foreground` `#5e5a54` and `primary` `#2f5bea`.

`default-dark` is our dark version of it. The design has none yet, so pictures must show whether it fits. It starts from the colours in [the example above](#a-theme-file).

No others ship with the app. More can be added later as files in `themes/`.

## Which colour for what

These are the 18 names gpui-base already has. Agents know most of them from shadcn/ui, and parts of gpui-base, such as selected text, use them by themselves.

| Job | Colour |
|---|---|
| A panel | `surface`. **The browser draws it, so a mod sets nothing** |
| Normal text | `foreground`. **Inherited, so a mod sets nothing** |
| Less important text: addresses, dates, hints, icons | `muted_foreground` |
| Text fields, menus and popovers | `background`, with a `border` |
| Under the mouse | `accent` |
| Selected, such as the tab on screen | `background`, with a small shadow. `ListRow` does it |
| An ordinary button that needs a background | `secondary` |
| The one main button in a view | `primary`, with `primary_foreground` text |
| A quiet area, such as a group or a code block | `muted` |
| Lines between things | `border` |
| The edge of a text field | `input` |
| Keyboard focus, and the line where something will be dropped | `ring` |
| Errors, as text | `destructive` |
| A button that deletes | `destructive`, with `destructive_foreground` text |
| Selected text | `selection`. gpui-base uses it by itself |

`surface_foreground`, `secondary_foreground` and `accent_foreground` are for text on those three. The standard themes make them the same as `foreground`.

**The table is for us.** Agents get the same words as comments in the [types](#coretheme), and the guide for mods says only this:

> Make it look polished. Build the UI with the components in `core/ui`, such as `Button`, and with Lucide icons: `svg("icons/<name>.svg")`.
>
> You must always use theme colours, with `getTheme()` from `core/theme`, called inside `render()`. Its types say what each colour is for.
>
> The theme is in `themes/<name>.json`, and `settings.json` says which one is used.

The last line comes with step 3, when those files work. **No list of common mistakes yet:** we don't know what they are. The requests we give an agent in step 2 will show them.

### How the rest is worked out

Each is a mix, starting from `surface`, so that it can be seen on a panel. That fixes today's problem that `muted` and `accent` can hardly be seen there.

| Colour | From |
|---|---|
| `surface` | `background`, 50% towards black in dark themes, 4.5% towards `foreground` in light ones |
| `accent` | `surface`, 55% towards `background`, as in the design |
| `muted`, `secondary` | `surface`, 4% and 14% towards `foreground` |
| `border`, `input` | The same, 18% and 28% |
| `muted_foreground` | The same, 72% |
| `ring` | `primary` |
| `selection` | `background`, 30% towards `primary` |
| `destructive` | A fixed red, one for light and one for dark |
| `primary_foreground`, `destructive_foreground` | Black, white, `background` or `foreground`, whichever is easiest to read |

The numbers are a start. Pictures decide. Look above all at `accent` on `background`, such as a button under the mouse on white: in `default-light` the two are almost the same. The contrast measured [below](#what-we-tested) was with the old `accent`.

gpui-component has over 100 colours of its own, such as the one of a switch that is off. Theme sets each from these 18.

## What a mod looks like

```js
import { View } from "gpui-kit";
import { v_flex } from "gpui-base";
import { ListRow } from "core/ui";
import { getOpenTabs, getShownTab, showTab } from "core/tabs";

export default class TabList extends View {
  render() {
    const shownId = getShownTab()?.id;
    // No colours at all: the panel and the rows bring their own.
    return v_flex().size_full().p(8).gap(2).children(getOpenTabs().map((tab) =>
      ListRow.new(tab.id).label(tab.title || tab.url).selected(tab.id === shownId)
        .on_click(() => showTab(tab.id))));
  }
}
```

A mod that draws something of its own asks for colours:

```js
import { getTheme } from "core/theme";

const theme = getTheme(); // inside render()
div().text_color(theme.muted_foreground).child("No bookmarks yet")
```

When the theme changes, every mod is drawn again by itself. `getTheme()` must be called in `render()`, not kept in a constant or on `this`. The guide says so, and `check` doesn't look for it. gpui-shell lets the core give mods functions but not values, so `theme` can't be imported directly.

### `core/theme`

These are the types. `check` finds a misspelled name among the 18.

```ts
  /** The colours of the theme. Every theme has them all, except those in `extra`. */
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
    /** Colours that only some themes have: `theme.extra.recording ?? theme.destructive`. */
    readonly extra: { readonly [name: string]: Color | undefined };
  }
  /** Call it in `render()`, so that the colours follow the theme. */
  export function getTheme(): Theme;
```

They are written by hand in the Core API, like those of `core/tabs`. A test checks that they name the same colours as gpui-base.

**Why not `cx.theme().colors`, which works already?** In plain JavaScript, `cx` has no type, so a misspelled colour isn't found. `core/theme` has types, and room for extra colours. `cx.theme()` keeps working, but the guide stops mentioning it.

gpui-base also has `set_theme`, which would let one mod recolour the whole window. The guide already rules it out.

### Extra colours

The 18 names are fixed, and every theme has them all. A theme can add more in `extra_colors`, and a mod reads them like this:

```js
const recording = theme.extra.recording ?? theme.destructive;
```

**A mod must always say what to use instead**, because other themes don't have that colour. With the fallback, the mod works in every theme, and a theme can still give it something special.

They are kept apart from the 18 for two reasons. A misspelled `theme.primry` stays an error, and anyone reading a mod can see which colours might be missing. `check` can't find a misspelled extra colour: it gives the fallback.

If many mods want the same extra colour, such as one for success or warnings, we add it to the fixed names, worked out like the others.

### How Herdr does it

| | Herdr | Here |
|---|---|---|
| Fixed names | About 25 for the interface, and 16 for terminals | 18 |
| Worked out from a few colours | Yes | Yes |
| Extra names | Possible: `colors` takes any name, and `theme()` returns it | Yes, in `extra_colors` |
| A misspelled name in a theme | Becomes an extra colour, and nothing says so | An error |
| A mod reads a colour the theme doesn't have | It gets nothing | The same, so the type shows a fallback. `check` can't insist on one, because `strictNullChecks` is off for mods |
| Colours outside the theme | Allowed. Its own mods use some | Allowed |

## What the browser draws

| What | Colour |
|---|---|
| Behind a panel | `surface` |
| Lines between panels | `border` |
| A line being dragged | `ring` |
| Text everywhere | `foreground`, with the theme's font |
| **Problems and notices** | **Fixed, as today.** A theme with white text on white must not hide the message that says so |

**Text sizes** such as `text_xs()` and `text_lg()` follow the theme's size. Sizes in numbers, such as `h(28)`, don't.

**Websites don't change.** They follow macOS, so a dark browser can show light pages.

## When something is wrong

| Problem | What happens |
|---|---|
| A theme you saved is broken | The one before it stays, with the error in the window and in `config-problems` |
| It is broken at the start | The shipped one with that name, or else the default pair |
| `settings.json` names a theme that isn't there | The default pair, and an error that lists the themes there are |
| The font isn't installed | The macOS font, and a warning |
| You can't read anything any more | **Restart Without Your Mods** also ignores your `settings.json` and `themes/` |

## Black boxes

```mermaid
flowchart LR
    finder["Mod finder"] -->|"text of settings.json and themes"| reload["Live reload"]
    reload -->|"text to try"| theme["Theme (new)"]
    macos["macOS"] -->|"light or dark"| theme
    theme -->|"colours and font"| layout["Layout"]
    theme -->|"colours, light or dark"| api["Core API: core/theme"]
    api -->|"light or dark, when a mod switches"| theme
    theme -->|"all colours"| parts["Styled components (new): core/ui"]
    parts -->|"components mods can use"| runtime["Mod runtime"]
    theme -->|"what is wrong"| problems["Problem list"]
```

**Theme** (`src/theme.rs`) is the only box that understands theme files, works out colours and sets the theme of gpui-component, which sets gpui-base's.

**Styled components** (`src/styled_components_for_mods.rs`) is the only box that knows gpui-component's parts. It holds our sizes, and the icons.

| Box | What changes at its edge |
|---|---|
| Mod finder | Also gives the text of `settings.json` and every copy of a theme, and notices when they change |
| Live reload | Hands that text to Theme, before it starts any mod |
| Core API | Adds `core/theme`, for view mods. Passes on a switch between light and dark to Theme |
| Layout | Asks Theme for colours and the font |
| Mod runtime | Is given the styled components when it starts |
| Problem list | Can hold problems about the theme |

## Steps

Each step also gets a checklist step in `test-config/` and a test that does it, and updates [the map](architecture.html).

### Step 1: one theme, buttons and icons (M)

- The Theme box, with `default-light` and `default-dark`, and `core/theme`. The browser starts light. `setAppearance` takes only `"light"` and `"dark"`, and isn't remembered after a restart yet.
- The Styled components box, with `Button` and `IconButton`, Inter and the Lucide icons.
- Layout uses the theme, apart from problems and notices.
- A short instruction in the [guide for mods](../.claude/skills/change-mod-writing/SKILL.md): use these components and icons, and get the colours with `getTheme()`. The text is [above](#which-colour-for-what). Where the theme files are is added in step 3, when changing them works.
- **A new mod in `test-config/`, `theme-toggle-panel`.** It has one `Button` that switches between `default-light` and `default-dark`, and nothing else:

```js
import { View, div } from "gpui-kit";
import { Button } from "core/ui";
import { getAppearance, setAppearance } from "core/theme";

export default class ThemeTogglePanel extends View {
  render() {
    const isDark = getAppearance() === "dark";
    return div().p(8).child(Button.new("toggle-theme")
      .label(isDark ? "Switch to light" : "Switch to dark")
      .on_click(() => setAppearance(isDark ? "light" : "dark")));
  }
}
```

- **A checklist step for it**, "Switch between dark and light", and a test with the same name in `src/connect_boxes/tests_of_test_config.rs`. The test presses the button twice. Each time, the colours of the button and of the panels must change, without any mod being started again.

**Done when** that test passes, and the button looks right in both themes when you try it with `./open-test-config.sh`.

### Step 2: the other components, and new vertical tabs (L)

- `ListRow`, `TextField` and `Switch`.
- `vertical-tabs` is redesigned, as described below.
- `address-bar` and the example `bookmarks-panel` only change to the theme, the components and the icons. They are laid out as before. Agents copy from them, so they must be right.

#### The redesign of `vertical-tabs`

It follows the "Vertical tabs" board of the [design](https://claude.ai/artifact/VRBY2E5jYuMHFMvHVYN4WX). **Everything it does today still works**: folders, pins, dragging, renaming, the menus and reopening a closed tab.

| Part | How it looks |
|---|---|
| Pinned tabs | Tiles at the top, 4 in a row, 48 high, with 8 between them, and a thin line below |
| New tab | A row with a plus, above the tabs. New here: today this mod has no button for it, only ⌘T works |
| Tabs | `ListRow`, 2 apart. The shown one is lifted, with its close button always there. Others show it under the mouse |
| Folders | A row like a tab, with a small arrow. Its tabs are moved in |
| Loading | A turning circle at the end of the row, instead of "…" |
| Bottom bar | `IconButton`s for a new folder and for reopening a closed tab |

**Left out, because it isn't this mod's job or doesn't exist:** back, forward, reload and the address, which `address-bar` has, spaces, "Ask your agent", and the sign for sound.

**The design shows an icon of each website, and the browser doesn't have those yet.** Until then, a small tile with the first letter of the website takes its place. Real ones need a change to the Web view and `core/tabs`, so they are a plan of their own.

**Pins that are tiles need new rules for dragging**: left and right in a row of tiles, instead of above and below.

#### Spacing in the main window (optional)

Only if it is easy: 8 between panels instead of the line of 1, and 8 around the page. You must still be able to drag there to resize. It is a change inside Layout. Rounded corners on pages aren't included.

**Done when** no shipped mod has a `#` colour, or text or emoji as an icon. A test keeps it so.

`vertical-tabs` also has a checklist step for each row of its table that isn't covered yet, and its existing tests still pass.

**Then the real test:** give an agent with only the guide and the types three requests, such as "add a panel with my recent downloads". Anything ugly is a fault in our components, the comments or the guide.

### Step 3: your own themes (M)

- `settings.json`, your `themes/`, extra colours, live reload, following macOS, and remembering `setAppearance`.
- A test that text in both standard themes has a contrast of at least 4.5.

**Done when** saving a theme changes the open window, with half-typed text still there. Look at the panels the agent made in step 2 in `default-light` and `default-dark`.

### Later

- **More components**, when mods need them.
- **Icons of websites**, in `vertical-tabs` and for every mod.

## What we tested

With TypeScript 5.9.3 and made-up types for `core/theme`, `getTheme().hoverr` was found as a mistake, and `cx.theme().colors.hoverr` was not.

We also worked out four presets with a script, with Herdr's colours, before the design was there. At 68%, `muted_foreground` on `secondary` in the light one had a contrast of 4.25, so the plan says 72%. Every other text pair we measured had at least 4.7.

**In a window without a screen**, with gpui-shell 0.13.0 and gpui-component 0.13.0, outside this repo:

- The design's buttons, rows and colours, made in a mod with Lucide icons, look almost the same as in the design.
- `Button` and `IconButton` of our own, from `core/ui`, work: a click, restyling, and a faded icon when disabled.
- Changing the theme of the open window changed them all. The mod was loaded once and drawn a second time, and a text field kept its text.
- With 19 colours set, a switch that is off could hardly be seen in the dark theme. So Theme must set that one too.

**Read in the source, not tried:** transparency is lost.

**Not known yet:** changing the font while the window is open, noticing a saved theme, following macOS, and how much larger the app gets.

## Decisions

| Question | Suggestion |
|---|---|
| Is a colour outside the theme an error in `check`? | **Decided on 13 December 2026: no.** The guide says to always use the theme |
| Are the names fixed? | **18 fixed names, and extra ones kept apart**, each with a fallback in the mod |
| Do we keep gpui-base's names, though `accent` is easy to misread? | **Yes.** Our own names would mean two lists, because gpui-base's parts use theirs |
| Is the font only in the theme, so that using your own font with a standard theme means copying that theme? | **Decided on 13 December 2026: yes** |
| How do mods name a colour? | **Decided on 13 December 2026:** `theme.primary`, after `const theme = getTheme()` |
| Does a change of theme need a restart? | **Decided on 13 December 2026: not if we can help it.** A restart is acceptable if something can't work without it |
| Does `check` warn when a mod keeps the result of `getTheme()`? | **Decided on 13 December 2026: no.** The guide says it |
| Can a mod restyle a styled component? | **Decided on 13 December 2026: yes** |
| Can mods also use gpui-component's own parts? | **No, only ours from `core/ui`**, so that there is one `Button` |
| How does a button with text look? | **32 high, `primary` for the main one and `secondary` for the rest.** The design has none, so look at it in step 1 |
| What are the two standard themes called? | **Decided on 13 December 2026:** `default-light` and `default-dark` |
| Can a mod switch between light and dark? | **Yes**, with `setAppearance`. `test-config/` gets a button for it in step 1 |
| Does the guide list common mistakes? | **Decided on 13 December 2026: not yet.** We don't know them |
| Do other themes ship with the app? | **Decided on 13 December 2026: no.** Only the two standard ones, and nothing in the window to choose one |
| Which mods are redesigned? | **Decided on 13 December 2026: only `vertical-tabs`** |
| What stands in for the icons of websites? | **A tile with the first letter** |
