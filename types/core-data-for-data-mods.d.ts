declare module "core/data" {
  // For data mods only.

  /**
   * What a data mod exports. Put this above it, so that `check` finds mistakes:
   * `/** @satisfies {import("core/data").DataMod} *\/`
   *
   * Queries and actions get one object, or nothing. That and what they return is plain data.
   * Write `@param` and `@returns` above each, because `check` uses them in views too. Each, and
   * each event, gets 10 seconds. `await` everything: once one has finished, nothing can be
   * saved or changed.
   */
  export interface DataMod {
    /** Views read these. Those in use run again by themselves after each action. They must not change anything. */
    queries?: { [name: string]: (queryArguments: any) => any };
    /** Keys, menu items and other mods run these, as `<mod>.<action>`. They run one at a time, and may change things. */
    actions?: { [name: string]: (actionArguments: any) => any };
    /**
     * Run when something happens, one at a time and between actions. They may change
     * things too. Every data mod that lists an event gets it, in no promised order.
     */
    events?: Events;
    /** What the browser asks before it goes on. Only for that: to hear what happened, use events. */
    decisions?: Decisions;
  }

  /**
   * Saves one object, or several at once. Several are all saved, or none of them.
   * Only in actions and events. `await` it, or you won't hear that it failed.
   *
   * Without an `id` it is new, and what you get back has one. With an `id` it
   * replaces what was saved, so include the fields that stay the same:
   * `saveItem({ ...item, colour })`.
   *
   * What is saved belongs to the name of the mod and survives a restart, so a renamed mod
   * starts empty. Mods with that name read it in every config, so keep fields you don't
   * know. If there are several kinds of item, give each a `type`.
   */
  export function saveItem<Item extends object>(items: Item[]): Promise<(Item & { id: string })[]>;
  export function saveItem<Item extends object>(item: Item): Promise<Item & { id: string }>;
  /** What was saved with this `id`, or `null` if there is nothing. */
  export function getItem(id: string): Promise<any>;
  /**
   * Everything this data mod saved, in the order it was first saved. Fails above 10,000 items.
   * There are no indexes: to find something, filter it here. Read it again each time, unless a
   * query runs at every key typed: then keep a copy, and change it whenever you save. To sort,
   * save a time or position, and never use the `id`.
   *
   * With `newest`, only that many of the items saved last, still in that order, however many
   * there are. Saving an item again doesn't make it newer.
   *
   * Old items lack the fields that you add later, so fill those in: `({ colour: null, ...item })`.
   * Never rename a field, or change what it means.
   */
  export function getAllItems(options?: { newest?: number }): Promise<any[]>;
  /** Deletes one item, or several at once. Only in actions and events. One that has gone is fine. */
  export function deleteItem(id: string | string[]): Promise<void>;
  /**
   * Waits this many milliseconds, at most 9,000. `await` it. An action or event gets 10
   * seconds in total, and the others wait for it meanwhile.
   */
  export function wait(milliseconds: number): Promise<void>;
  /** A new GUID, for something inside an item. Don't sort by it. */
  export function newId(): string;
}
