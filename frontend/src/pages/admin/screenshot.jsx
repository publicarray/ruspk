import { useState } from "react";
import { del, postFile } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import Field from "../../components/field";
import Image from "../../components/image";
import Modal from "../../components/modal";

export default function ScreenshotPage() {
    const list = useList("screenshot");
    const [isOpen, setIsOpen] = useState(false);

    const columns = [
        { header: "Id", cell: (row) => row.id },
        { header: "Package", cell: (row) => row.package },
        { header: "Image", cell: (row) => <Image paths={[row.path]} alt={row.path} height="100" width="160" /> },
        {
            header: "Actions",
            cell: (row) => (
                <DeleteBtn
                    what={`screenshot ${row.path}`}
                    onDelete={() => list.change(() => del(`/api/screenshot/${row.id}`))}
                />
            ),
        },
    ];

    async function add(form) {
        const file = form.get("file");
        const query = new URLSearchParams({ package: form.get("package"), filename: file.name });
        await postFile(`/api/screenshot?${query}`, file);
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Screenshot</h1>
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Screenshot</Button>
            <Modal
                isOpen={isOpen}
                onClose={() => setIsOpen(false)}
                title="Add Screenshot"
                submitLabel="Save"
                onSubmit={add}
            >
                <Field data-autofocus label="Package:" name="package" required />
                <Field label="Screenshot:" name="file" type="file" accept=".png,.jpg,.jpeg,.gif,.webp" required />
            </Modal>
        </>
    );
}
