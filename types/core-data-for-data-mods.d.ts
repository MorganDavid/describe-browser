declare module "core/data" {
  // For data mods only.

  /**
   * What a data mod exports. Put this above it, so that `check` finds mistakes:
   * `/** @satisfies {import("core/data").DataMod} *\/`
   */
  export interface DataMod {
    /** Views read these. They run again by themselves, and must not change anything. */
    queries?: { [name: string]: (queryArguments: any) => any };
    /** Views ask for these. They run one at a time, and may change things. */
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
   * replaces what was saved, so include the fields that stay the same.
   */
  export function saveItem<Item extends object>(items: Item[]): Promise<(Item & { id: string })[]>;
  export function saveItem<Item extends object>(item: Item): Promise<Item & { id: string }>;
  /** What was saved with this `id`, or `null` if there is nothing. */
  export function getItem(id: string): Promise<any>;
  /** Everything this data mod saved, in the order it was first saved. At most 10,000. */
  export function getAllItems(): Promise<any[]>;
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
