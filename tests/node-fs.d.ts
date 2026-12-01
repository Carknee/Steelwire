// Tests run in Node (vitest environment "node"); this is the one Node API they use, declared here so the project
// doesn't need @types/node. Used to read stylesheets as text (Vitest blanks CSS imports, even with ?raw).
declare module "node:fs" {
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function readdirSync(path: string): string[];
}
