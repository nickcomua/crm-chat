// Research probe, not part of the app: does Google's own check (BotGuard)
// run without a browser? See ../botguard-re.md.
//
// Fetches a public challenge and Google's own script, logged out, and runs
// that script unchanged in jsdom. It pretends nothing: no browser's name, no
// made-up signals. The result is measured, never printed, kept or sent; that
// one comes out says nothing about whether Google would take it.
//
//   npm i --prefix <scratch> jsdom && node mint-offline.mjs <scratch>
import { createRequire } from "node:module";
import { resolve } from "node:path";
import vm from "node:vm";

const { JSDOM } = createRequire(resolve(process.argv[2], "package.json"))("jsdom");
// The public page's own names, the same for everyone (crates/gmessages/src/check.js).
const KEY = "AIzaSyBGb5fGAyC-pRcRU6MUHb__b_vKha71HRE";

const config = await (await fetch("https://messages.google.com/web/config")).json();
const check = config[3][0].find((flag) => flag?.[0] === "E7HgEf")[1][2];
const said = await (
  await fetch("https://waa-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/Create", {
    method: "POST",
    headers: { "content-type": "application/json+protobuf", "x-goog-api-key": KEY },
    body: JSON.stringify([check]),
  })
).json();
const parts =
  said[0] ??
  JSON.parse(Buffer.from(Buffer.from(said[1], "base64").map((byte) => byte + 97)).toString("utf8"));
const [address, program, name] = [parts[2]?.[3], parts[4], parts[5]];
// Some checks bring the script along instead of naming its address.
const script = address
  ? await (await fetch(new URL(address, "https://www.google.com/"))).text()
  : parts[1].find((part) => typeof part === "string");

// jsdom loads nothing from the network: images and scripts of the page stay out.
const page = new JSDOM("<!doctype html><body></body>", {
  url: "https://messages.google.com/robots.txt",
  runScripts: "outside-only",
  pretendToBeVisual: true,
});
const context = page.getInternalVMContext();
vm.runInContext(script, context);

const begun = performance.now();
const token = await vm.runInContext(
  `new Promise((done) => {
    const nothing = () => {};
    window[${JSON.stringify(name)}].a(${JSON.stringify(program)},
      (snapshot) => snapshot(done, [{ deviceId: "0".repeat(64), salt: "0".repeat(64) }]),
      true, undefined, nothing, [[], []], undefined, false, [nothing, nothing, nothing, nothing]);
  })`,
  context,
);
console.log({
  browser: page.window.navigator.userAgent,
  script: { from: address ?? "inline", bytes: script.length },
  program: program.length,
  // "!" begins a result; "E:" an error in its place.
  kind: token[0] === "!" ? "result" : token.slice(0, 80),
  length: token.length,
  ms: Math.round(performance.now() - begun),
});
page.window.close();
