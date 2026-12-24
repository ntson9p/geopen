// The page inside the frame. See embed.html.
const figure = document.createElement("geo-pen");
for (const [k, v] of new URLSearchParams(location.search)) {
  if (["view", "readonly", "toolbar", "panel", "controls", "theme", "lang", "src", "axes", "grid"].includes(k)) figure.setAttribute(k, v);
}
// A % that is not part of a code stays as it is.
const decode = (s) => s.replace(/(%[0-9a-f]{2})+/gi, (m) => {
  try {
    return decodeURIComponent(m);
  } catch {
    return m;
  }
});
if (location.hash.length > 1) figure.textContent = decode(location.hash.slice(1));

const calls = ["run", "load", "save", "set", "value", "svg", "undo", "redo", "clear", "fit", "look", "select", "delete", "setStyle"];
const send = (m) => parent !== window && parent.postMessage(m, "*");

figure.addEventListener("ready", () => send({ geopen: "ready" }));
figure.addEventListener("change", (e) => send({ geopen: "change", dragging: e.detail.dragging }));
addEventListener("message", async (e) => {
  const m = e.data;
  if (e.source !== parent || !m || !calls.includes(m.geopen)) return;
  try {
    await figure.ready;
    send({ geopen: "result", id: m.id, value: figure[m.geopen](...(m.args ?? [])) });
  } catch (x) {
    send({ geopen: "result", id: m.id, error: x.message, key: x.key });
  }
});
document.body.append(figure);
