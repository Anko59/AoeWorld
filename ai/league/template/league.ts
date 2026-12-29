// The league's tool for a mutator that runs on pi, which has no shell there: the same `tool` as the others use.
import { execFile } from "node:child_process";
import { Type } from "typebox";

export default function (pi) {
  pi.registerTool({
    name: "league",
    label: "League",
    description: "The league's tool: take, check, play, study, settings, split, losses, games, orders, query, state, notes, note, report, wait. `words` is what follows `tool` on a command line.",
    parameters: Type.Object({ words: Type.Array(Type.String()) }),
    execute(_id, { words }, signal) {
      return new Promise((resolve) => {
        execFile("/usr/bin/python3", [process.env.LEAGUE_TOOL, ...words], { signal, maxBuffer: 1 << 24 }, (error, out, err) =>
          resolve({ content: [{ type: "text", text: out || err || String(error) }], details: {} }),
        );
      });
    },
  });
}
