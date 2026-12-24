// Runs the command that mod.json declares, with arguments that this code chooses. Each one
// reaches /bin/echo as it is: no shell runs it, so "$(…)" and ";" are only letters.

const TEST_COMMAND = {
  command: "echoTestCommand",
  arguments: ["Hello from /bin/echo.", "$(not a shell); rm -rf ~"],
};

browser.runtime.onMessage.addListener((message, sender, reply) => {
  if (!message?.runTestCommand) return;
  browser.runtime
    .sendNativeMessage("describe", TEST_COMMAND)
    .then((answer) => reply(answer), (error) => reply({ error: error.message }));
  return true;
});
