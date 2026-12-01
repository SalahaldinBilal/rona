import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import path from "node:path";

import { releaseNotes } from "./changelog.mts";
import { doneFilePath, doneNames, manifest, newestDone, notesWithDownloads } from "./manifest.mts";
import type { Entry } from "./manifest.mts";
import { PUBLIC_KEY_PATH, signData, verifySignature } from "./minisign.mts";
import { capture, read, requireEnv, root, run, TaskError, write } from "./util.mts";
import { compareVersions, isVersion, packageVersion } from "./version.mts";

export const BUCKET = "rona-files";
export const DOWNLOAD_DOMAIN = "rona.won.fyi";
const MANIFEST_PATH = "updater/latest.json";

interface Artifact {
    // The platform's name in the release workflow. Its build artifact is downloaded into bundles/bundle-<name>.
    name: string;
    label: string;
    suffix: string;
    publishedSuffix: string;
    // Key in latest.json, `<os>-<arch>` as the app builds it.
    platform: string;
}

const ARTIFACTS: Artifact[] = [
    {
        name: "windows",
        label: "Windows",
        suffix: "-setup.exe",
        publishedSuffix: "x64-setup.exe",
        platform: "windows-x86_64",
    },
    {
        name: "linux",
        label: "Linux (AppImage)",
        suffix: ".AppImage",
        publishedSuffix: "amd64.AppImage",
        platform: "linux-x86_64",
    },
];

/** The platforms already done for this version, and "nix" once both Nix builds are, as JSON for the workflow. */
export function deployed(): string {
    authorizeB2();
    return JSON.stringify(doneNames(listInstallers(), packageVersion()));
}

/** Uploads one platform's files. Touches nothing another platform or version writes, so any number can run at once. */
export function deploy(platformName: string): void {
    const artifact = findArtifact(platformName);
    const version = packageVersion();
    const tag = `v${version}`;
    const notes = releaseNotes(read(path.join(root, "CHANGELOG.md")), version);
    const signKey = requireEnv("RONA_SIGN_KEY");
    const signPassword = requireEnv("RONA_SIGN_PASSWORD");
    const publicKey = read(path.join(root, PUBLIC_KEY_PATH));

    authorizeB2();
    // A re-run of an older attempt doesn't know what was deployed since, and must not replace it.
    if (doneNames(listInstallers(), version).includes(artifact.name)) {
        console.log(`${tag} is already deployed for ${artifact.name}.`);
        return;
    }

    const staging = emptyStaging();
    const built = findBuiltFile(path.join(root, "bundles", `bundle-${artifact.name}`), artifact.suffix);
    const file = path.join(staging, publishedName(artifact, version));
    copyFileSync(built, file);
    const bytes = readFileSync(file);
    const signature = signData(bytes, signKey, signPassword);
    // The app only accepts signatures from the key compiled into it, so a different key fails here, not there.
    if (!verifySignature(bytes, signature, publicKey)) {
        throw new TaskError(`the signature of ${path.basename(file)} doesn't verify with ${PUBLIC_KEY_PATH}`);
    }
    write(`${file}.minisig`, signature);

    const remotePath = installerPath(artifact, version);
    upload(file, remotePath);
    upload(`${file}.minisig`, `${remotePath}.minisig`);

    ensureRelease(version, notes);
    run("gh", ["release", "upload", tag, "--clobber", file, `${file}.minisig`]);

    const entry: Entry = { version, notes, url: downloadUrl(remotePath), signature };
    uploadDoneFile(version, artifact.name, entry);
    console.log(`\nDeployed ${tag} for ${artifact.name}.`);
}

/**
 * Points the latest download, latest.json and the release notes' download links at what is deployed. These are shared
 * by every platform, so the workflow runs one of these at a time.
 */
export function publish(platformName: string): void {
    const artifact = findArtifact(platformName);
    const version = packageVersion();
    const notes = releaseNotes(read(path.join(root, "CHANGELOG.md")), version);

    authorizeB2();
    const paths = listInstallers();
    const newest = newestDone(paths, artifact.name);
    if (newest === undefined) {
        throw new TaskError(`no version has been deployed for ${artifact.name}`);
    }
    const entries = new Map<string, Entry>();
    for (const { name, platform } of ARTIFACTS) {
        const newestVersion = newestDone(paths, name);
        if (newestVersion !== undefined) {
            entries.set(platform, readDoneFile(newestVersion, name));
        }
    }

    const source = `b2://${BUCKET}/${installerPath(artifact, newest)}`;
    const latest = `b2://${BUCKET}/rona_latest_${artifact.publishedSuffix}`;
    console.log(`Copying ${source} -> ${latest}`);
    run("b2", ["file", "server-side-copy", source, latest]);

    const manifestPath = path.join(emptyStaging(), "latest.json");
    write(manifestPath, manifest(entries, new Date().toISOString()));
    upload(manifestPath, MANIFEST_PATH);

    const doneNow = doneNames(paths, version);
    const done = ARTIFACTS.filter(({ name }) => doneNow.includes(name));
    ensureRelease(version, notes);
    attachMissingFiles(version, done);
    const downloads = done.map((artifact) => ({
        label: artifact.label,
        url: downloadUrl(installerPath(artifact, version)),
    }));
    run("gh", ["release", "edit", `v${version}`, "--notes", notesWithDownloads(notes, downloads)]);
}

export function markNixDone(): void {
    const version = packageVersion();
    authorizeB2();
    uploadDoneFile(version, "nix", { version });
}

function listInstallers(): string[] {
    return capture("b2", ["ls", "--recursive", `b2://${BUCKET}/installer/`]).split(/\r?\n/);
}

// `b2 file cat` can't write to the socket Node gives it as stdout.
function readDoneFile(version: string, name: string): Entry {
    const file = path.join(emptyStaging(), `${name}.json`);
    run("b2", ["file", "download", "--no-progress", `b2://${BUCKET}/${doneFilePath(version, name)}`, file]);
    return JSON.parse(read(file)) as Entry;
}

function uploadDoneFile(version: string, name: string, contents: object): void {
    const file = path.join(emptyStaging(), `${name}.json`);
    write(file, JSON.stringify(contents, null, 2));
    upload(file, doneFilePath(version, name));
}

// Another platform can create the release between the check and here, which makes `create` fail.
function ensureRelease(version: string, notes: string): void {
    const tag = `v${version}`;
    const list = capture("gh", ["release", "list", "--limit", "1000", "--json", "tagName,isDraft"]);
    const published = (JSON.parse(list) as { tagName: string; isDraft: boolean }[])
        .filter((release) => !release.isDraft)
        .map((release) => release.tagName);
    if (published.includes(tag)) {
        return;
    }
    // Without this, GitHub marks an older tag that is deployed late as the latest release.
    const others = published.map((other) => other.replace(/^v/, "")).filter(isVersion);
    const latest = `--latest=${others.every((other) => compareVersions(other, version) < 0)}`;
    try {
        run("gh", ["release", "create", tag, "--verify-tag", "--title", tag, "--notes", notes, latest]);
    } catch {
        run("gh", ["release", "view", tag]);
    }
}

// Deleting a tag turns its release into a draft, and the new one starts without the files of skipped platforms.
function attachMissingFiles(version: string, done: Artifact[]): void {
    const tag = `v${version}`;
    const release = JSON.parse(capture("gh", ["release", "view", tag, "--json", "assets"])) as {
        assets: { name: string }[];
    };
    const attached = release.assets.map((asset) => asset.name);
    const staging = emptyStaging();
    for (const artifact of done) {
        for (const suffix of ["", ".minisig"]) {
            const name = publishedName(artifact, version) + suffix;
            if (!attached.includes(name)) {
                const file = path.join(staging, name);
                const source = `b2://${BUCKET}/${installerPath(artifact, version)}${suffix}`;
                run("b2", ["file", "download", "--no-progress", source, file]);
                run("gh", ["release", "upload", tag, "--clobber", file]);
            }
        }
    }
}

function findArtifact(name: string): Artifact {
    const artifact = ARTIFACTS.find((artifact) => artifact.name === name);
    if (!artifact) {
        throw new TaskError(`unknown platform "${name}", use ${ARTIFACTS.map(({ name }) => name).join(" or ")}`);
    }
    return artifact;
}

function publishedName(artifact: Artifact, version: string): string {
    return `rona_${version}_${artifact.publishedSuffix}`;
}

function installerPath(artifact: Artifact, version: string): string {
    return `installer/${version}/${publishedName(artifact, version)}`;
}

function downloadUrl(remotePath: string): string {
    return `https://${DOWNLOAD_DOMAIN}/${remotePath}`;
}

function emptyStaging(): string {
    const staging = path.join(root, "release-files");
    rmSync(staging, { recursive: true, force: true });
    mkdirSync(staging, { recursive: true });
    return staging;
}

// Its output is the account's details, which would end up in what `deployed` prints for the workflow.
function authorizeB2(): void {
    capture("b2", ["account", "authorize", requireEnv("B2_APPLICATION_KEY_ID"), requireEnv("B2_APPLICATION_KEY")]);
}

function upload(local: string, remote: string): void {
    console.log(`Uploading ${local} -> b2://${BUCKET}/${remote}`);
    run("b2", ["file", "upload", BUCKET, local, remote]);
}

// The packagers name files after the product and version, so they are found by suffix anywhere in the bundle.
function findBuiltFile(dir: string, suffix: string): string {
    let entries: string[];
    try {
        entries = readdirSync(dir, { recursive: true, encoding: "utf8" });
    } catch {
        entries = [];
    }
    const matches = entries.filter((entry) => entry.endsWith(suffix)).map((entry) => path.join(dir, entry));
    if (matches.length === 0) {
        throw new TaskError(`no *${suffix} file in ${dir}`);
    }
    if (matches.length > 1) {
        throw new TaskError(`more than one *${suffix} file in ${dir}`);
    }
    return matches[0];
}
