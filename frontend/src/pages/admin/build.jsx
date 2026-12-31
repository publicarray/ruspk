import { Switch } from "@headlessui/react";
import { useState } from "react";
import { del, put } from "../../api";
import BuildActions from "../../components/build-actions";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import { DetailsLink } from "../../components/details";
import Filters, { YES_NO } from "../../components/filters";
import { formatBoolean, formatDay, formatSize, storageName, versionName } from "../../format";

export default function BuildPage() {
    const list = useList("admin/build", "-insert_date");
    const [selected, setSelected] = useState(new Set());

    const columns = [
        {
            header: "Package",
            sort: "package",
            cell: (row) => <DetailsLink to={list.link(`/admin/build/${row.id}`)}>{row.package}</DetailsLink>,
        },
        { header: "Version", sort: "revision", cell: versionName },
        {
            header: "Architectures",
            cell: (row) => (
                <span className="line-clamp-2" title={row.architectures.join(", ")}>
                    {row.architectures.join(", ")}
                </span>
            ),
        },
        { header: "Firmware", sort: "firmware", cell: (row) => row.firmware },
        { header: "Publisher", sort: "publisher", cell: (row) => row.publisher },
        { header: "Size", nowrap: true, sort: "size", cell: (row) => formatSize(row.size) },
        { header: "Storage", nowrap: true, sort: "storage", cell: (row) => storageName(row.storage) },
        { header: "Signed", sort: "signed", cell: (row) => formatBoolean(row.signed) },
        { header: "Added", nowrap: true, sort: "insert_date", cell: (row) => formatDay(row.insert_date) },
        {
            header: "Active",
            sort: "active",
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
            <Filters
                list={list}
                filters={[
                    { name: "q", label: "Package" },
                    { name: "version", label: "Version" },
                    { name: "arch", label: "Architecture" },
                    { name: "firmware", label: "Firmware from" },
                    { name: "publisher", label: "Publisher" },
                    { name: "storage", label: "Storage", options: { local: "local", remote: "object storage" } },
                    { name: "active", label: "Active", options: YES_NO },
                ]}
            />
            <BuildActions kind="ids" selected={selected} onDone={list.refresh} />
            <DataTable list={list} columns={columns} selected={selected} onSelect={setSelected} />
        </>
    );
}
