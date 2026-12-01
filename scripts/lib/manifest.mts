import { TaskError } from "./util.mts";
import { compareVersions, isVersion } from "./version.mts";

/** What a platform's done file holds, and its entry in latest.json. */
export interface Entry {
    version: string;
    notes: string;
    url: string;
    signature: string;
}

/** The file in the bucket that says a platform is deployed, uploaded after everything else of that platform. */
export function doneFilePath(version: string, name: string): string {
    return `installer/${version}/done/${name}.json`;
}

/** The names of everything that is done for a version, out of the paths in the bucket. */
export function doneNames(paths: string[], version: string): string[] {
    const done = paths.map(parseDoneFile).filter((file) => file !== undefined);
    return done.filter((file) => file.version === version).map((file) => file.name);
}

export function newestDone(paths: string[], name: string): string | undefined {
    const done = paths.map(parseDoneFile).filter((file) => file !== undefined);
    const versions = done.filter((file) => file.name === name).map((file) => file.version);
    return versions.sort((a, b) => compareVersions(b, a))[0];
}

function parseDoneFile(file: string): { version: string; name: string } | undefined {
    const match = /^installer\/([^/]+)\/done\/([^/]+)\.json$/.exec(file);
    return match && isVersion(match[1]) ? { version: match[1], name: match[2] } : undefined;
}

// Versions up to 0.2.2 read the version and notes at the top, later ones read their platform's entry.
export function manifest(entries: Map<string, Entry>, date: string): string {
    const newest = [...entries.values()].sort((a, b) => compareVersions(b.version, a.version))[0];
    if (newest === undefined) {
        throw new TaskError("no platform has been deployed");
    }
    const platforms = Object.fromEntries(
        [...entries].map(([platform, entry]) => [platform, { ...entry, version: `v${entry.version}` }]),
    );
    return JSON.stringify({ version: `v${newest.version}`, notes: newest.notes, pub_date: date, platforms }, null, 2);
}

export function notesWithDownloads(notes: string, downloads: { label: string; url: string }[]): string {
    const lines = downloads.map(({ label, url }) => `- ${label}: ${url}`);
    return `${notes}\n\n### Downloads\n\n${lines.join("\n")}`;
}
