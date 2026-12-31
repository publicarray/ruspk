import { DetailsLink, DetailsPage, External, LongText, Section, Sections, useDetails } from "../../components/details";
import Table from "../../components/table";
import { formatBoolean, formatCount, formatDate, formatDay, formatSize, storageName, versionName } from "../../format";
import { useProfile } from "../../profile";

const buildColumns = [
    {
        header: "Architectures",
        cell: (row) => <DetailsLink to={`/admin/build/${row.id}`}>{row.architectures.join(", ")}</DetailsLink>,
    },
    { header: "Minimum firmware", cell: (row) => row.firmware },
    { header: "Active", cell: (row) => formatBoolean(row.active) },
    { header: "Signed", cell: (row) => formatBoolean(row.signed) },
    { header: "Storage", nowrap: true, cell: (row) => storageName(row.storage) },
    { header: "Size", nowrap: true, cell: (row) => formatSize(row.size) },
    { header: "Added", nowrap: true, cell: (row) => formatDay(row.insert_date) },
];

export default function VersionDetailsPage() {
    const entry = useDetails("version");
    const { managesPackages } = useProfile();
    return (
        <DetailsPage entry={entry} title={(row) => `${row.package} ${versionName(row)}`}>
            {(row) => (
                <>
                    <Sections>
                        <Section
                            title="Version"
                            items={{
                                Package: managesPackages ? (
                                    <DetailsLink to={`/admin/package/${row.package_id}`}>{row.package}</DetailsLink>
                                ) : (
                                    row.package
                                ),
                                Name: row.displayname,
                                "Upstream version": row.upstream_version,
                                Revision: row.revision,
                                Beta: formatBoolean(row.beta),
                                "Report problems": <External url={row.report_url} />,
                                Added: formatDate(row.insert_date),
                            }}
                        />
                        <Section
                            title="Origin"
                            items={{
                                Maintainer: <External name={row.maintainer} url={row.maintainer_url} />,
                                Distributor: <External name={row.distributor} url={row.distributor_url} />,
                                License: <LongText text={row.license} />,
                                "Needs services": row.services.join(", "),
                            }}
                        />
                        <Section
                            title="Builds"
                            items={{
                                "All active": formatBoolean(row.all_builds_active),
                                "All in object storage": formatBoolean(row.all_builds_uploaded),
                                "Total size": formatSize(row.total_size),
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
                    <Table rows={row.build_list} columns={buildColumns} />
                </>
            )}
        </DetailsPage>
    );
}
