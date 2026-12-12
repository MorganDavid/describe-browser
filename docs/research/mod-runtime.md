# Mod language and runtime

Research date: 2026-12-12. Read from source only; nothing was built, run or measured.

Sources:

- `gpui-kit` at `e4017e9` (crate `gpui-shell` 0.13.0), a shallow clone
- `herdr-app` at `3b155aa` (crate `herdr-shell` 0.7.1), a shallow clone

Path shorthand used below:

- `gpui-kit:S/` = `gpui-kit/crates/shell/src/`
- `herdr-app:H/` = `herdr-app/crates/herdr-shell/src/`

Sections marked **Fact** were read in source. **Inference** is my reasoning from those facts. **Recommendation** is opinion.

Where `docs/gpui-shell.md` and the source disagree, the source wins. The doc is stale in places: it says QuickJS has "no JIT" (`gpui-kit/docs/gpui-shell.md:448-460`) while the crate depends on `quickjs-jit-runtime` (`gpui-kit/crates/shell/Cargo.toml`), and it says `fetch` and `TextEncoder` are open questions although both exist.

---

## Short answer (Recommendation)

1. Vendor **upstream** `gpui-shell` at a pinned commit, with a small patch stack. Do not take Herdr's copy; port five or six of its ideas.
2. Run all trusted mods in **one JS runtime and one context**. This is what makes `import { useBookmarks } from "mod:bookmarks"` return live functions.
3. Add a **mod graph** in Rust: a cross-mod import resolver, dependent reloads, and a way to run a provider's function under the provider's identity. None of this exists today.
4. Write mods in **TSX with function components and hooks**. Transpile in Rust at module load. Write the hooks layer in JS over the builder API, shipped with the core, with a few Rust hooks.
5. Treat capabilities as consent and accident protection, not security. Untrusted mods, if ever wanted, need a separate runtime at least, and really a separate process.

---

## 1. Lifecycle: JS source to GPUI element

### Fact

| Step | What happens | Evidence |
|---|---|---|
| Load | `load_app` resolves the folder, writes `.d.ts` files, registers a new module generation, reads the entry file, evaluates it | `gpui-kit:S/engine/quickjs/mod.rs:2197-2262` |
| Entry contract | The default export must be an object (a class extending `View`). Module evaluation must finish synchronously, so no top-level await | `gpui-kit:S/engine/quickjs/mod.rs:2269-2301` |
| Construct | The object is built with `init` deferred, then a `ScriptView` GPUI entity is made, then `init(props, cx)` runs with that entity as owner | `gpui-kit:S/engine/quickjs/mod.rs:2352-2407`, `View` class at `:6875-6882` |
| Render | `render(cx)` is called once per invalidation. Builder calls (`div().gap(8).child(...)`) each record one operation into a Rust arena; the JS object only holds an `__id` | `gpui-kit:S/engine/quickjs/mod.rs:5243-5256`, prelude `:5800-5910` |
| Publish | The arena is moved whole into a `RenderSnapshot` | `gpui-kit:S/engine/quickjs/mod.rs:3111-3189` (take at `:3166`) |
| Materialize | Rust walks the snapshot and builds fresh GPUI elements. No JS runs. The snapshot survives and can be replayed | `gpui-kit:S/materialize.rs:746-768`, `:821` onward |
| Clean frames | GPUI's cached-view path skips even materialization when the view is clean | `gpui-kit:S/root.rs:937`, `gpui-kit:S/view.rs:1-23` |

**There is no diffing.** A dirty view re-runs its whole `render` and the whole description is replaced. The arena is taken, not patched (`mod.rs:3166`). The structure comparison in `view.rs:262-305` only feeds a metric; nothing acts on it. The doc rejects a retained tree with a reconciler on purpose (`gpui-kit/docs/gpui-shell.md:909-925`).

**What triggers a script render** (`gpui-kit:S/view.rs:176-198`, `:337-360`):

- `cx.notify()` from an event or a task. It sets `dirty` and notifies GPUI; several calls before a frame give one rebuild.
- `ScriptView::refresh` from Rust. A bare GPUI `cx.notify()` on the entity only repaints.
- Hot reload (`replace_object`).
- A theme change.

Hover, focus, cursor blink, plain scrolling and native animations do not run JS.

**Exception: lazy lists.** `v_virtual_list`, `uniform_list` and `list` call a JS row renderer from inside layout, every frame they are drawn (`gpui-kit:S/materialize.rs:13-57`). Those rows may not register callbacks, create state or notify.

**Granularity is the view.** `cx.new(Class, props)` makes a nested `ScriptView` with its own dirty flag and snapshot. A parent rebuild does not re-run a clean child (`gpui-kit/docs/gpui-shell.md:3578-3612`).

**Callbacks** (`gpui-kit:S/runtime.rs:247-310`, `gpui-kit:S/engine/quickjs/mod.rs:3915-3975`):

- `.on_click(fn)` stores the JS function in a callback arena and records only an id.
- The ids belong to the snapshot. Dropping the snapshot frees them (`gpui-kit:S/snapshot.rs:152-165`).
- A view keeps one previous snapshot, so a click aimed at the last frame still lands (`view.rs:56-64`).
- Dispatch pushes a call frame with the view, the policy and the app generation, calls the function, then drains the promise queue.

**Lifetimes a mod author sees:**

- An element can be used once.
- A `cx` from `render` or an event is invalid after that call. The `cx` from `init`, `cx.spawn` and `cx.timer` is an async flavour that stays usable (`gpui-kit:S/engine/quickjs/mod.rs:9778-9818`).
- Description depth is limited to 64 levels (`gpui-kit:S/spec.rs:38`).

**Cost, from upstream's own doc, not re-measured:** 443 nodes cost 1.4 ms to describe and 0.7 ms to materialize, on one machine in a release build (`gpui-kit/docs/gpui-shell.md:3522-3560`).

---

## 2. Isolation and failure

### Fact: who shares what

- One `ShellRuntime` owns **one QuickJS runtime and one context** (`gpui-kit:S/engine/quickjs/mod.rs:1386-1473`, created at `:1677-1765`).
- A host may load many apps into one `ShellRuntime`. `PluginManager::load` takes one shared runtime and loads each plugin into it (`gpui-kit:S/plugin.rs:1740-1780`).
- Separate VMs are possible with `ShellRuntime::new_isolated()` (`gpui-kit:S/engine/quickjs/mod.rs:1621`). They still share the process and the UI thread (`gpui-kit/docs/gpui-shell.md:650-673`).
- Herdr uses **one VM per window for all mods** (`herdr-app/src/window.rs:641`, load at `:2123-2160`). Link handlers are the exception: each click gets a throwaway VM (`herdr-app:H/engine/quickjs/mod.rs:1573-1602`).
- JS always runs on the **UI thread**. There is no `Worker`. Async Rust host functions do their slow half on a background thread (`gpui-kit:S/host_modules.rs:495-535`).

### Fact: limits

| Limit | Upstream | Herdr |
|---|---|---|
| Render and list rows | 2 s | 50 ms |
| Event handler or task step | 5 s | 500 ms |
| Module load | 10 s | 5 s |
| Memory | **none** | 256 MiB per VM |
| JS stack | 1 MiB | 1 MiB |
| Promise jobs per drain | 100,000 | same |
| Outstanding tasks per VM | 1,024 | same |
| Module size | 8 MiB | same |

Evidence: `gpui-kit:S/engine/quickjs/sandbox.rs:747-824`, `:913-957`; `herdr-app:H/engine/quickjs/sandbox.rs:400-445`; `set_interrupt_handler` at `gpui-kit:S/engine/quickjs/mod.rs:1724` (no `set_memory_limit` beside it) and `herdr-app:H/engine/quickjs/mod.rs:1851-1853`; `gpui-kit:S/engine/quickjs/scheduler.rs:476-479`, `:1517`; `gpui-kit:S/engine/quickjs/mod.rs:55`.

Limits are constants. No per-mod budget and no public setting was found. Memory is per VM, so it cannot be charged to one mod.

### Fact: what happens on failure

| Failure | Result | Evidence |
|---|---|---|
| Throw in `render` | Last good snapshot stays, with an error banner over it. Not retried until the next invalidation | `gpui-kit:S/view.rs:262-305`, `:375-400` |
| Throw in the first render | Full error surface in that view | same |
| Throw in an event handler | Logged with the JS stack. State changes already made stay | `gpui-kit:S/engine/quickjs/mod.rs:3970-3974` |
| Rejected promise in `cx.spawn` | Logged with the stack | `gpui-kit:S/engine/quickjs/scheduler.rs:548-580`, `:699` |
| Infinite loop | Window freezes until the budget ends, then the call is cut off. JS `catch` cannot swallow it | `sandbox.rs:913-957`, test at `sandbox.rs:1322` |
| Broken reload | Old view keeps running. The error shows as a banner | `gpui-kit:S/watch.rs:494-567`, `view.rs:186-193` |
| Endless promise chain during nested-view creation | **The whole VM is disabled for good**, so every mod in it dies | `gpui-kit:S/engine/quickjs/scheduler.rs:222-269`, `mod.rs:2181-2191` |

Two details on broken reloads:

- The new module's top-level code has already run by the time it fails, so side effects on `globalThis` stay. Herdr warns its users about this (`herdr-app/defaults/AGENTS.md`, section "Mods").
- After `render` throws "not a function", the runtime **renders a second time** to produce a better message (`gpui-kit:S/engine/quickjs/mod.rs:5214-5237`).

### Fact: sharing hazards in one context

- `Object`, `Array`, `Function`, `String` and `Number` prototypes are frozen; `eval` and function constructors are removed (`sandbox.rs:169-220`).
- `globalThis` itself is not frozen by that code, and the runtime's own `__*` helpers are ordinary globals. A mod can overwrite them.

### Inference

- A bad mod can freeze the browser's chrome for seconds under upstream's defaults. Herdr's numbers are closer to what a browser wants. A debug build is slower, so budgets may need to differ there.
- The VM-wide shutdown is the worst case for one shared VM. The host must detect it and start a new VM.

---

## 3. Modules and sharing between mods

### Fact: what works today

- ES modules, static and dynamic `import`, work inside one mod folder.
- Resolver order is fixed in code: component catalog, standard modules, built-ins, host modules, then the app's files (`gpui-kit:S/engine/quickjs/mod.rs:1691-1718`).
- Relative imports may not leave the mod folder. The path is canonicalised first, so a symlink does not help (`mod.rs:5597-5709`).
- Bare names resolve only to built-ins, host modules or **Git dependencies** declared in `gpui-shell.json` (`mod.rs:5611-5629`, `docs/gpui-shell.md:3095-3122`).
- **Mod A cannot import mod B.** Upstream lists this as an open question: "Can a script define modules other plugins can import? ... Reuse within one plugin only, until there is evidence otherwise" (`docs/gpui-shell.md:4612-4614`).
- A Git dependency is not a shared instance. Resolved names carry the importing app's generation (`?v=N`, `mod.rs:5704-5708`), so two mods importing the same package get two copies with separate state.
- Upstream reloads and second copies of one mod also get separate module instances. Herdr added a code cache so copies of one mod share module-level state until the source changes (`herdr-app:H/engine/quickjs/mod.rs:1660-1664`, `code_cache.rs`).

### Fact: live sharing is already used, by a side door

Herdr's `files` and `changes` mods share a live `Map`, holding task handles, through a global:

```js
// The panels share data in one VM, but their host tasks belong to separate copies.
const scans = globalThis[Symbol.for("herdr.repoStatus.v2")] ??= new Map();
```

`herdr-app/defaults/mods/changes/main.js:5-6`, `herdr-app/defaults/mods/files/main.js:7`.

So live objects and functions do cross between mods in one context. The code also shows the trouble: lines 8-50 exist mostly to handle the owner of a shared task closing or reloading.

Herdr's official channel is `shared(key)` / `setShared(key, value)`: JSON values in a Rust store, persisted, with readers re-rendered on change (`herdr-app/src/mods.rs:601-612`, `:1645-1659`).

### Fact: authority and ownership follow the caller, not the function

This is the key trap for `useBookmarks()`.

- The current policy comes from the top call frame (`gpui-kit:S/scope.rs:361-368`).
- `localStorage`, file access and host modules all read that policy (`gpui-kit:S/engine/quickjs/host.rs:67`, `:939`; `gpui-kit:S/host_modules.rs:945`).
- `cx.spawn` and timers default to the current view as owner (`gpui-kit:S/engine/quickjs/scheduler.rs:1595-1627`).
- A nested view made from another mod's class takes the **parent's** policy (`gpui-kit:S/engine/quickjs/mod.rs:2493-2538`).

So if Tabs calls a function from Bookmarks, then inside that function `localStorage` is Tabs' storage, and any task started is cancelled when the Tabs view closes.

Notifying another mod's view is also blocked: `cx.notify(entity)` requires the same policy and app generation (`mod.rs:998-1011`, `:2597-2640`), and upstream's async `cx.notify()` hits whichever view is running now, not the one that captured it (`mod.rs:9778-9818`). Herdr fixed the second for tasks: its task `cx` remembers its owner (`herdr-app:H/engine/quickjs/mod.rs:9775-9805`).

### Fact: reload behaviour

- A reload re-reads every module of that one app under a new generation, builds the new view, then swaps the JS object behind the same GPUI entity. The old generation's tasks and entities are released (`gpui-kit:S/watch.rs:494-567`).
- JS state is lost. Upstream has no save and restore across reloads (`watch.rs:275-283`).
- There is no notion of a dependent, so nothing propagates.
- Old modules are **never freed** until the context goes (`mod.rs:5506-5515`). Herdr measures VM memory and, at 75% of its ceiling, starts a new VM and reloads all mods (`herdr-app/src/window.rs:360-362`, `:4926-4960`, `:4973-5022`).

### What `import { useBookmarks } from "mod:bookmarks"` needs (Inference)

1. **Resolver.** A new step in the loader chain that maps `mod:<id>` to that mod's *current* module generation, not the importer's.
2. **Start order.** Load providers first. Detect cycles and missing mods, with a readable error.
3. **Run as provider.** Provider functions must run under the provider's policy, with an owner that outlives any one consumer view. This needs a Rust primitive, e.g. `runAs(modId, fn)`, applied automatically to exported functions.
4. **Headless mods.** A data mod has no view. Today an entry must export a `View` class and tasks want a view owner. `owner: null` exists as an opt-out.
5. **Cross-mod invalidation.** A token for "mark this view dirty", safe to hold and to call from another mod's call frame. `ScriptView::refresh` already does the Rust half.
6. **Reload propagation.** See below.
7. **Types.** TypeScript needs `paths` from `mod:bookmarks` to the provider's source.

### Reload propagation options

| Option | How | For | Against |
|---|---|---|---|
| **Reload dependents** | Reload the provider and everything that imports it, in order, then swap all at once or none | Normal ES module semantics; types, constants and components all work | Dependents lose JS state |
| Stub exports | Each export is a stub that looks up the provider's current function on every call, as host modules already do (`S/engine/quickjs/host_modules.rs:1-45`) | Dependents keep running | Only functions work; constants, classes and hook state break quietly |

Recommendation: reload dependents. Make it cheap by keeping durable state in a Rust-owned store.

### One context versus message passing

| | One context | One context per mod, messages between |
|---|---|---|
| Share functions, hooks, components | Yes | No; only plain data |
| `useBookmarks()` | Ordinary function | Generated proxy over snapshots and async commands |
| Put one mod's component inside another | Yes | Only by mounting a whole view |
| Synchronous reads while rendering | Yes | Only from a local copy |
| Fault isolation | Weak | Better for heap and globals; the UI thread is still shared |
| Security boundary | None | Partial; upstream itself says separate VMs are not a sandbox (`docs/gpui-shell.md:650-673`) |
| Memory limit per mod | No | Yes |
| Unload and reload | Leaks until VM restart | Drop the context |
| Agent-friendliness | High: it is just an import | Lower: two programming models |

QuickJS can also put several contexts in one runtime and pass objects between them. Upstream does not do this: `ShellRuntime` holds exactly one context. Not explored further.

**Recommendation:** one context. "Mods can do anything, and share hooks" and "mods are isolated" pull in opposite directions, and the product brief asks for the first. Keep the Rust store as the only durable source of truth, so a VM restart is cheap.

---

## 4. Hooks, reactivity and JSX

### Fact

- **No signals, no observe, no hooks.** The doc says so directly: "there are no signals here, no `useState`, and no dependency arrays. Change state, then call `cx.notify()`" (`gpui-kit/docs/gpui-shell.md:1589-1602`).
- The JS `Entity` handle offers only `set_props` and `release`. It cannot be read or observed (`gpui-kit:S/engine/quickjs/mod.rs:6581-6587`, `gpui-kit:S/typings.rs:1328-1331`). Input-like states do have `.on("change", ...)`.
- **JSX is refused on purpose**, because it needs a compile step (`docs/gpui-shell.md:193-195`, `:338-343`). No transpiler exists in either repo. Only `.js` and `.mjs` are watched (`gpui-kit:S/watch.rs:75`) and only exact paths or `.js` are tried (`mod.rs:5635`).
- Herdr built coarse reactivity **in Rust**. Each mod copy's host module records which keys it reads; changing a key bumps a revision; copies that read it are refreshed (`herdr-app/src/mods.rs:755-786`, `:915-1015`; `herdr-app/src/window.rs:2161-2182`). This needs no VM change, and is a good base for core state such as tabs and page titles.

### Can a React-like layer sit on top? (Inference)

Yes. It is simpler than React, because there is no host tree to patch:

```text
TSX --Rust transpile--> jsx(type, props) --JS layer--> builder calls --> existing snapshot path
```

- `jsx()` returns a plain object.
- The layer walks the result, matches function components to their previous instance by position and `key`, and keeps hook state there.
- Host tags become builder calls: `<div gap={8}>` becomes `div().gap(8)`.
- Each top-level mod is one generated `class extends View` whose `render` runs the walk.

It can start as pure JS. Parts that already fit:

- `init` receives an async `cx`, which the layer can keep for `notify`.
- Promise jobs queued during `render` are drained afterwards in a task scope for that view (`gpui-kit:S/engine/quickjs/scheduler.rs:271-300`, `mod.rs:3176-3186`). That is a natural place to run effects.

### What is hard

1. **Nothing can be created during render.** Nested views, input states, focus handles and subscriptions are all refused (`mod.rs:10832-10844`, `entity_api.rs:979`, `:1333`, `:1612`). So `useInput()` cannot simply create its handle on first render. Either create it in an effect and render twice, or patch Rust to allow creation under a hook owner. This is the largest mismatch.
2. **Re-render size.** `setState` rebuilds the whole `ScriptView`. For per-component updates, component boundaries must become nested `ScriptView`s, which meets problem 1 again. Memoised components save JS work but must still record their nodes, because the arena is replaced each time.
3. **Lazy lists.** Rows render during layout and cannot register `onClick` or use hooks. `items.map(i => <Row onClick=... />)` works in a plain list but not in a virtual one. The layer needs a `<VirtualList>` with list-level handlers, and clear errors. Upstream already offers list-level row dispatch.
4. **Double render and throws.** Because of the "not a function" retry and transactional renders, hook state must be staged and committed only on success.
5. **Element identity.** Elements without an `.id()` take identity from their position in the tree (`docs/gpui-shell.md:1118-1135`), so a conditional sibling can shift animation or active state. The layer should set ids from component path and `key`.
6. **Cross-mod subscriptions.** Needs the invalidation token from section 3.
7. **Error positions.** Today a reported line is a source line because nothing is compiled (`docs/gpui-shell.md:4182-4184`). TSX needs source maps applied where stacks are formatted (`describe_value` and `tidy_stack`, `mod.rs:10868-10952`). Agents depend on this.
8. **Two ways to write UI.** Upstream warns about splitting into two dialects (`docs/gpui-shell.md:915-925`). Pick TSX as the only documented style; keep the builder API as the escape hatch.
9. **npm React will not just work.** There is no DOM, `setTimeout` throws, and prototypes are frozen. Write a small layer instead of porting React.

### Transpiling in Rust

**Fact** (crates.io, 2026-12-12): `oxc` 0.162.0, MIT, declares Rust 1.98. `swc_core` 86.0.2, Apache-2.0.

**Inference:**

- The hook point is small: `read_module_source` and its two callers (`mod.rs:2197-2262`, `:5711-5725`), plus the extension lists above.
- Either crate removes types and compiles JSX in-process, so no Node is needed.
- Both release breaking versions often. Pin exactly, and hide it behind one function: `(path, source) -> (js, source map)`.
- Transpiling does not type-check. Type errors need `tsc` or similar, run by the agent.
- I did not test that either crate's output runs in this QuickJS build, or measure compile time or binary size.

**Recommendation:** `oxc`, for the smaller API and MIT licence, unless its Rust version requirement is a problem; then `swc`.

### Suggested shape

A sketch only. `core/store`, `mod:` imports and the `column`/`text` tags do not exist yet.

```tsx
// mods/bookmarks/main.tsx
import { createStore } from "core/store";

const store = createStore("bookmarks", { items: [] });

export function useBookmarks() {
  const items = store.use((s) => s.items);
  return { items, add: (b) => store.set((s) => ({ items: [...s.items, b] })) };
}
```

```tsx
// mods/vertical-tabs/main.tsx
import { useBookmarks } from "mod:bookmarks";

export default function Tabs() {
  const { items } = useBookmarks();
  return <column gap={4}>{items.map((b) => <text key={b.url}>{b.title}</text>)}</column>;
}
```

`createStore` binds to the mod that created it. That avoids the "wrong `localStorage`" problem for the common case, even before `runAs` exists.

---

## 5. Capabilities

### Fact

- Grants: read and write folders, commands to execute, network hosts, per-method and per-path HTTP rules, storage, clipboard read and write, exit, named environment variables (`gpui-kit:S/capability.rs:30-41`, `:149-157`). The default is nothing.
- A `Policy` bundles the grant, the storage file and the host modules. Each view holds one, and each call frame carries it, including across `await` (`gpui-kit:S/policy.rs:1-45`, `:60-112`).
- It is truly per app inside one VM: two plugins can hold different grants at the same time.
- The manifest `gpui-shell.json` requests capabilities. `PluginManager::load` requires a host callback to approve them (`gpui-kit:S/plugin.rs:1740-1780`).
- Not built: prompts, remembered decisions, asking again on update (`docs/gpui-shell.md:3285-3300`).
- Host modules have no per-function grant. `PluginManager` gives every plugin the same set (`docs/gpui-shell.md:3256-3263`). A host building its own policies can vary it per app.

**Herdr effectively turns this off.** Every mod gets read on the home folder, write on the app folder, unrestricted commands, unrestricted network, storage and clipboard (`herdr-app/src/mods.rs:1732-1749`). Its guide states "Mods are trusted code" (`herdr-app/defaults/AGENTS.md:1516`). It still builds one policy per copy, for identity: props, storage file and host module (`herdr-app/src/mods.rs:1776-1797`). It uses its own `mod.json`, not upstream's manifest.

### Inference

With live sharing in one context, capabilities cannot be a security boundary. A mod can call another mod's functions, change shared objects or replace globals. They still help to show the user what a mod asks for, to catch mistakes by an agent, and to block by default.

### Recommendation

- Use one policy per mod for identity from day one.
- Declare capabilities in the manifest, show them at install, and grant broadly for mods the user or their agent wrote.
- Say plainly that mods are trusted code. For a browser this matters more than for a terminal: a mod that can reach pages can read logged-in sessions.

---

## 6. Host modules: Rust to JS

### Fact

```rust
HostModule::new("tabs")
    .function("list", |_args| Ok(HostValue::...))          // sync, UI thread
    .async_function("load", |args| Ok(async move { ... })) // returns a promise
    .component("WebPage", |args, window, cx| element)      // a Rust-built element
    .declarations("export function list(): Tab[]; ...")    // TypeScript text
```

API at `gpui-kit:S/host_modules.rs:411-600`; arguments for components at `gpui-kit:S/component.rs:51-73`.

- JS imports it as an ES module: `import { list } from "tabs"`.
- Values are null, bool, number, string, array and object only. **JS functions are refused as arguments** (`gpui-kit:S/engine/quickjs/host_modules.rs:386-396`). Nesting is capped at 16 and arrays at 10,000 items (`:81`, `:88`).
- A host function may not call back into JS (`gpui-kit:S/host_modules.rs:71-85`, `:956-965`).
- The sync half can reach GPUI's `App` through `with_current_app`. Herdr also exports `with_current`, which adds the `Window` (`herdr-app:H/lib.rs:129`); upstream does not (`gpui-kit:S/lib.rs`, `pub use scope::...`).
- Each import is a stub that looks the function up on every call, under the calling frame's policy.
- `validate` compares declared names with registered names, but not their types (`gpui-kit:S/host_modules.rs:649-715`).
- Events to JS: there is no push. Herdr uses a promise loop, `await nextCommand()`, for commands (`herdr-app/src/mods.rs:1677-1680`) and a refresh for data.

### Inference for the browser

- `.component()` is the natural way to place a `WKWebView` in a mod's layout: JS returns `WebPage.new(id, props)` and Rust owns the native view.
- Keep page state (url, title, loading) in Rust and expose it as tracked reads in Herdr's style.
- A synchronous decision by a mod, such as "may this navigation proceed?", does not fit, because host code cannot call JS and wait inline from within a host call. Rust can start a JS call from its own event, as click dispatch does, but there is no public generic entry point. Treat it as async, as WebKit's policy callbacks allow.
- Upstream already has a `WebView` component over `wry`, but its `webview` feature switches the whole runtime to the GPUI Fast fork (`gpui-kit/crates/shell/Cargo.toml`, features; `docs/gpui-shell.md:2309-2356`). Calling `WKWebView` directly avoids that: build with `default-features = false, features = ["gpui-pre", "quickjs"]`.

---

## 7. Upstream versus Herdr's copy

### Fact

- Herdr's copy began at upstream commit `1ccf011`. Its README says it is now Herdr's own code and "upstream improvements are ported by behavior rather than merged" (`herdr-app/crates/herdr-shell/README.md`).
- `vendor/PATCHES.md` does **not** list changes to `herdr-shell`. It covers the vendored GPUI, `gpui-base` and QuickJS crates. In-crate changes carry `HERDR:` comments, but not all do; `code_cache.rs` and `lifecycle.rs` have none.
- Size: upstream's `src` is about 113,500 lines of Rust, of which 19,200 are the component catalog. Herdr's is about 84,300.
- A plain `diff -r` of the files present in both `src` trees gives 19,725 changed lines: 13,765 only upstream, 5,960 only in Herdr. This excludes files that exist on one side. Much of it is upstream moving ahead since the fork, not Herdr's work. The exact Herdr-only delta needs the `1ccf011` tree, which the shallow clone lacks.
- Unchanged: `scope.rs`.

**What Herdr added that matters here:**

| Change | Evidence |
|---|---|
| JIT off: upkeep on the main thread grew with each loaded copy and froze the window for seconds | `herdr-app:H/engine/quickjs/mod.rs:1787-1803` |
| `memory_share()` and `replace_default()` for a VM restart | same file, `:2147-2166` |
| `reload_now()`, so one OS file watcher serves all mods | `herdr-app:H/watch.rs:442-463` |
| Task `cx` bound to its owner view | `H/engine/quickjs/mod.rs:9775-9833` |
| Code cache shared by copies of a mod | `H/engine/quickjs/code_cache.rs` |
| `async close(cx)` on views, with a deadline | `H/engine/quickjs/lifecycle.rs` |
| Link check and one-off module calls | `H/engine/quickjs/mod.rs:1538-1602` |
| Native looping animation, code editor, zoom, side mouse buttons | `HERDR:` comments |

**What upstream has that Herdr lacks:** per-path HTTP grants, streaming child processes, text encoding, description and nested-view depth guards, better errors, the component catalog, `bundle`, and JIT 0.14.

**Coupling:** `herdr-shell` calls GPUI methods that exist only in Herdr's patched GPUI (`Div::on_paint`, `Window::observe_mouse_event`; `herdr-app:H/materialize.rs:2363-2381`, `herdr-app/vendor/PATCHES.md:46`), plus patched `gpui-base` APIs (`PATCHES.md:179-193`). Taking it means taking that vendored stack too.

**Upstream extension points.** The runtime cannot be configured from outside for the resolver chain, the source transform, the JIT or the time budgets. The interpreter-only constructor is test-only (`gpui-kit:S/engine/quickjs/mod.rs:1630-1640`). The mod graph and TSX therefore require a patched copy.

**Licences:** all `gpui-kit` crates and `herdr-app` are Apache-2.0. `quickjs-jit` is MIT. Keep the licence texts and mark changed files. Not legal advice.

### Recommendation

Vendor upstream, pinned, using Herdr's "replay discipline": one clean import commit, then one commit per patch (`herdr-app/vendor/PATCHES.md`, top).

Patch list, smallest first:

1. Configurable budgets, memory limit and JIT on/off.
2. `memory_share`, `replace_default`, `reload_now` (port from Herdr).
3. Owner-bound task `cx` and a holdable view-invalidation token.
4. Source-transform hook, extra extensions, source-mapped stacks.
5. Mod resolver with dependency reporting.
6. `runAs` a mod, and headless mod owners.
7. State creation under a hook owner during render.

Offer 1 to 4 upstream as general hooks; each one accepted is one patch fewer. Upstream is active (crates.io shows a new minor version almost every week since 0.9.0 on 2026-11-02, up to 0.13.0 on 2026-12-07), so expect merge work. Its docs also warn that the API is experimental and may change between minor releases.

Not recommended: depending on the published crate unpatched (blocks mod imports and TSX), or writing a runtime from scratch (the arena, materializer, scheduler and entity lifetimes are the hard-won parts).

---

## 8. `check`, types and hot reload: what is reusable

### Fact

**`check`**

- Opens a hidden window, loads the app, runs `init`, renders once, materializes once, exits 0 or 1. `--print-spec` prints the description tree (`gpui-kit:S/host.rs:924-1010`, `gpui-kit:S/plugin.rs:1510-1600`).
- It does not run layout, paint, lazy rows, nested view renders, events or later async states (`plugin.rs:1512-1519`).
- `init` runs for real with live powers. Herdr exposes `checking()` so mods can skip side effects (`herdr-app/src/mods.rs:43-50`, `:1751-1759`).
- Herdr reuses the checker with its own host module installed (`herdr-app/src/main.rs:115-135`).

**Types**

- `gpui-kit.d.ts` is generated from the same tables that drive the runtime, including registered host modules and components (`gpui-kit:S/typings.rs`, `gpui-kit:S/lib.rs` `type_declarations`). It is also written on load by default, with a `jsconfig.json`; `set_editor_files(false)` stops that (`mod.rs:2019`, `:2199-2206`).
- Host module types are hand-written strings, with only the names checked.

**Agent guide**

- Upstream generates one for coding agents (`gpui-kit:S/host/agents.md`). Herdr ships a 1,539-line `AGENTS.md`, rewritten on each start, next to the type files (`herdr-app/src/mods.rs:79-113`).
- Herdr's `herdr-app shot` saves a picture of the window so an agent can look at its result (`herdr-app/defaults/AGENTS.md:67-76`).

**Hot reload**

- Upstream polls each app folder every 250 ms with a 200 ms debounce (`DEFAULT_DEBOUNCE` and `POLL_INTERVAL` in `gpui-kit:S/watch.rs`).
- Herdr uses one OS watcher and skips mods whose contents did not change (`herdr-app/src/window.rs:4905-4920`).

### What to reuse

| Part | Verdict |
|---|---|
| Hidden-window check | Reuse. Add: load dependencies, render nested views, run `tsc`, use a fake page and fake state |
| `.d.ts` generation | Reuse for the builder API. Add JSX element types generated from the same tables |
| Safe swap on reload | Reuse. Extend from one app to a set of mods |
| Polling watcher | Replace with one OS watcher plus `reload_now` |
| Agent guide, `shot`, `checking()` | Copy the idea |

For hand-written type text, prefer generating host-module types from Rust types, so agents never see a wrong signature.

---

## Risks and unknowns, most important first

1. **Creating state inside render.** Whether patch 7 can be done without breaking the rules that stop leaks and re-entry. The hooks design depends on it. Prototype this first.
2. **Reloading a set of mods atomically** in one VM, with old generations still referenced by live closures. Nobody has built this here.
3. **Speed of the extra layer.** The JSX walk adds objects and calls on top of upstream's 1.4 ms for 443 nodes, perhaps without the JIT. Not measured. The target to test is a sidebar with several hundred tabs.
4. **JIT on or off.** Herdr's freeze was on 0.12. Its notes say two needed fixes were still missing in 0.14.1 (`herdr-app/vendor/PATCHES.md:138-143`). Version 0.14.2 exists and was not checked. Start with the JIT off.
5. **Memory growth while an agent edits.** Each save leaks the old modules, multiplied by the number of dependents. VM restart must be invisible, so no important state may live only in JS.
6. **One stuck mod freezes the chrome.** Budgets limit this, they do not remove it.
7. **Transpiler fit**: output compatibility with this QuickJS, source maps, build size.
8. **Upstream pace.** Frequent breaking releases and a move toward GPUI Fast in default features.

## First prototype

One branch of vendored upstream, two mods, no browser:

1. `.tsx` loads through the transpiler, and a thrown error shows the right TSX line.
2. `useState`, `useEffect` and `useInput` work in one mod.
3. `bookmarks` exports `useBookmarks()` and `tabs` imports it. Adding a bookmark redraws `tabs`.
4. Saving `bookmarks` reloads both. A broken save changes nothing on screen.
5. Closing the `tabs` view does not stop work `bookmarks` started.
6. 500 rows render within the frame budget, with the JIT off.

If 2 or 4 fails, revisit the language choice before building any browser feature.
