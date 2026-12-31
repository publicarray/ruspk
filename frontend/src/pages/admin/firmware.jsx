import { useState } from "react";
import { post } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import Field from "../../components/field";
import Modal from "../../components/modal";

const columns = [
    { header: "Id", cell: (row) => row.id },
    { header: "Version", cell: (row) => row.version },
    { header: "Build", cell: (row) => row.build },
];

export default function FirmwarePage() {
    const list = useList("firmware");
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
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Firmware</Button>
            <Modal isOpen={isOpen} onClose={() => setIsOpen(false)} title="Add Firmware" submitLabel="Add" onSubmit={add}>
                <Field data-autofocus label="Version:" name="version" placeholder="7.2" pattern="\d+\.\d+" maxLength="4" required />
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
