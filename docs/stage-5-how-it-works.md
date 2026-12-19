# How the window layout works

This describes the code as built in [stage 5](10-mvp.md#stage-5-the-layout-m). For every box, see the [black box map](architecture.html). For the file's format, see [the layout file](05-ui.md#the-layout-file).

In short: `layout.json` says where each mod and the page go. The **Layout** box reads it, gives every mod a panel, and draws everything. Nothing outside that box knows where things sit.

## 1. The boxes, and what crosses between them

Only the boxes that take part in the layout are shown. They never look for each other: `src/connect_boxes.rs` makes them and passes these things along.

```mermaid
flowchart LR
    files[("Your setup folder,<br/>then the shipped files")]
    finder["Mod finder<br/>src/mod_finder.rs"]
    layout["Layout<br/>src/layout.rs"]
    runtime["Mod runtime<br/>src/mod_runtime.rs"]
    browser["Browser<br/>src/browser.rs"]
    screen["The window"]

    files --> finder
    finder -->|"text of each layout.json"| layout
    layout -->|"panels: an ID and a mod name each"| finder
    finder -->|"folders of each mod"| runtime
    runtime -->|"one view for each panel"| layout
    browser -->|"the shown page's view"| layout
    layout -->|"everything in its panel"| screen
```

The finder doesn't know what the text means. The Layout doesn't know where files are, or what a mod does.

## 2. From `layout.json` to a window

```mermaid
flowchart TB
    start(["The browser starts"]) --> yours{"Is there a layout.json<br/>in your setup folder?"}
    yours -->|"yes"| checkYours{"Does it make sense?"}
    yours -->|"no"| checkShipped{"Does the shipped one<br/>make sense?"}
    checkYours -->|"yes"| panels["List the panels"]
    checkYours -->|"no: keep the error"| checkShipped
    checkShipped -->|"yes"| panels
    checkShipped -->|"no: keep the error"| onlyPage["Use the page alone"]
    onlyPage --> panels
    panels --> startMods["For each panel, find its mod and start it.<br/>If a mod fails, its panel says why"]
    startMods --> openTab["Open the first tab"]
    openTab --> draw["Draw the rows and columns.<br/>Put each view in its panel, and the page in its area"]
    draw --> errors{"Was a layout refused?"}
    errors -->|"yes"| withError(["The window, with the errors at the top"])
    errors -->|"no"| window(["The window"])
```

- One mistake refuses the whole file, so you never get half a layout.
- A setting the browser doesn't know is ignored, with a warning in the terminal and in `describe-browser config-problems`.
- Saving `layout.json` moves things at once, and mods that only moved keep their state. If it is refused, the layout on screen stays.
- A panel with `hidden` gets a running mod too. It just isn't drawn.

## 3. Dragging the line between two panels

```mermaid
sequenceDiagram
    actor You
    participant Layout
    participant Mods
    participant Page as Web page

    You->>Layout: Press on the line
    Note over Layout: Remember where the pointer is
    loop Each time the pointer moves
        You->>Layout: Move
        Layout->>Layout: Stay within min and max
        Layout->>Layout: Draw a blue line there
        Note over Mods,Page: Nothing is resized
    end
    You->>Layout: Let go, even over the page
    Layout->>Layout: Give one side more space and the other less
    Layout->>Mods: New size, once
    Layout->>Page: New size, once
    Note over Layout: Kept until you quit or save layout.json
```

- Pages are resized once because heavy ones can't keep up. [We measured it](research/two-page-test.md).
- Dragging never runs a mod's code.
- The line listens to the whole window, because a page would otherwise hide the release from it.
- If the release is missed, the drag is cancelled and nothing changes.
