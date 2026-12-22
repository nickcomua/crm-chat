// Asks Google's own check (BotGuard) for its result, on a page of
// messages.google.com. Google's code is loaded from Google each time; nothing
// of it is in this app, and nothing the check reads is changed here.
// `ASK` is { bind, value, person }: what the result is for, and whether it
// waits until a person has clicked in the page.
// Run again and again, it starts once a page, and says how it stands and at
// which step: as its value, and to the window where that listens. null: the
// window is not on Google Messages (yet).
((ask) => {
  const SITE = "messages.google.com";
  const KEPT = "crmChatCheck";
  if (location.hostname !== SITE || !document.documentElement) return null;
  if (window[KEPT]) return window[KEPT];
  const told = (window[KEPT] = { state: "busy", step: "settings", why: "", token: "", salt: "" });
  const tell = (news) => {
    Object.assign(told, news);
    window.webkit?.messageHandlers?.[KEPT]?.postMessage(JSON.stringify(told));
  };
  // A click of the person's own, not one a program made.
  const clicked = new Promise((done) => {
    const heard = (event) => event.isTrusted && done();
    window.addEventListener("click", heard, { capture: true, passive: true });
  });

  const json = async (address, options) => {
    const answer = await fetch(address, options);
    if (!answer.ok) throw new Error("HTTP " + answer.status + " from " + new URL(address, location.href).host);
    return answer.json();
  };

  // What the page of Messages for web is told as it opens: who is logged in,
  // and which check that page has to run.
  const settings = async () => {
    const said = await json("/web/config", { credentials: "include" });
    const flags = said?.[3]?.[0] ?? [];
    const check = flags.find((flag) => flag?.[0] === "E7HgEf")?.[1]?.[2];
    if (!check) throw new Error("the page names no check");
    return { check, account: said?.[4]?.[1] };
  };

  // Google's answer comes plain, or as base64 of bytes moved by 97.
  const challenge = async (check) => {
    const said = await json("https://waa-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/Create", {
      method: "POST",
      headers: {
        "content-type": "application/json+protobuf",
        // The page's own, the same for everyone.
        "x-goog-api-key": "AIzaSyBGb5fGAyC-pRcRU6MUHb__b_vKha71HRE",
        "x-user-agent": "grpc-web-javascript/0.1",
      },
      body: JSON.stringify([check]),
    });
    let parts = said?.[0];
    if (!parts && typeof said?.[1] === "string") {
      const moved = atob(said[1]);
      const bytes = new Uint8Array(moved.length);
      for (let i = 0; i < moved.length; i++) bytes[i] = moved.charCodeAt(i) + 97;
      parts = JSON.parse(new TextDecoder().decode(bytes));
    }
    // Where the code is, or the code itself.
    const [address, text] = [parts?.[2]?.[3], parts?.[1]?.[5]];
    const [program, name] = [parts?.[4], parts?.[5]];
    if (!(address || typeof text === "string") || !program || !name) {
      throw new Error("the check came in a form not known here");
    }
    return { address: address && new URL(address, "https://www.google.com/"), text, program, name };
  };

  const load = ({ address, text }) =>
    new Promise((done, failed) => {
      // Google's own code, from Google only: there, or in its answer.
      if (address && (address.protocol !== "https:" || !/(^|\.)(google|gstatic)\.com$/.test(address.hostname))) {
        failed(new Error("the check is not at Google"));
        return;
      }
      const script = document.createElement("script");
      const nonce = document.querySelector("script[nonce]")?.nonce;
      if (nonce) script.nonce = nonce;
      const as = (it) => it;
      const rule = window.trustedTypes?.createPolicy("crm-chat-check", { createScriptURL: as, createScript: as });
      if (address) {
        script.src = rule ? rule.createScriptURL(address.href) : address.href;
        script.onload = done;
        script.onerror = () => failed(new Error("the check did not load"));
      } else {
        script.text = rule ? rule.createScript(text) : text;
      }
      document.documentElement.appendChild(script);
      if (!address) done();
    });

  const hash = async (text) => {
    const sum = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
    return [...new Uint8Array(sum)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
  };

  const run = async () => {
    const { check, account } = await settings();
    tell({ step: "account" });
    if (!account) throw new Error("nobody is logged in there");
    const value = ask.value ?? account;
    tell({ step: "challenge" });
    const { program, name, ...code } = await challenge(check);
    tell({ step: "load" });
    // The page may have run a check of its own, by the same name but perhaps
    // of another day: only the very same code is taken for this one.
    // A text that the page's rules hold back fails without a word.
    const there = code.address && [...document.scripts].some((script) => script.src === code.address.href);
    const before = window[name]?.a;
    if (!there || !before) await load(code);
    const start = window[name]?.a;
    if (typeof start !== "function" || (!code.address && start === before)) throw new Error("the check did not load");
    tell({ step: "run" });
    const nothing = () => {};
    const snapshot = await new Promise((done) => {
      window[name].a(program, done, true, undefined, nothing, [[], []], undefined, false, [nothing, nothing, nothing, nothing]);
    });
    // It has seen the page so far, and sees the click too.
    if (ask.person) {
      tell({ state: "waiting" });
      await clicked;
      tell({ state: "busy" });
    }
    const salt = crypto.randomUUID().toUpperCase();
    const about = { [ask.bind]: await hash(value + salt), salt: await hash(salt) };
    const token = await new Promise((done) => snapshot(done, [about]));
    if (typeof token !== "string" || !token) throw new Error("the check gave no result");
    tell({ state: "done", token, salt });
  };

  tell({});
  run().catch((error) => tell({ state: "failed", why: String(error?.message ?? error) }));
  return told;
})(ASK)
