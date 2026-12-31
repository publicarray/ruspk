import { formatDownloads } from "../format";

export function DownloadsBadge({ count }) {
    const downloads = formatDownloads(count);
    if (!downloads) return null;
    return (
        <span
            title="In the last 90 days"
            className="inline-block px-2 py-0.5 text-xs rounded-full bg-green-700 text-white whitespace-nowrap"
        >
            {downloads} downloads
        </span>
    );
}

export function ArchivedBadge() {
    return <span className="inline-block px-2 py-0.5 text-xs rounded-full bg-gray-600 text-white">Archived</span>;
}
