const told = new Set();

function waiting() {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return list.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
}

function minutes(terminal) {
  return terminal.since ? Math.floor((Date.now() - terminal.since) / 60000) : 0;
}

const limit = () => Number(weavr.settings().limit);

weavr.view(() => {
  const list = waiting();
  return ui.scroll(
    { pad: 12, gap: 8 },
    ui.text(list.length ? `${list.length} waiting` : "Nobody waits", { weight: "bold" }),
    list.map((terminal) =>
      ui.row(
        { gap: 8, pad: 8, back: "raised", radius: 6, press: () => weavr.go(terminal) },
        ui.sign(terminal.state),
        ui.text(terminal.name, { grow: true, cut: true }),
        ui.text(`${minutes(terminal)} min`, { size: 12, colour: minutes(terminal) >= limit() ? "warning" : "muted" }),
      ),
    ),
  );
});

weavr.on("command", (id) => {
  const [first] = waiting();
  if (id === "longest" && first) weavr.go(first);
});

function look() {
  const late = waiting().find((terminal) => minutes(terminal) >= limit() && !told.has(`${terminal.id} ${terminal.since}`));
  if (!late) return;
  told.add(`${late.id} ${late.since}`);
  weavr.notify(late.name, `Waits for ${minutes(late)} minutes.`);
}

setInterval(look, 20000);
