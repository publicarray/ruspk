import { DetailsLink, DetailsPage, LongText, Section, Sections, useDetails } from "../../components/details";
import { formatBoolean, formatDate, formatSize, storageName, versionName } from "../../format";

export default function BuildDetailsPage() {
    const entry = useDetails("build");
    return (
        <DetailsPage
            entry={entry}
            title={(row) => `${row.package} ${versionName(row)} for ${row.architectures.join(", ")}`}
        >
            {(row) => (
                <Sections>
                    <Section
                        title="Build"
                        items={{
                            Version: (
                                <DetailsLink to={`/admin/version/${row.version_id}`}>
                                    {row.package} {versionName(row)}
                                </DetailsLink>
                            ),
                            Description: row.description,
                            Publisher: row.publisher,
                            Added: formatDate(row.insert_date),
                        }}
                    />
                    <Section
                        title="Runs on"
                        items={{
                            Architectures: row.architectures.join(", "),
                            "Minimum firmware": row.firmware,
                            "Maximum firmware": row.firmware_max,
                            "Needs packages": row.dependencies,
                            "Conflicts with": row.conflicts,
                        }}
                    />
                    <Section
                        title="File"
                        items={{
                            Path: row.path,
                            Size: formatSize(row.size),
                            "Package checksum (MD5)": row.md5,
                            "Application checksum": row.checksum,
                            Storage: storageName(row.storage),
                        }}
                    />
                    <Section
                        title="State"
                        items={{
                            Active: formatBoolean(row.active),
                            Signed: formatBoolean(row.signed),
                            "Install wizard": formatBoolean(row.install_wizard),
                            "Upgrade wizard": formatBoolean(row.upgrade_wizard),
                            Startable: formatBoolean(row.startable),
                        }}
                    />
                    <Section title="Changelog" items={{ Changes: <LongText text={row.changelog} /> }} />
                </Sections>
            )}
        </DetailsPage>
    );
}
