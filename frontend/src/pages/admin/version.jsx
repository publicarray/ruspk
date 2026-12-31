import { useState } from "react";
import { del } from "../../api";
import BuildActions from "../../components/build-actions";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import { DetailsLink } from "../../components/details";
import Filters, { YES_NO } from "../../components/filters";
import { formatBoolean, formatDay, formatSize, versionName } from "../../format";

export default function VersionPage() {
    const list = useList("admin/version", "-insert_date");
    const [selected, setSelected] = useState(new Set());

    const columns = [
        {
            header: "Package",
            sort: "package",
            cell: (row) => <DetailsLink to={list.link(`/admin/version/${row.id}`)}>{row.package}</DetailsLink>,
        },
        { header: "Upstream version", sort: "upstream_version", cell: (row) => row.upstream_version },
        { header: "Revision", sort: "revision", cell: (row) => row.revision },
        { header: "Beta", sort: "beta", cell: (row) => formatBoolean(row.beta) },
        { header: "All active", sort: "all_builds_active", cell: (row) => formatBoolean(row.all_builds_active) },
        { header: "All uploaded", sort: "all_builds_uploaded", cell: (row) => formatBoolean(row.all_builds_uploaded) },
        { header: "Size", nowrap: true, sort: "total_size", cell: (row) => formatSize(row.total_size) },
        { header: "Added", nowrap: true, sort: "insert_date", cell: (row) => formatDay(row.insert_date) },
        {
            header: "Actions",
            cell: (row) => (
                <DeleteBtn
                    what={`${row.package} ${versionName(row)} with all its builds and files`}
                    onDelete={() => list.change(() => del(`/api/version/${row.id}`))}
                />
            ),
        },
    ];

    return (
        <>
            <h1 className="text-2xl my-4">Version</h1>
            <Filters
                list={list}
                filters={[
                    { name: "q", label: "Package" },
                    { name: "version", label: "Version" },
                    { name: "beta", label: "Beta", options: YES_NO },
                    { name: "active", label: "All active", options: YES_NO },
                    { name: "uploaded", label: "All uploaded", options: YES_NO },
                ]}
            />
            <BuildActions kind="version_ids" selected={selected} onDone={list.refresh} />
            <DataTable list={list} columns={columns} selected={selected} onSelect={setSelected} />
        </>
    );
}
