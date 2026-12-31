import { Switch } from "@headlessui/react";
import { useState } from "react";
import { del, put } from "../../api";
import BuildActions from "../../components/build-actions";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import { formatBoolean, formatDate } from "../../format";

export default function BuildPage() {
    const list = useList("build");
    const [selected, setSelected] = useState(new Set());

    const columns = [
        { header: "Id", cell: (row) => row.id },
        { header: "Package", cell: (row) => row.package },
        { header: "Upstream Version", cell: (row) => row.upstream_version },
        { header: "Revision", cell: (row) => row.revision },
        { header: "Architectures", cell: (row) => row.architectures.join(", ") },
        { header: "Firmware", cell: (row) => row.firmware },
        { header: "Publisher", cell: (row) => row.publisher },
        { header: "Insert Date", cell: (row) => formatDate(row.insert_date) },
        { header: "Signed", cell: (row) => formatBoolean(row.signed) },
        {
            header: "Active",
            cell: (row) => (
                <Switch
                    checked={row.active}
                    onChange={(active) => list.change(() => put("/api/build/active", { id: row.id, active }))}
                    aria-label="Active"
                    className="group relative inline-flex items-center h-6 rounded-full w-11 bg-gray-200 dark:bg-gray-700 data-checked:bg-blue-600"
                >
                    <span className="inline-block w-4 h-4 bg-white rounded-full translate-x-1 group-data-checked:translate-x-6" />
                </Switch>
            ),
        },
        {
            header: "Actions",
            cell: (row) => (
                <DeleteBtn
                    what={`build ${row.id} of ${row.package}`}
                    onDelete={() => list.change(() => del(`/api/build/${row.id}`))}
                />
            ),
        },
    ];

    return (
        <>
            <h1 className="text-2xl my-4">Build</h1>
            <BuildActions kind="ids" selected={selected} onDone={list.refresh} />
            <DataTable list={list} columns={columns} selected={selected} onSelect={setSelected} />
        </>
    );
}
