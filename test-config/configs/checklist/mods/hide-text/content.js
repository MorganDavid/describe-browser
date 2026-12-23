// Adds a button to example.com that hides and shows the text. It is the simplest
// site mod that uses both a script and a style.

addButton();

function addButton() {
  // When you save this file, it runs again in pages that are already open.
  document.querySelector("#hide-text-button")?.remove();
  const button = document.createElement("button");
  button.id = "hide-text-button";
  const page = document.documentElement;
  const showLabel = () => {
    const isHidden = page.classList.contains("hides-the-text");
    button.textContent = isHidden ? "Show the text" : "Hide the text";
  };
  button.addEventListener("click", () => {
    page.classList.toggle("hides-the-text");
    showLabel();
  });
  showLabel();
  document.body.append(button);
}
