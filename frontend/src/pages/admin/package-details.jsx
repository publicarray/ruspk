import { DetailsLink, DetailsPage, Section, Sections, useDetails } from "../../components/details";
import DownloadCharts from "../../components/download-charts";
import Table from "../../components/table";
import { formatBoolean, formatCount, formatDate, formatDay, formatSize, versionName } from "../../format";

const versionColumns = [
    { header: "Version", cell: (row) => <DetailsLink to={`/admin/version/${row.id}`}>{versionName(row)}</DetailsLink> },
    { header: "Beta", cell: (row) => formatBoolean(row.beta) },
    { header: "Builds", cell: (row) => row.builds },
    { header: "All active", cell: (row) => formatBoolean(row.all_builds_active) },
    { header: "All uploaded", cell: (row) => formatBoolean(row.all_builds_uploaded) },
    { header: "Size", nowrap: true, cell: (row) => formatSize(row.total_size) },
    { header: "Added", nowrap: true, cell: (row) => formatDay(row.insert_date) },
];

export default function PackageDetailsPage() {
    const entry = useDetails("package");
    return (
        <DetailsPage entry={entry} title={(row) => row.name}>
            {(row) => (
                <>
                    <Sections>
                        <Section
                            title="Package"
                            items={{
                                Author: row.author?.username,
                                Maintainers: row.maintainers.map((user) => user.username).join(", "),
                                Archived: formatBoolean(row.archived),
                                Added: formatDate(row.insert_date),
                                "Public page": <DetailsLink to={`/package/${row.name}`}>Open</DetailsLink>,
                            }}
                        />
                        <Section
                            title="Downloads"
                            items={{
                                Total: formatCount(row.download_count),
                                "Last 90 days": formatCount(row.recent_download_count),
                                "Last download": formatDay(row.last_download_date),
                            }}
                        />
                    </Sections>
                    <DownloadCharts key={row.id} packageId={row.id} />
                    <h2 className="text-xl">Versions</h2>
                    <Table rows={row.versions} columns={versionColumns} />
                </>
            )}
        </DetailsPage>
    );
}
