// Shows the key of macOS in a login field once you are in it. It runs in a world of its own,
// so the page can't see or change it. See src/web/native_password_manager.rs.
(() => {
  // Only by what the website says about a field. Nothing is guessed from names.
  const LOGIN_FIELDS =
    'input[type="password"]:not([autocomplete~="new-password"]), input[autocomplete~="username"]';
  const PASSWORD_FIELDS = 'input[type="password"]:not([autocomplete~="new-password"])';
  const FIELDS_FOR_TEXT =
    'input:not([type]), input:is([type="text"], [type="email"], [type="tel"], [type="number"], [type="password"])';

  // Looks at a field only when you enter it, so it also works for those that come later.
  addEventListener("focusin", (event) => {
    const field = event.composedPath()[0];
    if (field instanceof HTMLInputElement && field.matches(LOGIN_FIELDS)) {
      field.autofillButtonType = "credentials"; // Only this world has it.
    }
  }, true);

  const canBeFilled = (field) =>
    field instanceof HTMLInputElement && field.matches(FIELDS_FOR_TEXT)
    && !field.disabled && !field.readOnly && field.checkVisibility() && field.offsetWidth > 0;

  const findFocusedElement = () => {
    let focused = document.activeElement;
    while (focused?.shadowRoot?.activeElement) focused = focused.shadowRoot.activeElement;
    return focused;
  };

  // The browser calls this before it opens the password manager. After a click on the key,
  // macOS only knows which field to fill if that gets the focus again. Without a field that
  // you are in, it takes the first one for a password. Returns whether there is one.
  globalThis.focusFieldToFill = () => {
    const focused = findFocusedElement();
    if (focused instanceof HTMLIFrameElement) return true; // You are in a field of a frame.
    const field = canBeFilled(focused)
      ? focused
      : [...document.querySelectorAll(PASSWORD_FIELDS)].find(canBeFilled);
    if (!field) return false;
    field.blur();
    field.focus();
    return findFocusedElement() === field;
  };
})();
