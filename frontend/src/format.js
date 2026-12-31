export const formatBoolean = (value) => ({ true: "Yes", false: "No" })[value] ?? "-";
const LEVELS = [
    [100_000, "100k+"],
    [50_000, "50k+"],
    [25_000, "25k+"],
    [10_000, "10k+"],
    [5_000, "5k+"],
    [2_500, "2.5k+"],
    [1_000, "1k+"],
];
/** Rough number of downloads as shown by spkrepo, or `undefined` for few */
export const formatDownloads = (count) => LEVELS.find(([level]) => count >= level)?.[1];
export const formatDate = (value) => (value ? value.replace("T", " ").split(".")[0] : "-");
export const formatDay = (value) => (value ? value.slice(0, 10) : "-");
export const formatCount = (value) => (value ?? 0).toLocaleString();
export const formatSize = (bytes) => (bytes ? `${(bytes / 1024 / 1024).toFixed(1)} MB` : "-");
export const versionName = (row) => `${row.upstream_version}-${row.revision}`;
export const storageName = (value) => ({ local: "Local", remote: "Object storage" })[value] ?? value;
