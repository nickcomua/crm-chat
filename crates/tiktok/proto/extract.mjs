// Rebuilds im_proto.proto from TikTok's web client.
//
// TikTok's messages page loads a remote module (manifest:
// https://www.tiktok.com/module_meta/messages-vmok/vmok-manifest.json). One of
// its chunks holds the protobufjs static code for the `im_proto` namespace:
// the chunk with many `new a.im_proto.` decoders. This script parses that
// chunk into a syntax tree (the code is never run), reads every message's
// decoder (field numbers, names, types, repeated and map fields, required
// fields) and every enum, and writes the messages `spec.json` asks for, with
// everything they use.
//
// usage (from the repository root, after `npm ci` in web/):
//   node crates/tiktok/proto/extract.mjs <chunk.js> crates/tiktok/proto/spec.json crates/tiktok/proto/im_proto.proto
// then regenerate the Rust bindings:
//   TIKTOK_REGENERATE=1 cargo test -p crm-chat-tiktok proto::
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import url from "node:url";

const here = path.dirname(url.fileURLToPath(import.meta.url));
// acorn comes with the web shell's dependencies; WEB_NODE_MODULES points at
// another checkout's when this one has none.
const require = createRequire(path.join(process.env.WEB_NODE_MODULES ?? path.join(here, "../../../web/node_modules"), "/"));
const acorn = require("acorn");

const [, , input, specPath, output] = process.argv;
if (!output) {
  console.error("usage: node extract.mjs <chunk.js> <spec.json> <out.proto>");
  process.exit(2);
}
const source = fs.readFileSync(input, "utf8");
const spec = JSON.parse(fs.readFileSync(specPath, "utf8"));
const ast = acorn.parse(source, { ecmaVersion: "latest", sourceType: "script", allowHashBang: true });

function visit(node, fn) {
  if (!node || typeof node.type !== "string") return;
  fn(node);
  for (const key of Object.keys(node)) {
    const v = node[key];
    if (Array.isArray(v)) for (const c of v) visit(c, fn);
    else if (v && typeof v.type === "string") visit(v, fn);
  }
}
const on = (node, handlers) => visit(node, (n) => handlers[n.type]?.(n));

const NAMESPACES = new Set(["im_proto", "im_conv_core_ext", "im_conv_setting_ext"]);
const SCALARS = new Set([
  "int32", "int64", "uint32", "uint64", "sint32", "sint64", "fixed32", "fixed64",
  "sfixed32", "sfixed64", "bool", "string", "bytes", "double", "float",
]);

// a.im_proto.Frame.ExtendedEntry -> "im_proto.Frame.ExtendedEntry"
function typePath(node) {
  const parts = [];
  while (node.type === "MemberExpression" && !node.computed) {
    parts.unshift(node.property.name);
    node = node.object;
  }
  if (node.type === "Identifier") parts.unshift(node.name);
  const i = parts.findIndex((p) => NAMESPACES.has(p));
  return i < 0 ? null : parts.slice(i).join(".");
}

// e.int64() -> "int64"; a.im_proto.X.decode(e, e.uint32()) -> ".im_proto.X"
function valueType(node) {
  if (!node || node.type !== "CallExpression" || node.callee.type !== "MemberExpression") return null;
  const name = node.callee.property.name;
  if (SCALARS.has(name) && node.arguments.length === 0) return name;
  if (name === "decode") {
    const p = typePath(node.callee.object);
    if (p) return "." + p;
  }
  return null;
}

const isTag = (n) => n && n.type === "BinaryExpression" && n.operator === ">>>" && n.right.type === "Literal" && n.right.value === 3;

function analyzeCase(body, result) {
  let out = null;
  const inner = {};
  const program = { type: "Program", body: body.map((b) => (/Statement|Declaration/.test(b.type) ? b : { type: "ExpressionStatement", expression: b })) };
  on(program, {
    SwitchStatement(s) {
      for (const c of s.cases) {
        if (!c.test) continue;
        for (const st of c.consequent) {
          if (st.type === "ExpressionStatement" && st.expression.type === "AssignmentExpression") inner[c.test.value] = valueType(st.expression.right);
        }
      }
    },
    AssignmentExpression(a) {
      const l = a.left;
      if (l.type !== "MemberExpression") return;
      if (l.computed && l.object.type === "MemberExpression" && l.object.object.type === "Identifier" && l.object.object.name === result) {
        out = { name: l.object.property.name, map: true };
      } else if (!l.computed && l.object.type === "Identifier" && l.object.name === result) {
        const t = valueType(a.right);
        if (t && !out) out = { name: l.property.name, type: t };
      }
    },
    CallExpression(c) {
      if (c.callee.type === "MemberExpression" && c.callee.property.name === "push") {
        const o = c.callee.object;
        if (o.type === "MemberExpression" && o.object.type === "Identifier" && o.object.name === result) {
          const t = valueType(c.arguments[0]);
          if (t) out = { name: o.property.name, type: t, repeated: true };
        }
      }
    },
  });
  if (out?.map) {
    out.key = inner[1];
    out.value = inner[2];
  }
  return out;
}

const decodes = [];
const encodes = [];
const iifes = [];
const namespaces = [];

function analyzeDecode(fn, start, end) {
  let messagePath = null;
  let result = null;
  on(fn.body, {
    VariableDeclarator(d) {
      if (!messagePath && d.init?.type === "NewExpression") {
        const p = typePath(d.init.callee);
        if (p) {
          messagePath = p;
          result = d.id.name;
        }
      }
    },
  });
  if (!messagePath) return;
  const required = [];
  on(fn.body, {
    Literal(l) {
      const m = typeof l.value === "string" && /^missing required '(\w+)'$/.exec(l.value);
      if (m) required.push(m[1]);
    },
  });
  // The field dispatch: a switch on (tag >>> 3), or for one field an `if` or `?:`.
  const dispatches = [];
  on(fn.body, {
    SwitchStatement(s) {
      if (isTag(s.discriminant)) dispatches.push({ start: s.start, cases: s.cases.filter((c) => c.test).map((c) => ({ n: c.test.value, body: c.consequent })) });
    },
    ConditionalExpression(c) {
      if (c.test.type === "BinaryExpression" && c.test.operator === "==" && isTag(c.test.left)) dispatches.push({ start: c.start, cases: [{ n: c.test.right.value, body: [c.consequent] }] });
    },
    IfStatement(c) {
      if (c.test.type === "BinaryExpression" && c.test.operator === "==" && isTag(c.test.left)) {
        dispatches.push({ start: c.start, cases: [{ n: c.test.right.value, body: c.consequent.type === "BlockStatement" ? c.consequent.body : [c.consequent] }] });
      }
    },
  });
  dispatches.sort((a, b) => a.start - b.start);
  const fields = (dispatches[0]?.cases ?? []).map(({ n, body }) => {
    const field = analyzeCase(body, result);
    if (!field) throw new Error(`${messagePath}: cannot read field ${n}`);
    return { number: n, ...field };
  });
  decodes.push({ start, end, path: messagePath, fields, required });
}

visit(ast, (node) => {
  if (node.type !== "AssignmentExpression" || node.left.type !== "MemberExpression" || node.left.computed) return;
  const prop = node.left.property.name;
  const r = node.right;
  if (prop === "decode" && r.type === "FunctionExpression") analyzeDecode(r, node.start, node.end);
  if (prop === "encode" && r.type === "FunctionExpression") encodes.push({ start: node.start, text: source.slice(r.start, r.end) });
  if (NAMESPACES.has(prop)) namespaces.push({ start: node.start, end: node.end, name: prop });
  if (r.type === "CallExpression" && /FunctionExpression/.test(r.callee.type) && r.arguments.length === 0) {
    const head = source.slice(r.start, Math.min(r.end, r.start + 200));
    iifes.push({ start: r.start, end: r.end, name: prop, isEnum: /Object\.create\(\w+\);return/.test(head), node: r });
  }
});

const innermost = (ranges, start, end) => ranges.filter((m) => m.start < start && end <= m.end).sort((a, b) => a.end - a.start - (b.end - b.start))[0];

const messages = {};
const messageRanges = [];
for (const d of decodes) {
  const owner = innermost(iifes.filter((i) => !i.isEnum), d.start, d.end);
  messages[d.path] = { fields: d.fields, required: d.required };
  if (owner) messageRanges.push({ start: owner.start, end: owner.end, path: d.path });
  // Packed repeated numbers: the encoder forks once before its loop.
  const enc = encodes.filter((e) => e.start < d.start && (!owner || e.start > owner.start)).pop();
  for (const f of d.fields) {
    if (enc && f.repeated && !f.type.startsWith(".") && f.type !== "string" && f.type !== "bytes") {
      f.packed = enc.text.includes(`uint32(${(f.number << 3) | 2}).fork();for`);
    }
  }
}

const enums = {};
for (const i of iifes.filter((x) => x.isEnum)) {
  const values = [];
  on(i.node, {
    AssignmentExpression(a) {
      if (a.left.type === "MemberExpression" && a.left.computed && a.left.property.type === "AssignmentExpression") {
        const inner = a.left.property;
        if (inner.right.type === "Literal" && a.right.type === "Literal") values.push([inner.right.value, a.right.value]);
      }
    },
  });
  const parent = innermost(messageRanges, i.start, i.end);
  const ns = namespaces.find((n) => n.start <= i.start && i.end <= n.end);
  enums[parent ? `${parent.path}.${i.name}` : `${ns ? ns.name : "im_proto"}.${i.name}`] = values;
}

// Keep what the spec's roots reach; trim the listed messages to the fields named.
const trim = spec.trim ?? {};
const fieldsOf = (p) => {
  const keep = trim[p];
  const all = messages[p].fields;
  if (!keep) return all;
  const missing = keep.filter((k) => !all.some((f) => f.name === k));
  if (missing.length) throw new Error(`${p}: no fields ${missing}`);
  return all.filter((f) => keep.includes(f.name));
};
const keep = new Set();
const stack = [...spec.roots];
while (stack.length) {
  const p = stack.pop();
  if (keep.has(p)) continue;
  if (!messages[p]) throw new Error(`unknown message ${p}`);
  keep.add(p);
  const parts = p.split(".");
  for (let i = 2; i < parts.length; i++) {
    const parent = parts.slice(0, i).join(".");
    if (messages[parent]) stack.push(parent);
  }
  for (const f of fieldsOf(p)) for (const t of [f.type, f.value]) if (t?.startsWith(".")) stack.push(t.slice(1));
}
const keepEnums = new Set(spec.enums ?? []);
for (const e of keepEnums) if (!enums[e]) throw new Error(`unknown enum ${e}`);

const tree = {};
for (const p of [...keep, ...keepEnums].sort()) {
  let node = tree;
  for (const part of p.split(".").slice(1)) node = node[part] ??= {};
}
const nodeAt = (p) => p.split(".").slice(1).reduce((n, part) => n[part], tree);

function emitMessage(p, indent, out) {
  const pad = "  ".repeat(indent);
  const required = new Set(messages[p].required);
  out.push(`${pad}message ${p.split(".").pop()} {`);
  for (const f of fieldsOf(p)) {
    if (f.map) {
      out.push(`${pad}  map<${f.key}, ${f.value}> ${f.name} = ${f.number};`);
      continue;
    }
    const label = f.repeated ? "repeated" : required.has(f.name) ? "required" : "optional";
    out.push(`${pad}  ${label} ${f.type} ${f.name} = ${f.number}${f.packed ? " [packed = true]" : ""};`);
  }
  emitChildren(p, indent + 1, out);
  out.push(`${pad}}`);
}

function emitEnum(p, indent, out) {
  const pad = "  ".repeat(indent);
  const name = p.split(".").pop();
  const values = enums[p];
  out.push(`${pad}enum ${name} {`);
  if (new Set(values.map(([, v]) => v)).size !== values.length) out.push(`${pad}  option allow_alias = true;`);
  const seen = new Set();
  for (const [n, v] of values) {
    if (seen.has(n)) continue;
    seen.add(n);
    // Prefixed: proto2 enum values share their package's scope.
    out.push(`${pad}  ${name}_${n} = ${v};`);
  }
  out.push(`${pad}}`);
}

function emitChildren(p, indent, out) {
  for (const child of Object.keys(nodeAt(p)).sort()) {
    const c = `${p}.${child}`;
    if (keep.has(c)) emitMessage(c, indent, out);
    else if (keepEnums.has(c)) emitEnum(c, indent, out);
  }
}

const out = [
  "// TikTok's web IM protocol, rebuilt from the protobufjs code in TikTok's web client",
  `// by crates/tiktok/proto/extract.mjs. Source: ${spec.source}.`,
  "// Do not edit by hand: change spec.json and rerun the script.",
  "// Only what the client uses is kept; RequestBody and ResponseBody list only the",
  "// commands it sends or receives (other fields are skipped when decoding).",
  'syntax = "proto2";',
  "",
  "package im_proto;",
  "",
];
for (const top of Object.keys(tree).sort()) {
  const p = `im_proto.${top}`;
  if (keep.has(p)) emitMessage(p, 0, out);
  else if (keepEnums.has(p)) emitEnum(p, 0, out);
  out.push("");
}
fs.writeFileSync(output, out.join("\n"));
console.log(`${Object.keys(messages).length} messages and ${Object.keys(enums).length} enums found; wrote ${keep.size} messages and ${keepEnums.size} enums`);
