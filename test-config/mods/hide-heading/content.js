// Adds a button to example.com that hides and shows the heading. It is the simplest
// site mod that uses both a script and a style.

addButton();

function addButton() {
  // When you save this file, it runs again in pages that are already open.
  document.querySelector("#hide-heading-button")?.remove();
  const button = document.createElement("button");
  button.id = "hide-heading-button";
  const page = document.documentElement;
  const showLabel = () => {
    const isHidden = page.classList.contains("hides-the-heading");
    button.textContent = isHidden ? "Show the heading" : "Hide the heading";
  };
  button.addEventListener("click", () => {
    page.classList.toggle("hides-the-heading");
    showLabel();
  });
  showLabel();
  document.body.append(button);
}
