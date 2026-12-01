import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";

const read = (p: string) => readFileSync(p, "utf8");

describe("version", () => {
  it("is the same in package.json, tauri.conf.json and Cargo.toml (Settings shows package.json's)", () => {
    const pkg = JSON.parse(read("package.json")).version;
    const tauri = JSON.parse(read("src-tauri/tauri.conf.json")).version;
    const cargo = read("src-tauri/Cargo.toml").match(/^version = "([^"]+)"/m)?.[1];
    expect(pkg).toMatch(/^\d+\.\d+\.\d+$/);
    expect(tauri).toBe(pkg);
    expect(cargo).toBe(pkg);
  });
});
