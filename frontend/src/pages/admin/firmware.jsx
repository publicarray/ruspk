import { useState } from "react";
import { post } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import Field from "../../components/field";
import Modal from "../../components/modal";
import Search from "../../components/search";
import { formatCount } from "../../format";

const columns = [
    { header: "Version", sort: "version", cell: (row) => row.version },
    { header: "Build", sort: "build", cell: (row) => row.build },
    { header: "Type", sort: "type", cell: (row) => row.type.toUpperCase() },
    { header: "By NAS", sort: "nas_count", cell: (row) => formatCount(row.nas_count) },
    { header: "By NAS (90 days)", sort: "recent_nas_count", cell: (row) => formatCount(row.recent_nas_count) },
    { header: "By build", sort: "build_count", cell: (row) => formatCount(row.build_count) },
    { header: "By build (90 days)", sort: "recent_build_count", cell: (row) => formatCount(row.recent_build_count) },
];

export default function FirmwarePage() {
    const list = useList("admin/firmware", "type");
    const [isOpen, setIsOpen] = useState(false);

    async function add(form) {
        await post("/api/firmware", {
            version: form.get("version"),
            build: Number(form.get("build")),
            type: form.get("type"),
        });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Firmware</h1>
            <p className="mb-4">
                Downloads are counted for the firmware of the NAS and for the one its build was made for.
            </p>
            <Search list={list} label="Search" />
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Firmware</Button>
            <Modal isOpen={isOpen} onClose={() => setIsOpen(false)} title="Add Firmware" submitLabel="Add" onSubmit={add}>
                <Field data-autofocus label="Version:" name="version" placeholder="7.2" pattern="\d+\.\d" maxLength="4" required />
                <Field label="Build:" name="build" type="number" min="1" required />
                <label className="block mb-2">
                    Type:
                    <select name="type" className="block w-full rounded-sm dark:bg-gray-800 dark:border-gray-600">
                        <option value="dsm">DSM (NAS)</option>
                        <option value="srm">SRM (router)</option>
                    </select>
                </label>
            </Modal>
        </>
    );
}
