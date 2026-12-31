import { useState } from "react";
import { del } from "../../api";
import BuildActions from "../../components/build-actions";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import { formatBoolean, formatDate } from "../../format";

export default function VersionPage() {
    const list = useList("version");
    const [selected, setSelected] = useState(new Set());

    const columns = [
        { header: "Id", cell: (row) => row.id },
        { header: "Package", cell: (row) => row.package },
        { header: "Upstream Version", cell: (row) => row.upstream_version },
        { header: "Revision", cell: (row) => row.revision },
        { header: "Beta", cell: (row) => formatBoolean(Boolean(row.report_url)) },
        { header: "Insert Date", cell: (row) => formatDate(row.insert_date) },
        { header: "All Builds Active", cell: (row) => formatBoolean(row.all_builds_active) },
        { header: "Install Wizard", cell: (row) => formatBoolean(row.install_wizard) },
        { header: "Upgrade Wizard", cell: (row) => formatBoolean(row.upgrade_wizard) },
        { header: "Startable", cell: (row) => formatBoolean(row.startable) },
        {
            header: "Actions",
            cell: (row) => (
                <DeleteBtn
                    what={`${row.package} ${row.upstream_version}-${row.revision} with all its builds and files`}
                    onDelete={() => list.change(() => del(`/api/version/${row.id}`))}
                />
            ),
        },
    ];

    return (
        <>
            <h1 className="text-2xl my-4">Version</h1>
            <BuildActions kind="version_ids" selected={selected} onDone={list.refresh} />
            <DataTable list={list} columns={columns} selected={selected} onSelect={setSelected} />
        </>
    );
}
