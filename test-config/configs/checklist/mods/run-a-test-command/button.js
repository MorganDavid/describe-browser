// Adds a button to example.com. A click asks the background code to run the test command,
// because only that code can ask the browser. The page shows what came back.

addButton();

function addButton() {
  // When you save this file, it runs again in pages that are already open.
  document.querySelector("#run-a-test-command")?.remove();
  const box = document.createElement("div");
  box.id = "run-a-test-command";
  const button = document.createElement("button");
  button.textContent = "Run the test command";
  const result = document.createElement("pre");
  button.addEventListener("click", async () => {
    result.textContent = "Waiting…";
    const answer = await browser.runtime.sendMessage({ runTestCommand: true });
    result.textContent = answer.error
      ? `Refused: ${answer.error}`
      : `Exit code ${answer.exitCode}. It printed: ${answer.stdout}`;
  });
  box.append(button, result);
  document.body.prepend(box);
}
