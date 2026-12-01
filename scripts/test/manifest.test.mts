import assert from "node:assert/strict";
import { test } from "node:test";

import { doneNames, manifest, newestDone, notesWithDownloads } from "../lib/manifest.mts";
import type { Entry } from "../lib/manifest.mts";

function entry(version: string): Entry {
    return { version, notes: `- Notes of ${version}.`, url: `https://rona.won.fyi/${version}`, signature: "sig" };
}

const BUCKET = [
    "installer/0.10.0/done/nix.json",
    "installer/0.10.0/done/windows.json",
    "installer/0.10.0/rona_0.10.0_amd64.AppImage",
    "installer/0.10.0/rona_0.10.0_amd64.AppImage.minisig",
    "installer/0.10.0/rona_0.10.0_x64-setup.exe",
    "installer/0.2.2/rona_0.2.2_amd64.AppImage",
    "installer/0.9.0/done/linux.json",
    "installer/0.9.0/done/windows.json",
];

test("a platform that failed on the newest version stays on its last deployed one", () => {
    assert.equal(newestDone(BUCKET, "windows"), "0.10.0");
    assert.equal(newestDone(BUCKET, "linux"), "0.9.0");
});

test("running a tag again skips what is done and not what only has its files up", () => {
    assert.deepEqual(doneNames(BUCKET, "0.10.0"), ["nix", "windows"]);
});

test("versions from before done files don't count as deployed", () => {
    assert.deepEqual(doneNames(BUCKET, "0.2.2"), []);
});

// 0.2.2 and earlier only read the top version, later versions only their platform's entry.
test("the manifest has the newest version on top and each platform's own below", () => {
    const entries = new Map([
        ["linux-x86_64", entry("0.9.0")],
        ["windows-x86_64", entry("0.10.0")],
    ]);
    const parsed = JSON.parse(manifest(entries, "2026-12-01T12:00:00.000Z"));
    assert.equal(parsed.version, "v0.10.0");
    assert.equal(parsed.notes, "- Notes of 0.10.0.");
    assert.equal(parsed.platforms["windows-x86_64"].version, "v0.10.0");
    assert.equal(parsed.platforms["linux-x86_64"].version, "v0.9.0");
    assert.equal(parsed.platforms["linux-x86_64"].notes, "- Notes of 0.9.0.");
    assert.equal(parsed.platforms["linux-x86_64"].url, "https://rona.won.fyi/0.9.0");
});

test("a platform that was never deployed is left out of the manifest", () => {
    const parsed = JSON.parse(manifest(new Map([["windows-x86_64", entry("0.10.0")]]), "2026-12-01T12:00:00.000Z"));
    assert.deepEqual(Object.keys(parsed.platforms), ["windows-x86_64"]);
});

test("the release notes end with the download links", () => {
    const downloads = [{ label: "Windows", url: "https://rona.won.fyi/installer/0.2.2/rona_0.2.2_x64-setup.exe" }];
    assert.equal(
        notesWithDownloads("### Fixed\n- A crash.", downloads),
        "### Fixed\n- A crash.\n\n### Downloads\n\n" +
            "- Windows: https://rona.won.fyi/installer/0.2.2/rona_0.2.2_x64-setup.exe",
    );
});
