// Icônes Material Design : seules celles utilisées dans l'interface sont
// incluses (dessins SVG), au lieu de la police complète de 7 000 icônes
// (~3,6 Mo). Les noms « mdi-xxx » sont relevés dans src/ à la construction.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import * as all from "@mdi/js";

const ID = "virtual:mdi-icons";

function files(dir) {
  return readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? files(p) : /\.(vue|js|ts)$/.test(f) ? [p] : [];
  });
}

const camel = (name) => name.replace(/-([a-z0-9])/g, (_, c) => c.toUpperCase());

export default function mdiIcons(srcDir) {
  return {
    name: "mdi-icons",
    resolveId: (id) => (id === ID ? "\0" + ID : null),
    load(id) {
      if (id !== "\0" + ID) return null;
      const names = new Set();
      for (const f of files(srcDir)) {
        this.addWatchFile(f);
        for (const m of readFileSync(f, "utf8").matchAll(/mdi-[a-z0-9]+(?:-[a-z0-9]+)*/g)) names.add(m[0]);
      }
      const map = {};
      for (const n of [...names].sort()) {
        const path = all[camel(n)];
        if (path) map[n] = path;
      }
      return `export default ${JSON.stringify(map)};`;
    },
  };
}
