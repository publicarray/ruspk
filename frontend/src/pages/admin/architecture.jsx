import { useState } from "react";
import { post } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import Field from "../../components/field";
import Modal from "../../components/modal";

const columns = [
    { header: "Id", cell: (row) => row.id },
    { header: "Code", cell: (row) => row.code },
];

export default function ArchitecturePage() {
    const list = useList("architecture");
    const [isOpen, setIsOpen] = useState(false);

    async function add(form) {
        await post("/api/architecture", { code: form.get("code") });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Architecture</h1>
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Architecture</Button>
            <Modal
                isOpen={isOpen}
                onClose={() => setIsOpen(false)}
                title="Add Architecture"
                submitLabel="Add"
                onSubmit={add}
            >
                <Field data-autofocus label="Architecture:" name="code" maxLength="20" required />
            </Modal>
        </>
    );
}
