// What is dragged with the mouse, and where it would go. It draws nothing. Each function says whether
// something changed that can be seen, so that the bar is only drawn again if it has to be.

import { planDropInHorizontalTabs } from "core/component-library";

/** How far the mouse must go, so that a click with an unsteady hand moves nothing. */
const PIXELS_BEFORE_DRAGGING = 5;

/**
 * @typedef {{ id: string, part: "before" | "after" | "inside" }} Target
 * @typedef {{ type: "tab" | "folder", id: string, folder?: string | null, pinned: boolean }} Item
 */

export class Dragging {
  constructor() {
    this.letGo();
  }

  /**
   * The mouse went down on a tab or folder. It isn't dragged until the mouse has moved.
   * @param {string} id
   * @param {{ local_position?: { x: number }, bounds?: { width: number } }} press
   */
  hold(id, { local_position, bounds }) {
    this.letGo();
    this.heldId = id;
    this.grabbedAt = local_position?.x ?? 0;
    this.heldWidth = bounds?.width ?? 0;
  }

  letGo() {
    /** The ID of what is held with the mouse. @type {string | null} */
    this.heldId = null;
    /** Whether it has moved far enough. */
    this.isDragging = false;
    /** Where it would go. @type {Target | null} */
    this.target = null;
    /** Where the mouse is in the bar, and where it first was. */
    this.mouseX = 0;
    /** @type {number | null} */
    this.startX = null;
    /** How far from the left of the item the mouse went down, and how wide that is. */
    this.grabbedAt = 0;
    this.heldWidth = 0;
  }

  /** @param {number} mouseX @returns {boolean} */
  follow(mouseX) {
    if (this.heldId === null || mouseX === this.mouseX) return false;
    this.mouseX = mouseX;
    this.startX ??= mouseX;
    if (Math.abs(mouseX - this.startX) >= PIXELS_BEFORE_DRAGGING) this.isDragging = true;
    return this.isDragging;
  }

  /**
   * Over an item, the mouse is before it, behind it, or in it if it is a folder.
   * @param {Item[]} items
   * @param {Item} item
   * @param {{ local_position: { x: number }, bounds: { width: number } }} mouse
   * @returns {boolean}
   */
  aimAtItem(items, item, { local_position, bounds }) {
    if (!this.isDragging) return false;
    const share = local_position.x / bounds.width;
    const held = items.find(({ id }) => id === this.heldId);
    if (item.type === "folder" && held?.type === "tab" && share > 0.25) {
      return this.aim(items, { id: item.id, part: "inside" });
    }
    return this.aim(items, { id: item.id, part: share < 0.5 ? "before" : "after" });
  }

  /**
   * @param {Item[]} items
   * @param {Target} target Ignored if nothing can go there.
   * @returns {boolean}
   */
  aim(items, target) {
    if (!this.isDragging) return false;
    const possible = planDropInHorizontalTabs(items, this.heldId, target) ? target : null;
    if (possible?.id === this.target?.id && possible?.part === this.target?.part) return false;
    this.target = possible;
    return true;
  }
}
