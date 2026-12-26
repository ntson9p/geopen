// Algebra: formulas in the list, exact values, menus and what is said when there is no answer.
import { eq, near, ok, test } from "./lib.mjs";

/** The rows as they are read, without the kinds that only screen readers hear */
const rows = (t) => t.g((g) => [...g.shadowRoot.querySelectorAll(".row .txt")].map((r) => {
  const e = r.cloneNode(true);
  e.querySelector(".sr").remove();
  e.querySelector("br")?.replaceWith(" | ");
  return e.textContent;
}));
/** Exact values come when nothing moves. */
const quiet = async (t) => {
  await t.settle();
  await t.p.waitForTimeout(400);
};
const type = async (t, text) => {
  await t.el(".cmd input").first().fill(text);
  await t.p.keyboard.press("Enter");
  await t.settle();
};
const menu = async (t, row, ...labels) => {
  await t.el(".row .b").nth(row).click();
  for (const l of labels) await t.el(".pop .item").filter({ hasText: new RegExp(`^${l}$`) }).click();
  await t.settle();
};

test("results of algebra stand in the list", async (t) => {
  await t.run("f(x) = x^3 - 6x\ng(x) = Derivative(f)\nS = Solve(f(x) = 0)\nT = Expand((a + b)^2)\nn = Simplify(sqrt(8) + sqrt(2))\nU = Solve({x + y = 3, x y = 2}, {x, y})\nV = Solve(x^2 < -1)\nW = Solve(sin(x) = 1)");
  await quiet(t);
  eq(await rows(t), [
    "f(x) = x³ − 6x", "g(x) = 3x² − 6", "S = Solve(f(x) = 0) | x = −√6 or x = 0 or x = √6", "T = Expand((a + b)^2) | a² + 2ab + b²",
    "n = Simplify(sqrt(8) + sqrt(2)) | 3√2 ≈ 4.24", "U = Solve(x + y = 3, x * y = 2, x, y) | (x = 1 and y = 2) or (x = 2 and y = 1)",
    "V = Solve(x^2 < -1) | no solution", "W = Solve(sin(x) = 1) | x = π/2 + 2kπ, k ∈ ℤ",
  ]);
  await t.g((g) => g.setAttribute("lang", "vi"));
  await t.settle();
  const vi = await rows(t);
  eq([vi[2], vi[5], vi[6]], ["S = Solve(f(x) = 0) | x = −√6 hoặc x = 0 hoặc x = √6", "U = Solve(x + y = 3, x * y = 2, x, y) | (x = 1 và y = 2) hoặc (x = 2 và y = 1)", "V = Solve(x^2 < -1) | vô nghiệm"]);
  // There is nothing to show or hide in the drawing.
  eq(await t.g((g) => [...g.shadowRoot.querySelectorAll(".row")].map((r) => !!r.querySelector(".eye"))), [true, true, false, false, true, false, false, false]);
});

test("exact values stand in front of decimal numbers", async (t) => {
  await t.run("f(x) = x^2 - 2\nA = Root(f, 2)\nI = Integral(f, 0, 1)\nh(x) = f'(x)\np = 0.25 + 0.5");
  eq(await t.g((g) => ["A", "I", "h", "p", "f", "no"].map((n) => g.exact(n) ?? null)), ["(√2, 0)", "−5/3", "2x", null, null, null]);
  await quiet(t);
  eq((await rows(t)).slice(1), ["A = Root(f, 2) | (√2, 0) ≈ (1.41, 0)", "I = Integral(f, 0, 1) | −5/3 ≈ −1.67", "h(x) = f′(x) = 2x", "p = 0.25 + 0.5 | 0.75"]);
});

test("an exact value never stays behind", async (t) => {
  await t.run("a = 2\nf(x) = x^2 - a\nA = Root(f, 2)\nh(x) = a f'(x)");
  await quiet(t);
  eq((await rows(t)).slice(2), ["A = Root(f, 2) | (√2, 0) ≈ (1.41, 0)", "h(x) = a·f′(x) | 2f′(x) = 4x"]);
  // Between two frames, the old formula is gone already. On a slow machine, the new one can be there.
  const now = await t.g(async (g) => {
    g.set("a", 2.0001);
    await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    return [...g.shadowRoot.querySelectorAll(".row .exact")].map((e) => e.textContent);
  });
  ok(["", "(√20001/100, 0) ≈ "].includes(now[0]) && ["", " = 4.0002x"].includes(now[1]) && now.length === 2, String(now));
  await t.g((g) => g.set("a", 3));
  await quiet(t);
  eq((await rows(t)).slice(2), ["A = Root(f, 2) | (√3, 0) ≈ (1.73, 0)", "h(x) = a·f′(x) | 3f′(x) = 6x"]);
  await t.g((g) => g.undo());
  await quiet(t);
  ok(!(await rows(t))[2].includes("√3"));
});

test("algebra says why there is no formula", async (t) => {
  const say = async (cmd) => (await type(t, cmd), t.el(".err").first().textContent());
  ok((await say("Integral(e^(x^2))")).includes("Integral(e^(x^2), 0, 1)"));
  ok((await say("Solve(x sin(x) = 1)")).includes("Solve(x sin(x) = 1, -5, 5)"));
  ok((await say("Solve(a b = 1)")).includes("Solve(a b = 1, b)"));
  ok((await say("Derivative(a t^2)")).includes("Derivative(a t^2, t)"));
  eq(await t.names(), []);
  // What is proposed there works.
  await type(t, "S = Solve(x sin(x) = 1, -5, 5)");
  await type(t, "R = Solve(a b = 1, b)");
  eq((await rows(t)).map((r) => r.split("| ")[1]), ["x ≈ −2.77 or x ≈ −1.11 or x ≈ 1.11 or x ≈ 2.77", "b = 1/a, a ≠ 0"]);
  await t.g((g) => g.setAttribute("lang", "vi"));
  ok((await say("Integral(e^(x^2))")).startsWith("Không tìm được công thức"));
});

test("the menu of a function has algebra", async (t) => {
  await t.run("f(x) = (x + 1)(x - 2)");
  await menu(t, 0, "Algebra…", "Expand");
  await menu(t, 0, "Algebra…", "Antiderivative");
  await menu(t, 0, "Algebra…", "f\\(x\\) = 0");
  await quiet(t);
  const all = await rows(t);
  eq(all.length, 4);
  ok(all[1].endsWith("= x² − x − 2"), all[1]);
  ok(all[2].endsWith("= x³/3 − x²/2 − 2x") || all[2].includes("x³"), all[2]);
  ok(all[3].endsWith("| x = −1 or x = 2"), all[3]);
  // The same graph is not drawn a second time.
  eq(await t.g((g) => g.objects.map((o) => o.visible)), [true, false, true, true]);
  // A formula has only what makes sense for it.
  await t.el(".row .b").nth(3).click();
  const labels = await t.el(".pop .item").allTextContents();
  ok(!labels.includes("Show") && labels.includes("Rename…"), labels.join());
});

test("a slider may be called like the variable of a function", async (t) => {
  await t.run("s(t) = t^2 - 4\nt = 5");
  await menu(t, 0, "Algebra…", "s\\(t\\) = 0");
  await quiet(t);
  ok((await rows(t))[2].endsWith("| t = −2 or t = 2"), (await rows(t))[2]);
});

test("a formula has no style", async (t) => {
  await t.run("T = Expand((a + b)^2)\nA = (1, 2)");
  await t.el('.top [data-key="style"]').click();
  await t.el(".row .txt").nth(0).click();
  await t.settle();
  const card = () => t.el(".card").textContent();
  const none = await card();
  await t.el(".row .txt").nth(1).click();
  await t.settle();
  ok((await card()).length > none.length + 20, `${none} | ${await card()}`);
});

test("the input line proposes the forms of a command", async (t) => {
  const input = t.el(".cmd input").first();
  await input.pressSequentially("Deriv");
  await t.settle();
  const list = await t.el('[role="listbox"] [role="option"]').allTextContents();
  ok(list.some((l) => l.includes("(formula, number)")) && !list.some((l) => /\(o|\(any/i.test(l)), list.join(" | "));
});

test("letters stay letters in files", async (t) => {
  await t.run("E = Expand((a + b)^2)\na = 3\nF = Expand((a + b)^2)");
  await t.g((g) => g.load(g.save()));
  await t.settle();
  eq((await rows(t)).filter((r) => /^[EF]/.test(r)).map((r) => r.split("| ")[1]), ["a² + 2ab + b²", "b² + 6b + 9"]);
  near(await t.value("a"), 3);
});

test("what could mean two things is not guessed", async (t) => {
  const say = (line) => t.g((g, s) => { try { g.run(s); return g.objects.map((o) => o.value).join(); } catch (e) { return e.message; } finally { g.clear(); } }, line);
  for (const [line, want] of [
    ["A = (1,5; 2)", "(1.5, 2)"], ["Circle((0; 0); 2,5)", "x² + y² = 6.25"], ["(4; 60°)", "(2, 3.46)"], ["A(1; 2)", "(1, 2)"],
    ["A = (1, 5; 2)", "This can mean two things: 1, 5"], ["a = 2e+1", "This can mean two things: 2e+1. Write 2e + 1  /  2E+1"], ["y = asinx", "This can mean two things: asinx. Write a sin(x)  /  arcsin(x)"],
    ["(1, 2) + 1", "Wrong kind of object: point + number"], ["z = 2 + 3i", "Complex numbers cannot be used yet. If i is meant as a number, give it a value first"],
    ["r = 2sin(3θ)", "Curves in polar form cannot be drawn yet: r = 2sin(3θ)"],
    ["(cos(t), sin(t))", "Curves with a parameter cannot be drawn yet. If a point is meant, give the letter a value first: (cos(t), sin(t))"],
  ]) eq(await say(line), want, line);
  // In the input line nothing is made of it, not even a slider.
  const input = t.el(".cmd input").first();
  for (const [line, want] of [["r = 2sin(3θ)", 0], ["(1,5; 2)", 1]]) {
    await input.fill(line);
    await input.press("Enter");
    await t.settle();
    eq((await t.names()).length, want, line);
  }
});

test("limits are written and answered as on paper", async (t) => {
  await t.run("f(x) = (2x + 1)/(x - 3)\nk = Limit(f, ∞)\nl = lim(x→0) sin(3x)/x\nm = Limit(f, 3)\nn = Limit(1/x^2, 0)\nd = Limit((a^x - 1)/x, x, 0)\nw = Limit(sin(x), ∞)");
  await quiet(t);
  eq(await rows(t), [
    "f(x) = (2x + 1)/(x − 3)", "k = Limit(f(x), ∞) | 2", "l = Limit(sin(3 * x) / x, x, 0) | 3", "m = Limit(f(x), 3) | ? (3⁻: −∞; 3⁺: ∞)", "n = Limit(1 / x^2, 0) | ∞",
    "d = Limit((a^x - 1) / x, x, 0) | ln(a)", "w = Limit(sin(x), ∞) | ?",
  ]);
  // Why there is none
  const say = () => t.g((g) => g.shadowRoot.querySelector(".said").textContent);
  await type(t, "Limit(1/x, 0)");
  ok(/two sides differ/.test(await t.g((g) => g.shadowRoot.textContent)), await say());
  await type(t, "1/x + ∞");
  ok((await t.el(".cmd .err").textContent()).includes("Limit(1/x, ∞)"), "∞ is no number");
  await t.el(".cmd input").first().fill("");
  await menu(t, 0, "Algebra…", "Limit for x → ∞");
  eq((await rows(t)).at(-1).split(" | ")[1], "2");
  await t.g((g) => g.setAttribute("lang", "vi"));
  await type(t, "lim_{x→+∞} e^(1/x)");
  eq((await rows(t)).at(-1).split(" | ")[1], "1");
});
