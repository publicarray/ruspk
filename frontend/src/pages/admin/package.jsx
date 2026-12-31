import { useState } from "react";
import { del, post } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import Field from "../../components/field";
import Modal from "../../components/modal";
import { formatDate } from "../../format";

export default function AdminPackagePage() {
    const list = useList("package");
    const [isOpen, setIsOpen] = useState(false);

    const columns = [
        { header: "Id", cell: (row) => row.id },
        { header: "Name", cell: (row) => row.name },
        { header: "Author", cell: (row) => row.author },
        { header: "Insert Date", cell: (row) => formatDate(row.insert_date) },
        {
            header: "Actions",
            cell: (row) => (
                <DeleteBtn
                    what={`package ${row.name} with all its versions, builds and files`}
                    onDelete={() => list.change(() => del(`/api/package/${row.id}`))}
                />
            ),
        },
    ];

    async function add(form) {
        await post("/api/package", { name: form.get("name") });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Package</h1>
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Package</Button>
            <Modal isOpen={isOpen} onClose={() => setIsOpen(false)} title="Add Package" submitLabel="Add" onSubmit={add}>
                <Field data-autofocus label="Name:" name="name" maxLength="50" required />
                <p className="text-sm">The package appears in the list once its first version has been published.</p>
            </Modal>
        </>
    );
}
